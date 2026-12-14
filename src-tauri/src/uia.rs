//! Cache taskbar geometry in one Explorer query on a dedicated COM thread.
use crate::win32::{H, Rect};
use std::sync::OnceLock;
use windows::Win32::{Foundation::HWND, System::Com::*, UI::Accessibility::*};

#[derive(Default, Debug, PartialEq)]
pub struct Gaps { pub left: i32, pub right: i32, pub tray: i32 }

fn gaps(bar: Rect, buttons: &[(i32, i32)], tray: Option<i32>) -> Gaps {
    let (mut first, mut last) = (bar.r, bar.l);
    for &(left, right) in buttons {
        // A tray child can expose a plain Button without a SystemTray class.
        if left >= tray.unwrap_or(bar.r) { continue; }
        first = first.min(left);
        last = last.max(right);
    }
    if last <= first { return Gaps::default(); }
    // Without a known clock/tray boundary the right side is unsafe.
    let end = tray.unwrap_or(last).min(bar.r);
    Gaps { left: (first.min(end) - bar.l).max(0), right: (end - last).max(0), tray: end }
}

pub fn measure(uia: &IUIAutomation, hwnd: H, bar: Rect) -> Option<Gaps> {
    unsafe {
        let root = uia.ElementFromHandle(HWND(hwnd as *mut _)).ok()?;
        let cache = uia.CreateCacheRequest().ok()?;
        for property in [UIA_ControlTypePropertyId, UIA_ClassNamePropertyId, UIA_BoundingRectanglePropertyId] {
            cache.AddProperty(property).ok()?;
        }
        let all = root.FindAllBuildCache(TreeScope_Descendants, &uia.CreateTrueCondition().ok()?, &cache).ok()?;
        let (mut buttons, mut tray) = (Vec::new(), None::<i32>);
        for i in 0..all.Length().ok()? {
            let e = all.GetElement(i).ok()?;
            let r = e.CachedBoundingRectangle().ok()?;
            if r.right <= r.left || r.bottom <= r.top || r.bottom <= bar.t || r.top >= bar.b || r.right <= bar.l || r.left >= bar.r { continue; }
            let class = e.CachedClassName().ok()?.to_string();
            if class.starts_with("SystemTray") || class.contains("Clock") || class == "TrayNotifyWnd" {
                tray = Some(tray.unwrap_or(bar.r).min(r.left));
            } else if [UIA_ButtonControlTypeId, UIA_EditControlTypeId, UIA_ListItemControlTypeId].contains(&e.CachedControlType().ok()?) {
                buttons.push((r.left, r.right));
            }
        }
        Some(gaps(bar, &buttons, tray))
    }
}

static WORKER: OnceLock<std::thread::Thread> = OnceLock::new();

pub fn refresh() {
    if let Some(worker) = WORKER.get() { worker.unpark(); }
}

pub fn spawn() {
    std::thread::spawn(|| {
        let _ = WORKER.set(std::thread::current());
        let uia = unsafe {
            CoInitializeEx(None, COINIT_MULTITHREADED).ok()
                .and_then(|_| CoCreateInstance::<_, IUIAutomation>(&CUIAutomation, None, CLSCTX_INPROC_SERVER)).ok()
        };
        loop {
            crate::window::update_env(uia.as_ref());
            std::thread::park_timeout(std::time::Duration::from_secs(5));
        }
    });
}

#[test]
fn gaps_use_screen_coordinates_and_require_known_boundaries() {
    let bar = Rect { l: -1920, r: 0, ..Default::default() };
    let buttons = [(-100, -70), (-650, -600), (-1920, -1870)];
    assert_eq!(gaps(bar, &buttons, Some(-120)), Gaps { left: 0, right: 480, tray: -120 });
    assert_eq!(gaps(bar, &[(-1400, -600)], None), Gaps { left: 520, right: 0, tray: -600 });
    assert_eq!(gaps(bar, &[], Some(-120)), Gaps::default());
}
