//! Read hook JSON from stdin. For SessionStart and subsequent Codex hooks, add process-ancestry and
//! window info, forward to the running app. Never prints, never fails, never blocks for long.
use crate::{config, facts, model::Source};
use serde_json::{json, Value};
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::time::Duration;

fn read_stdin() -> Option<Vec<u8>> {
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut buf = Vec::new();
        let _ = std::io::stdin().lock().take(1 << 20).read_to_end(&mut buf);
        let _ = tx.send(buf);
    });
    rx.recv_timeout(Duration::from_millis(300)).ok()
}

#[derive(Clone)]
pub struct Proc { pub pid: u32, pub ppid: u32, pub name: String }

#[cfg(windows)]
mod sys {
    use super::Proc;
    #[repr(C)]
    struct ProcessEntry {
        size: u32, usage: u32, pid: u32, heap: usize, module: u32, threads: u32, ppid: u32,
        pri: i32, flags: u32, exe: [u16; 260],
    }
    #[link(name = "kernel32")]
    extern "system" {
        fn CreateToolhelp32Snapshot(flags: u32, pid: u32) -> isize;
        fn Process32FirstW(h: isize, e: *mut ProcessEntry) -> i32;
        fn Process32NextW(h: isize, e: *mut ProcessEntry) -> i32;
        fn CloseHandle(h: isize) -> i32;
    }
    #[link(name = "user32")]
    extern "system" {
        fn EnumWindows(cb: unsafe extern "system" fn(isize, isize) -> i32, l: isize) -> i32;
        fn IsWindowVisible(h: isize) -> i32;
        fn GetWindow(h: isize, cmd: u32) -> isize;
        fn GetWindowLongPtrW(h: isize, i: i32) -> isize;
        fn GetWindowTextLengthW(h: isize) -> i32;
        fn GetWindowThreadProcessId(h: isize, pid: *mut u32) -> u32;
    }

    pub fn processes() -> Vec<Proc> {
        let mut out = vec![];
        unsafe {
            let h = CreateToolhelp32Snapshot(2, 0); // TH32CS_SNAPPROCESS
            if h == -1 { return out; }
            let mut e: ProcessEntry = std::mem::zeroed();
            e.size = std::mem::size_of::<ProcessEntry>() as u32;
            let mut ok = Process32FirstW(h, &mut e);
            while ok != 0 {
                let n = e.exe.iter().position(|&c| c == 0).unwrap_or(260);
                out.push(Proc { pid: e.pid, ppid: e.ppid, name: String::from_utf16_lossy(&e.exe[..n]) });
                ok = Process32NextW(h, &mut e);
            }
            CloseHandle(h);
        }
        out
    }

    unsafe extern "system" fn collect(h: isize, l: isize) -> i32 {
        let v = &mut *(l as *mut Vec<(isize, u32)>);
        let tool = GetWindowLongPtrW(h, -20) & 0x80 != 0; // GWL_EXSTYLE & WS_EX_TOOLWINDOW
        if IsWindowVisible(h) != 0 && GetWindow(h, 4) == 0 && !tool && GetWindowTextLengthW(h) > 0 {
            let mut pid = 0u32;
            GetWindowThreadProcessId(h, &mut pid);
            v.push((h, pid));
        }
        1
    }
    #[link(name = "kernel32")]
    extern "system" {
        fn AttachConsole(pid: u32) -> i32;
        fn FreeConsole() -> i32;
        fn GetConsoleWindow() -> isize;
    }
    #[link(name = "user32")]
    extern "system" { fn GetAncestor(h: isize, flags: u32) -> isize; }

    /// The visible window hosting our parent's console. Windows Terminal runs every window in one
    /// process, so the pid alone can't tell its windows apart; its ConPTY pseudo-window is owned by the real one.
    pub fn console_owner() -> Option<(isize, u32)> { console_owner_of(u32::MAX) } // ATTACH_PARENT_PROCESS

