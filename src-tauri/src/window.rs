//! The UIA worker measures the selected display. A hidden window receives shell changes
//! and periodically reasserts TOPMOST without waiting on Explorer.
use crate::model::{Dock, Edge, Side, SnapshotEnv, Theme};
use crate::config::Placement;
use crate::win32::*;
use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU32, Ordering::SeqCst};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Listener, Manager};

#[repr(C)]
#[derive(Default)]
struct MonitorInfo { size: u32, screen: Rect, work: Rect, flags: u32, device: [u16; 32] }

#[link(name = "user32")]
extern "system" {
    fn EnumDisplayMonitors(dc: H, clip: *const Rect, cb: unsafe extern "system" fn(H, H, *mut Rect, isize) -> i32, data: isize) -> i32;
    fn GetMonitorInfoW(m: H, info: *mut MonitorInfo) -> i32;
    fn MonitorFromWindow(hwnd: H, flags: u32) -> H;
    fn FindWindowExW(parent: H, after: H, class: *const u16, title: *const u16) -> H;
}
#[link(name = "shcore")]
extern "system" { fn GetDpiForMonitor(m: H, kind: u32, x: *mut u32, y: *mut u32) -> i32; }

#[derive(Serialize)]
pub struct Display {
    id: String, label: String, primary: bool,
    #[serde(skip)] handle: H,
    #[serde(skip)] screen: Rect,
    #[serde(skip)] work: Rect,
}

#[tauri::command]
pub fn list_monitors() -> Vec<Display> {
    unsafe extern "system" fn collect(m: H, _: H, _: *mut Rect, data: isize) -> i32 {
        let mut info = MonitorInfo { size: std::mem::size_of::<MonitorInfo>() as u32, ..Default::default() };
        if GetMonitorInfoW(m, &mut info) != 0 {
            let id = String::from_utf16_lossy(&info.device).trim_end_matches('\0').to_owned();
            let label = id.replace(r"\\.\DISPLAY", "Display ");
            let displays = &mut *(data as *mut Vec<Display>);
            displays.push(Display { id, label, primary: info.flags & 1 != 0, handle: m, screen: info.screen, work: info.work });
        }
        1
    }
    let mut displays = Vec::new();
    unsafe { EnumDisplayMonitors(0, std::ptr::null(), collect, &mut displays as *mut _ as isize); }
    displays
}

fn selected_display<'a>(displays: &'a [Display], id: Option<&str>) -> Option<&'a Display> {
    displays.iter().find(|d| Some(d.id.as_str()) == id)
        .or_else(|| displays.iter().find(|d| d.primary))
}

impl Display {
    fn taskbar(&self, auto_hide: bool) -> H {
        if self.primary { return taskbar(); }
        unsafe {
            // A tucked bar can overlap the next monitor more than its own.
            let mut registered = 0;
            if auto_hide {
                let mut data = appbar_data();
                data.rc = self.screen;
                for edge in [3, 1, 0, 2] {
                    data.edge = edge;
                    registered = SHAppBarMessage(0x0b, &mut data) as H; // ABM_GETAUTOHIDEBAREX
                    if registered != 0 { break; }
                }
            }
            let class = wide("Shell_SecondaryTrayWnd");
            let mut h = 0;
            let mut fallback = 0;
            loop {
                h = FindWindowExW(0, h, class.as_ptr(), std::ptr::null());
                if h == 0 { return fallback; }
                if h == registered { return h; }
                if MonitorFromWindow(h, 2) == self.handle { fallback = h; }
            }
        }
    }

