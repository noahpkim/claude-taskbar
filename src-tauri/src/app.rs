//! Wiring: core -> `snapshot` event -> windows, the Tauri commands the UI calls, tray and hook setup.
use crate::{autostart, config, core, focus, hooks_ctl, model::*, server, stats, tray, window};
use std::io::Write;
use std::sync::{mpsc::Sender, Arc, Mutex};
use tauri::{Emitter, Manager, State};

/// Shared with the tray handlers.
pub struct Ctx {
    pub cfg: Mutex<config::Config>,
    pub tx: Sender<Input>,
    /// Persistent tray note, e.g. a busy port.
    pub note: Mutex<Option<String>>,
    pub tray: std::sync::OnceLock<tray::Tray>,
}

struct Shared { core: core::CoreHandle, last: Arc<Mutex<Option<Snapshot>>> }

/// Append to %APPDATA%\claude-taskbar\widget.log (best effort).
pub fn log(msg: &str) {
    let path = config::dir().join("widget.log");
    let _ = std::fs::create_dir_all(config::dir());
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
        let _ = writeln!(f, "{} {msg}", core::now_ms());
    }
}

#[tauri::command]
fn get_snapshot(s: State<Shared>) -> Option<Snapshot> { s.last.lock().unwrap().clone() }
#[tauri::command]
fn set_strip_width(app: tauri::AppHandle, width: u32, left: Option<u32>) {
    #[cfg(target_os = "macos")]
    window::set_left(left.unwrap_or(0)); // the part of the strip that sits left of the notch
    #[cfg(not(target_os = "macos"))]
    let _ = left;
    window::set_width(&app, width)
}
#[tauri::command]
fn focus_session(s: State<Shared>, session_id: String) -> focus::FocusResult {
    let w = session_window(&s, &session_id);
    #[cfg(windows)]
    let r = focus::focus_session_tab(w, &session_id);
    #[cfg(not(windows))]
    let r = focus::focus_session(w);
    log(&format!("click {session_id}: window={w:?} -> {r:?}"));
    r
}

fn session_window(s: &Shared, session_id: &str) -> Option<WindowRef> {
    let mut w = s.core.windows.lock().unwrap().get(session_id).copied();
    // no recorded window (session predates the widget): find its agent process by working folder
    if w.is_none() {
        let cwd = s.last.lock().unwrap().as_ref().and_then(|snap| snap.sessions.iter().find(|x| x.id == session_id).map(|x| (x.cwd.clone(), x.source)));
        w = cwd.and_then(|(c, source)| crate::hook_cli::find_window_for_session(session_id, &c, source)).map(|(pid, hwnd)| WindowRef { pid, hwnd: hwnd as i64 });
    }
    w
}

#[cfg(target_os = "macos")]
pub fn session_windows(app: &tauri::AppHandle) -> Vec<WindowRef> {
    app.try_state::<Shared>().map(|s| s.core.windows.lock().unwrap().values().copied().collect()).unwrap_or_default()
}

fn jump_to_session(s: &Shared) {
    let id = s.last.lock().unwrap().as_ref()
        .and_then(|snap| crate::hotkey::pick(&snap.sessions)).map(str::to_owned);
    let Some(id) = id else { return };
    let w = session_window(s, &id);
    // A jump must never toggle the foreground terminal like a second click.
    #[cfg(windows)]
    let fg = unsafe { crate::win32::GetForegroundWindow() };
    #[cfg(not(windows))]
    let fg = focus::foreground();
    if fg != 0 && w.is_some_and(|w| w.hwnd == fg as i64) { return; }
    #[cfg(windows)]
    focus::foreground_changed(0); // forget the last click even if the widget has focus
    #[cfg(windows)]
    let r = focus::focus_session_tab(w, &id);
    #[cfg(not(windows))]
    let r = focus::focus_session(w);
    log(&format!("Ctrl+Alt+J {id}: window={w:?} -> {r:?}"));
}
#[tauri::command]
fn open_settings(app: tauri::AppHandle) { window::open_settings(&app, false) }
#[tauri::command]
async fn show_session_menu(window: tauri::WebviewWindow, session_id: String) -> Result<(), String> {
    window::hide_card(window.app_handle());
    tray::session_menu(&window, &session_id).map_err(|e| e.to_string())
}
// async: creating a window from a sync command can deadlock on Windows
#[tauri::command]
async fn show_card(app: tauri::AppHandle, req: window::CardRequest) { window::show_card(&app, &req) }
#[tauri::command]
fn hide_card(app: tauri::AppHandle) { window::hide_card(&app) }
#[tauri::command]
fn get_card() -> Option<window::CardRequest> { window::last_card() }
#[tauri::command]
fn card_ready(app: tauri::AppHandle) { window::card_ready(&app) }
#[tauri::command]
fn get_stats() -> stats::Stats { stats::compute_today() }
#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct HooksStatus { state: &'static str, text: String }

