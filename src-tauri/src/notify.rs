//! Toast + chime for permission prompts, questions and finished turns.
use crate::model::{Notify, NotifyKind};

static PERMISSION_WAV: &[u8] = include_bytes!("../assets/permission.wav");
static DONE_WAV: &[u8] = include_bytes!("../assets/done.wav");

const MIN_DONE_TURN_MS: u64 = 10_000;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Chime { Permission, Done }

#[derive(PartialEq, Eq, Debug)]
pub struct Plan { pub toast: bool, pub chime: Option<Chime> }

/// What to do for `n` when `foreground` is the window the user is looking at. Pure.
pub fn plan(n: &Notify, foreground: i64) -> Plan {
    let none = Plan { toast: false, chime: None };
    // the user is already looking at that session
    if foreground != 0 && n.hwnd == Some(foreground) { return none; }
    let chime = match n.kind {
        NotifyKind::Permission | NotifyKind::NeedsInput | NotifyKind::UsageWarn => Chime::Permission,
        NotifyKind::UsageReset => Chime::Done,
        NotifyKind::Done => {
            if n.subagent || n.turn_ms < MIN_DONE_TURN_MS { return none; }
            Chime::Done
        }
    };
    Plan { toast: n.toast, chime: n.sounds.then_some(chime) }
}

#[cfg(windows)]
fn foreground() -> i64 { unsafe { crate::win32::GetForegroundWindow() as i64 } }
#[cfg(not(windows))]
fn foreground() -> i64 { crate::focus::foreground() }

#[cfg(windows)]
fn chime(c: Chime) {
    #[link(name = "winmm")]
    extern "system" { fn PlaySoundW(sound: *const u8, module: isize, flags: u32) -> i32; }
    let wav = match c { Chime::Permission => PERMISSION_WAV, Chime::Done => DONE_WAV };
    // SND_ASYNC | SND_NODEFAULT | SND_MEMORY; the buffer is 'static so async playback stays valid
    unsafe { PlaySoundW(wav.as_ptr(), 0, 0x1 | 0x2 | 0x4); }
}
#[cfg(not(windows))]
fn chime(c: Chime) {
    let (name, wav) = match c { Chime::Permission => ("permission.wav", PERMISSION_WAV), Chime::Done => ("done.wav", DONE_WAV) };
    let path = crate::config::dir().join(name); // afplay only plays files
    if !path.exists() && crate::config::write_atomic(&path, wav).is_err() { return; }
    let _ = std::process::Command::new("/usr/bin/afplay").arg(&path).status();
}

pub const APP_ID: &str = "ClaudeTaskbar.Widget";

/// Registers the AppUserModelID (HKCU\\Software\\Classes\\AppUserModelId\\<id>\\DisplayName) so toasts are
/// labelled "Claude Taskbar" instead of "Windows PowerShell". Idempotent, per-user, no admin needed.
#[cfg(windows)]
pub fn register_app_id() -> bool {
    register_app_id_in(crate::win32::HKCU)
}

#[cfg(windows)]
fn register_app_id_in(root: isize) -> bool {
    use crate::win32::{wide as w, RegCreateKeyExW, RegSetValueExW, RegCloseKey};
    let (sub_key, name, value) = (w(&format!("Software\\Classes\\AppUserModelId\\{APP_ID}")), w("DisplayName"), w("Claude Taskbar"));
    unsafe {
        let mut key = 0isize;
        // KEY_WRITE
        if RegCreateKeyExW(root, sub_key.as_ptr(), 0, std::ptr::null(), 0, 0x20006, std::ptr::null(), &mut key, std::ptr::null_mut()) != 0 { return false; }
        let ok = RegSetValueExW(key, name.as_ptr(), 0, 1, value.as_ptr() as *const u8, (value.len() * 2) as u32) == 0;
        RegCloseKey(key);
        ok
    }
}
#[cfg(not(windows))]
pub fn register_app_id() -> bool { false }

#[cfg(windows)]
fn toast(title: &str, body: &str) {
    // registered once, on the first toast; if that fails, toasts keep the PowerShell identity
    static ID: std::sync::OnceLock<&'static str> = std::sync::OnceLock::new();
    let id = *ID.get_or_init(|| if register_app_id() { APP_ID } else { tauri_winrt_notification::Toast::POWERSHELL_APP_ID });
    let _ = tauri_winrt_notification::Toast::new(id).title(title).text1(body).show();
}
#[cfg(not(windows))]
fn toast(title: &str, body: &str) {
    static ID: std::sync::Once = std::sync::Once::new();
    ID.call_once(|| { let _ = mac_notification_sys::set_application("dev.claudetaskbar.widget"); });
    if let Err(e) = mac_notification_sys::send_notification(title, None, body, None) { crate::app::log(&format!("notification: {e}")); }
}