    fn scale(&self, bar: H) -> f32 {
        let (mut x, mut y) = (0, 0);
        unsafe {
            if GetDpiForMonitor(self.handle, 0, &mut x, &mut y) != 0 { x = GetDpiForWindow(bar); }
        }
        if x == 0 { 1.0 } else { x as f32 / 96.0 }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct CardRequest { pub kind: String, pub session_id: Option<String>, pub anchor_x: f64, pub width: f64, pub height: f64 }

const NOACTIVATE: isize = 0x0800_0000;
const TOOLWINDOW: isize = 0x80;
const TOPMOST: H = -1;
const FLAGS_ASSERT: u32 = 0x1 | 0x2 | 0x10 | 0x200; // NOMOVE NOSIZE NOACTIVATE NOOWNERZORDER
const FLAGS_PLACE: u32 = 0x10 | 0x200;
const CARD_IDLE_DESTROY: Duration = Duration::from_secs(120);
const MARGIN_LOGICAL: f32 = 8.0;
/// Must match additionalBrowserArgs in tauri.conf.json: windows with different args cannot share a WebView2 process.
/// --disable-gpu drops about 30 MB (the GPU process) and transparency still renders.
const BROWSER_ARGS: &str = "--disable-gpu --renderer-process-limit=1 --disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection";

static STRIP: AtomicIsize = AtomicIsize::new(0);
static TASKBAR: AtomicIsize = AtomicIsize::new(0);
static WIDTH: AtomicU32 = AtomicU32::new(360);
static TASKBAR_CREATED: AtomicU32 = AtomicU32::new(0);
static APP: OnceLock<AppHandle> = OnceLock::new();
static ENV: OnceLock<Arc<Mutex<SnapshotEnv>>> = OnceLock::new();
static REFRESH: OnceLock<Box<dyn Fn() + Send + Sync>> = OnceLock::new();
static CARD: Mutex<Option<(CardRequest, Instant)>> = Mutex::new(None);

fn env() -> Arc<Mutex<SnapshotEnv>> { ENV.get().expect("window::init not called").clone() }
fn visible() -> bool { env().lock().unwrap().visible }

fn appbar_data() -> AppBarData {
    let mut data: AppBarData = unsafe { std::mem::zeroed() };
    data.size = std::mem::size_of::<AppBarData>() as u32;
    data
}

fn primary_edge() -> Option<u32> {
    let mut data = appbar_data();
    data.edge = u32::MAX; // Some shells only fill rc.
    (unsafe { SHAppBarMessage(5, &mut data) } != 0).then_some(data.edge) // ABM_GETTASKBARPOS
}

fn edge_of(bar: Rect, screen: Rect, shell_edge: Option<u32>) -> Edge {
    match shell_edge {
        Some(0) => return Edge::Left,
        Some(1) => return Edge::Top,
        Some(2) => return Edge::Right,
        Some(3) => return Edge::Bottom,
        _ => {}
    }
    if bar.b - bar.t > bar.r - bar.l {
        if (bar.l - screen.l).abs() < (bar.r - screen.r).abs() { Edge::Left } else { Edge::Right }
    } else if (bar.t - screen.t).abs() < (bar.b - screen.b).abs() { Edge::Top } else { Edge::Bottom }
}

fn choose_side(mode: Placement, previous: Option<Side>, left: f32, right: f32) -> Side {
    match mode {
        Placement::Left => Side::Left,
        Placement::Right => Side::Right,
        Placement::Auto => match previous {
            Some(Side::Left) if right <= left + 24.0 => Side::Left,
            Some(Side::Right) if left <= right + 24.0 => Side::Right,
            _ if right > left => Side::Right,
            _ => Side::Left,
        },
    }
}

fn budget_px(gap: i32, scale: f32) -> u32 {
    let margin = (MARGIN_LOGICAL * scale).ceil() as i32;
    ((gap - 2 * margin) as f32 / scale) as u32
}

fn dock_for(edge: Edge, chosen: Side, budget: u32) -> Dock {
    let side = if matches!(edge, Edge::Left | Edge::Right) || budget < 110 { Side::Float } else { chosen };
    Dock { edge, side, notch: None }
}

#[derive(Clone)]
struct Layout {
    id: String, bar: Rect, work: Rect, tray: i32, scale: f32, dock: Dock, budget: u32,
    position: Option<(i32, i32)>, mode: Placement, chosen: Option<Side>,
}
static LAYOUT: Mutex<Option<Layout>> = Mutex::new(None);
static DRAGGING: AtomicBool = AtomicBool::new(false);

fn strip_bounds(layout: &Layout, width: u32) -> (i32, i32, i32, i32) {
    let Layout { bar, work, tray, scale, dock, budget, position, .. } = *layout;
    let margin = (MARGIN_LOGICAL * scale).ceil() as i32;
    let w = (width.clamp(40, budget) as f32 * scale).ceil() as i32;
    let (x, y, h) = match dock.side {
        Side::Float => {
            let h = (48.0 * scale).round() as i32;
            let (x, y) = position.map(|(x, y)| (
                work.l.saturating_add((x as f32 * scale).round() as i32),
                work.t.saturating_add((y as f32 * scale).round() as i32),
            )).unwrap_or((work.r - w - margin, work.b - h - margin));
            (x.min(work.r - w).max(work.l), y.min(work.b - h).max(work.t), h)
        }
        Side::Right => (tray - margin - w, bar.t, bar.b - bar.t),
        Side::Left => (bar.l + margin, bar.t, bar.b - bar.t),
    };
    (x, y, w, h)
}

fn place() {
    let me = STRIP.load(SeqCst);
    let Some(layout) = LAYOUT.lock().unwrap().clone() else { return };
    if DRAGGING.load(SeqCst) { return; }
    let (x, y, w, h) = strip_bounds(&layout, WIDTH.load(SeqCst));
    let cur = rect(me);
    if (cur.l, cur.t, cur.r - cur.l, cur.b - cur.t) != (x, y, w, h) {
        unsafe { SetWindowPos(me, TOPMOST, x, y, w, h, FLAGS_PLACE); }
    }
}

fn reassert() {
    if visible() { unsafe { SetWindowPos(STRIP.load(SeqCst), TOPMOST, 0, 0, 0, 0, FLAGS_ASSERT); } }
}

fn revealed(bar: Rect, screen: Rect, auto_hide: bool, shown: bool) -> bool {
    if !shown || bar.r <= bar.l || bar.b <= bar.t { return false; }
    if !auto_hide { return true; }
    // Ignore the activation sliver and wait for the bar to finish sliding onto this display.
    let w = bar.r.min(screen.r) - bar.l.max(screen.l);
    let h = bar.b.min(screen.b) - bar.t.max(screen.t);
    w > 4 && h > 4 && w >= bar.r - bar.l - 2 && h >= bar.b - bar.t - 2
}

fn publish(app: &AppHandle, vis: bool) {
    if let Some(w) = app.get_webview_window("strip") { let _ = if vis { w.show() } else { w.hide() }; }
    if vis { reassert(); } else { hide_card(app); }
    if let Some(f) = REFRESH.get() { f(); }
}

pub(crate) fn update_env(uia: Option<&windows::Win32::UI::Accessibility::IUIAutomation>) {
    let Some(app) = APP.get() else { return };
    let ctx = app.state::<Arc<crate::app::Ctx>>();
    let displays = list_monitors();
    let (display, mode) = {
        let cfg = ctx.cfg.lock().unwrap();
        let Some(display) = selected_display(&displays, cfg.monitor.as_deref()) else { return };
        (display, cfg.placement)
    };
    const ABM_GETSTATE: u32 = 4;
    const ABS_AUTOHIDE: usize = 1;
    let auto_hide = unsafe { SHAppBarMessage(ABM_GETSTATE, &mut appbar_data()) } & ABS_AUTOHIDE != 0;
    let hwnd = display.taskbar(auto_hide);
    TASKBAR.store(hwnd, SeqCst);
    let bar = rect(hwnd);
    // Keep the last measured gaps while hidden. A missing bar (Explorer still starting) floats rather than hides.
    let vis = !matches!(notification_state(), Some(2..=4)) && if hwnd == 0 {
        !auto_hide
    } else {
        revealed(bar, display.screen, auto_hide, unsafe { IsWindowVisible(hwnd) != 0 })
    };
    if !vis {
        let changed = std::mem::replace(&mut env().lock().unwrap().visible, false);
        if changed { publish(app, false); }
        return;
    }
    let dpr = display.scale(hwnd);
    let shell_edge = if display.primary { primary_edge() } else { None };
    let edge = if hwnd == 0 { Edge::Bottom } else { edge_of(bar, display.screen, shell_edge) };
    let gaps = uia.filter(|_| hwnd != 0 && matches!(edge, Edge::Top | Edge::Bottom))
        .and_then(|u| crate::uia::measure(u, hwnd, bar)).unwrap_or_default();
    if DRAGGING.load(SeqCst) { return; }
    let previous = LAYOUT.lock().unwrap().as_ref()
        .filter(|l| l.id == display.id && l.mode == mode && l.dock.edge == edge)
        .and_then(|l| l.chosen);
    let chosen = choose_side(mode, previous, gaps.left as f32 / dpr, gaps.right as f32 / dpr);
    let gap = if chosen == Side::Left { gaps.left } else { gaps.right };
    let mut budget = budget_px(gap, dpr);
    let dock = dock_for(edge, chosen, budget);
    let chosen = if gaps.left == 0 && gaps.right == 0 { previous } else { Some(chosen) };
    if dock.side == Side::Float { budget = 220; }
    let position = ctx.cfg.lock().unwrap().float_positions.get(&display.id).copied();
    *LAYOUT.lock().unwrap() = Some(Layout { id: display.id.clone(), bar, work: display.work, tray: gaps.tray,
        scale: dpr, dock, budget, position, mode, chosen });
    let theme = if crate::theme::taskbar_is_light() { Theme::Light } else { Theme::Dark };
    let changed = {
        let e = env();
        let mut e = e.lock().unwrap();
        let c = e.theme != theme || e.visible != vis || (e.dpr - dpr).abs() > f32::EPSILON || e.budget_px != budget || e.dock != dock;
        e.dock = dock;
        (e.theme, e.visible, e.dpr, e.budget_px) = (theme, vis, dpr, budget);
        c
    };
    place();
    if changed { publish(app, vis); }
}

fn card_gc() {
    let expired = matches!(&*CARD.lock().unwrap(), Some((_, t)) if t.elapsed() > CARD_IDLE_DESTROY);
    if !expired { return; }
    if let Some(w) = APP.get().and_then(|a| a.get_webview_window("card")) {
        if w.is_visible().unwrap_or(false) { return; }
        let _ = w.close();
    }
    *CARD.lock().unwrap() = None;
}

unsafe extern "system" fn on_foreground(_: H, _: u32, fg: H, _: i32, _: i32, _: u32, _: u32) { crate::focus::foreground_changed(fg); crate::core::foreground(fg as i64); reassert(); }

unsafe extern "system" fn on_taskbar(_: H, _: u32, hwnd: H, object: i32, child: i32, _: u32, _: u32) {
    if object == 0 && child == 0 && hwnd != 0 && hwnd == TASKBAR.load(SeqCst) { crate::uia::refresh(); }
}

unsafe extern "system" fn wndproc(h: H, m: u32, wp: usize, lp: isize) -> isize {
    const WM_TIMER: u32 = 0x113; const WM_DISPLAYCHANGE: u32 = 0x7E; const WM_DPICHANGED: u32 = 0x2E0; const WM_SETTINGCHANGE: u32 = 0x1A;
    let tc = TASKBAR_CREATED.load(SeqCst);
    if (tc != 0 && m == tc) || m == WM_DISPLAYCHANGE || m == WM_DPICHANGED || m == WM_SETTINGCHANGE {
        crate::uia::refresh();
    } else if m == WM_TIMER {
        reassert();
        card_gc();
    }
    DefWindowProcW(h, m, wp, lp)
}

unsafe extern "system" fn on_move(_: H, event: u32, hwnd: H, _: i32, _: i32, _: u32, _: u32) {
    if hwnd != STRIP.load(SeqCst) { return; }
    if event == 10 {
        DRAGGING.store(true, SeqCst);
        return;
    }
    let layout = LAYOUT.lock().unwrap().clone();
    if let Some(l) = layout.filter(|l| l.dock.side == Side::Float) {
        let r = rect(hwnd);
        let pos = (((r.l - l.work.l) as f32 / l.scale).round() as i32,
                   ((r.t - l.work.t) as f32 / l.scale).round() as i32);
        let ctx = APP.get().unwrap().state::<Arc<crate::app::Ctx>>();
        let mut cfg = ctx.cfg.lock().unwrap();
        cfg.float_positions.insert(l.id, pos);
        if let Err(e) = crate::config::save(&cfg) { crate::app::log(&format!("save floating position: {e}")); }
    }
    DRAGGING.store(false, SeqCst);
    crate::uia::refresh();
}

fn message_thread() {
    unsafe {
        TASKBAR_CREATED.store(RegisterWindowMessageW(wide("TaskbarCreated").as_ptr()), SeqCst);
        let cls = wide("ClaudeTaskbarMsg");
        let wc = WndClass { style: 0, proc_: wndproc, cb_cls: 0, cb_wnd: 0, inst: 0, icon: 0, cursor: 0, bg: 0, menu: std::ptr::null(), name: cls.as_ptr() };
        RegisterClassW(&wc);
        // hidden top-level window (message-only windows do not receive broadcasts)
        let h = CreateWindowExW(0, cls.as_ptr(), cls.as_ptr(), 0, 0, 0, 0, 0, 0, 0, 0, std::ptr::null());
        SetWinEventHook(3, 3, 0, on_foreground, 0, 0, 0); // EVENT_SYSTEM_FOREGROUND
        SetWinEventHook(0x8002, 0x8003, 0, on_taskbar, 0, 0, 0); // EVENT_OBJECT_SHOW / HIDE
        SetWinEventHook(0x800b, 0x800b, 0, on_taskbar, 0, 0, 0); // EVENT_OBJECT_LOCATIONCHANGE
        SetWinEventHook(10, 11, 0, on_move, std::process::id(), 0, 0); // MOVESIZESTART / END
        SetTimer(h, 1, 2000, 0);
        let mut m: Msg = std::mem::zeroed();
        while GetMessageW(&mut m, 0, 0, 0) > 0 { TranslateMessage(&m); DispatchMessageW(&m); }
    }
}

fn no_activate(hwnd: H) { unsafe { SetWindowLongPtrW(hwnd, -20, GetWindowLongPtrW(hwnd, -20) | NOACTIVATE | TOOLWINDOW); } }

pub fn init(app: &AppHandle, env_: Arc<Mutex<SnapshotEnv>>, refresh: Box<dyn Fn() + Send + Sync>) {
    let _ = (APP.set(app.clone()), ENV.set(env_), REFRESH.set(refresh));
    let win = app.get_webview_window("strip").expect("strip window missing from tauri.conf.json");
    let hwnd = win.hwnd().expect("strip hwnd").0 as isize;
    STRIP.store(hwnd, SeqCst);
    no_activate(hwnd);
    env().lock().unwrap().visible = false; // update_env shows the window once it knows
    if let Err(e) = app.add_capability(r#"{"identifier":"strip-drag","windows":["strip"],"permissions":["core:window:allow-start-dragging"]}"#) {
        crate::app::log(&format!("strip drag capability: {e}"));
    }
    app.listen("settings", |_| crate::uia::refresh());
    win.on_window_event(|event| {
        if matches!(event, tauri::WindowEvent::ScaleFactorChanged { .. }) { crate::uia::refresh(); }
    });
    crate::uia::spawn();
    std::thread::spawn(message_thread);
}

/// Logical px, from the UI after each layout change.
pub fn set_width(_app: &AppHandle, logical: u32) { WIDTH.store(logical, SeqCst); place(); }

static CARD_STATS: AtomicBool = AtomicBool::new(false);
static CARD_GEN: AtomicU32 = AtomicU32::new(0);
static CARD_PENDING: AtomicBool = AtomicBool::new(false);
static CARD_BLUR_AT: Mutex<Option<Instant>> = Mutex::new(None);

pub fn show_card(app: &AppHandle, req: &CardRequest) {
    let stats = req.kind != "agent"; // click-opened popovers (usage, hidden-session list) take focus and close on blur
    let existing = app.get_webview_window("card");
    if stats {
        // second click on the same control closes; a click that just blurred the popover counts as that second click
        let same = CARD.lock().unwrap().as_ref().is_some_and(|(r, _)| r.kind == req.kind);
        let open = existing.as_ref().map_or(false, |w| w.is_visible().unwrap_or(false)) && CARD_STATS.load(SeqCst);
        let blurred = matches!(*CARD_BLUR_AT.lock().unwrap(), Some(t) if t.elapsed() < Duration::from_millis(400));
        if same && (open || blurred) { hide_card(app); return; }
    }
    let fresh = existing.is_none();
    let win = match existing {
        Some(w) => w,
        None => {
            let b = tauri::WebviewWindowBuilder::new(app, "card", tauri::WebviewUrl::App("card.html".into()))
                .transparent(true).decorations(false).always_on_top(true).skip_taskbar(true)
                .shadow(false).resizable(false).focused(false).visible(false).additional_browser_args(BROWSER_ARGS)
                .inner_size(req.width, req.height);
            let Ok(w) = b.build() else { return };
            let a = app.clone();
            w.on_window_event(move |e| {
                if let tauri::WindowEvent::Focused(false) = e {
                    if CARD_STATS.load(SeqCst) { *CARD_BLUR_AT.lock().unwrap() = Some(Instant::now()); hide_card(&a); }
                }
            });
            w
        }
    };
    let Ok(hw) = win.hwnd().map(|h| h.0 as isize) else { return };
    // hide and blank the old content first so the other card's contents never show
    let _ = win.hide();
    unsafe {
        let ex = GetWindowLongPtrW(hw, -20) | TOOLWINDOW;
        SetWindowLongPtrW(hw, -20, if stats { ex & !NOACTIVATE } else { ex | NOACTIVATE }); // popover takes focus, hover card never does
    }
    let Some(layout) = LAYOUT.lock().unwrap().clone() else { return };
    let (s, work, strip) = (layout.scale, layout.work, rect(STRIP.load(SeqCst)));
    let (w, h) = ((req.width as f32 * s) as i32, (req.height as f32 * s) as i32);
    let x = strip.l + (req.anchor_x as f32 * s) as i32;
    let x = x.min(work.r - w).max(work.l);
    let margin = (MARGIN_LOGICAL * s).ceil() as i32;
    let above = strip.t - margin - h;
    let below = strip.b + margin;
    let down = if layout.dock.side == Side::Float { above < work.t } else { layout.dock.edge == Edge::Top };
    let y = (if down { below } else { above }).min(work.b - h).max(work.t);
    unsafe { SetWindowPos(hw, TOPMOST, x, y, w, h, FLAGS_PLACE); }
    CARD_STATS.store(stats, SeqCst);
    CARD_PENDING.store(true, SeqCst);
    let gen = CARD_GEN.fetch_add(1, SeqCst) + 1;
    *CARD.lock().unwrap() = Some((req.clone(), Instant::now()));
    let _ = app.emit_to("card", "card", req.clone());
    // a freshly created page may not be listening yet (it can also call get_card()); and never wait forever for card_ready
    let (a, r) = (app.clone(), req.clone());
    std::thread::spawn(move || {
        if fresh { std::thread::sleep(Duration::from_millis(500)); let _ = a.emit_to("card", "card", r); }
        std::thread::sleep(Duration::from_millis(if fresh { 600 } else { 500 }));
        if CARD_GEN.load(SeqCst) == gen { card_ready(&a); }
    });
}

/// The page has painted the new content: show the window now.
pub fn card_ready(app: &AppHandle) {
    if !CARD_PENDING.swap(false, SeqCst) || !visible() { return; }
    let Some(win) = app.get_webview_window("card") else { return };
    let _ = win.show();
    if CARD_STATS.load(SeqCst) { if let Ok(h) = win.hwnd() { unsafe { SetForegroundWindow(h.0 as isize); } } }
}

/// Settings is created on open and destroyed on close.
pub fn open_settings(app: &AppHandle, prompt: bool) {
    let app = app.clone();
    // building a window from the menu callback can deadlock, so hop to the async runtime like show_card does
    tauri::async_runtime::spawn(async move {
        if let Some(w) = app.get_webview_window("settings") {
            let _ = w.unminimize();
            let _ = w.show();
            let _ = w.set_focus();
            return;
        }
        let b = tauri::WebviewWindowBuilder::new(&app, "settings", tauri::WebviewUrl::App("settings.html".into()))
            .title("Claude Taskbar settings").inner_size(420.0, 600.0).resizable(false).maximizable(false).center()
            .additional_browser_args(BROWSER_ARGS);
        if let Err(e) = b.build() { crate::app::log(&format!("settings window: {e}")); return; }
        if prompt {
            let ctx = app.state::<Arc<crate::app::Ctx>>();
            let mut cfg = ctx.cfg.lock().unwrap();
            cfg.hooks_prompted = true;
            if let Err(e) = crate::config::save(&cfg) { crate::app::log(&format!("save hooks prompt: {e}")); }
        }
    });
}

pub fn hide_card(app: &AppHandle) {
    CARD_PENDING.store(false, SeqCst);
    CARD_STATS.store(false, SeqCst);
    if let Some(w) = app.get_webview_window("card") { let _ = w.hide(); }
    let _ = app.emit_to("strip", "card_hidden", ()); // keeps the strip's open flag honest
    if let Some((_, t)) = CARD.lock().unwrap().as_mut() { *t = Instant::now(); }
}

pub fn last_card() -> Option<CardRequest> { CARD.lock().unwrap().as_ref().map(|(r, _)| r.clone()) }

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn auto_switches_only_beyond_24_logical_pixels() {
        assert_eq!(choose_side(Placement::Auto, None, 0., 400.), Side::Right);
        assert_eq!(choose_side(Placement::Auto, Some(Side::Left), 200., 224.), Side::Left);
        assert_eq!(choose_side(Placement::Auto, Some(Side::Left), 200., 224.5), Side::Right);
        assert_eq!(choose_side(Placement::Auto, Some(Side::Right), 224., 200.), Side::Right);
        assert_eq!(choose_side(Placement::Auto, Some(Side::Right), 225., 200.), Side::Left);
        assert_eq!(choose_side(Placement::Left, None, 0., 400.), Side::Left);
        assert_eq!(choose_side(Placement::Right, None, 400., 0.), Side::Right);
    }

    #[test]
    fn margins_and_float_threshold_are_logical() {
        assert_eq!(budget_px(0, 1.), 0);
        assert_eq!(budget_px(251, 2.), 109);
        assert_eq!(budget_px(252, 2.), 110);
        assert_eq!(dock_for(Edge::Bottom, Side::Left, 109).side, Side::Float);
        assert_eq!(dock_for(Edge::Top, Side::Right, 110).side, Side::Right);
        for edge in [Edge::Left, Edge::Right] {
            assert_eq!(dock_for(edge, Side::Left, 500).side, Side::Float);
        }
    }

    #[test]
    fn edges_are_relative_to_monitor() {
        let screen = Rect { l: -1600, r: 0, t: -900, b: 0 };
        let bottom = Rect { t: -48, ..screen };
        for (code, edge, bar) in [
            (0, Edge::Left, Rect { r: -1552, ..screen }),
            (1, Edge::Top, Rect { b: -852, ..screen }),
            (2, Edge::Right, Rect { l: -48, ..screen }),
            (3, Edge::Bottom, bottom),
        ] {
            assert_eq!(edge_of(bar, screen, None), edge);
            assert_eq!(edge_of(bottom, screen, Some(code)), edge);
            assert_eq!(edge_of(bar, screen, Some(u32::MAX)), edge);
            assert!(revealed(bar, screen, true, true));
            assert!(!revealed(bar, screen, true, false));
        }
    }

    #[test]
    fn auto_hide_ignores_slivers_and_partially_revealed_bars() {
        let screen = Rect { l: -1920, r: 0, t: 0, b: 1080 };
        for bar in [
            Rect { t: 1078, b: 1126, ..screen },
            Rect { t: -46, b: 2, ..screen },
            Rect { l: -1966, r: -1918, ..screen },
            Rect { l: -2, r: 46, ..screen },
            Rect { t: 1056, b: 1104, ..screen },
            Rect { t: 1078, ..screen },
        ] {
            assert!(!revealed(bar, screen, true, true));
        }
        assert!(revealed(Rect { t: 1032, ..screen }, screen, false, true));
        assert!(!revealed(Rect::default(), screen, true, true));
    }

    #[test]
    fn primary_on_right_uses_own_origin_and_scale_on_each_display() {
        let left = Rect { l: -1920, r: 0, t: 0, b: 1080 };
        let right = Rect { l: 0, r: 3840, t: 0, b: 2160 };
        let displays = [
            Display { id: "external".into(), label: String::new(), primary: false, handle: 2,
                screen: left, work: Rect { t: 48, ..left } },
            Display { id: "main".into(), label: String::new(), primary: true, handle: 1,
                screen: right, work: Rect { b: 2064, ..right } },
        ];
        assert_eq!(selected_display(&displays, Some("unplugged")).unwrap().handle, 1);
        for (id, handle, bar, scale, expected) in [
            (Some("external"), 2, Rect { b: 48, ..left }, 1., (-1912, 0, 220, 48)),
            (None, 1, Rect { t: 2064, ..right }, 2., (16, 2064, 440, 96)),
        ] {
            let display = selected_display(&displays, id).unwrap();
            assert_eq!(display.handle, handle);
            let edge = edge_of(bar, display.screen, None);
            let layout = Layout { id: display.id.clone(), bar, work: display.work, tray: bar.r,
                scale, dock: dock_for(edge, Side::Left, 220), budget: 220, position: None,
                mode: Placement::Left, chosen: Some(Side::Left) };
            assert_eq!(strip_bounds(&layout, 360), expected);
        }
    }
}