fn hooks_status_of(st: &hooks_ctl::HooksState) -> HooksStatus {
    use hooks_ctl::HooksState as H;
    HooksStatus { state: match st { H::Installed => "installed", H::NotInstalled => "not-installed", H::Outdated => "outdated", H::Failed(_) => "failed" }, text: st.text() }
}

fn prefs_of(c: &config::Config) -> Prefs {
    Prefs { sounds_permission: c.sounds_permission, sounds_done: c.sounds_done, toast_permission: c.toast_permission,
        toast_done: c.toast_done, toast_usage: c.toast_usage, usage_warn_pct: c.usage_warn_pct }
}

#[tauri::command]
fn get_settings(ctx: State<Arc<Ctx>>) -> config::Settings { ctx.cfg.lock().unwrap().settings(autostart::is_enabled()) }

#[tauri::command]
fn set_settings(app: tauri::AppHandle, ctx: State<Arc<Ctx>>, settings: config::Settings) -> Result<config::Settings, String> {
    let mut cfg = ctx.cfg.lock().unwrap();
    let tap_changed = settings.statusline_tap != cfg.statusline_tap;
    let path = hooks_ctl::settings_path();
    let result = hooks_ctl::apply_and_save(&path, &mut cfg, &settings, |c| config::save(c));
    if tap_changed {
        if let Some(t) = ctx.tray.get() {
            let hooks = hooks_ctl::state(&path, &hooks_ctl::plan(&cfg));
            t.show(&hooks, result.as_ref().err().map(|s| s.as_str()).or(ctx.note.lock().unwrap().as_deref()));
        }
    }
    if let Err(msg) = result { log(&msg); return Err(msg); }
    if settings.start_with_windows != autostart::is_enabled() { autostart::set(settings.start_with_windows)?; }
    let _ = ctx.tx.send(Input::Prefs(prefs_of(&cfg)));
    let out = cfg.settings(autostart::is_enabled());
    let _ = app.emit("settings", out.clone());
    Ok(out)
}

fn hooks_now(ctx: &Ctx) -> hooks_ctl::HooksState {
    let cfg = ctx.cfg.lock().unwrap();
    hooks_ctl::state(&hooks_ctl::settings_path(), &hooks_ctl::plan(&cfg))
}

/// Explicit user action (tray or Settings): install or remove the hooks, then refresh the tray status line.
pub fn change_hooks(ctx: &Ctx, install: bool) -> hooks_ctl::HooksState {
    let mut cfg = ctx.cfg.lock().unwrap();
    let path = hooks_ctl::settings_path();
    let res = if install { hooks_ctl::install(&path, &mut cfg) } else { hooks_ctl::uninstall(&path, &mut cfg) };
    let st = match res {
        Ok(r) => { log(&format!("{} hooks: changed={} backup={:?}", if install { "installed" } else { "removed" }, r.changed, r.backup)); if install { hooks_ctl::HooksState::Installed } else { hooks_ctl::HooksState::NotInstalled } }
        Err(e) => { log(&format!("hook setup failed: {e}")); hooks_ctl::HooksState::Failed(e.to_string()) }
    };
    if let Some(t) = ctx.tray.get() { t.show(&st, ctx.note.lock().unwrap().as_deref()); }
    st
}

