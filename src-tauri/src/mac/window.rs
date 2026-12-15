//! The strip is a black shape wrapped around the notch: Pips on its left, the meter on its right. It floats
//! above the menu bar on every Space and is always shown (a sleeping Pip stands in when no session exists). Cards drop down below it.
//! All AppKit calls run on the main thread; a worker polls the pointer and display.
use crate::model::{Dock, Edge, Side, SnapshotEnv};
use objc2::MainThreadMarker;
use objc2_app_kit::{NSEvent, NSScreen, NSWindow, NSWindowCollectionBehavior};
use objc2_foundation::{NSPoint, NSRect, NSSize};
use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::SeqCst};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager, WebviewWindow};

/// Settings offers a display choice only when there are several; the strip always follows the notch.
#[derive(Serialize)]
pub struct Display { id: String, label: String, primary: bool }
#[tauri::command]
pub fn list_monitors() -> Vec<Display> { vec![] }

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct CardRequest { pub kind: String, pub session_id: Option<String>, pub anchor_x: f64, pub width: f64, pub height: f64 }

/// One above the menu bar (NSMainMenuWindowLevel 24), the same as status items' menus.
const LEVEL: isize = 25;
/// Enough that the page never folds its single Pip or the meter away.
const BUDGET: u32 = 300;
const MARGIN: f64 = 6.0;
const CARD_IDLE_DESTROY: Duration = Duration::from_secs(120);

/// Cocoa coordinates (origin bottom-left). `left`..`right` is the notch; equal on displays without one.
#[derive(Clone, Copy, PartialEq, Debug)]
struct Geometry { left: f64, right: f64, top: f64, height: f64, screen_l: f64, screen_r: f64, scale: f64 }
static GEO: Mutex<Option<Geometry>> = Mutex::new(None);
static APP: OnceLock<AppHandle> = OnceLock::new();
static ENV: OnceLock<Arc<Mutex<SnapshotEnv>>> = OnceLock::new();
static REFRESH: OnceLock<Box<dyn Fn() + Send + Sync>> = OnceLock::new();
static WIDTH: AtomicU32 = AtomicU32::new(0);
static LEFT: AtomicU32 = AtomicU32::new(0);
static SHOWN: AtomicBool = AtomicBool::new(false);
static CARD: Mutex<Option<(CardRequest, Instant)>> = Mutex::new(None);
/// The hover card on screen, so the pointer can move into it and click a row.
static HOVER_CARD: Mutex<Option<NSRect>> = Mutex::new(None);
static CARD_POPOVER: AtomicBool = AtomicBool::new(false);
static CARD_PENDING: AtomicBool = AtomicBool::new(false);
static CARD_GEN: AtomicU32 = AtomicU32::new(0);
static CARD_BLUR_AT: Mutex<Option<Instant>> = Mutex::new(None);

fn on_main(f: impl FnOnce(&AppHandle, MainThreadMarker) + Send + 'static) {
    let Some(app) = APP.get() else { return };
    let _ = app.run_on_main_thread(move || { if let Some(m) = MainThreadMarker::new() { f(app, m) } });
}

fn with_ns(w: &WebviewWindow, _main: MainThreadMarker, f: impl FnOnce(&NSWindow)) {
    // SAFETY: Tauri returns its live NSWindow, and `_main` proves we are on the main thread.
    if let Ok(p) = w.ns_window() { if let Some(n) = unsafe { (p as *const NSWindow).as_ref() } { f(n) } }
}

fn float_above_menu_bar(w: &WebviewWindow, m: MainThreadMarker) {
    with_ns(w, m, |n| {
        n.setLevel(LEVEL);
        n.setCollectionBehavior(NSWindowCollectionBehavior::CanJoinAllSpaces | NSWindowCollectionBehavior::Stationary
            | NSWindowCollectionBehavior::FullScreenAuxiliary | NSWindowCollectionBehavior::IgnoresCycle);
    });
}