    /// Same, for the console of any process (the widget itself has no console, so attaching is safe).
    pub fn console_owner_of(target: u32) -> Option<(isize, u32)> {
        unsafe {
            let attached = AttachConsole(target) != 0;
            let c = GetConsoleWindow();
            if attached { FreeConsole(); }
            if c == 0 { return None; }
            let h = GetAncestor(c, 3); // GA_ROOTOWNER
            if h == 0 || IsWindowVisible(h) == 0 { return None; }
            let mut pid = 0u32;
            GetWindowThreadProcessId(h, &mut pid);
            Some((h, pid))
        }
    }

    /// Visible, unowned, titled top-level windows as (hwnd, pid).
    pub fn windows() -> Vec<(isize, u32)> {
        let mut v: Vec<(isize, u32)> = vec![];
        unsafe { EnumWindows(collect, &mut v as *mut _ as isize); }
        v
    }

    #[link(name = "kernel32")]
    extern "system" {
        fn OpenProcess(access: u32, inherit: i32, pid: u32) -> isize;
        fn ReadProcessMemory(h: isize, addr: usize, buf: *mut u8, len: usize, read: *mut usize) -> i32;
    }
    #[link(name = "ntdll")]
    extern "system" { fn NtQueryInformationProcess(h: isize, class: u32, info: *mut usize, len: u32, ret: *mut u32) -> i32; }

    unsafe fn read(h: isize, addr: usize, buf: *mut u8, len: usize) -> bool {
        let mut n = 0usize;
        ReadProcessMemory(h, addr, buf, len, &mut n) != 0 && n == len
    }

    /// Current directory of another (same-user, 64-bit) process, read from its PEB.
    pub fn process_cwd(pid: u32) -> Option<String> {
        unsafe {
            let h = OpenProcess(0x400 | 0x10, 0, pid); // PROCESS_QUERY_INFORMATION | PROCESS_VM_READ
            if h == 0 { return None; }
            let out = (|| {
                let mut pbi = [0usize; 6]; // PROCESS_BASIC_INFORMATION; [1] = PebBaseAddress
                if NtQueryInformationProcess(h, 0, pbi.as_mut_ptr(), 48, std::ptr::null_mut()) != 0 { return None; }
                let mut params = 0usize; // PEB.ProcessParameters at +0x20
                if !read(h, pbi[1] + 0x20, &mut params as *mut usize as *mut u8, 8) { return None; }
                let mut us = [0u8; 16]; // RTL_USER_PROCESS_PARAMETERS.CurrentDirectory.DosPath at +0x38
                if !read(h, params + 0x38, us.as_mut_ptr(), 16) { return None; }
                let len = u16::from_le_bytes([us[0], us[1]]) as usize;
                let buf = usize::from_le_bytes(us[8..16].try_into().ok()?);
                if len == 0 || len > 2048 { return None; }
                let mut w = vec![0u16; len / 2];
                if !read(h, buf, w.as_mut_ptr() as *mut u8, len) { return None; }
                Some(String::from_utf16_lossy(&w))
            })();
            CloseHandle(h);
            out
        }
    }
}
#[cfg(not(windows))]
use crate::proc as sys;

/// Lower-case process name without Windows' extension.
fn stem(name: &str) -> String { let n = name.to_ascii_lowercase(); n.strip_suffix(".exe").unwrap_or(&n).to_owned() }

fn norm(p: &str) -> String { p.replace('/', "\\").trim_end_matches('\\').to_ascii_lowercase() }

/// Claude Code's transcript folder name for a launch directory: every non-alphanumeric char becomes '-'.
fn folder_key(p: &str) -> String {
    p.trim_end_matches(['\\', '/']).chars().map(|c| if c.is_ascii_alphanumeric() { c.to_ascii_lowercase() } else { '-' }).collect()
}

/// The folder a session was launched in, as its transcript folder key (`.claude/projects/<key>/<id>.jsonl`).
fn launch_key(session_id: &str) -> Option<String> {
    let file = format!("{session_id}.jsonl");
    std::fs::read_dir(crate::stats::projects_root()).ok()?.flatten()
        .find(|d| d.path().join(&file).is_file())
        .map(|d| d.file_name().to_string_lossy().to_ascii_lowercase())
}