#[tauri::command]
fn hooks_status(ctx: State<Arc<Ctx>>) -> HooksStatus { hooks_status_of(&hooks_now(&ctx)) }
#[tauri::command]
fn install_hooks(ctx: State<Arc<Ctx>>) -> HooksStatus { hooks_status_of(&change_hooks(&ctx, true)) }
#[tauri::command]
fn uninstall_hooks(ctx: State<Arc<Ctx>>) -> HooksStatus { hooks_status_of(&change_hooks(&ctx, false)) }

fn should_prompt_hooks(hooks: &hooks_ctl::HooksState, prompted: bool) -> bool {
    !prompted && *hooks == hooks_ctl::HooksState::NotInstalled
}

#[test]
fn prompt_only_once_for_missing_hooks() {
    use hooks_ctl::HooksState::*;
    assert!(should_prompt_hooks(&NotInstalled, false));
    assert!(!should_prompt_hooks(&NotInstalled, true));
    for state in [Installed, Outdated, Failed("invalid settings".into())] {
        assert!(!should_prompt_hooks(&state, false));
    }
}

pub fn run() {
    #[cfg(windows)]
    use crate::win32::single_instance;
    #[cfg(not(windows))]
    use crate::proc::single_instance;
    if !single_instance() { return; } // already running: exit quietly
    #[cfg_attr(not(target_os = "macos"), allow(unused_mut))]
    let mut app = tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![window::list_monitors, get_snapshot, set_strip_width, focus_session, show_session_menu, show_card, hide_card, get_card, card_ready, get_stats, get_settings, set_settings, hooks_status, install_hooks, uninstall_hooks, open_settings])
        .setup(|app| {
            let cfg = config::load();
            let env = Arc::new(Mutex::new(SnapshotEnv::default()));
            let last: Arc<Mutex<Option<Snapshot>>> = Arc::new(Mutex::new(None));
            let (h, last2) = (app.handle().clone(), last.clone());
            let sink = Box::new(move |snap: Snapshot| {
                *last2.lock().unwrap() = Some(snap.clone());
                let _ = h.emit("snapshot", snap);
            });
            let core = core::spawn(sink, Box::new(crate::notify::handle), env.clone());
            let tx = core.tx.clone();
            stats::warm(); // first transcript scan runs in the background
            let _ = tx.send(Input::Prefs(prefs_of(&cfg)));

            // hook server: a failed bind is logged and shown in the tray, not swallowed
            let note = server::spawn(cfg.port, cfg.token.clone(), core.tx.clone()).err()
                .map(|e| format!("Port {} unavailable ({e}): hooks inactive", cfg.port));
            if let Some(n) = &note { log(n); }

            // repair hooks the user approved earlier; never installs from scratch
            let settings = hooks_ctl::settings_path();
            if let Some(r) = hooks_ctl::repair_if_approved(&settings, &cfg) { log(&format!("hook repair: {r:?}")); }
            let hooks = hooks_ctl::state(&settings, &hooks_ctl::plan(&cfg));
            let prompt = should_prompt_hooks(&hooks, cfg.hooks_prompted);

            let ctx = Arc::new(Ctx { cfg: Mutex::new(cfg), tx: tx.clone(), note: Mutex::new(note.clone()), tray: Default::default() });
            match tray::init(app.handle(), ctx.clone(), hooks, note) { Ok(t) => { let _ = ctx.tray.set(t); } Err(e) => log(&format!("tray: {e}")) }
            app.manage(ctx);

            let tx2 = tx.clone();
            window::init(app.handle(), env, Box::new(move || { let _ = tx2.send(Input::Refresh); }));
            crate::codex_usage::spawn(core.tx.clone(), core.codex_paths.clone());
            crate::usage::spawn(core.tx.clone(), core.activity.clone(), Arc::new(std::sync::atomic::AtomicBool::new(false)));
            app.manage(Shared { core, last });
            if prompt { window::open_settings(app.handle(), true); }
            let handle = app.handle().clone();
            crate::hotkey::spawn(move || jump_to_session(&handle.state::<Shared>()));
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("tauri build");
    // No Dock icon. Must precede window creation: macOS keeps a regular app's windows out of other apps' full-screen Spaces.
    #[cfg(target_os = "macos")]
    app.set_activation_policy(tauri::ActivationPolicy::Accessory);
    app.run(|_, _| {});
}