/// The notched display, else the main one with a zero-width notch at its centre.
fn measure(m: MainThreadMarker) -> Option<Geometry> {
    let screens = NSScreen::screens(m);
    let s = screens.iter().find(|s| s.safeAreaInsets().top > 0.0).or_else(|| NSScreen::mainScreen(m))?;
    let (f, v, inset) = (s.frame(), s.visibleFrame(), s.safeAreaInsets().top);
    let (l, r) = if inset > 0.0 { (s.auxiliaryTopLeftArea(), s.auxiliaryTopRightArea()) } else { Default::default() };
    let mid = f.origin.x + f.size.width / 2.0;
    let top = f.origin.y + f.size.height;
    Some(Geometry {
        left: if inset > 0.0 { l.origin.x + l.size.width } else { mid },
        right: if inset > 0.0 { r.origin.x } else { mid },
        top, height: if inset > 0.0 { inset } else { (top - v.origin.y - v.size.height).max(32.0) },
        screen_l: f.origin.x, screen_r: f.origin.x + f.size.width, scale: s.backingScaleFactor(),
    })
}

fn strip_rect(g: &Geometry, left: f64, width: f64) -> NSRect {
    NSRect::new(NSPoint::new(g.left - left, g.top - g.height), NSSize::new(width, g.height))
}
fn card_rect(g: &Geometry, strip_x: f64, req: &CardRequest) -> NSRect {
    let x = (strip_x + req.anchor_x).min(g.screen_r - req.width - MARGIN).max(g.screen_l + MARGIN);
    NSRect::new(NSPoint::new(x, g.top - g.height - MARGIN - req.height), NSSize::new(req.width, req.height))
}

fn strip() -> Option<(Geometry, NSRect)> {
    let g = (*GEO.lock().unwrap())?;
    Some((g, strip_rect(&g, LEFT.load(SeqCst) as f64, WIDTH.load(SeqCst) as f64)))
}

/// Re-measure and move the strip. Main thread.
fn update(app: &AppHandle, m: MainThreadMarker) {
    let Some(g) = measure(m) else { return };
    *GEO.lock().unwrap() = Some(g);
    let changed = ENV.get().is_some_and(|e| {
        let mut e = e.lock().unwrap();
        let dock = Dock { edge: Edge::Top, side: Side::Left, notch: Some(((g.right - g.left).round() as u32, g.height.round() as u32)) };
        let c = !e.visible || e.dock != dock || e.dpr != g.scale as f32 || e.budget_px != BUDGET;
        (e.visible, e.dock, e.dpr, e.budget_px) = (true, dock, g.scale as f32, BUDGET);
        c
    });
    if let (Some(w), Some((_, rect))) = (app.get_webview_window("strip"), strip()) {
        with_ns(&w, m, |n| {
            if rect.size.width > 0.0 && n.frame() != rect { n.setFrame_display(rect, true); }
            // the width is 0 until the page's first layout
            if rect.size.width > 0.0 && !SHOWN.swap(true, SeqCst) { n.orderFrontRegardless(); }
        });
    }
    if changed { if let Some(f) = REFRESH.get() { f(); } }
}

/// Pointer position in the strip's page coordinates, or None when it is elsewhere.
fn hit(rect: NSRect, p: NSPoint) -> Option<(f64, f64)> {
    let (x, y) = (p.x - rect.origin.x, rect.origin.y + rect.size.height - p.y);
    // at the very top of the screen the pointer reports y == 0
    (x >= 0.0 && x < rect.size.width && y >= -1.0 && y < rect.size.height).then_some((x, y.max(0.0)))
}

/// Inside the hover card or the gap between it and the strip.
fn in_card(card: NSRect, p: NSPoint) -> bool {
    hit(NSRect::new(card.origin, NSSize::new(card.size.width, card.size.height + MARGIN)), p).is_some()
}

/// WebKit sends no hover events to a window that is not key, and this one never is, so the pointer is polled.
fn worker() {
    let mut last: Option<(f64, f64)> = None;
    for n in 0u32.. {
        std::thread::sleep(Duration::from_millis(100));
        let Some(app) = APP.get() else { continue };
        if SHOWN.load(SeqCst) {
            let p = NSEvent::mouseLocation();
            let at = strip().and_then(|(_, r)| hit(r, p));
            let in_card = at.is_none() && HOVER_CARD.lock().unwrap().is_some_and(|r| in_card(r, p));
            if at != last && !in_card { last = at; let _ = app.emit_to("strip", "pointer", at); }
        }
        if n % 20 == 0 { on_main(update); card_gc(app); }
        if n % 30 == 0 && SHOWN.load(SeqCst) { crate::focus::poll_foreground(&crate::app::session_windows(app)); }
    }
}

