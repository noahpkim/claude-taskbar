//! Bring a session's terminal to the front: the exact tab in Terminal, the project's window in VS Code or
//! Cursor, otherwise the app.
//! shortcut: iTerm, Ghostty and others only come forward as an app; add their tab scripting when someone uses them.
use crate::{model::WindowRef, proc};
use objc2_app_kit::NSWorkspace;
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, AtomicI64, Ordering::Relaxed};

#[derive(Serialize, Debug, PartialEq)]
pub struct FocusResult { pub ok: bool, pub reason: Option<&'static str> }
const fn fail(r: &'static str) -> FocusResult { FocusResult { ok: false, reason: Some(r) } }

/// Set by the first successful tab jump. Asking Terminal anything before that would raise macOS's
/// Automation prompt out of nowhere instead of in answer to a click.
static TERMINAL_ALLOWED: AtomicBool = AtomicBool::new(false);
static FOREGROUND: AtomicI64 = AtomicI64::new(0);

const SELECT_TAB: &str = r#"on run argv
  with timeout of 3 seconds
    tell application "Terminal"
      repeat with w in windows
        repeat with t in tabs of w
          if tty of t is (item 1 of argv) then
            set miniaturized of w to false
            set selected of t to true
            set index of w to 1
            activate
            return "ok"
          end if
        end repeat
      end repeat
    end tell
  end timeout
  return "none"
end run"#;
const FRONT_TTY: &str = r#"with timeout of 2 seconds
  tell application "Terminal" to return tty of selected tab of front window
end timeout"#;

fn osascript(script: &str, arg: Option<&str>) -> Option<String> {
    let out = Command::new("/usr/bin/osascript").args(["-e", script]).args(arg).output().ok()?;
    if !out.status.success() { crate::app::log(&format!("osascript: {}", String::from_utf8_lossy(&out.stderr).trim())); return None; }
    Some(String::from_utf8_lossy(&out.stdout).trim().to_owned())
}

fn open_app(app: &Path, folder: Option<&Path>) -> bool {
    Command::new("/usr/bin/open").arg("-a").arg(app).args(folder).status().is_ok_and(|s| s.success())
}

fn is_terminal(app: &Path) -> bool { app.file_name().is_some_and(|n| n == "Terminal.app") }

fn decode(uri: &str) -> Option<PathBuf> {
    let (raw, mut out, mut i) = (uri.strip_prefix("file://")?.as_bytes(), vec![], 0);
    while i < raw.len() {
        let hex = (raw[i] == b'%').then(|| raw.get(i + 1..i + 3)).flatten()
            .and_then(|h| u8::from_str_radix(std::str::from_utf8(h).ok()?, 16).ok());
        out.push(hex.unwrap_or(raw[i]));
        i += if hex.is_some() { 3 } else { 1 };
    }
    Some(PathBuf::from(String::from_utf8(out).ok()?))
}

/// The editor window whose folder holds `cwd` (deepest match). Opening that folder focuses its window;
/// opening any other folder would create a new one.
fn window_folder(state: &serde_json::Value, cwd: &Path) -> Option<PathBuf> {
    let w = &state["windowsState"];
    w["openedWindows"].as_array().into_iter().flatten().chain([&w["lastActiveWindow"]])
        .filter_map(|x| decode(x["folder"].as_str()?)).filter(|f| cwd.starts_with(f))
        .max_by_key(|f| f.components().count())
}

fn editor_folder(app: &Path, tty: i64) -> Option<PathBuf> {
    let dir = match app.file_name()?.to_str()? { "Visual Studio Code.app" => "Code", "Cursor.app" => "Cursor", _ => return None };
    let state = crate::config::home().join("Library/Application Support").join(dir).join("User/globalStorage/storage.json");
    let state = serde_json::from_slice(&std::fs::read(state).ok()?).ok()?;
    window_folder(&state, &proc::tty_cwd(tty)?)
}

pub fn focus_session(win: Option<WindowRef>) -> FocusResult {
    let Some(w) = win else { return fail("unavailable") };
    let Some(app) = proc::path(w.pid).and_then(|p| proc::bundle(&p)) else { return fail("dead") };
    let tty = proc::tty_path(w.hwnd);
    let ok = if let (true, Some(tty)) = (is_terminal(&app), &tty) {
        let found = osascript(SELECT_TAB, Some(tty)).is_some_and(|r| r == "ok");
        if found { TERMINAL_ALLOWED.store(true, Relaxed); }
        found || open_app(&app, None)
    } else {
        open_app(&app, editor_folder(&app, w.hwnd).as_deref())
    };
    if !ok { return fail("denied"); }
    FOREGROUND.store(w.hwnd, Relaxed);
    crate::core::foreground(w.hwnd);
    FocusResult { ok: true, reason: None }
}

/// The session id (tty device, or negated app pid) in front, 0 when unknown.
pub fn foreground() -> i64 { FOREGROUND.load(Relaxed) }

/// Re-reads what is in front. `live` are the sessions' windows. Runs on the window worker thread.
pub fn poll_foreground(live: &[WindowRef]) {
    let Some(pid) = NSWorkspace::sharedWorkspace().frontmostApplication().map(|a| a.processIdentifier() as u32) else { return };
    let here: Vec<_> = live.iter().filter(|w| w.pid == pid).collect();
    let id = if here.is_empty() { 0 }
        else if proc::path(pid).and_then(|p| proc::bundle(&p)).is_some_and(|b| is_terminal(&b)) {
            if !TERMINAL_ALLOWED.load(Relaxed) { 0 } else {
                let tty = osascript(FRONT_TTY, None).unwrap_or_default();
                here.iter().find(|w| proc::tty_path(w.hwnd).is_some_and(|t| t == tty)).map_or(0, |w| w.hwnd)
            }
        }
        // one session in that app: it is the one; several: we cannot tell which, so keep notifying
        else if let [only] = here[..] { only.hwnd } else { 0 };
    if FOREGROUND.swap(id, Relaxed) != id { crate::core::foreground(id); }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picks_the_deepest_open_editor_folder_and_never_an_unrelated_one() {
        let state = serde_json::json!({"windowsState": {
            "openedWindows": [{"folder": "file:///Users/x/My%20Code"}, {"folder": "file:///Users/x/My%20Code/app"}, {}],
            "lastActiveWindow": {"folder": "file:///Users/x/other"}}});
        assert_eq!(window_folder(&state, Path::new("/Users/x/My Code/app/src")), Some("/Users/x/My Code/app".into()));
        assert_eq!(window_folder(&state, Path::new("/Users/x/other")), Some("/Users/x/other".into()));
        assert_eq!(window_folder(&state, Path::new("/Users/x/else")), None);
    }

    /// Needs a real Terminal tab: cargo test -- --ignored jumps_to_this_terminal_tab
    #[test]
    #[ignore]
    fn jumps_to_this_terminal_tab() {
        let (hwnd, pid) = proc::console_owner().expect("run from a terminal app");
        assert!(proc::tty_path(hwnd as i64).is_some());
        assert_eq!(focus_session(Some(WindowRef { pid, hwnd: hwnd as i64 })), FocusResult { ok: true, reason: None });
        assert!(TERMINAL_ALLOWED.load(Relaxed), "tab not found by tty");
        assert_eq!(foreground(), hwnd as i64);
    }
}