/// Click-time fallback for sessions whose window was never recorded (started before the widget):
/// the one agent process whose working folder is the session's launch folder (hook `cwd` follows `cd`, the
/// process doesn't), else its current cwd; then the window hosting it. Returns (window_pid, hwnd).
/// shortcut: two sessions launched in the same folder are ambiguous and return None; match on more if that bites.
pub fn find_window_for_session(session_id: &str, cwd: &str, source: Source) -> Option<(u32, isize)> {
    let want = norm(cwd);
    let (exe, key) = match source {
        Source::Claude => ("claude", launch_key(session_id)),
        Source::Codex => ("codex", None),
    };
    let procs = sys::processes();
    let mut hits = procs.iter().filter(|p| stem(&p.name) == exe).filter(|p| {
        sys::process_cwd(p.pid).is_some_and(|c| key.as_deref() == Some(folder_key(&c).as_str()) || (!want.is_empty() && norm(&c) == want))
    });
    let p = hits.next()?;
    if hits.next().is_some() { return None; }
    if let Some((h, pid)) = sys::console_owner_of(p.pid) { return Some((pid, h)); }
    let (_, wpid, h) = pick(&ancestry(&procs, p.pid), &sys::windows());
    wpid.zip(h)
}

/// Ancestors of `start` (nearest first), max 12 hops, stopping at the shell/login processes.
pub fn ancestry(procs: &[Proc], start: u32) -> Vec<Proc> {
    let mut chain = vec![];
    let mut pid = start;
    for _ in 0..12 {
        let Some(p) = procs.iter().find(|p| p.pid == pid) else { break };
        let n = p.name.to_ascii_lowercase();
        if n == "explorer.exe" || n == "winlogon.exe" || p.pid == 0 { break; }
        chain.push(p.clone());
        pid = p.ppid;
    }
    chain
}

/// (claude_pid, window_pid, hwnd) for the chain; claude = first agent process else the direct parent.
pub fn pick(chain: &[Proc], windows: &[(isize, u32)]) -> (Option<u32>, Option<u32>, Option<isize>) {
    let claude = chain.iter().find(|p| matches!(stem(&p.name).as_str(), "claude" | "codex" | "node"))
        .or(chain.first()).map(|p| p.pid);
    let win = chain.iter().find_map(|p| windows.iter().find(|w| w.1 == p.pid).map(|w| (p.pid, w.0)));
    (claude, win.map(|w| w.0), win.map(|w| w.1))
}

fn endpoint() -> Option<(SocketAddr, String)> {
    let ep: Value = serde_json::from_slice(&std::fs::read(config::dir().join("endpoint.json")).ok()?).ok()?;
    let port = u16::try_from(ep["port"].as_u64()?).ok()?;
    let token = ep["token"].as_str()?;
    let pid = u32::try_from(ep["pid"].as_u64()?).ok()?;
    facts::process_created_ms(pid)?; // app is dead: skip the connect
    Some((SocketAddr::from(([127, 0, 0, 1], port)), token.to_owned()))
}