fn card_gc(app: &AppHandle) {
    let expired = matches!(&*CARD.lock().unwrap(), Some((_, t)) if t.elapsed() > CARD_IDLE_DESTROY);
    if !expired { return; }
    if let Some(w) = app.get_webview_window("card") {
        if w.is_visible().unwrap_or(false) { return; }
        let _ = w.close();
    }
    *CARD.lock().unwrap() = None;
}

pub fn init(app: &AppHandle, env: Arc<Mutex<SnapshotEnv>>, refresh: Box<dyn Fn() + Send + Sync>) {
    env.lock().unwrap().visible = false; // shown after the first layout
    let _ = (APP.set(app.clone()), ENV.set(env), REFRESH.set(refresh));
    on_main(|app, m| {
        if let Some(w) = app.get_webview_window("strip") { float_above_menu_bar(&w, m); }
        update(app, m);
    });
    std::thread::spawn(worker);
}

pub fn set_left(logical: u32) { LEFT.store(logical, SeqCst); }
/// Logical px, from the UI after each layout change.
pub fn set_width(_app: &AppHandle, logical: u32) { WIDTH.store(logical, SeqCst); on_main(update); }

pub fn show_card(app: &AppHandle, req: &CardRequest) {
    let popover = req.kind == "stats"; // click-opened: takes focus and closes on blur. The others open on hover
    let existing = app.get_webview_window("card");
    if popover {
        // a click that just blurred the popover counts as the second click that closes it
        let same = CARD.lock().unwrap().as_ref().is_some_and(|(r, _)| r.kind == req.kind);
        let open = existing.as_ref().is_some_and(|w| w.is_visible().unwrap_or(false)) && CARD_POPOVER.load(SeqCst);
        let blurred = matches!(*CARD_BLUR_AT.lock().unwrap(), Some(t) if t.elapsed() < Duration::from_millis(400));
        if same && (open || blurred) { hide_card(app); return; }
    }
    let fresh = existing.is_none();
    if fresh {
        let built = tauri::WebviewWindowBuilder::new(app, "card", tauri::WebviewUrl::App("card.html".into()))
            .transparent(true).decorations(false).shadow(false).resizable(false).focused(false).visible(false)
            .accept_first_mouse(true).inner_size(req.width, req.height).build();
        let w = match built { Ok(w) => w, Err(e) => { crate::app::log(&format!("card window: {e}")); return; } };
        let a = app.clone();
        w.on_window_event(move |e| {
            if matches!(e, tauri::WindowEvent::Focused(false)) && CARD_POPOVER.load(SeqCst) {
                *CARD_BLUR_AT.lock().unwrap() = Some(Instant::now());
                hide_card(&a);
            }
        });
    }
    CARD_POPOVER.store(false, SeqCst); // hiding the old card below must not count as a blur
    let r = req.clone();
    on_main(move |app, m| {
        let (Some(w), Some((g, s))) = (app.get_webview_window("card"), strip()) else { return };
        if fresh { float_above_menu_bar(&w, m); }
        with_ns(&w, m, |n| { n.orderOut(None); n.setFrame_display(card_rect(&g, s.origin.x, &r), true); });
        CARD_POPOVER.store(popover, SeqCst);
        *HOVER_CARD.lock().unwrap() = (!popover).then(|| card_rect(&g, s.origin.x, &r));
        CARD_PENDING.store(true, SeqCst);
        let gen = CARD_GEN.fetch_add(1, SeqCst) + 1;
        *CARD.lock().unwrap() = Some((r.clone(), Instant::now()));
        let _ = app.emit_to("card", "card", r.clone());
        // a freshly created page may not be listening yet; and never wait forever for card_ready
        let a = app.clone();
        std::thread::spawn(move || {
            if fresh { std::thread::sleep(Duration::from_millis(500)); let _ = a.emit_to("card", "card", r); }
            std::thread::sleep(Duration::from_millis(500));
            if CARD_GEN.load(SeqCst) == gen { card_ready(&a); }
        });
    });
}

