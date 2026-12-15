//! Ctrl+Alt+J jumps to the session that needs attention.
use crate::model::{AgentState::*, SessionView};
#[cfg(windows)]
use crate::win32::*;

#[cfg(windows)]
pub(crate) fn spawn(jump: impl Fn() + Send + 'static) {
    const ID: i32 = 1;
    const WM_HOTKEY: u32 = 0x0312;
    const MODIFIERS: u32 = 0x0002 | 0x0001 | 0x4000; // CONTROL | ALT | NOREPEAT

    std::thread::spawn(move || unsafe {
        // A null HWND routes WM_HOTKEY directly to this thread's queue.
        if RegisterHotKey(0, ID, MODIFIERS, b'J' as u32) == 0 {
            crate::app::log(&format!(
                "Ctrl+Alt+J registration failed: {}",
                std::io::Error::last_os_error()
            ));
            return;
        }
        let mut msg: Msg = std::mem::zeroed();
        while GetMessageW(&mut msg, 0, WM_HOTKEY, WM_HOTKEY) > 0 {
            if msg.msg == WM_HOTKEY && msg.w == ID as usize {
                jump();
            }
        }
        UnregisterHotKey(0, ID);
    });
}

/// Control+Option+J. Call from the main thread (the app's setup hook).
#[cfg(target_os = "macos")]
pub(crate) fn spawn(jump: impl Fn() + Send + 'static) {
    use global_hotkey::{hotkey::{Code, HotKey, Modifiers}, GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState};
    let registered = GlobalHotKeyManager::new().and_then(|m| {
        m.register(HotKey::new(Some(Modifiers::CONTROL | Modifiers::ALT), Code::KeyJ))?;
        std::mem::forget(m); // dropping the manager unregisters the key
        Ok(())
    });
    if let Err(e) = registered { crate::app::log(&format!("Ctrl+Option+J registration failed: {e}")); return; }
    std::thread::spawn(move || for e in GlobalHotKeyEvent::receiver() { if e.state == HotKeyState::Pressed { jump(); } });
}

pub(crate) fn pick(sessions: &[SessionView]) -> Option<&str> {
    sessions
        .iter()
        .filter(|s| s.state == NeedsPermission)
        .min_by_key(|s| s.waiting_since_ms.unwrap_or(s.last_event_at_ms))
        .or_else(|| {
            sessions
                .iter()
                .filter(|s| s.unseen_done && matches!(s.state, Done | Asleep))
                .max_by_key(|s| s.last_event_at_ms)
        })
        .map(|s| s.id.as_str())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{AgentState, Snapshot};

    fn session(id: &str, state: AgentState, last: u64, unseen: bool) -> SessionView {
        let mut snap: Snapshot =
            serde_json::from_str(include_str!("../tests/fixtures/snapshot.example.json")).unwrap();
        SessionView {
            id: id.into(),
            state,
            last_event_at_ms: last,
            unseen_done: unseen,
            ..snap.sessions.remove(0)
        }
    }

    #[test]
    fn longest_wait_beats_newer_prompt_and_unseen_completion() {
        let mut first = session("first", NeedsPermission, 40, false);
        first.waiting_since_ms = Some(10);
        first.child_needs_you = true;
        let mut second = session("second", NeedsPermission, 20, false);
        second.waiting_since_ms = Some(20);
        let done = session("done", Done, 50, true);
        assert_eq!(pick(&[done, second, first]), Some("first"));
    }

    #[test]
    fn missing_wait_time_uses_last_event() {
        let mut later = session("later", NeedsPermission, 30, false);
        later.waiting_since_ms = Some(20);
        assert_eq!(
            pick(&[later, session("early", NeedsPermission, 10, false)]),
            Some("early")
        );
    }

    #[test]
    fn latest_unseen_completion_includes_sleeping_sessions() {
        let mut sessions = [
            session("seen", Done, 40, false),
            session("new", Asleep, 20, true),
            session("old", Done, 10, true),
        ];
        assert_eq!(pick(&sessions), Some("new"));
        sessions[1].unseen_done = false;
        assert_eq!(pick(&sessions), Some("old"));
    }

    #[test]
    fn no_target_for_empty_seen_or_busy_sessions() {
        assert_eq!(pick(&[]), None);
        assert_eq!(
            pick(&[
                session("seen", Done, 10, false),
                session("busy", Typing, 20, true)
            ]),
            None
        );
    }
}