#[cfg(any(windows, test))]
fn muted(state: Option<i32>) -> bool {
    matches!(state, Some(2..=4 | 6)) // busy, full-screen D3D, presentation, quiet time
}

/// Called from the core's notification thread, never from the state thread.
pub fn handle(n: Notify) {
    #[cfg(windows)]
    if muted(crate::win32::notification_state()) { return; }
    let p = plan(&n, foreground());
    if p.toast { toast(&n.title, &n.body); }
    if let Some(c) = p.chime { chime(c); }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn busy_and_quiet_states_suppress_both_outputs() {
        for state in [2, 3, 4, 6] { assert!(muted(Some(state))); }
        assert!(!muted(Some(5)));
        assert!(!muted(None));
    }
    fn n(kind: NotifyKind) -> Notify {
        Notify { kind, session_id: "s".into(), title: "t".into(), body: "b".into(), turn_ms: 30_000,
            subagent: false, toast: true, sounds: true, hwnd: Some(100) }
    }
    #[test] fn permission_and_question_toast_and_chime() {
        for k in [NotifyKind::Permission, NotifyKind::NeedsInput] {
            assert_eq!(plan(&n(k), 5), Plan { toast: true, chime: Some(Chime::Permission) });
        }
    }
    #[test] fn usage_notices_always_show_and_follow_the_sounds_setting() {
        let mut u = n(NotifyKind::UsageWarn);
        u.hwnd = None;
        u.turn_ms = 0;
        assert_eq!(plan(&u, 100), Plan { toast: true, chime: Some(Chime::Permission) });
        u.kind = NotifyKind::UsageReset;
        assert_eq!(plan(&u, 100), Plan { toast: true, chime: Some(Chime::Done) });
        u.sounds = false;
        assert_eq!(plan(&u, 100), Plan { toast: true, chime: None });
    }
    #[test] fn done_needs_a_turn_of_ten_seconds() {
        let mut d = n(NotifyKind::Done);
        assert_eq!(plan(&d, 5), Plan { toast: true, chime: Some(Chime::Done) });
        d.turn_ms = 9_999;
        assert_eq!(plan(&d, 5), Plan { toast: false, chime: None });
        d.turn_ms = 10_000;
        assert!(plan(&d, 5).toast);
        d.subagent = true;
        assert!(!plan(&d, 5).toast);
    }
    #[test] fn suppressed_when_the_sessions_window_is_in_front() {
        for k in [NotifyKind::Permission, NotifyKind::NeedsInput, NotifyKind::Done] {
            assert_eq!(plan(&n(k), 100), Plan { toast: false, chime: None }, "{k:?}");
        }
        let mut other = n(NotifyKind::Permission);
        other.hwnd = None; // adopted session, unknown window: never suppressed
        assert!(plan(&other, 100).toast);
        assert!(plan(&n(NotifyKind::Permission), 0).toast, "no foreground window known");
    }
    #[test] fn sounds_setting_silences_the_chime_but_not_the_toast() {
        let mut p = n(NotifyKind::Permission);
        p.sounds = false;
        assert_eq!(plan(&p, 5), Plan { toast: true, chime: None });
    }
    #[test] fn toast_flag_is_independent_of_the_chime() {
        let mut p = n(NotifyKind::Permission);
        p.toast = false;
        assert_eq!(plan(&p, 5), Plan { toast: false, chime: Some(Chime::Permission) });
    }
    #[cfg(windows)]
    #[test] fn app_id_registers_in_private_hive() {
        use std::os::windows::ffi::OsStrExt;
        #[link(name = "advapi32")]
        extern "system" {
            fn RegLoadAppKeyW(file: *const u16, key: *mut isize, access: u32, options: u32, reserved: u32) -> i32;
        }
        let dir = std::env::temp_dir().join(crate::config::random_hex32());
        std::fs::create_dir(&dir).unwrap();
        let file: Vec<_> = dir.join("test.hiv").as_os_str().encode_wide().chain([0]).collect();
        let mut root = 0;
        assert_eq!(unsafe { RegLoadAppKeyW(file.as_ptr(), &mut root, 0x20006, 1, 0) }, 0);
        assert!(register_app_id_in(root));
        assert!(register_app_id_in(root), "idempotent");
        unsafe { crate::win32::RegCloseKey(root); }
        std::fs::remove_dir_all(dir).unwrap();
    }
    #[test] fn embedded_chimes_are_wav_files() {
        assert!(PERMISSION_WAV.starts_with(b"RIFF") && DONE_WAV.starts_with(b"RIFF"));
    }
}