fn post(addr: SocketAddr, path: &str, token: &str, body: &[u8]) -> std::io::Result<()> {
    let mut s = TcpStream::connect_timeout(&addr, Duration::from_millis(50))?;
    s.set_write_timeout(Some(Duration::from_millis(100)))?;
    s.set_read_timeout(Some(Duration::from_millis(100)))?;
    let head = format!("POST {path} HTTP/1.1\r\nHost: 127.0.0.1\r\nX-Taskbar-Token: {token}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len());
    s.write_all(head.as_bytes())?;
    s.write_all(body)?;
    if path == "/statusline" { return Ok(()); } // never wait for the widget's reply
    let mut ack = [0u8; 12];
    let _ = s.read(&mut ack); // wait for the reply so the app has the event before we exit
    Ok(())
}

fn dbg(m: &str) { if std::env::var_os("CLAUDE_TASKBAR_DEBUG").is_some() { eprintln!("hook: {m}"); } }

fn parse_payload(raw: &[u8], codex: bool) -> Option<Value> {
    let mut payload: Value = serde_json::from_slice(raw).ok().filter(Value::is_object)?;
    if codex {
        if payload["hook_event_name"] == "SessionStart" { payload["startup_source"] = payload["source"].take(); }
        payload["source"] = json!("codex");
    }
    Some(payload)
}

/// A Codex session started from inside a Claude Code session is drawn as a drone under that session
/// (Claude Code passes CLAUDE_CODE_SESSION_ID to its child processes). None = nothing to send.
fn nest_under_claude(mut p: Value, parent: &str) -> Option<Value> {
    let event = match p["hook_event_name"].as_str()? {
        "SessionStart" | "UserPromptSubmit" => "SubagentStart",
        "Stop" | "SessionEnd" | "Interrupt" => "SubagentStop",
        e @ ("PreToolUse" | "PostToolUse" | "PermissionRequest") => e,
        _ => return None, // Codex's own sub-agents fold into this one drone
    };
    let id = p["session_id"].as_str()?.to_owned();
    p["hook_event_name"] = json!(event);
    p["agent_id"] = json!(format!("codex-{id}"));
    p["agent_type"] = json!("gpt:codex");
    p["session_id"] = json!(parent);
    p["source"] = json!("claude");
    for k in ["cwd", "transcript_path", "startup_source"] { p.as_object_mut()?.remove(k); }
    Some(p)
}

fn forward(codex: bool) -> Option<()> {
    let raw = read_stdin()?;
    if !codex { dbg("stdin read"); }
    let parent = std::env::var("CLAUDE_CODE_SESSION_ID").ok().filter(|_| codex).filter(|s| !s.is_empty());
    if let Some(parent) = parent {
        let payload = nest_under_claude(serde_json::from_slice(&raw).ok()?, &parent)?;
        let (addr, token) = endpoint()?;
        return post(addr, "/h", &token, payload.to_string().as_bytes()).ok();
    }
    let mut payload = parse_payload(&raw, codex)?;
    let (addr, token) = endpoint()?;
    if !codex { dbg("endpoint ok"); }
    if codex || payload["hook_event_name"] == "SessionStart" { capture(&mut payload); }
    #[cfg(windows)]
    if payload["hook_event_name"] == "UserPromptSubmit" {
        payload["typed_in"] = crate::focus::foreground_ref();
        if let Some(t) = crate::focus::foreground_tab() { payload["wt_tab"] = t; }
    }
    post(addr, "/h", &token, payload.to_string().as_bytes()).ok()
}

/// Exit code of the user's original statusLine command; 1 if its record is unreadable or it cannot be launched.
fn original_statusline(dir: &std::path::Path, raw: &[u8]) -> i32 {
    // uninstall renames the record to .old so wrappers already running still find it
    let read = || ["statusline-orig.json", "statusline-orig.json.old"].iter().find_map(|n| std::fs::read(dir.join(n)).ok());
    let Some(saved) = read().and_then(|b| serde_json::from_slice::<Value>(&b).ok()) else { return 1 };
    if saved["command"].is_null() { return 0; }
    run_original(&saved, raw).unwrap_or(1)
}

fn run_original(saved: &Value, raw: &[u8]) -> Option<i32> {
    use std::process::{Command, Stdio};
    let command = saved["command"].as_str()?;
    #[cfg(windows)]
    let mut shell = {
        use std::os::windows::process::CommandExt;
        let mut cmd = Command::new("cmd.exe");
        cmd.args(["/D", "/S", "/C"]).raw_arg(format!("\"{command}\"")).creation_flags(0x08000000); // CREATE_NO_WINDOW
        cmd
    };
    #[cfg(not(windows))]
    let mut shell = { let mut sh = Command::new("sh"); sh.args(["-c", command]); sh };
    // Inherited stdout streams verbatim, even while the command is still reading stdin.
    let mut child = shell.stdin(Stdio::piped()).spawn().ok()?;
    let _ = child.stdin.take()?.write_all(raw);
    child.wait().ok()?.code()
}

pub fn statusline() -> i32 {
    let mut raw = Vec::new();
    if std::io::stdin().read_to_end(&mut raw).is_err() { return 0; }
    let raw = std::sync::Arc::new(raw);
    let body = raw.clone();
    let start = std::time::Instant::now();
    let (tx, rx) = std::sync::mpsc::channel();
    let _ = std::thread::Builder::new().spawn(move || {
        if body.len() <= 1 << 20 && parse_payload(&body, false).is_some() {
            if let Some((addr, token)) = endpoint() { let _ = post(addr, "/statusline", &token, &body); }
        }
        let _ = tx.send(());
    });
    let code = original_statusline(&config::dir(), &raw);
    let _ = rx.recv_timeout(Duration::from_secs(1).saturating_sub(start.elapsed()));
    code
}

fn capture(payload: &mut Value) {
    let procs = sys::processes();
    let Some(parent) = procs.iter().find(|p| p.pid == std::process::id()) else { return };
    let chain = ancestry(&procs, parent.ppid);
    let (claude_pid, mut window_pid, mut hwnd) = pick(&chain, &sys::windows());
    // prefer the console's owner window, but only when it belongs to a process in our chain (the terminal)
    if let Some((h, pid)) = sys::console_owner().filter(|w| chain.iter().any(|p| p.pid == w.1)) { window_pid = Some(pid); hwnd = Some(h); }
    payload["widget"] = json!({
        "claude_pid": claude_pid, "claude_created_ms": claude_pid.and_then(facts::process_created_ms),
        "window_pid": window_pid, "hwnd": hwnd,
    });
}

pub fn run(codex: bool) {
    // a Codex worker launched from a Claude session is already drawn as a drone under that session
    if codex && std::env::var_os("CLAUDE_TASKBAR_QUIET").is_some() { return; }
    let ok = forward(codex).is_some();
    if !codex && !ok && std::env::var_os("CLAUDE_TASKBAR_DEBUG").is_some() { eprintln!("claude-taskbar --hook: not forwarded"); }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn p(pid: u32, ppid: u32, name: &str) -> Proc { Proc { pid, ppid, name: name.into() } }

    #[test] fn statusline_passes_exit_code_and_fails_closed() {
        let d = std::env::temp_dir().join(format!("ct-sl-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        assert_eq!(original_statusline(&d, b"{}"), 1, "missing record");
        std::fs::write(d.join("statusline-orig.json"), b"not json").unwrap();
        assert_eq!(original_statusline(&d, b"{}"), 1, "unreadable record");
        std::fs::write(d.join("statusline-orig.json"), json!({"command": "exit 37"}).to_string()).unwrap();
        assert_eq!(original_statusline(&d, b"{}"), 37);
        std::fs::rename(d.join("statusline-orig.json"), d.join("statusline-orig.json.old")).unwrap();
        assert_eq!(original_statusline(&d, b"{}"), 37, "falls back to .old");
        std::fs::write(d.join("statusline-orig.json.old"), json!({"command": 5}).to_string()).unwrap();
        assert_eq!(original_statusline(&d, b"{}"), 1, "bad command");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test] fn codex_inside_claude_becomes_a_drone_of_that_session() {
        use crate::{model::*, reducer::reduce};
        let mut st = State::default();
        fn send(st: &mut State, p: Value, now: u64) { if let Some(h) = Hook::parse(&p).unwrap() { reduce(st, Input::Hook(h), now); } }
        send(&mut st, json!({"hook_event_name":"SessionStart","session_id":"claude-1","source":"startup","cwd":"C:/p"}), 0);
        let codex = |event: &str| json!({"hook_event_name":event,"session_id":"cx-9","source":"startup","cwd":"C:/p","tool_name":"shell","tool_use_id":"a"});
        for (event, now) in [("SessionStart", 1), ("PreToolUse", 2)] { send(&mut st, nest_under_claude(codex(event), "claude-1").unwrap(), now); }
        assert_eq!(st.sessions.len(), 1, "no separate Codex robot");
        assert_eq!(st.sessions[0].subagents.iter().map(|a| (a.id.as_str(), a.agent_type.as_str())).collect::<Vec<_>>(), [("codex-cx-9", "gpt:codex")]);
        send(&mut st, nest_under_claude(codex("SessionEnd"), "claude-1").unwrap(), 3);
        assert!(st.sessions[0].subagents.is_empty());
        assert!(nest_under_claude(codex("SubagentStart"), "claude-1").is_none());
    }

    #[test] fn codex_compaction_preserves_active_turn() {
        use crate::{model::*, reducer::reduce};
        let mut st = State::default();
        let mut send = |event, source, now| {
            let raw = json!({"hook_event_name":event,"source":source,"session_id":"x","tool_name":"shell","tool_use_id":"a"});
            let payload = parse_payload(raw.to_string().as_bytes(), true).unwrap();
            let h = Hook::parse(&payload).unwrap().unwrap();
            reduce(&mut st, Input::Hook(h), now)
        };
        send("SessionStart", "startup", 0);
        send("UserPromptSubmit", "", 100);
        send("PreToolUse", "", 200);
        send("SessionStart", "compact", 300);
        let s = &st.sessions[0];
        assert_eq!((s.own, s.turn_started_ms, s.open_bash()), (AgentState::Running, Some(100), true));
        let stop = json!({"source":"codex","hook_event_name":"Stop","session_id":"x"});
        let fx = reduce(&mut st, Input::Hook(Hook::parse(&stop).unwrap().unwrap()), 12_100);
        assert!(fx.iter().any(|e| matches!(e, Effect::Notify(n) if n.kind == NotifyKind::Done && n.turn_ms == 12_000)));
    }

    #[test] fn codex_payload_overrides_startup_source() {
        let raw = br#"{"source":"startup","hook_event_name":"SessionStart","session_id":"x"}"#;
        for (flag, source) in [(true, Source::Codex), (false, Source::Claude)] {
            let payload = parse_payload(raw, flag).unwrap();
            assert_eq!(crate::model::Hook::parse(&payload).unwrap().unwrap().source, source);
        }
        assert!(parse_payload(b"[]", true).is_none());
        let chain = [p(8, 7, "cmd.exe"), p(7, 6, "Codex.exe"), p(6, 0, "terminal.exe")];
        assert_eq!(pick(&chain, &[(9, 6)]), (Some(7), Some(6), Some(9)));
    }

    #[test] fn ancestry_stops_at_explorer_and_caps_hops() {
        let procs = [p(1, 0, "System"), p(2, 1, "explorer.exe"), p(3, 2, "WindowsTerminal.exe"), p(4, 3, "pwsh.exe"), p(5, 4, "claude.exe"), p(6, 5, "hook.exe")];
        let names: Vec<_> = ancestry(&procs, 5).iter().map(|x| x.pid).collect();
        assert_eq!(names, [5, 4, 3]);
        let cyc = [p(1, 2, "a.exe"), p(2, 1, "b.exe")];
        assert_eq!(ancestry(&cyc, 1).len(), 12);
    }
    #[test] fn pick_prefers_claude_and_nearest_window() {
        let chain = [p(5, 4, "claude.exe"), p(4, 3, "pwsh.exe"), p(3, 2, "WindowsTerminal.exe")];
        let wins = [(900, 3), (901, 77)];
        assert_eq!(pick(&chain, &wins), (Some(5), Some(3), Some(900)));
        let chain = [p(9, 8, "cmd.exe")];
        assert_eq!(pick(&chain, &[]), (Some(9), None, None), "falls back to direct parent, no window");
    }
}

#[cfg(test)]
mod live {
    /// Manual check: SID=<session id> CWD=<current folder> cargo test --lib live -- --ignored --nocapture
    #[test] #[ignore]
    fn finds_window_for_session() {
        let (id, cwd) = (std::env::var("SID").unwrap_or_default(), std::env::var("CWD").unwrap_or_default());
        println!("sid={id} cwd={cwd} -> {:?}", super::find_window_for_session(&id, &cwd, super::Source::Claude));
    }
    #[test]
    fn folder_key_matches_claude_code_naming() {
        assert_eq!(super::folder_key(r"C:\Users\noahp\"), "c--users-noahp");
        assert_eq!(super::folder_key(r"C:\Users\noahp\my.proj"), "c--users-noahp-my-proj");
    }
}
