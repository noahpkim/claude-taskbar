//! Bring a session's terminal window to the front. Call only from the click handler:
//! Windows allows SetForegroundWindow for the process that just received user input.
use crate::model::WindowRef;
use crate::win32::*;
use serde::Serialize;

#[derive(Serialize, Debug, PartialEq)]
pub struct FocusResult { pub ok: bool, pub reason: Option<&'static str> }
use std::sync::atomic::{AtomicIsize, Ordering::Relaxed};
/// The terminal window we last brought to the front (0 = none / minimized since).
static LAST: AtomicIsize = AtomicIsize::new(0);
const fn fail(r: &'static str) -> FocusResult { FocusResult { ok: false, reason: Some(r) } }

struct Search { pid: u32, best: H, area: i64 }
unsafe extern "system" fn each(h: H, l: isize) -> i32 {
    let s = &mut *(l as *mut Search);
    let mut pid = 0u32;
    GetWindowThreadProcessId(h, &mut pid);
    // visible, unowned, not a tool window
    if pid == s.pid && IsWindowVisible(h) != 0 && GetWindow(h, 4) == 0 && GetWindowLongPtrW(h, -20) & 0x80 == 0 {
        let r = rect(h);
        let a = (r.r - r.l) as i64 * (r.b - r.t) as i64;
        if a > s.area { s.area = a; s.best = h; }
    }
    1
}

/// The stored hwnd if it still belongs to `pid`, else the largest visible top-level window of `pid`.
fn resolve(w: WindowRef) -> Option<H> {
    unsafe {
        let h = w.hwnd as H;
        let mut pid = 0u32;
        if h != 0 && IsWindow(h) != 0 { GetWindowThreadProcessId(h, &mut pid); if pid == w.pid { return Some(h); } }
        let mut s = Search { pid: w.pid, best: 0, area: 0 };
        EnumWindows(each, &mut s as *mut Search as isize);
        (s.best != 0).then_some(s.best)
    }
}

pub fn focus_session(win: Option<WindowRef>) -> FocusResult { focus_inner(win, true) }

fn focus_inner(win: Option<WindowRef>, may_minimize: bool) -> FocusResult {
    let Some(w) = win else { return fail("unavailable") };
    let Some(h) = resolve(w.clone()) else { return fail(if pid_alive(w.pid) { "no-window" } else { "dead" }) };
    unsafe {
        let fg = GetForegroundWindow();
        let mut fg_pid = 0u32;
        let fg_thread = GetWindowThreadProcessId(fg, &mut fg_pid);
        // a click can activate our own strip/WebView, so "ours is in front and we last raised h" also counts as in front
        let in_front = fg == h || (fg_pid == std::process::id() && LAST.load(Relaxed) == h);
        if may_minimize && in_front && IsIconic(h) == 0 {
            ShowWindow(h, 6); // SW_MINIMIZE
            LAST.store(0, Relaxed);
            return FocusResult { ok: true, reason: Some("minimized") };
        }
        if IsIconic(h) != 0 { ShowWindow(h, 9); } // SW_RESTORE
        // the click may have gone to the WebView process, not ours, so borrow the foreground thread's input state
        let me = GetCurrentThreadId();
        let attached = fg_thread != 0 && fg_thread != me && AttachThreadInput(me, fg_thread, 1) != 0;
        BringWindowToTop(h);
        SetForegroundWindow(h);
        if attached { AttachThreadInput(me, fg_thread, 0); }
        std::thread::sleep(std::time::Duration::from_millis(150));
        if GetForegroundWindow() == h { LAST.store(h, Relaxed); return FocusResult { ok: true, reason: None }; }
        // denied: flash the taskbar button instead (FLASHW_ALL | FLASHW_TIMERNOFG)
        FlashWindowEx(&FlashInfo { size: std::mem::size_of::<FlashInfo>() as u32, hwnd: h, flags: 3 | 12, count: 3, timeout: 0 });
    }
    fail("denied")
}

/// Another app came to the front: forget the last-raised terminal so a click raises it again instead of minimizing.
pub fn foreground_changed(fg: H) {
    let mut pid = 0u32;
    unsafe { GetWindowThreadProcessId(fg, &mut pid); }
    if fg != LAST.load(Relaxed) && pid != std::process::id() { LAST.store(0, Relaxed); }
}

// Windows Terminal hosts many sessions as tabs of one window. The hook notes the selected tab when the user
// submits a prompt (they just typed in it); a click then selects that tab after raising the window.
use std::collections::HashMap;
use std::sync::Mutex;
static TABS: Mutex<Option<HashMap<String, (i64, Vec<i32>)>>> = Mutex::new(None);
static LAST_SESSION: Mutex<String> = Mutex::new(String::new());

/// Server side: remember `{"wt_tab": {"hwnd", "id"}}` from a hook payload.
pub fn note_tab(v: &serde_json::Value) {
    let (Some(sid), Some(h)) = (v["session_id"].as_str(), v["wt_tab"]["hwnd"].as_i64()) else { return };
    let Some(id) = v["wt_tab"]["id"].as_array().map(|a| a.iter().filter_map(|x| x.as_i64().map(|n| n as i32)).collect::<Vec<_>>()) else { return };
    let mut tabs = TABS.lock().unwrap();
    let map = tabs.get_or_insert_with(HashMap::new);
    if map.len() >= 200 { map.clear(); } // shortcut: forgets every tab at 200 sessions; they re-learn on their next prompt
    map.insert(sid.to_owned(), (h, id));
}

/// Click on a session's Pip: a different session than last time never minimizes (it may share the window).
pub fn focus_session_tab(win: Option<WindowRef>, session: &str) -> FocusResult {
    let same = *LAST_SESSION.lock().unwrap() == session;
    let r = focus_inner(win, same);
    if r.ok && r.reason.is_none() {
        let tab = TABS.lock().unwrap().as_ref().and_then(|m| m.get(session).cloned());
        if let (Some(w), Some((h, id))) = (win, tab) {
            if resolve(w) == Some(h as H) { tabs::select(h as H, &id); }
        }
        *LAST_SESSION.lock().unwrap() = session.to_owned();
    } else { LAST_SESSION.lock().unwrap().clear(); }
    r
}

/// Hook side: the window the user just typed a prompt into, with its process.
pub fn foreground_ref() -> serde_json::Value {
    let h = unsafe { GetForegroundWindow() };
    let mut pid = 0u32;
    unsafe { GetWindowThreadProcessId(h, &mut pid); }
    serde_json::json!({ "hwnd": h as i64, "pid": pid })
}

/// Hook side: the foreground window and the runtime id of its selected tab, if it has tabs.
pub fn foreground_tab() -> Option<serde_json::Value> {
    let h = unsafe { GetForegroundWindow() };
    // the hook runs on every prompt: walk tabs only in Windows Terminal, whose window class is fixed
    let mut buf = [0u16; 64];
    let n = unsafe { GetClassNameW(h, buf.as_mut_ptr(), 64) } as usize;
    if String::from_utf16_lossy(&buf[..n]) != "CASCADIA_HOSTING_WINDOW_CLASS" { return None; }
    tabs::selected(h).map(|id| serde_json::json!({ "hwnd": h as i64, "id": id }))
}

mod tabs {
    use crate::win32::H;
    use windows::Win32::{Foundation::HWND, System::Com::*, System::Ole::*, UI::Accessibility::*};

    fn each(h: H, mut f: impl FnMut(&IUIAutomationElement, &IUIAutomationSelectionItemPattern) -> bool) {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            let Ok(uia) = CoCreateInstance::<_, IUIAutomation>(&CUIAutomation, None, CLSCTX_INPROC_SERVER) else { return };
            let Ok(root) = uia.ElementFromHandle(HWND(h as *mut _)) else { return };
            let Ok(cond) = uia.CreateTrueCondition() else { return };
            let Ok(all) = root.FindAll(TreeScope_Descendants, &cond) else { return };
            for i in 0..all.Length().unwrap_or(0) {
                let Ok(el) = all.GetElement(i) else { continue };
                if el.CurrentControlType().ok() != Some(UIA_TabItemControlTypeId) { continue }
                let Ok(sel) = el.GetCurrentPatternAs::<IUIAutomationSelectionItemPattern>(UIA_SelectionItemPatternId) else { continue };
                if f(&el, &sel) { return }
            }
        }
    }

    fn runtime_id(el: &IUIAutomationElement) -> Option<Vec<i32>> {
        unsafe {
            let sa = el.GetRuntimeId().ok()?;
            if sa.is_null() { return None }
            let bounds = (SafeArrayGetLBound(sa, 1), SafeArrayGetUBound(sa, 1));
            let (Ok(lo), Ok(hi)) = bounds else { let _ = SafeArrayDestroy(sa); return None };
            let mut out = vec![];
            for i in lo..=hi { let mut v = 0i32; if SafeArrayGetElement(sa, &i, &mut v as *mut i32 as *mut _).is_ok() { out.push(v) } }
            let _ = SafeArrayDestroy(sa);
            Some(out)
        }
    }

    pub fn selected(h: H) -> Option<Vec<i32>> {
        let mut found = None;
        each(h, |el, sel| unsafe {
            if sel.CurrentIsSelected().is_ok_and(|b| b.as_bool()) { found = runtime_id(el); true } else { false }
        });
        found
    }

    pub fn select(h: H, id: &[i32]) {
        each(h, |el, sel| {
            if runtime_id(el).as_deref() == Some(id) { unsafe { let _ = sel.Select(); } true } else { false }
        });
    }
}