/// The page has painted the new content: show the window now.
pub fn card_ready(_app: &AppHandle) {
    if !CARD_PENDING.swap(false, SeqCst) || !SHOWN.load(SeqCst) { return; }
    on_main(|app, m| {
        let Some(w) = app.get_webview_window("card") else { return };
        with_ns(&w, m, |n| n.orderFrontRegardless()); // never takes the keyboard from the terminal
        if CARD_POPOVER.load(SeqCst) { let _ = w.set_focus(); }
    });
}

pub fn hide_card(app: &AppHandle) {
    CARD_PENDING.store(false, SeqCst);
    CARD_POPOVER.store(false, SeqCst);
    *HOVER_CARD.lock().unwrap() = None;
    if let Some(w) = app.get_webview_window("card") { let _ = w.hide(); }
    let _ = app.emit_to("strip", "card_hidden", ()); // keeps the strip's open flag honest
    if let Some((_, t)) = CARD.lock().unwrap().as_mut() { *t = Instant::now(); }
}

pub fn last_card() -> Option<CardRequest> { CARD.lock().unwrap().as_ref().map(|(r, _)| r.clone()) }

/// Settings is created on open and destroyed on close.
pub fn open_settings(app: &AppHandle, prompt: bool) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        if let Some(w) = app.get_webview_window("settings") {
            let _ = (w.unminimize(), w.show(), w.set_focus());
            return;
        }
        let b = tauri::WebviewWindowBuilder::new(&app, "settings", tauri::WebviewUrl::App("settings.html".into()))
            .title("Claude Taskbar settings").inner_size(420.0, 600.0).resizable(false).maximizable(false).center();
        match b.build() { Ok(w) => { let _ = w.set_focus(); } Err(e) => { crate::app::log(&format!("settings window: {e}")); return; } }
        if prompt {
            let ctx = app.state::<Arc<crate::app::Ctx>>();
            let mut cfg = ctx.cfg.lock().unwrap();
            cfg.hooks_prompted = true;
            if let Err(e) = crate::config::save(&cfg) { crate::app::log(&format!("save hooks prompt: {e}")); }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    // 13" MacBook Air M2
    const G: Geometry = Geometry { left: 751.0, right: 960.0, top: 1112.0, height: 38.0, screen_l: 0.0, screen_r: 1710.0, scale: 2.0 };

    #[test]
    fn strip_gap_lands_on_the_notch_and_the_pointer_maps_into_it() {
        let r = strip_rect(&G, 50.0, 50.0 + 209.0 + 90.0);
        assert_eq!((r.origin.x, r.origin.y, r.size.width, r.size.height), (701.0, 1074.0, 349.0, 38.0));
        assert_eq!(hit(r, NSPoint::new(711.0, 1112.0)), Some((10.0, 0.0)));
        assert_eq!(hit(r, NSPoint::new(711.0, 1080.0)), Some((10.0, 32.0)));
        assert_eq!(hit(r, NSPoint::new(700.0, 1100.0)), None);
        assert_eq!(hit(r, NSPoint::new(711.0, 1074.0)), None);
    }

    #[test]
    fn card_hangs_below_the_strip_and_stays_on_screen() {
        let req = |x| CardRequest { kind: "stats".into(), session_id: None, anchor_x: x, width: 248.0, height: 188.0 };
        assert_eq!(card_rect(&G, 701.0, &req(10.0)).origin, NSPoint::new(711.0, 880.0));
        assert_eq!(card_rect(&G, 701.0, &req(2000.0)).origin.x, 1456.0);
        let card = card_rect(&G, 701.0, &req(10.0)); // the pointer can cross the gap (y 1068..1074) into it
        for (y, inside) in [(1073.0, true), (900.0, true), (879.0, false)] { assert_eq!(in_card(card, NSPoint::new(800.0, y)), inside); }
    }
}
