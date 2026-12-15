//! Pure state machine: reduce(State, Input) -> Effects. No I/O.
use crate::model::*;
use serde_json::Value;
use AgentState::*;
use HookName as H;

const STALE_MS: u64 = 120_000;
const STALE_BASH_MS: u64 = 600_000;
const DONE_HOLD_MS: u64 = 10_000;
const SUB_QUIET_MS: u64 = 5 * 60_000;
const GPT_MAX_QUIET_MS: u64 = 3 * 60 * 60_000;
const ADOPTED_STALE_MS: u64 = 30 * 60_000;
const SWEAT_FRESH_MS: u64 = 15 * 60_000;
const ENDED_MEMORY_MS: u64 = 60_000;
const MAX_DISMISSED: usize = 200;
pub const PERMISSION_GRACE_MS: u64 = 2_500;

pub fn category(tool: &str) -> AgentState {
    match tool {
        "Edit" | "Write" | "MultiEdit" | "NotebookEdit" | "apply_patch" | "edit" | "write" => Typing,
        "Grep" | "Glob" | "Read" | "LS" | "WebSearch" | "WebFetch" | "read" | "view" | "grep" | "glob" | "search" | "web_search" | "list" => Searching,
        "Bash" | "PowerShell" | "shell" | "exec_command" | "local_shell" | "unified_exec" => Running,
        _ => Thinking,
    }
}

pub fn target(input: &Option<Value>) -> Option<String> {
    let o = input.as_ref()?.as_object()?;
    for k in ["file_path", "command", "pattern", "url", "query", "description"] {
        if let Some(s) = o.get(k).and_then(Value::as_str) {
            return Some(if k == "command" { s.chars().take(80).collect() } else { s.to_owned() });
        }
    }
    None
}

fn project_of(cwd: &str) -> String {
    cwd.split(['\\', '/']).filter(|p| !p.is_empty()).next_back().unwrap_or("session").to_owned()
}

fn home_or_root(cwd: &str, homes: &[String]) -> bool {
    let dir = cwd.trim_end_matches(['\\', '/']);
    if dir.is_empty() || matches!(dir.as_bytes(), [drive, b':'] if drive.is_ascii_alphabetic()) { return true; }
    homes.iter().any(|home| {
        let home = home.trim_end_matches(['\\', '/']);
        if cfg!(windows) { dir.replace('\\', "/").to_lowercase() == home.replace('\\', "/").to_lowercase() }
        else { dir == home }
    })
}

fn fmt_dur(ms: u64) -> String {
    let s = ms / 1000;
    match (s / 3600, s / 60 % 60, s % 60) {
        (0, 0, s) => format!("{s}s"),
        (0, m, s) => format!("{m}m {s}s"),
        (h, m, _) => format!("{h}h {m}m"),
    }
}

struct Slot<'a> {
    state: &'a mut AgentState,
    tool: &'a mut Option<ToolView>,
    pending: &'a mut Option<Pending>,
}

/// The turn ended or a new one began: no subagent of it can still be waiting on a prompt.
fn clear_sub_prompts(s: &mut Session) {
    for a in &mut s.subagents { if a.pending.take().is_some() { a.state = activity(&a.tool); } }
}

/// how long a terminal must be in front before leaving it counts as having answered its prompt
const SEEN_MS: u64 = 1_000;

fn activity(tool: &Option<ToolView>) -> AgentState {
    tool.as_ref().map_or(Thinking, |t| category(&t.name))
}

fn pending_matches(p: &Pending, h: &Hook) -> bool {
    if p.needs_input && h.source != Source::Codex { return true; }
    let Some(pn) = &p.tool_name else { return true };
    if let (Some(a), Some(b)) = (&p.tool_use_id, &h.tool_use_id) { return a == b; }
    if h.tool_name.as_ref() != Some(pn) { return false; }
    let (Some(a), Some(b)) = (&p.input, &h.tool_input) else { return true };
    // Codex includes approval text only on the request. Compare the full command, not its display target.
    a == b || (h.source == Source::Codex && a["command"].is_string() && a["command"] == b["command"])
}

/// Tool/permission/notification rules shared by a session's own agent and its subagents.
fn agent_event(h: &Hook, slot: Slot, open: &mut Vec<OpenTool>, now: u64) -> Option<NotifyKind> {
    match h.event {
        H::PreToolUse => {
            let name = h.tool_name.clone().unwrap_or_default();
            let question = h.source == Source::Codex && name == "request_user_input";
            if question && slot.pending.as_ref().is_some_and(|p| p.needs_input && pending_matches(p, h)) { return None; }
            let cat = category(&name);
            let tool = ToolView { name, target: target(&h.tool_input) };
            if h.tool_use_id.is_some() { open.retain(|t| t.id != h.tool_use_id); }
            open.push(OpenTool { id: h.tool_use_id.clone(), bash: cat == Running, tool: tool.clone() });
            *slot.tool = Some(tool);
            if question {
                *slot.pending = Some(Pending { tool_name: h.tool_name.clone(), tool_use_id: h.tool_use_id.clone(),
                    input: h.tool_input.clone(), notified: true, needs_input: true, since_ms: now, due_ms: None });
                *slot.state = NeedsPermission;
                return Some(NotifyKind::NeedsInput);
            }
            if slot.pending.as_ref().is_none_or(|p| p.due_ms.is_some()) { *slot.state = cat; }
            None
        }
        H::PermissionRequest => {
            let new = Pending { tool_name: h.tool_name.clone(), tool_use_id: h.tool_use_id.clone(),
                input: h.tool_input.clone(), notified: true, needs_input: false, since_ms: now, due_ms: None };
            match slot.pending {
                Some(p) if p.tool_name.is_none() && !p.needs_input => { *p = new; None } // fills a Notification-made stub
                Some(p) if p.tool_name == new.tool_name && p.input == new.input => None,
                // Claude's auto-mode classifier can resolve a first request without user input.
                None if h.source == Source::Claude => { *slot.pending = Some(Pending { due_ms: Some(now + PERMISSION_GRACE_MS), ..new }); None }
                _ => { *slot.pending = Some(new); *slot.state = NeedsPermission; Some(NotifyKind::Permission) }
            }
        }
        H::PostToolUse | H::PostToolUseFailure | H::PermissionDenied => {
            let closed = h.tool_use_id.as_ref().and_then(|id| open.iter().position(|t| t.id.as_ref() == Some(id))).or_else(|| {
                let value = target(&h.tool_input);
                open.iter().position(|t| (h.tool_use_id.is_none() || t.id.is_none())
                    && h.tool_name.as_ref() == Some(&t.tool.name) && (value.is_none() || value == t.tool.target))
            });
            if let Some(i) = closed { open.remove(i); }
            *slot.tool = open.last().map(|t| t.tool.clone());
            if slot.pending.as_ref().is_some_and(|p| pending_matches(p, h)) { *slot.pending = None; }
            if slot.pending.as_ref().is_none_or(|p| p.due_ms.is_some()) { *slot.state = activity(slot.tool); }
            None
        }
        H::Notification => {
            let blank = || Pending { tool_name: None, tool_use_id: None, input: None, notified: true, needs_input: false, since_ms: now, due_ms: None };
            match h.notification_type.as_deref() {
                Some("permission_prompt") if slot.pending.is_none() => {
                    *slot.pending = Some(blank());
                    *slot.state = NeedsPermission;
                    Some(NotifyKind::Permission)
                }
                Some("elicitation_dialog" | "agent_needs_input") => {
                    let p = slot.pending.get_or_insert_with(blank);
                    let first = !p.needs_input;
                    p.needs_input = true;
                    *slot.state = NeedsPermission;
                    first.then_some(NotifyKind::NeedsInput)
                }
                _ => None,
            }
        }
        _ => None,
    }
}

/// An adopted session (the widget restarted under it) gets its saved window back, but only while the saved
/// process is still the same one: a reused pid must not hand out someone else's window.
fn restore_window(saved: &mut Vec<SavedWindow>, s: &mut Session) {
    let Some(i) = saved.iter().position(|w| w.session_id == s.id) else { return };
    let w = saved.remove(i);
    if s.pid.is_some_and(|pid| pid != w.claude_pid) || s.created_ms.is_some_and(|t| t != w.claude_created_ms) { return; }
    if !crate::winstore::still_valid(&w) { return; }
    s.pid = Some(w.claude_pid); s.created_ms = Some(w.claude_created_ms);
    s.window = Some(WindowRef { pid: w.window_pid, hwnd: w.hwnd });
}

fn command_failed(r: &Option<Value>) -> bool {
    let Some(o) = r.as_ref().and_then(Value::as_object) else { return false };
    o.get("exit_code").and_then(Value::as_i64).is_some_and(|code| code != 0)
        || o.get("is_error").and_then(Value::as_bool) == Some(true) || o.get("success").and_then(Value::as_bool) == Some(false)
        || o.get("interrupted").and_then(Value::as_bool) == Some(true) || o.get("error").is_some_and(|e| !e.is_null())
}

/// Whole-word phrase match on a lowercased, whitespace-collapsed command (like \\bgit\\s+push\\b).
fn has_phrase(cmd: &str, phrase: &str) -> bool {
    let word = |c: char| c.is_alphanumeric() || c == '_';
    cmd.match_indices(phrase).any(|(i, m)| {
        !cmd[..i].chars().next_back().is_some_and(word) && !cmd[i + m.len()..].chars().next().is_some_and(word)
    })
}

/// push beats commit beats tests when a chained command contains several.
pub fn reaction_kind(command: &str) -> Option<ReactionKind> {
    let c = command.to_lowercase().split_whitespace().collect::<Vec<_>>().join(" ");
    let any = |ps: &[&str]| ps.iter().any(|p| has_phrase(&c, p));
    if any(&["git push"]) { Some(ReactionKind::Push) }
    else if any(&["git commit"]) { Some(ReactionKind::Commit) }
    else if any(&["cargo test", "npm test", "npm run test", "pnpm test", "yarn test", "npx vitest", "npx jest", "vitest", "jest",
        "pytest", "go test", "dotnet test", "mvn test", "gradle test"]) { Some(ReactionKind::Tests) }
    else { None }
}

fn new_session(h: &Hook, now: u64, st: &State) -> Session {
    let adopted = h.event != H::SessionStart;
    let cwd = h.cwd.clone().unwrap_or_default();
    let unplaced = home_or_root(&cwd, &st.home_dirs).then(|| st.sessions.iter().filter_map(|s| s.unplaced).max().unwrap_or(0) + 1);
    Session { source: h.source, id: h.session_id.clone(), project: project_of(&cwd), unplaced, cwd, own: Asleep, pid: None,
        created_ms: None, window: None, adopted, started_ms: now, turn_started_ms: None,
        last_event_ms: now, transcript_path: None, tool: None, open_tools: vec![], pending: None,
        statusline_context_pct: None, model: None,
        subagents: vec![], done_at_ms: None, error_at_ms: None, metrics: None, unseen_done: false, reaction: None, spawn_queue: vec![] }
}

fn notify_for(s: &Session, kind: NotifyKind, sub_idx: Option<usize>, sounds: bool) -> Notify {
    let pending = match sub_idx { Some(i) => s.subagents[i].pending.as_ref(), None => s.pending.as_ref() };
    let agent = if s.source == Source::Codex { "Codex" } else { "Claude" };
    let body = match kind {
        NotifyKind::Permission => match pending.and_then(|p| p.tool_name.as_ref().map(|n| (n, target(&p.input)))) {
            Some((n, Some(t))) => format!("{agent} wants to run: {n} {t}"),
            Some((n, None)) => format!("{agent} wants to run: {n}"),
            None => format!("{agent} needs your permission"),
        },
        NotifyKind::NeedsInput => format!("{agent} has a question"),
        _ => String::new(),
    };
    Notify { kind, session_id: s.id.clone(), title: format!("{} needs you", s.project), body,
        turn_ms: 0, subagent: sub_idx.is_some(), toast: true, sounds, hwnd: s.window.map(|w| w.hwnd) }
}

/// A session we never saw start is only adopted by events that show it is alive and mid-work.
fn adopts(h: &Hook) -> bool {
    match h.event {
        H::UserPromptSubmit | H::PreToolUse | H::PostToolUse | H::PostToolUseFailure | H::PermissionRequest
        | H::PermissionDenied | H::SubagentStart => true,
        H::Notification => matches!(h.notification_type.as_deref(), Some("permission_prompt" | "elicitation_dialog" | "agent_needs_input")),
        _ => false,
    }
}

// External GPT jobs emit only start/stop, with no Claude spawn call or heartbeat.
fn gpt_job(source: Source, ty: &str) -> bool {
    source == Source::Claude && ty.starts_with("gpt")
}

fn start_subagent(s: &mut Session, id: &str, ty: String, now: u64) {
    let q = &mut s.spawn_queue;
    let (label, model) = if gpt_job(s.source, &ty) {
        (None, None)
    } else if q.is_empty() {
        (None, s.model.clone())
    } else {
        let i = q.iter().position(|(t, _, _)| *t == ty).unwrap_or(0);
        let (_, desc, model) = q.remove(i);
        ((!desc.is_empty()).then_some(desc), model.or_else(|| s.model.clone()))
    };
    s.subagents.push(Subagent { id: id.to_owned(), agent_type: ty, state: Thinking, tool: None,
        open_tools: vec![], started_ms: now, last_event_ms: now, pending: None, label, model });
}

fn hook(st: &mut State, h: Hook, now: u64) -> Vec<Effect> {
    st.ended.retain(|(_, t)| now.saturating_sub(*t) < ENDED_MEMORY_MS);
    if matches!(h.event, H::SessionEnd | H::UserPromptSubmit) || (h.event == H::SessionStart && h.startup_or_resume) {
        st.dismissed.retain(|id| *id != h.session_id);
    } else if st.dismissed.contains(&h.session_id) {
        return vec![];
    }
    if h.event == H::SessionEnd {
        let n = st.sessions.len();
        st.sessions.retain(|s| s.id != h.session_id);
        st.ended.push((h.session_id.clone(), now));
        st.saved.retain(|w| w.session_id != h.session_id);
        return if st.sessions.len() != n { vec![Effect::Changed] } else { vec![] };
    }
    if h.event == H::SessionStart {
        st.ended.retain(|(id, _)| *id != h.session_id);
    } else if st.ended.iter().any(|(id, _)| *id == h.session_id) {
        return vec![]; // late event from a session that already ended
    }
    let sounds = true; // final value is applied by gate() in reduce()
    let idx = match st.sessions.iter().position(|s| s.id == h.session_id) {
        Some(i) => i,
        None if h.event != H::SessionStart && !adopts(&h) => return vec![],
        None => { st.sessions.push(new_session(&h, now, st)); st.sessions.len() - 1 }
    };
    let fg = st.foreground;
    let s = &mut st.sessions[idx];
    let compact = h.source == Source::Codex && h.compact;
    if h.event == H::SessionStart && !compact {
        s.pid = None; s.created_ms = None; s.window = None;
    }
    if h.event == H::SessionStart || h.source == Source::Codex {
        if let Some(w) = &h.widget {
            if s.pid.is_none() { s.pid = w.claude_pid; }
            if s.pid == w.claude_pid && (s.created_ms.is_none() || s.created_ms == w.claude_created_ms) {
                s.created_ms = w.claude_created_ms;
                s.window = s.window.or_else(|| w.window_pid.zip(w.hwnd).map(|(pid, hwnd)| WindowRef { pid, hwnd }));
            }
        }
    }
    if s.adopted && s.window.is_none() && h.event != H::SessionStart { restore_window(&mut st.saved, s); }
    // One terminal process can own several windows; startup can only guess which. Typing a prompt settles it.
    // After the restore above, so a stale saved guess can't overwrite it.
    if let Some(t) = h.typed_in.filter(|t| h.event == H::UserPromptSubmit && t.hwnd != 0 && s.window.is_none_or(|w| w.pid == t.pid)) { s.window = Some(t); }
    s.source = h.source;
    s.last_event_ms = now;
    // Codex children share the root session_id but can have their own cwd and transcript.
    if h.source != Source::Codex || h.agent_id.is_none() {
        if let Some(c) = h.cwd.as_ref().filter(|c| !c.is_empty() && **c != s.cwd) {
            if s.unplaced.is_some() {
                s.project = project_of(c);
                if !home_or_root(c, &st.home_dirs) { s.unplaced = None; }
            }
            s.cwd.clone_from(c);
        }
        if h.transcript_path.is_some() { s.transcript_path = h.transcript_path.clone(); }
    }
    let mut fx = vec![Effect::Changed];

    // a successful shell command: PostToolUse only (failures arrive as PostToolUseFailure), and not when the payload flags an error
    if h.event == H::PostToolUse && h.tool_name.as_deref().map(category) == Some(Running) && !command_failed(&h.tool_response) {
        let cmd = h.tool_input.as_ref().and_then(|i| i["command"].as_str()).unwrap_or_default();
        if let Some(kind) = reaction_kind(cmd) { s.reaction = Some(Reaction { kind, at_ms: now }); }
    }

    if h.event == H::PreToolUse && h.agent_id.is_none() && matches!(h.tool_name.as_deref(), Some("Agent" | "Task")) {
        let i = h.tool_input.as_ref();
        let get = |k| i.and_then(|v| v[k].as_str()).unwrap_or_default().trim().to_owned();
        let model = get("model");
        if s.spawn_queue.len() >= 16 { s.spawn_queue.remove(0); }
        s.spawn_queue.push((get("subagent_type"), get("description"), (!model.is_empty()).then_some(model)));
    }

    match h.event {
        H::SessionStart if compact => {}
        H::SessionStart => {
            s.own = Asleep; s.adopted = false; s.turn_started_ms = None; s.tool = None;
            s.subagents.clear(); s.spawn_queue.clear(); s.pending = None; s.open_tools.clear();
            s.done_at_ms = None; s.error_at_ms = None;
        }
        H::UserPromptSubmit => {
            s.own = Thinking; s.turn_started_ms = Some(now); s.pending = None; s.tool = None;
            clear_sub_prompts(s);
            s.open_tools.clear(); s.done_at_ms = None; s.error_at_ms = None; s.unseen_done = false;
        }
        H::SubagentStart => if let Some(id) = &h.agent_id {
            if !s.subagents.iter().any(|a| &a.id == id) {
                start_subagent(s, id, h.agent_type.clone().unwrap_or_default(), now);
            }
        },
        H::SubagentStop => if let Some(id) = &h.agent_id { s.subagents.retain(|a| &a.id != id); },
        H::Stop | H::Interrupt => {
            s.pending = None; s.open_tools.clear(); s.tool = None;
            clear_sub_prompts(s);
            if h.event == H::Interrupt {
                s.own = Asleep; s.turn_started_ms = None; s.done_at_ms = None; s.error_at_ms = None;
                s.unseen_done = false; s.reaction = None;
            } else if h.background_busy { s.own = Thinking; } else {
                s.own = Done; s.done_at_ms = Some(now);
                // finishing while its window is already in front is not news
                s.unseen_done = !s.window.is_some_and(|w| w.hwnd == fg);
                let turn_ms = now.saturating_sub(s.turn_started_ms.unwrap_or(now));
                fx.push(Effect::Notify(Notify { kind: NotifyKind::Done, session_id: s.id.clone(),
                    title: format!("{} finished", s.project), body: format!("Took {}", fmt_dur(turn_ms)),
                    turn_ms, subagent: false, toast: true, sounds, hwnd: s.window.map(|w| w.hwnd) }));
            }
        }
        H::StopFailure => { s.own = Error; s.error_at_ms = Some(now); }
        H::Notification if h.notification_type.as_deref() == Some("idle_prompt") => {
            if s.own != NeedsPermission { s.own = Asleep; }
        }
        H::SessionEnd => unreachable!(),
        // tool / permission / notification events: own agent or a subagent
        _ => {
            let kind = match &h.agent_id {
                None => agent_event(&h, Slot { state: &mut s.own, tool: &mut s.tool, pending: &mut s.pending }, &mut s.open_tools, now)
                    .map(|k| (k, None)),
                Some(id) => {
                    let mut i = s.subagents.iter().position(|a| &a.id == id);
                    // shortcut: events of an unknown subagent only create it when they are activity, so amber is never missed
                    if i.is_none() && matches!(h.event, H::PreToolUse | H::PermissionRequest) {
                        start_subagent(s, id, h.agent_type.clone().unwrap_or_default(), now);
                        i = Some(s.subagents.len() - 1);
                    }
                    i.and_then(|i| {
                        let a = &mut s.subagents[i];
                        a.last_event_ms = now;
                        agent_event(&h, Slot { state: &mut a.state, tool: &mut a.tool, pending: &mut a.pending }, &mut a.open_tools, now)
                            .map(|k| (k, Some(i)))
                    })
                }
            };
            if let Some((k, sub)) = kind { fx.push(Effect::Notify(notify_for(s, k, sub, sounds))); }
        }
    }
    fx
}

fn tick(st: &mut State, f: Facts, now: u64) -> Vec<Effect> {
    let n0 = st.sessions.len();
    // A resumed session can reuse the id while the previous process's probe is in flight.
    let facts = |s: &Session| f.sessions.get(&s.id).filter(|x| (x.pid, x.created_ms) == (s.pid, s.created_ms));
    st.sessions.retain(|s| facts(s).and_then(|x| x.pid_alive) != Some(false));
    let mut changed = st.sessions.len() != n0;
    for s in &mut st.sessions {
        let probe = facts(s);
        let mtime = probe.and_then(|x| x.transcript_mtime_ms).unwrap_or(0);
        if let Some(m) = probe.and_then(|x| x.metrics) {
            if s.metrics != Some(m) { s.metrics = Some(m); changed = true; }
        }
        if matches!(s.own, Done | Error)
            && now.saturating_sub(s.done_at_ms.or(s.error_at_ms).unwrap_or(now)) > DONE_HOLD_MS {
            s.own = Asleep; s.done_at_ms = None; s.error_at_ms = None; changed = true;
        }
        // Esc / "No" on a prompt: no hook fires, but the transcript gets an interrupt marker after the prompt appeared
        let interrupted = probe.and_then(|x| x.interrupted_at_ms);
        if let (Some(p), Some(t)) = (&s.pending, interrupted) {
            if s.own == NeedsPermission && t > p.since_ms {
                s.pending = None; s.own = Asleep; s.tool = None; s.open_tools.clear(); changed = true;
            }
        }
        let limit = if s.open_bash() { STALE_BASH_MS } else { STALE_MS };
        if s.own.is_working() && now.saturating_sub(s.last_event_ms.max(mtime)) > limit { s.own = Stale; changed = true; }
        if s.own == Stale && mtime > s.last_event_ms && now.saturating_sub(mtime) <= limit {
            s.own = activity(&s.tool); changed = true;
        }
        let n = s.subagents.len();
        s.subagents.retain_mut(|a| {
            let quiet = now.saturating_sub(a.last_event_ms);
            // a lost SubagentStop must not leave a gpt job on the row for as long as the session lives
            if gpt_job(s.source, &a.agent_type) { return quiet <= GPT_MAX_QUIET_MS; }
            let limit = if a.open_tools.iter().any(|t| t.bash) { STALE_BASH_MS } else { STALE_MS };
            if a.state.is_working() && quiet > limit { a.state = Stale; changed = true; }
            s.own.is_working() || quiet <= SUB_QUIET_MS
        });
        changed |= s.subagents.len() != n;
    }
    let n1 = st.sessions.len();
    st.sessions.retain(|s| !(s.adopted && s.pid.is_none() && s.own == Stale
        && now.saturating_sub(s.last_event_ms) > ADOPTED_STALE_MS
        && !s.subagents.iter().any(|a| gpt_job(s.source, &a.agent_type))));
    changed |= st.sessions.len() != n1;
    if changed { vec![Effect::Changed] } else { vec![] }
}

fn fmt_mins(ms: u64) -> String {
    let m = ms.div_ceil(60_000);
    if m >= 60 { format!("{}h {}m", m / 60, m % 60) } else { format!("{m} min") }
}

fn reset_due(alert: UsageAlert, sample: Option<UsageWindow>, now: u64) -> bool {
    let Some(end) = alert.resets_at_ms else { return false };
    alert.warned && (now >= end || sample.is_some_and(|w| {
        w.pct <= 5 && w.resets_at_ms.is_some_and(|next| next > end)
    }))
}

fn usage_alerts(st: &mut State, source: Source, sample: Option<UsageWindow>, now: u64, fx: &mut Vec<Effect>) {
    let (alert, provider) = match source {
        Source::Claude => (&mut st.usage_alert, "Claude"),
        Source::Codex => (&mut st.codex_alert, "Codex"),
    };
    let mk = |kind, title: &str, body: String| Effect::Notify(Notify { kind, session_id: String::new(), title: title.into(), body,
        turn_ms: 0, subagent: false, toast: true, sounds: true, hwnd: None });
    if reset_due(*alert, sample, now) {
        *alert = UsageAlert::default();
        fx.push(mk(NotifyKind::UsageReset, &format!("{provider} 5-hour limit reset"), "You're back to 0%.".into()));
    }
    let Some(w) = sample else { return };
    // Expired or replayed samples must never arm a reset, including on startup.
    if let Some(end) = w.resets_at_ms {
        if end <= now || alert.resets_at_ms.is_some_and(|last| end < last) { return; }
        alert.resets_at_ms = Some(end);
    }
    if alert.warned || w.precise < st.prefs.usage_warn_pct.clamp(50, 95) as f64 { return; }
    alert.warned = true;
    if source == Source::Claude {
        let tail = match (st.usage.five_hour_full_at_ms, w.resets_at_ms) {
            (Some(t), _) => format!("At this pace it fills in {}", fmt_mins(t.saturating_sub(now))),
            (None, Some(r)) => format!("Resets in {}", fmt_mins(r.saturating_sub(now))),
            _ => String::new(),
        };
        fx.push(mk(NotifyKind::UsageWarn, &format!("5-hour limit at {}%", w.pct), tail));
    }
}

/// Earliest moment a hidden permission request becomes visible; the core loop wakes then.
pub fn next_deadline(st: &State) -> Option<u64> {
    st.sessions.iter().flat_map(|s| s.pending.iter().chain(s.subagents.iter().filter_map(|a| a.pending.as_ref())))
        .filter_map(|p| p.due_ms).min()
}

/// Hidden permission requests still unresolved after the grace period turn amber and notify, once.
fn promote(st: &mut State, now: u64, fx: &mut Vec<Effect>) {
    let sounds = true;
    for s in &mut st.sessions {
        let due = |p: &Option<Pending>| p.as_ref().is_some_and(|p| p.due_ms.is_some_and(|d| d <= now));
        if due(&s.pending) {
            s.pending.as_mut().unwrap().due_ms = None;
            s.own = NeedsPermission;
            fx.push(Effect::Changed);
            fx.push(Effect::Notify(notify_for(s, NotifyKind::Permission, None, sounds)));
        }
        for i in 0..s.subagents.len() {
            if due(&s.subagents[i].pending) {
                s.subagents[i].pending.as_mut().unwrap().due_ms = None;
                s.subagents[i].state = NeedsPermission;
                fx.push(Effect::Changed);
                fx.push(Effect::Notify(notify_for(s, NotifyKind::Permission, Some(i), sounds)));
            }
        }
    }
}

pub fn reduce(state: &mut State, input: Input, now_ms: u64) -> Vec<Effect> {
    let mut fx = reduce_input(state, input, now_ms);
    promote(state, now_ms, &mut fx);
    gate(&state.prefs, fx)
}

/// Applies the Prefs to every notification: final `toast` and `sounds`, dropped when neither is wanted.
fn gate(p: &Prefs, fx: Vec<Effect>) -> Vec<Effect> {
    fx.into_iter().filter_map(|e| match e {
        Effect::Notify(mut n) => {
            let (toast, sounds) = match n.kind {
                NotifyKind::Permission | NotifyKind::NeedsInput => (p.toast_permission, p.sounds_permission),
                NotifyKind::Done => (p.toast_done, p.sounds_done),
                NotifyKind::UsageWarn | NotifyKind::UsageReset => (p.toast_usage, p.toast_usage),
            };
            (toast || sounds).then(|| { n.toast = toast; n.sounds = sounds; Effect::Notify(n) })
        }
        e => Some(e),
    }).collect()
}

fn reduce_input(state: &mut State, input: Input, now_ms: u64) -> Vec<Effect> {
    match input {
        Input::Hook(h) => hook(state, h, now_ms),
        Input::Dismiss(id) => {
            let Some(i) = state.sessions.iter().position(|s| s.id == id) else { return vec![] };
            state.sessions.remove(i);
            if state.dismissed.len() >= MAX_DISMISSED { state.dismissed.remove(0); }
            state.dismissed.push(id);
            vec![Effect::Changed]
        }
        Input::Tick(f) => {
            let mut fx = tick(state, f, now_ms);
            for source in [Source::Claude, Source::Codex] {
                usage_alerts(state, source, None, now_ms, &mut fx);
            }
            fx
        }
        Input::StatusLine(v) => {
            let mut changed = false;
            if let Some(s) = state.sessions.iter_mut().find(|s| s.source == Source::Claude && v["session_id"] == s.id) {
                if let Some(pct) = v["context_window"]["used_percentage"].as_f64() {
                    let pct = Some(pct.round().clamp(0.0, 100.0) as u8);
                    changed = s.statusline_context_pct != pct;
                    s.statusline_context_pct = pct;
                }
                let model = &v["model"];
                if let Some(name) = model["id"].as_str().or(model["display_name"].as_str()).or(model.as_str()) {
                    s.model = Some(name.to_owned());
                    // The first status line can arrive after a child starts.
                    for a in &mut s.subagents {
                        if a.model.is_none() && !gpt_job(s.source, &a.agent_type) {
                            a.model = s.model.clone();
                            changed = true;
                        }
                    }
                }
            }
            if let Some(u) = crate::usage::statusline_view(&state.usage, &v, now_ms) {
                return reduce_input(state, Input::UsageChanged(u), now_ms);
            }
            if changed { vec![Effect::Changed] } else { vec![] }
        }
        Input::CodexUsageChanged(u) => {
            state.codex_usage = u;
            let mut fx = vec![Effect::Changed];
            usage_alerts(state, Source::Codex, u.and_then(|v| v.five_hour), now_ms, &mut fx);
            fx
        }
        Input::UsageChanged(mut u) => {
            // The poller's private history can predate the last successful statusline sample.
            if u.status != UsageStatus::Ok && u.fetched_at_ms < state.usage.fetched_at_ms {
                u = UsageView { status: UsageStatus::Stale, reason: u.reason, next_poll_at_ms: u.next_poll_at_ms, ..state.usage.clone() };
            }
            let mut fx = vec![Effect::Changed];
            let fresh = u.fetched_at_ms.is_some_and(|t| now_ms.saturating_sub(t) < SWEAT_FRESH_MS);
            let top = [u.five_hour, u.seven_day].into_iter().flatten().map(|w| w.precise).fold(0.0, f64::max);
            if !fresh || top < 80.0 { state.sweat = false; } else if top >= 85.0 { state.sweat = true; }
            state.usage = u;
            usage_alerts(state, Source::Claude, state.usage.five_hour, now_ms, &mut fx);
            fx
        }
        Input::Prefs(p) => { state.prefs = Prefs { usage_warn_pct: p.usage_warn_pct.clamp(50, 95), ..p }; vec![Effect::Changed] }
        Input::Sounds(b) => { state.prefs.sounds_permission = b; state.prefs.sounds_done = b; vec![Effect::Changed] }
        Input::Foreground(hwnd) => {
            let (left, since) = (state.foreground, state.foreground_since);
            state.foreground = hwnd;
            state.foreground_since = now_ms;
            let mut cleared = false;
            // No hook reports an approved prompt until its tool finishes, so leaving the terminal after a visit
            // counts as answered. shortcut: Windows Terminal tabs share one window, so a prompt in another tab
            // clears too; only when it is the window's only prompt. Upgrade: check the selected tab.
            if left != hwnd && left != 0 && now_ms >= since + SEEN_MS {
                let asked = |p: &Option<Pending>| p.as_ref().is_some_and(|p| p.due_ms.is_none() && p.since_ms + SEEN_MS <= now_ms);
                let mut hit = state.sessions.iter_mut().filter(|s| s.window.is_some_and(|w| w.hwnd == left)
                    && (asked(&s.pending) || s.subagents.iter().any(|a| asked(&a.pending)))).collect::<Vec<_>>();
                if let [s] = hit.as_mut_slice() {
                    if asked(&s.pending) { s.pending = None; s.own = activity(&s.tool); }
                    for a in s.subagents.iter_mut().filter(|a| asked(&a.pending)) { a.pending = None; a.state = activity(&a.tool); }
                    cleared = true;
                }
            }
            for s in state.sessions.iter_mut().filter(|s| s.unseen_done && s.window.is_some_and(|w| w.hwnd == hwnd)) {
                s.unseen_done = false;
                cleared = true;
            }
            if cleared { vec![Effect::Changed] } else { vec![] }
        }
        Input::Refresh => vec![Effect::Changed],
    }
}

fn rank(s: AgentState) -> u8 {
    match s { NeedsPermission => 6, Error => 5, Typing | Searching | Running => 4, Thinking => 3, Done => 2, Asleep => 1, Stale => 0 }
}

fn session_view(s: &Session) -> SessionView {
    // (rank, is_own, last_event): own tool wins ties, else the most recent event
    let best = std::iter::once((s.own, true, s.last_event_ms))
        .chain(s.subagents.iter().map(|a| (a.state, false, a.last_event_ms)))
        .max_by_key(|&(st, own, last)| (rank(st), own, last))
        .map(|x| x.0).unwrap_or(s.own);
    let shown = |p: &&Pending| p.due_ms.is_none();
    let pend = s.pending.as_ref().filter(shown).or_else(|| s.subagents.iter().find_map(|a| a.pending.as_ref().filter(shown)));
    SessionView {
        source: s.source, id: s.id.clone(), cwd: s.cwd.clone(), state: best, own_state: s.own,
        // The card looks up icons by label. A slash cannot occur in a project basename.
        project: match s.unplaced { Some(n) => format!("#{n} / {}", s.project), None => s.project.clone() },
        child_needs_you: s.subagents.iter().any(|a| a.state == NeedsPermission),
        needs_input: pend.is_some_and(|p| p.needs_input),
        tool: s.tool.clone(),
        pending: pend.map(|p| PendingView { tool_name: p.tool_name.clone(), target: target(&p.input) }),
        started_at_ms: s.started_ms, turn_started_at_ms: s.turn_started_ms, last_event_at_ms: s.last_event_ms,
        adopted: s.adopted, can_focus: s.window.is_some(), context_pct: s.statusline_context_pct.or_else(|| s.metrics.and_then(|m| m.context_pct)),
        unseen_done: s.unseen_done, reaction: s.reaction,
        waiting_since_ms: (best == NeedsPermission).then(|| {
            s.pending.iter().chain(s.subagents.iter().filter_map(|a| a.pending.as_ref())).filter(|p| p.due_ms.is_none()).map(|p| p.since_ms).min()
        }).flatten(),
        burn_share: None, burn_hot: false, cache_hit_pct: s.metrics.and_then(|m| m.cache_hit_pct),
        subagents: s.subagents.iter().map(|a| SubagentView { id: a.id.clone(), kind: a.agent_type.clone(),
            state: a.state, tool: a.tool.clone(), started_at_ms: a.started_ms, label: a.label.clone(), model: a.model.clone() }).collect(),
    }
}

/// burnShare for every session, burnHot for the single top one (share >= 0.5 with at least two sessions burning).
fn apply_burn(views: &mut [SessionView], sessions: &[Session]) {
    let tokens: Vec<u64> = sessions.iter().map(|s| s.metrics.map_or(0, |m| m.burn_tokens)).collect();
    let total: u64 = tokens.iter().sum();
    if total == 0 { return; }
    for (v, t) in views.iter_mut().zip(&tokens) { v.burn_share = Some(*t as f64 / total as f64); }
    let top = tokens.iter().copied().max().unwrap_or(0);
    let active = tokens.iter().filter(|t| **t > 0).count();
    if active >= 2 && top as f64 / total as f64 >= 0.5 && tokens.iter().filter(|t| **t == top).count() == 1 {
        if let Some(i) = tokens.iter().position(|t| *t == top) { views[i].burn_hot = true; }
    }
}

/// `seq` is stamped by the core loop.
pub fn snapshot(state: &State, now_ms: u64, env: &SnapshotEnv) -> Snapshot {
    let mut sessions: Vec<SessionView> = state.sessions.iter().map(session_view).collect();
    apply_burn(&mut sessions, &state.sessions);
    let mut usage = state.usage.clone();
    usage.age_ms = usage.fetched_at_ms.map(|t| now_ms.saturating_sub(t));
    if usage.five_hour.as_mut().is_some_and(|w| w.expire(now_ms)) { usage.five_hour_full_at_ms = None; }
    if let Some(w) = usage.seven_day.as_mut() { w.expire(now_ms); }
    Snapshot { v: 1, seq: 0, sessions,
        codex_usage: state.codex_usage.map(|mut u| {
            for w in [&mut u.five_hour, &mut u.seven_day].into_iter().flatten() { w.expire(now_ms); }
            u.at(now_ms)
        }),
        usage, sweat: state.sweat, sounds: state.prefs.sounds_permission || state.prefs.sounds_done, theme: env.theme,
        visible: env.visible, budget_px: env.budget_px, dpr: env.dpr, dock: env.dock }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn ev(st: &mut State, v: Value, now: u64) -> Vec<Effect> {
        let h = Hook::parse(&v).unwrap().expect("known event");
        reduce(st, Input::Hook(h), now)
    }
    /// a PermissionRequest followed by the end of the grace period
    fn evp(st: &mut State, v: Value, now: u64) -> Vec<Effect> {
        let mut fx = ev(st, v, now);
        fx.extend(reduce(st, Input::Refresh, now + PERMISSION_GRACE_MS));
        fx
    }
    fn sess<'a>(st: &'a State, id: &str) -> &'a Session { st.sessions.iter().find(|s| s.id == id).unwrap() }
    fn notifies(fx: &[Effect]) -> Vec<&Notify> {
        fx.iter().filter_map(|e| if let Effect::Notify(n) = e { Some(n) } else { None }).collect()
    }
    #[test]
    fn home_session_fixes_its_project_at_the_first_real_folder() {
        let mut st = State { home_dirs: vec!["C:/Users/noahp".into()], ..State::default() };
        let home = if cfg!(windows) { "c:\\USERS\\Noahp\\" } else { "C:/Users/noahp/" };
        ev(&mut st, json!({"hook_event_name":"SessionStart","session_id":"s1","cwd":home}), 1);
        for cwd in ["C:/p/api-server", home, "C:/p/api-server/ui"] {
            ev(&mut st, json!({"hook_event_name":"PreToolUse","session_id":"s1","tool_name":"Bash","cwd":cwd}), 2);
            assert_eq!(sess(&st, "s1").project, "api-server");
            assert_eq!(session_view(sess(&st, "s1")).project, "api-server");
        }
    }
    #[test]
    fn home_and_drive_root_stay_unplaced_until_a_project_arrives() {
        let mut st = State { home_dirs: vec!["/Users/noahp".into()], ..State::default() };
        for (id, cwd) in [("a", "/Users/noahp"), ("b", "/Users/noahp"), ("c", "D:\\")] {
            ev(&mut st, json!({"hook_event_name":"SessionStart","session_id":id,"cwd":cwd}), 1);
            ev(&mut st, json!({"hook_event_name":"UserPromptSubmit","session_id":id,"cwd":cwd}), 2);
        }
        assert_eq!(session_view(sess(&st, "a")).project, "#1 / noahp");
        assert_eq!(session_view(sess(&st, "b")).project, "#2 / noahp");
        assert_eq!(session_view(sess(&st, "c")).project, "#3 / D:");
        for (cwd, label) in [("/Users/noahp", "#3 / noahp"), ("D:/work", "work"), ("D:/other", "work")] {
            ev(&mut st, json!({"hook_event_name":"UserPromptSubmit","session_id":"c","cwd":cwd}), 3);
            assert_eq!(session_view(sess(&st, "c")).project, label);
        }
    }
    #[test]
    fn project_name_stays_put_when_the_session_cds_into_a_subfolder() {
        let mut st = started();
        ev(&mut st, json!({"hook_event_name":"PreToolUse","session_id":"s1","tool_name":"Bash","cwd":"C:\\p\\api-server\\ui"}), 5);
        assert_eq!((sess(&st, "s1").project.as_str(), sess(&st, "s1").cwd.as_str()), ("api-server", "C:\\p\\api-server\\ui"));
    }
    #[test]
    fn codex_permission_request_sets_needs_permission_like_claude() {
        let request = |source: &str| {
            let mut st = State::default();
            let fx = evp(&mut st, json!({"source":source,"session_id":"s1","hook_event_name":"PermissionRequest",
                "tool_name":"Bash","tool_input":{"command":"cargo test"}}), 1_000);
            let view = session_view(&st.sessions[0]);
            assert_eq!(view.state, NeedsPermission);
            assert_eq!(view.waiting_since_ms, Some(1_000));
            assert_eq!(notifies(&fx).iter().map(|n| n.kind).collect::<Vec<_>>(), [NotifyKind::Permission]);
            view.pending.unwrap()
        };
        assert_eq!(request("codex"), request("claude"));
    }
    #[test]
    fn codex_approval_matches_the_full_command_without_description() {
        let mut st = State::default();
        let prefix = "x".repeat(80);
        ev(&mut st, json!({"source":"codex","session_id":"x","hook_event_name":"PermissionRequest",
            "tool_name":"Bash","tool_input":{"command":[prefix, "test"],"description":"Run tests"}}), 1);
        for (arg, state) in [("check", NeedsPermission), ("test", Thinking)] {
            ev(&mut st, json!({"source":"codex","session_id":"x","hook_event_name":"PostToolUse",
                "tool_name":"Bash","tool_input":{"command":format!("{prefix} {arg}")}}), 2);
            assert_eq!(st.sessions[0].own, state);
        }
    }
    #[test]
    fn codex_question_notifies_once_and_waits_for_its_own_completion() {
        let mut st = State::default();
        let ask = json!({"source":"codex","session_id":"x","hook_event_name":"PreToolUse",
            "tool_name":"request_user_input","tool_use_id":"q"});
        let fx = ev(&mut st, ask.clone(), 1);
        assert_eq!(notifies(&fx)[0].kind, NotifyKind::NeedsInput);
        assert!(notifies(&ev(&mut st, ask, 2)).is_empty());
        for (name, id) in [("shell", "a"), ("request_user_input", "other"), ("request_user_input", "q")] {
            ev(&mut st, json!({"source":"codex","session_id":"x","hook_event_name":"PostToolUse",
                "tool_name":name,"tool_use_id":id}), 3);
            let v = session_view(&st.sessions[0]);
            assert_eq!(v.needs_input, id != "q");
            assert_eq!(v.state, if id == "q" { Thinking } else { NeedsPermission });
        }
        let mut ask = json!({"source":"codex","session_id":"x","hook_event_name":"PreToolUse","tool_name":"request_user_input"});
        ev(&mut st, ask.clone(), 4);
        ev(&mut st, ask.clone(), 5);
        ask["hook_event_name"] = json!("PostToolUse");
        ev(&mut st, ask, 6);
        assert!(st.sessions[0].tool.is_none() && st.sessions[0].pending.is_none());
    }
    #[test]
    fn codex_tools_permissions_reactions_and_turn_end() {
        let mut st = State::default();
        for (expected, names) in [
            (Running, "shell exec_command local_shell unified_exec Bash"),
            (Typing, "apply_patch edit write"),
            (Searching, "read view grep glob search web_search list"),
            (Thinking, "unknown"),
        ] {
            for name in names.split_whitespace() {
                ev(&mut st, json!({"source":"codex","session_id":"x","hook_event_name":"PreToolUse","tool_name":name}), 1);
                assert_eq!(st.sessions[0].own, expected, "{name}");
            }
        }
        let mut e = json!({"source":"codex","session_id":"x","hook_event_name":"PermissionRequest",
            "tool_name":"shell","tool_input":{"command":["cargo","test"]}});
        ev(&mut st, e.clone(), 2);
        let view = session_view(&st.sessions[0]);
        assert_eq!(view.source, Source::Codex);
        assert_eq!(view.state, NeedsPermission);
        assert_eq!(view.pending.unwrap().target.as_deref(), Some("cargo test"));
        e["hook_event_name"] = json!("PostToolUse");
        ev(&mut st, e.clone(), 3);
        assert_eq!(st.sessions[0].reaction.unwrap().kind, ReactionKind::Tests);
        e["tool_input"]["command"] = json!("git push");
        ev(&mut st, e.clone(), 4);
        assert_eq!(st.sessions[0].reaction.unwrap().kind, ReactionKind::Push);
        for (event, expected) in [("Stop", Done), ("Interrupt", Asleep)] {
            e["hook_event_name"] = json!(event);
            ev(&mut st, e.clone(), 5);
            assert_eq!(st.sessions[0].own, expected);
        }
    }

    fn started() -> State {
        let mut st = State::default();
        ev(&mut st, json!({"hook_event_name":"SessionStart","session_id":"s1","cwd":"C:\\p\\api-server",
            "widget":{"claude_pid":null,"window_pid":null,"hwnd":null}}), 0);
        st
    }
    fn pre(st: &mut State, tool: &str, id: &str, input: Value, now: u64) {
        ev(st, json!({"hook_event_name":"PreToolUse","session_id":"s1","tool_name":tool,"tool_use_id":id,"tool_input":input}), now);
    }
    fn perm(st: &mut State, tool: &str, input: Value, now: u64) -> Vec<Effect> {
        evp(st, json!({"hook_event_name":"PermissionRequest","session_id":"s1","tool_name":tool,"tool_input":input}), now)
    }
    fn plain(st: &mut State, name: &str, now: u64) -> Vec<Effect> {
        ev(st, json!({"hook_event_name":name,"session_id":"s1"}), now)
    }
    fn tick_at(st: &mut State, now: u64, facts: &[(&str, Option<bool>, Option<u64>)]) -> Vec<Effect> {
        let mut f = Facts::default();
        for (id, alive, m) in facts { f.sessions.insert(id.to_string(), SessionFacts { pid_alive: *alive, transcript_mtime_ms: *m, ..Default::default() }); }
        reduce(st, Input::Tick(f), now)
    }

    #[test] fn dismiss_drops_drones_and_ignores_hooks_until_a_new_turn() {
        let mut st = started();
        ev(&mut st, json!({"hook_event_name":"SubagentStart","session_id":"s1","agent_id":"a"}), 1);
        assert_eq!(reduce(&mut st, Input::Dismiss("s1".into()), 2), [Effect::Changed]);
        assert!(st.sessions.is_empty());
        for name in ["PreToolUse", "PermissionRequest", "SessionStart"] {
            assert!(plain(&mut st, name, 70_000).is_empty());
        }
        assert_eq!(plain(&mut st, "UserPromptSubmit", 71_000), [Effect::Changed]);
        assert_eq!(sess(&st, "s1").own, Thinking);
        assert!(sess(&st, "s1").subagents.is_empty());
        assert!(!plain(&mut st, "PreToolUse", 72_000).is_empty());
    }
    #[test] fn dismiss_allows_startup_and_resume_but_not_compaction() {
        let mut st = started();
        for start in [
            json!({"hook_event_name":"SessionStart","session_id":"s1","source":"startup"}),
            json!({"hook_event_name":"SessionStart","session_id":"s1","source":"codex","startup_source":"resume"}),
        ] {
            reduce(&mut st, Input::Dismiss("s1".into()), 1);
            assert!(ev(&mut st, json!({"hook_event_name":"SessionStart","session_id":"s1","source":"codex","startup_source":"compact"}), 2).is_empty());
            assert_eq!(ev(&mut st, start, 3), [Effect::Changed]);
            assert_eq!(sess(&st, "s1").own, Asleep);
        }
    }
    #[test] fn session_end_clears_dismissal_but_keeps_the_late_event_guard() {
        let mut st = started();
        reduce(&mut st, Input::Dismiss("s1".into()), 1);
        plain(&mut st, "SessionEnd", 2);
        assert!(plain(&mut st, "PreToolUse", 3).is_empty());
        assert_eq!(plain(&mut st, "PreToolUse", 61_000), [Effect::Changed]);
    }
    #[test] fn dismiss_evicts_the_oldest_id() {
        let mut st = State::default();
        for i in 0..=200 {
            ev(&mut st, json!({"hook_event_name":"SessionStart","session_id":i.to_string()}), i);
            reduce(&mut st, Input::Dismiss(i.to_string()), i);
        }
        assert_eq!(st.dismissed.len(), 200);
        assert_eq!(st.dismissed[0], "1");
    }
    #[test] fn row_late_events_after_session_end_are_ignored_for_a_minute() {
        let mut st = started();
        plain(&mut st, "SessionEnd", 1_000);
        for late in ["Stop", "PostToolUse", "SubagentStop", "UserPromptSubmit"] {
            assert!(plain(&mut st, late, 2_000).is_empty(), "{late}");
        }
        assert!(st.sessions.is_empty(), "no ghost");
        plain(&mut st, "UserPromptSubmit", 62_000);
        assert_eq!(st.sessions.len(), 1, "adopted again after 60 s");
        let mut st = started();
        plain(&mut st, "SessionEnd", 1_000);
        ev(&mut st, json!({"hook_event_name":"SessionStart","session_id":"s1"}), 2_000);
        plain(&mut st, "UserPromptSubmit", 3_000);
        assert_eq!(sess(&st, "s1").own, Thinking, "resumed id after a new SessionStart");
    }
    #[test] fn row_closing_events_never_create_a_session() {
        let mut st = State::default();
        for name in ["Stop", "StopFailure", "Interrupt", "SubagentStop", "SessionEnd"] {
            assert!(ev(&mut st, json!({"hook_event_name":name,"session_id":"zz"}), 1).is_empty(), "{name}");
        }
        ev(&mut st, json!({"hook_event_name":"Notification","session_id":"zz","notification_type":"idle_prompt"}), 2);
        assert!(st.sessions.is_empty());
    }
    #[test] fn row_unknown_session_is_adopted() {
        let mut st = State::default();
        ev(&mut st, json!({"hook_event_name":"UserPromptSubmit","session_id":"x","cwd":"C:\\a\\proj\\"}), 5);
        let s = sess(&st, "x");
        assert!(s.adopted && s.window.is_none() && s.pid.is_none());
        assert_eq!(s.project, "proj");
        assert_eq!(s.own, Thinking);
    }
    #[test] fn row_session_start_upserts_and_resets() {
        let mut st = started();
        plain(&mut st, "UserPromptSubmit", 10);
        pre(&mut st, "Bash", "t1", json!({}), 11);
        ev(&mut st, json!({"hook_event_name":"SessionStart","session_id":"s1","cwd":"C:\\p\\api-server",
            "widget":{"claude_pid":8120,"claude_created_ms":99,"window_pid":24340,"hwnd":1052130}}), 20);
        let s = sess(&st, "s1");
        assert_eq!(st.sessions.len(), 1);
        assert_eq!((s.own, s.pid, s.created_ms), (Asleep, Some(8120), Some(99)));
        assert_eq!(s.window, Some(WindowRef { pid: 24340, hwnd: 1052130 }));
        assert!(s.open_tools.is_empty() && s.turn_started_ms.is_none() && !s.adopted && s.subagents.is_empty());
    }
    #[test] fn row_user_prompt_submit() {
        let mut st = started();
        perm(&mut st, "Bash", json!({"command":"x"}), 1);
        plain(&mut st, "Stop", 2);
        plain(&mut st, "UserPromptSubmit", 100);
        let s = sess(&st, "s1");
        assert_eq!((s.own, s.turn_started_ms), (Thinking, Some(100)));
        assert!(s.pending.is_none() && s.done_at_ms.is_none());
    }
    #[test] fn row_pre_tool_use_categories_and_target() {
        let mut st = started();
        for (t, want) in [("Edit", Typing), ("Write", Typing), ("MultiEdit", Typing), ("NotebookEdit", Typing),
            ("Grep", Searching), ("Glob", Searching), ("Read", Searching), ("LS", Searching), ("WebSearch", Searching),
            ("WebFetch", Searching), ("Bash", Running), ("PowerShell", Running), ("Task", Thinking), ("mcp__x", Thinking)] {
            pre(&mut st, t, "id", json!({}), 1);
            assert_eq!(sess(&st, "s1").own, want, "{t}");
        }
        pre(&mut st, "Edit", "e", json!({"file_path":"src/a.ts"}), 2);
        assert_eq!(sess(&st, "s1").tool, Some(ToolView { name: "Edit".into(), target: Some("src/a.ts".into()) }));
        let long = "x".repeat(200);
        assert_eq!(target(&Some(json!({"command": long}))).unwrap().len(), 80);
        assert_eq!(target(&Some(json!({"pattern":"p","description":"d"}))), Some("p".into()));
        assert_eq!(target(&Some(json!({"description":"d"}))), Some("d".into()));
        assert_eq!(target(&Some(json!({"other":1}))), None);
    }
    #[test] fn row_pre_tool_use_tracks_open_and_never_overwrites_amber() {
        let mut st = started();
        pre(&mut st, "Bash", "b1", json!({}), 1);
        assert!(sess(&st, "s1").open_bash());
        perm(&mut st, "Edit", json!({"file_path":"a"}), 2);
        pre(&mut st, "Grep", "g1", json!({}), 3);
        let s = sess(&st, "s1");
        assert_eq!(s.own, NeedsPermission);
        assert_eq!(s.tool.as_ref().unwrap().name, "Grep");
        assert_eq!(s.open_tools.len(), 2);
    }
    #[test] fn row_permission_request_notifies_once_per_distinct_pending() {
        let mut st = started();
        let fx = perm(&mut st, "Bash", json!({"command":"npm test"}), 1);
        let n = notifies(&fx);
        assert_eq!(n.len(), 1);
        assert_eq!(n[0].kind, NotifyKind::Permission);
        assert_eq!(n[0].title, "api-server needs you");
        assert_eq!(n[0].body, "Claude wants to run: Bash npm test");
        assert_eq!(sess(&st, "s1").own, NeedsPermission);
        assert!(notifies(&perm(&mut st, "Bash", json!({"command":"npm test"}), 2)).is_empty());
        assert_eq!(notifies(&perm(&mut st, "Bash", json!({"command":"ls"}), 3)).len(), 1);
    }
    #[test] fn row_post_tool_use_clears_matching_amber_by_id() {
        let mut st = started();
        evp(&mut st, json!({"hook_event_name":"PermissionRequest","session_id":"s1","tool_name":"Bash","tool_use_id":"A","tool_input":{"command":"x"}}), 1);
        ev(&mut st, json!({"hook_event_name":"PostToolUse","session_id":"s1","tool_name":"Bash","tool_use_id":"B","tool_input":{"command":"x"}}), 2);
        assert_eq!(sess(&st, "s1").own, NeedsPermission, "different id = parallel tool");
        ev(&mut st, json!({"hook_event_name":"PostToolUse","session_id":"s1","tool_name":"Bash","tool_use_id":"A"}), 3);
        let s = sess(&st, "s1");
        assert_eq!(s.own, Thinking);
        assert!(s.pending.is_none());
    }
    #[test] fn row_post_tool_use_matches_by_name_and_input_without_ids() {
        let mut st = started();
        perm(&mut st, "Bash", json!({"command":"x"}), 1);
        ev(&mut st, json!({"hook_event_name":"PostToolUse","session_id":"s1","tool_name":"Edit","tool_input":{"file_path":"f"}}), 2);
        assert_eq!(sess(&st, "s1").own, NeedsPermission, "other tool leaves amber");
        ev(&mut st, json!({"hook_event_name":"PostToolUse","session_id":"s1","tool_name":"Bash","tool_input":{"command":"y"}}), 3);
        assert_eq!(sess(&st, "s1").own, NeedsPermission, "same tool, different input");
        ev(&mut st, json!({"hook_event_name":"PostToolUse","session_id":"s1","tool_name":"Bash"}), 4);
        assert_eq!(sess(&st, "s1").own, Thinking, "input None matches");
    }
    #[test] fn row_failure_and_denied_clear_same_tool_amber() {
        for name in ["PostToolUseFailure", "PermissionDenied"] {
            let mut st = started();
            perm(&mut st, "Bash", json!({"command":"x"}), 1);
            ev(&mut st, json!({"hook_event_name":name,"session_id":"s1","tool_name":"Bash","tool_input":{"command":"x"}}), 2);
            assert_eq!(sess(&st, "s1").own, Thinking, "{name}");
        }
    }
    #[test] fn row_post_tool_use_without_pending_is_thinking_and_closes_tool() {
        let mut st = started();
        pre(&mut st, "Bash", "b", json!({}), 1);
        ev(&mut st, json!({"hook_event_name":"PostToolUse","session_id":"s1","tool_name":"Bash","tool_use_id":"b"}), 2);
        let s = sess(&st, "s1");
        assert_eq!(s.own, Thinking);
        assert!(!s.open_bash());
    }
    #[test] fn codex_subagent_tracks_tools_under_its_parent_until_stop() {
        let mut st = State::default();
        ev(&mut st, json!({"source":"codex","session_id":"root","hook_event_name":"UserPromptSubmit",
            "cwd":"C:/root","transcript_path":"root.jsonl"}), 0);
        let child = |st: &mut State, event, now| {
            let mut h = json!({"source":"codex","session_id":"root","hook_event_name":event,
                "agent_id":"child","agent_type":"explorer","cwd":"C:/child","transcript_path":"child.jsonl"});
            if event == "SubagentStop" {
                h["agent_transcript_path"] = json!("child.jsonl");
                h["transcript_path"] = json!("root.jsonl");
            } else if matches!(event, "PreToolUse" | "PostToolUse") {
                h["tool_name"] = json!("Bash");
                h["tool_use_id"] = json!("call");
            }
            ev(st, h, now);
            assert_eq!(st.sessions.len(), 1);
            let s = sess(st, "root");
            assert_eq!((s.cwd.as_str(), s.transcript_path.as_deref()), ("C:/root", Some("root.jsonl")));
            assert_eq!((s.source, s.own), (Source::Codex, Thinking));
            session_view(s).subagents
        };
        let start = child(&mut st, "SubagentStart", 1);
        assert_eq!((start[0].id.as_str(), start[0].kind.as_str(), start[0].state), ("child", "explorer", Thinking));
        let active = child(&mut st, "PreToolUse", 2);
        assert_eq!(active.len(), 1);
        assert_eq!(active[0].state, Running);
        assert_eq!(child(&mut st, "PostToolUse", 3)[0].state, Thinking);
        assert!(child(&mut st, "SubagentStop", 4).is_empty());
        assert_eq!(child(&mut st, "PreToolUse", 5)[0].state, Running);
        assert!(child(&mut st, "SubagentStop", 6).is_empty());
    }
    #[test] fn parallel_tools_restore_the_latest_open_tool_per_agent() {
        let mut st = started();
        let send = |st: &mut State, event, agent: Option<&str>, name, id, now| {
            ev(st, json!({"source":"codex","session_id":"s1","hook_event_name":event,"agent_id":agent,
                "tool_name":name,"tool_use_id":id,"tool_input":{"file_path":id}}), now);
        };
        for agent in [None, Some("child")] {
            send(&mut st, "PreToolUse", agent, "read", "a", 1);
            send(&mut st, "PreToolUse", agent, "edit", "b", 2);
        }
        send(&mut st, "PostToolUse", None, "read", "a", 3);
        send(&mut st, "PostToolUseFailure", Some("child"), "edit", "b", 4);
        let v = session_view(&st.sessions[0]);
        assert_eq!((v.own_state, v.tool.unwrap().target.as_deref()), (Typing, Some("b")));
        let child = &v.subagents[0];
        assert_eq!((child.state, child.tool.as_ref().unwrap().target.as_deref()), (Searching, Some("a")));
        send(&mut st, "PostToolUse", None, "edit", "b", 5);
        assert_eq!(st.sessions[0].own, Thinking);
        assert!(st.sessions[0].tool.is_none());
    }
    #[test] fn row_notification_permission_prompt() {
        let mut st = started();
        let fx = ev(&mut st, json!({"hook_event_name":"Notification","session_id":"s1","notification_type":"permission_prompt"}), 1);
        assert_eq!(notifies(&fx).len(), 1);
        assert_eq!(notifies(&fx)[0].body, "Claude needs your permission");
        assert_eq!(sess(&st, "s1").own, NeedsPermission);
        // with a pending already: no second chime
        let mut st = started();
        perm(&mut st, "Bash", json!({}), 1);
        let fx = ev(&mut st, json!({"hook_event_name":"Notification","session_id":"s1","notification_type":"permission_prompt"}), 7);
        assert!(notifies(&fx).is_empty());
        // and a late PermissionRequest fills a Notification-made stub without a second notify
        let mut st = started();
        ev(&mut st, json!({"hook_event_name":"Notification","session_id":"s1","notification_type":"permission_prompt"}), 1);
        assert!(notifies(&perm(&mut st, "Bash", json!({"command":"x"}), 2)).is_empty());
        assert_eq!(sess(&st, "s1").pending.as_ref().unwrap().tool_name.as_deref(), Some("Bash"));
    }
    #[test] fn row_notification_needs_input() {
        for t in ["elicitation_dialog", "agent_needs_input"] {
            let mut st = started();
            let n = json!({"hook_event_name":"Notification","session_id":"s1","notification_type":t});
            let fx = ev(&mut st, n.clone(), 1);
            assert_eq!(notifies(&fx)[0].kind, NotifyKind::NeedsInput);
            assert!(notifies(&ev(&mut st, n, 2)).is_empty(), "once");
            assert!(snapshot(&st, 3, &SnapshotEnv::default()).sessions[0].needs_input);
            ev(&mut st, json!({"hook_event_name":"PostToolUse","session_id":"s1","tool_name":"Anything"}), 4);
            assert_eq!(sess(&st, "s1").own, Thinking, "any PostToolUse clears");
        }
    }
    #[test] fn row_notification_idle_prompt() {
        let mut st = started();
        plain(&mut st, "UserPromptSubmit", 1);
        ev(&mut st, json!({"hook_event_name":"Notification","session_id":"s1","notification_type":"idle_prompt"}), 2);
        assert_eq!(sess(&st, "s1").own, Asleep);
        perm(&mut st, "Bash", json!({}), 3);
        ev(&mut st, json!({"hook_event_name":"Notification","session_id":"s1","notification_type":"idle_prompt"}), 4);
        assert_eq!(sess(&st, "s1").own, NeedsPermission);
    }
    #[test] fn row_notification_other_ignored() {
        let mut st = started();
        plain(&mut st, "UserPromptSubmit", 1);
        let fx = ev(&mut st, json!({"hook_event_name":"Notification","session_id":"s1","notification_type":"auth_success"}), 2);
        assert!(notifies(&fx).is_empty());
        assert_eq!(sess(&st, "s1").own, Thinking);
    }
    #[test] fn row_subagent_start_stop() {
        let mut st = started();
        let start = json!({"hook_event_name":"SubagentStart","session_id":"s1","agent_id":"a1","agent_type":"Explore"});
        ev(&mut st, start.clone(), 1);
        ev(&mut st, start, 2);
        assert_eq!(sess(&st, "s1").subagents.len(), 1, "deduped");
        assert_eq!(sess(&st, "s1").subagents[0].state, Thinking);
        ev(&mut st, json!({"hook_event_name":"SubagentStop","session_id":"s1","agent_id":"nope"}), 3);
        assert_eq!(sess(&st, "s1").subagents.len(), 1);
        ev(&mut st, json!({"hook_event_name":"SubagentStop","session_id":"s1","agent_id":"a1"}), 4);
        assert!(sess(&st, "s1").subagents.is_empty());
    }
    #[test] fn row_subagent_tool_events_leave_own_untouched() {
        let mut st = started();
        plain(&mut st, "UserPromptSubmit", 1);
        ev(&mut st, json!({"hook_event_name":"SubagentStart","session_id":"s1","agent_id":"a1","agent_type":"Explore"}), 2);
        ev(&mut st, json!({"hook_event_name":"PreToolUse","session_id":"s1","agent_id":"a1","tool_name":"Grep","tool_use_id":"g","tool_input":{"pattern":"usage"}}), 3);
        let s = sess(&st, "s1");
        assert_eq!(s.own, Thinking);
        assert_eq!(s.subagents[0].state, Searching);
        assert_eq!(s.subagents[0].tool.as_ref().unwrap().target.as_deref(), Some("usage"));
        let fx = evp(&mut st, json!({"hook_event_name":"PermissionRequest","session_id":"s1","agent_id":"a1","tool_name":"Bash","tool_input":{"command":"x"}}), 4);
        assert!(notifies(&fx)[0].subagent);
        let v = &snapshot(&st, 5, &SnapshotEnv::default()).sessions[0];
        assert_eq!((v.state, v.own_state, v.child_needs_you), (NeedsPermission, Thinking, true));
        ev(&mut st, json!({"hook_event_name":"PostToolUse","session_id":"s1","agent_id":"a1","tool_name":"Bash","tool_input":{"command":"x"}}), 6);
        let s = sess(&st, "s1");
        assert_eq!((s.own, s.subagents[0].state), (Thinking, Searching), "Grep is still open");
    }
    #[test] fn row_stop_done_and_notify() {
        let mut st = started();
        plain(&mut st, "UserPromptSubmit", 1_000);
        pre(&mut st, "Bash", "b", json!({}), 2_000);
        let fx = plain(&mut st, "Stop", 373_000);
        let s = sess(&st, "s1");
        assert_eq!((s.own, s.done_at_ms), (Done, Some(373_000)));
        assert!(s.pending.is_none() && s.open_tools.is_empty());
        let n = notifies(&fx);
        assert_eq!((n[0].kind, n[0].turn_ms, n[0].title.as_str(), n[0].body.as_str()),
            (NotifyKind::Done, 372_000, "api-server finished", "Took 6m 12s"));
    }
    #[test] fn interrupt_returns_to_idle_without_completion() {
        let mut st = started();
        plain(&mut st, "UserPromptSubmit", 1_000);
        pre(&mut st, "Read", "r", json!({}), 2_000);
        assert!(sess(&st, "s1").own.is_working());
        let fx = plain(&mut st, "Interrupt", 20_000);
        let s = sess(&st, "s1");
        assert_eq!(s.own, Asleep);
        assert!(s.pending.is_none() && s.open_tools.is_empty() && s.tool.is_none());
        assert!(!s.unseen_done && s.reaction.is_none() && notifies(&fx).is_empty());
        tick_at(&mut st, 20_000 + STALE_MS + 1, &[]);
        assert_eq!(sess(&st, "s1").own, Asleep);
    }
    #[test] fn row_stop_with_background_work_is_not_done() {
        let mut st = started();
        plain(&mut st, "UserPromptSubmit", 1);
        let fx = ev(&mut st, json!({"hook_event_name":"Stop","session_id":"s1","background_tasks":[{"id":"1"}]}), 2);
        assert_eq!(sess(&st, "s1").own, Thinking);
        assert!(notifies(&fx).is_empty());
    }
    #[test] fn row_stop_failure() {
        let mut st = started();
        plain(&mut st, "StopFailure", 5);
        let s = sess(&st, "s1");
        assert_eq!((s.own, s.error_at_ms), (Error, Some(5)));
    }
    #[test] fn row_session_end_removes() {
        let mut st = started();
        ev(&mut st, json!({"hook_event_name":"SubagentStart","session_id":"s1","agent_id":"a"}), 1);
        plain(&mut st, "SessionEnd", 2);
        assert!(st.sessions.is_empty());
        assert!(plain(&mut st, "SessionEnd", 3).is_empty(), "unknown session: no-op, not adopted");
        assert!(st.sessions.is_empty());
    }
    #[test] fn row_tick_removes_dead_pid() {
        let mut st = started();
        ev(&mut st, json!({"hook_event_name":"SessionStart","session_id":"s2"}), 1);
        tick_at(&mut st, 10, &[("s1", Some(false), None), ("s2", Some(true), None)]);
        assert_eq!(st.sessions.len(), 1);
        assert_eq!(st.sessions[0].id, "s2");
    }
    fn dead_probe(st: &State) -> Input {
        let mut f = Facts::default();
        for p in crate::facts::probes(st) {
            f.sessions.insert(p.id, SessionFacts { pid: p.pid, created_ms: p.created_ms,
                pid_alive: p.pid.map(|_| false), ..Default::default() });
        }
        Input::Tick(f)
    }
    #[test] fn codex_adoption_binds_same_folder_sessions_and_reaps_crashes() {
        let mut st = State::default();
        for (id, pid, event) in [("a", 1, "PermissionRequest"), ("b", 2, "Interrupt")] {
            ev(&mut st, json!({"source":"codex","hook_event_name":"UserPromptSubmit","session_id":id,"cwd":"C:/p"}), 1);
            ev(&mut st, json!({"source":"codex","hook_event_name":event,"session_id":id,"cwd":"C:/p",
                "widget":{"claude_pid":pid,"claude_created_ms":42,"window_pid":8,"hwnd":pid}}), 2);
            let s = sess(&st, id);
            assert_eq!((s.pid, s.created_ms, s.window.unwrap().hwnd), (Some(pid), Some(42), pid as i64));
        }
        assert_eq!((sess(&st, "a").own, sess(&st, "b").own), (NeedsPermission, Asleep));
        let tick = dead_probe(&st);
        reduce(&mut st, tick, 3);
        assert!(st.sessions.is_empty());
    }
    #[test] fn codex_resume_rejects_old_pid_and_reused_pid_results() {
        let mut st = State::default();
        let start = |pid, created| json!({"source":"codex","hook_event_name":"SessionStart","session_id":"x",
            "widget":{"claude_pid":pid,"claude_created_ms":created}});
        ev(&mut st, start(1, 10), 1);
        for resumed in [start(2, 10), start(2, 11)] {
            let old = dead_probe(&st);
            ev(&mut st, resumed, 2);
            reduce(&mut st, old, 3);
            assert_eq!(st.sessions.len(), 1);
        }
        let current = dead_probe(&st);
        reduce(&mut st, current, 4);
        assert!(st.sessions.is_empty());
    }
    #[test] fn row_tick_done_and_error_fall_asleep_after_10s() {
        let mut st = started();
        plain(&mut st, "Stop", 1_000);
        assert!(tick_at(&mut st, 11_000, &[]).is_empty(), "exactly 10 s: still done");
        assert_eq!(sess(&st, "s1").own, Done);
        tick_at(&mut st, 11_001, &[]);
        assert_eq!(sess(&st, "s1").own, Asleep);
        plain(&mut st, "StopFailure", 20_000);
        tick_at(&mut st, 31_000, &[]);
        assert_eq!(sess(&st, "s1").own, Asleep);
    }
    #[test] fn row_tick_stale_120s_and_600s_with_bash_and_mtime() {
        let mut st = started();
        plain(&mut st, "UserPromptSubmit", 0);
        tick_at(&mut st, 120_000, &[]);
        assert_eq!(sess(&st, "s1").own, Thinking);
        tick_at(&mut st, 121_000, &[("s1", None, Some(100_000))]);
        assert_eq!(sess(&st, "s1").own, Thinking, "transcript mtime keeps it alive");
        tick_at(&mut st, 221_001, &[("s1", None, Some(100_000))]);
        assert_eq!(sess(&st, "s1").own, Stale);
        let mut st = started();
        pre(&mut st, "Bash", "b", json!({}), 0);
        tick_at(&mut st, 599_000, &[]);
        assert_eq!(sess(&st, "s1").own, Running);
        tick_at(&mut st, 601_000, &[]);
        assert_eq!(sess(&st, "s1").own, Stale);
    }
    #[test] fn fresh_transcript_after_sleep_revives_only_stale_work() {
        let mut st = started();
        plain(&mut st, "UserPromptSubmit", 10);
        pre(&mut st, "Read", "r", json!({"file_path":"a"}), 20);
        tick_at(&mut st, 700_000, &[("s1", None, Some(30))]);
        assert_eq!(sess(&st, "s1").own, Stale);
        assert!(tick_at(&mut st, 705_000, &[("s1", None, Some(30))]).is_empty());
        assert_eq!(tick_at(&mut st, 710_000, &[("s1", None, Some(709_000))]), [Effect::Changed]);
        assert_eq!(sess(&st, "s1").own, Searching);
        plain(&mut st, "Stop", 711_000);
        tick_at(&mut st, 730_000, &[("s1", None, Some(729_000))]);
        assert_eq!(sess(&st, "s1").own, Asleep);
    }
    #[test] fn row_tick_interrupt_marker_after_the_prompt_clears_amber() {
        let mut st = started();
        perm(&mut st, "Bash", json!({"command":"x"}), 1_000);
        let at = |st: &mut State, t: u64| {
            let mut f = Facts::default();
            f.sessions.insert("s1".into(), SessionFacts { interrupted_at_ms: Some(t), ..Default::default() });
            reduce(st, Input::Tick(f), 2_000)
        };
        assert!(at(&mut st, 500).is_empty(), "marker from before the prompt is old news");
        assert_eq!(sess(&st, "s1").own, NeedsPermission);
        assert!(!at(&mut st, 1_500).is_empty());
        let s = sess(&st, "s1");
        assert_eq!(s.own, Asleep);
        assert!(s.pending.is_none());
        // not amber: a marker changes nothing
        let mut st = started();
        plain(&mut st, "UserPromptSubmit", 100);
        at(&mut st, 1_500);
        assert_eq!(sess(&st, "s1").own, Thinking);
    }
    #[test] fn subagent_models_follow_the_spawn_even_without_a_description() {
        let mut st = started();
        pre(&mut st, "Agent", "a", json!({"subagent_type":"Explore","model":"haiku"}), 2);
        pre(&mut st, "Task", "b", json!({"subagent_type":"Plan","description":"Plan changes","model":"sonnet"}), 3);
        pre(&mut st, "Agent", "c", json!({"subagent_type":"Explore"}), 4);
        for (id, ty) in [("0", "gpt:worker"), ("1", "Plan"), ("2", "Explore"), ("3", "Explore")] {
            ev(&mut st, json!({"hook_event_name":"SubagentStart","session_id":"s1","agent_id":id,"agent_type":ty}), 5);
        }
        let fx = reduce(&mut st, Input::StatusLine(json!({"session_id":"s1","model":{"id":"claude-opus-4-6"}})), 6);
        assert!(matches!(fx.as_slice(), [Effect::Changed]));
        ev(&mut st, json!({"hook_event_name":"PreToolUse","session_id":"s1","agent_id":"4","tool_name":"Read"}), 7);
        let snap = snapshot(&st, 8, &SnapshotEnv::default());
        let subs = &snap.sessions[0].subagents;
        assert_eq!(subs.iter().map(|a| a.model.as_deref()).collect::<Vec<_>>(),
            [None, Some("sonnet"), Some("haiku"), Some("claude-opus-4-6"), Some("claude-opus-4-6")]);
        assert_eq!(subs[1].label.as_deref(), Some("Plan changes"));
        assert_eq!(subs[2].label, None);
    }
    #[test] fn subagents_get_the_description_their_parent_spawned_them_with() {
        let mut st = started();
        for (id, d) in [("t1", "Audit the installer"), ("t2", "Write stats tests")] {
            ev(&mut st, json!({"hook_event_name":"PreToolUse","session_id":"s1","tool_name":"Agent","tool_use_id":id,
                "tool_input":{"description":d,"subagent_type":"general-purpose","prompt":"long"}}), 1);
        }
        ev(&mut st, json!({"hook_event_name":"PreToolUse","session_id":"s1","tool_name":"Task","tool_use_id":"t3",
            "tool_input":{"description":"Find usages","subagent_type":"Explore"}}), 1);
        let start = |st: &mut State, id: &str, ty: &str| ev(st, json!({"hook_event_name":"SubagentStart","session_id":"s1","agent_id":id,"agent_type":ty}), 2);
        start(&mut st, "a1", "general-purpose");
        start(&mut st, "a2", "general-purpose");
        start(&mut st, "a3", "Explore");
        let l: Vec<_> = sess(&st, "s1").subagents.iter().map(|a| a.label.clone()).collect();
        assert_eq!(l, [Some("Audit the installer".to_string()), Some("Write stats tests".to_string()), Some("Find usages".to_string())]);
        // type mismatch falls back to the oldest pending entry; nothing pending gives None
        ev(&mut st, json!({"hook_event_name":"PreToolUse","session_id":"s1","tool_name":"Agent","tool_use_id":"t4","tool_input":{"description":"Odd one","subagent_type":"x"}}), 3);
        start(&mut st, "a4", "other");
        start(&mut st, "a5", "other");
        let s = sess(&st, "s1");
        assert_eq!(s.subagents[3].label.as_deref(), Some("Odd one"));
        assert_eq!(s.subagents[4].label, None);
        assert_eq!(snapshot(&st, 3, &SnapshotEnv::default()).sessions[0].subagents[0].label.as_deref(), Some("Audit the installer"));
    }
    #[test] fn permission_request_is_invisible_during_the_grace_period_and_cancelled_silently_when_approved() {
        let mut st = started();
        pre(&mut st, "Bash", "b1", json!({"command":"ls"}), 1_000);
        let fx = ev(&mut st, json!({"hook_event_name":"PermissionRequest","session_id":"s1","tool_name":"Bash","tool_use_id":"b1","tool_input":{"command":"ls"}}), 1_100);
        assert!(notifies(&fx).is_empty());
        assert_eq!(sess(&st, "s1").own, Running, "still showing the working state");
        assert!(snapshot(&st, 1_200, &SnapshotEnv::default()).sessions[0].pending.is_none());
        assert_eq!(next_deadline(&st), Some(1_100 + PERMISSION_GRACE_MS));
        assert!(notifies(&reduce(&mut st, Input::Refresh, 3_000)).is_empty(), "inside the grace");
        assert_eq!(sess(&st, "s1").own, Running);
        ev(&mut st, json!({"hook_event_name":"PostToolUse","session_id":"s1","tool_name":"Bash","tool_use_id":"b1"}), 3_300);
        assert_eq!(next_deadline(&st), None);
        assert!(notifies(&reduce(&mut st, Input::Refresh, 9_000)).is_empty(), "approved: never amber, no notify");
        assert_eq!(sess(&st, "s1").own, Thinking);
    }
    #[test] fn unresolved_permission_request_turns_amber_after_the_grace_with_one_notify() {
        let mut st = started();
        ev(&mut st, json!({"hook_event_name":"PermissionRequest","session_id":"s1","tool_name":"Bash","tool_input":{"command":"rm x"}}), 1_000);
        assert!(notifies(&reduce(&mut st, Input::Refresh, 3_499)).is_empty());
        let fx = reduce(&mut st, Input::Refresh, 3_500);
        assert_eq!(notifies(&fx).len(), 1);
        assert_eq!(sess(&st, "s1").own, NeedsPermission);
        assert_eq!(snapshot(&st, 3_500, &SnapshotEnv::default()).sessions[0].pending.as_ref().unwrap().tool_name.as_deref(), Some("Bash"));
        assert!(notifies(&reduce(&mut st, Input::Refresh, 9_000)).is_empty(), "exactly one");
        // Stop inside the grace cancels too
        let mut st = started();
        ev(&mut st, json!({"hook_event_name":"PermissionRequest","session_id":"s1","tool_name":"Bash","tool_input":{}}), 1_000);
        plain(&mut st, "Stop", 1_500);
        assert!(notifies(&reduce(&mut st, Input::Refresh, 9_000)).is_empty());
        assert_eq!(next_deadline(&st), None);
    }
    #[test] fn row_tick_amber_never_times_out() {
        let mut st = started();
        perm(&mut st, "Bash", json!({}), 0);
        tick_at(&mut st, 10_000_000, &[]);
        assert_eq!(sess(&st, "s1").own, NeedsPermission);
    }
    #[test] fn row_tick_stale_subagent_and_quiet_removal() {
        let mut st = started();
        plain(&mut st, "UserPromptSubmit", 0);
        ev(&mut st, json!({"hook_event_name":"SubagentStart","session_id":"s1","agent_id":"a"}), 0);
        ev(&mut st, json!({"hook_event_name":"PreToolUse","session_id":"s1","tool_name":"Read","tool_use_id":"r"}), 119_000);
        tick_at(&mut st, 121_000, &[]);
        assert_eq!(sess(&st, "s1").subagents[0].state, Stale);
        assert_eq!(sess(&st, "s1").own, Searching, "own saw an event 2 s ago");
        // own not working + subagent quiet over 5 min -> removed
        plain(&mut st, "Stop", 130_000);
        tick_at(&mut st, 299_000, &[]);
        assert_eq!(sess(&st, "s1").subagents.len(), 1);
        tick_at(&mut st, 301_000, &[]);
        assert!(sess(&st, "s1").subagents.is_empty());
    }
    #[test] fn quiet_gpt_jobs_survive_until_stop_or_session_end() {
        let mut st = State::default();
        pre(&mut st, "Agent", "t", json!({"description":"Search files"}), 0);
        for (id, ty) in [("a", "gpt"), ("b", "Explore"), ("c", "gpt:worker")] {
            ev(&mut st, json!({"hook_event_name":"SubagentStart","session_id":"s1","agent_id":id,"agent_type":ty}), 1);
        }
        assert_eq!(sess(&st, "s1").subagents[1].label.as_deref(), Some("Search files"));
        let now = ADOPTED_STALE_MS + 2;
        tick_at(&mut st, now, &[]);
        let subs = &sess(&st, "s1").subagents;
        assert_eq!(subs.iter().map(|a| (a.id.as_str(), a.state)).collect::<Vec<_>>(), [("a", Thinking), ("c", Thinking)]);
        ev(&mut st, json!({"hook_event_name":"SubagentStop","session_id":"s1","agent_id":"a"}), now + 1);
        assert_eq!(sess(&st, "s1").subagents.len(), 1);
        plain(&mut st, "SessionEnd", now + 2);
        assert!(st.sessions.is_empty());
    }
    #[test] fn quiet_gpt_job_dropped_after_three_hours() {
        let mut st = State::default();
        plain(&mut st, "SessionStart", 0);
        for (id, ty) in [("a", "gpt"), ("b", "Explore")] {
            ev(&mut st, json!({"hook_event_name":"SubagentStart","session_id":"s1","agent_id":id,"agent_type":ty}), 0);
        }
        tick_at(&mut st, 2 * 3_600_000, &[]);
        assert_eq!(sess(&st, "s1").subagents.len(), 1);
        assert_eq!(sess(&st, "s1").subagents[0].id, "a");
        tick_at(&mut st, 3 * 3_600_000 + 1, &[]);
        assert!(sess(&st, "s1").subagents.is_empty());
    }
    #[test] fn row_tick_adopted_stale_30min_removed_unless_started() {
        let mut st = State::default();
        ev(&mut st, json!({"hook_event_name":"UserPromptSubmit","session_id":"a"}), 0);
        ev(&mut st, json!({"hook_event_name":"SessionStart","session_id":"b"}), 0);
        ev(&mut st, json!({"hook_event_name":"UserPromptSubmit","session_id":"b"}), 0);
        tick_at(&mut st, 200_000, &[]); // both Stale
        assert_eq!(st.sessions.len(), 2);
        tick_at(&mut st, 30 * 60_000 + 1, &[]);
        assert_eq!(st.sessions.iter().map(|s| s.id.as_str()).collect::<Vec<_>>(), ["b"], "adopted gone, started stays");
    }
    #[test] fn row_any_event_after_stale_revives() {
        let mut st = started();
        plain(&mut st, "UserPromptSubmit", 0);
        tick_at(&mut st, 200_000, &[]);
        assert_eq!(sess(&st, "s1").own, Stale);
        pre(&mut st, "Edit", "e", json!({}), 201_000);
        assert_eq!(sess(&st, "s1").own, Typing);
    }
    #[test] fn snapshot_usage_age_ms_from_fetched_at() {
        let st = State { usage: usage(42.0, Some(100)), ..State::default() };
        assert_eq!(snapshot(&st, 350, &SnapshotEnv::default()).usage.age_ms, Some(250));
        assert_eq!(snapshot(&st, 99, &SnapshotEnv::default()).usage.age_ms, Some(0));
    }
    #[test] fn snapshot_usage_age_none_without_fetch() {
        assert_eq!(snapshot(&State::default(), 350, &SnapshotEnv::default()).usage.age_ms, None);
    }
    #[test] fn statusline_keeps_live_session_metadata_and_survives_a_failed_poll() {
        let mut st = started();
        reduce(&mut st, Input::StatusLine(json!({"session_id":"s1","model":{"id":"opus"},
            "context_window":{"used_percentage":34},"five_hour":{"used_percentage":70,"resets_at":"2026-12-09T20:00:00Z"}})), 100);
        assert_eq!(sess(&st, "s1").model.as_deref(), Some("opus"));
        reduce(&mut st, Input::StatusLine(json!({"session_id":"unknown","context_window":{"used_percentage":51}})), 101);
        assert_eq!(st.sessions.len(), 1);
        assert_eq!(session_view(sess(&st, "s1")).context_pct, Some(34));
        assert_eq!(st.usage.fetched_at_ms, Some(100));
        reduce(&mut st, Input::UsageChanged(UsageView { reason: Some(UsageReason::NoToken), ..Default::default() }), 102);
        assert_eq!(st.usage.status, UsageStatus::Stale);
        assert_eq!(st.usage.five_hour.unwrap().pct, 70);
    }
    fn usage(p5: f64, fetched: Option<u64>) -> UsageView {
        UsageView { status: UsageStatus::Ok, reason: None, fetched_at_ms: fetched,
            five_hour: Some(UsageWindow { pct: p5 as u8, precise: p5, resets_at_ms: None }), seven_day: None, next_poll_at_ms: None, five_hour_full_at_ms: None, age_ms: None }
    }
    #[test] fn row_usage_sweat_hysteresis_and_freshness() {
        let mut st = State::default();
        let now = 1_000_000;
        reduce(&mut st, Input::UsageChanged(usage(84.9, Some(now))), now);
        assert!(!st.sweat);
        reduce(&mut st, Input::UsageChanged(usage(85.0, Some(now))), now);
        assert!(st.sweat);
        reduce(&mut st, Input::UsageChanged(usage(82.0, Some(now))), now);
        assert!(st.sweat, "between 80 and 85 holds");
        reduce(&mut st, Input::UsageChanged(usage(79.9, Some(now))), now);
        assert!(!st.sweat);
        reduce(&mut st, Input::UsageChanged(usage(90.0, Some(now))), now);
        reduce(&mut st, Input::UsageChanged(usage(90.0, Some(now - 15 * 60_000))), now);
        assert!(!st.sweat, "not fresh");
    }
    #[test] fn usage_warns_once_at_80_and_announces_the_reset_once() {
        let mut st = State::default();
        let mk = |p: f64, reset: u64| UsageView { five_hour: Some(UsageWindow { pct: p as u8, precise: p, resets_at_ms: Some(reset) }), ..usage(p, Some(1)) };
        let n = |fx: &[Effect]| notifies(fx).iter().map(|n| n.kind).collect::<Vec<_>>();
        let (r1, r2) = (5 * 3_600_000, 10 * 3_600_000);
        assert!(n(&reduce(&mut st, Input::UsageChanged(mk(60.0, r1)), 1)).is_empty());
        let fx = reduce(&mut st, Input::UsageChanged(mk(81.4, r1)), 1_800_000);
        assert_eq!(n(&fx), [NotifyKind::UsageWarn]);
        let w = notifies(&fx)[0];
        assert_eq!((w.title.as_str(), w.body.as_str(), w.hwnd, w.sounds), ("5-hour limit at 81%", "Resets in 4h 30m", None, true));
        assert!(n(&reduce(&mut st, Input::UsageChanged(mk(95.0, r1 + 1000)), 2_000_000)).is_empty(), "same window (resets_at jitter): no second warning");
        let fx = reduce(&mut st, Input::UsageChanged(mk(3.0, r2)), 3_000_000);
        assert_eq!(n(&fx), [NotifyKind::UsageReset]);
        let reset = notifies(&fx)[0];
        assert_eq!((reset.title.as_str(), reset.body.as_str(), reset.toast), ("Claude 5-hour limit reset", "You're back to 0%.", true));
        assert!(n(&reduce(&mut st, Input::UsageChanged(mk(4.0, r2)), 3_100_000)).is_empty());
        // a window that never warned resets silently
        assert!(n(&reduce(&mut st, Input::UsageChanged(mk(5.0, r2 + 5 * 3_600_000)), 4_000_000)).is_empty());
        // forecast wording
        let mut st = State::default();
        let mut v = mk(85.0, r1);
        v.five_hour_full_at_ms = Some(25 * 60_000);
        assert_eq!(notifies(&reduce(&mut st, Input::UsageChanged(v), 0))[0].body, "At this pace it fills in 25 min");
    }
    #[test] fn reset_due_needs_expiry_or_low_usage_with_a_later_deadline() {
        let alert = UsageAlert { resets_at_ms: Some(100), warned: true };
        let sample = |pct: u8, end| Some(UsageWindow { pct, precise: pct as f64, resets_at_ms: end });
        assert!(!reset_due(alert, sample(0, None), 99));
        assert!(!reset_due(alert, sample(0, Some(100)), 99));
        assert!(!reset_due(alert, sample(80, Some(200)), 99));
        assert!(reset_due(alert, sample(5, Some(200)), 99));
        assert!(reset_due(alert, None, 100));
        assert!(!reset_due(UsageAlert { warned: false, ..alert }, None, 100));
    }
    #[test] fn codex_reset_requires_a_live_warned_window_and_fires_once() {
        let mut st = State::default();
        st.prefs.usage_warn_pct = 90;
        let codex = |pct: u8, end| Input::CodexUsageChanged(Some(CodexUsage {
            five_hour: Some(UsageWindow { pct, precise: pct as f64, resets_at_ms: Some(end) }),
            seven_day: None, observed_at_ms: 1, age_ms: 0, stale: false,
        }));
        assert!(notifies(&reduce(&mut st, codex(100, 10), 11)).is_empty());
        assert!(notifies(&tick_at(&mut st, 12, &[])).is_empty());
        reduce(&mut st, codex(89, 20), 13);
        assert!(notifies(&tick_at(&mut st, 20, &[])).is_empty());
        assert!(notifies(&reduce(&mut st, codex(90, 30), 21)).is_empty());
        let fx = tick_at(&mut st, 30, &[]);
        let notices = notifies(&fx);
        assert_eq!(notices.len(), 1);
        let n = notices[0];
        assert_eq!((n.kind, n.title.as_str(), n.body.as_str(), n.toast),
            (NotifyKind::UsageReset, "Codex 5-hour limit reset", "You're back to 0%.", true));
        assert!(notifies(&reduce(&mut st, codex(100, 30), 31)).is_empty());
        assert!(notifies(&reduce(&mut st, codex(0, 40), 32)).is_empty());
        assert!(notifies(&tick_at(&mut st, 40, &[])).is_empty());
        st.prefs.toast_usage = false;
        reduce(&mut st, codex(95, 50), 41);
        let fx = reduce(&mut st, codex(0, 60), 49);
        assert!(notifies(&fx).is_empty());
        reduce(&mut st, codex(95, 50), 49);
        assert!(notifies(&tick_at(&mut st, 50, &[])).is_empty());
    }
    #[test] fn prefs_gate_toast_and_sound_per_kind_and_drop_silent_effects() {
        let kinds = |st: &mut State| {
            let mut out = vec![];
            out.push(notifies(&perm(st, "Bash", json!({"command":"a"}), 1_000).into_iter().chain(reduce(st, Input::Refresh, 9_000)).collect::<Vec<_>>()).into_iter().map(|n| (n.toast, n.sounds)).collect::<Vec<_>>());
            out
        };
        let mut st = started();
        assert_eq!(kinds(&mut st), [[(true, true)]]);
        let mut st = started();
        reduce(&mut st, Input::Prefs(Prefs { toast_permission: false, ..Prefs::default() }), 0);
        assert_eq!(kinds(&mut st), [[(false, true)]], "chime only");
        let mut st = started();
        reduce(&mut st, Input::Prefs(Prefs { toast_permission: false, sounds_permission: false, ..Prefs::default() }), 0);
        assert_eq!(kinds(&mut st), [Vec::<(bool, bool)>::new()], "both off: dropped");
        // Done follows its own pair
        let mut st = started();
        reduce(&mut st, Input::Prefs(Prefs { sounds_done: false, toast_permission: false, ..Prefs::default() }), 0);
        plain(&mut st, "UserPromptSubmit", 100);
        let n = notifies(&plain(&mut st, "Stop", 20_000)).into_iter().map(|n| (n.toast, n.sounds)).collect::<Vec<_>>();
        assert_eq!(n, [(true, false)]);
    }
    #[test] fn usage_toast_alone_controls_warning_and_reset_chimes() {
        for enabled in [false, true] {
            let prefs = Prefs { toast_usage: enabled, sounds_permission: !enabled, sounds_done: !enabled, ..Prefs::default() };
            let mut st = State { prefs, ..State::default() };
            let mut v = usage(85.0, Some(1));
            v.five_hour.as_mut().unwrap().resets_at_ms = Some(100);
            let mut fx = reduce(&mut st, Input::UsageChanged(v), 1);
            assert_eq!(snapshot(&st, 1, &SnapshotEnv::default()).sounds, !enabled);
            fx.extend(tick_at(&mut st, 100, &[]));
            let notices = notifies(&fx);
            if enabled {
                assert_eq!(notices.iter().map(|n| n.kind).collect::<Vec<_>>(), [NotifyKind::UsageWarn, NotifyKind::UsageReset]);
                assert!(notices.iter().all(|n| n.toast && n.sounds));
            } else {
                assert!(notices.is_empty());
            }
        }
    }
    #[test] fn snapshot_treats_an_expired_window_as_reset_for_both_providers() {
        let win = |pct: u8, end| Some(UsageWindow { pct, precise: pct as f64, resets_at_ms: Some(end) });
        let mut st = State::default();
        st.usage = UsageView { five_hour: win(94, 100), seven_day: win(50, 900), five_hour_full_at_ms: Some(500), ..usage(94.0, Some(1)) };
        st.codex_usage = Some(CodexUsage { five_hour: win(32, 1_000), seven_day: None, observed_at_ms: 1, age_ms: 0, stale: false });
        let s = snapshot(&st, 200, &SnapshotEnv::default());
        assert_eq!(s.usage.five_hour, Some(UsageWindow { pct: 0, precise: 0.0, resets_at_ms: None }));
        assert_eq!((s.usage.seven_day.unwrap().pct, s.usage.five_hour_full_at_ms), (50, None));
        assert_eq!(s.codex_usage.unwrap().five_hour.unwrap().pct, 32);
        let s = snapshot(&st, 1_000, &SnapshotEnv::default());
        assert_eq!(s.codex_usage.unwrap().five_hour, Some(UsageWindow { pct: 0, precise: 0.0, resets_at_ms: None }));
    }
    #[test] fn usage_warning_threshold_is_configurable_and_clamped() {
        let mut st = State::default();
        reduce(&mut st, Input::Prefs(Prefs { usage_warn_pct: 60, ..Prefs::default() }), 0);
        let mk = |p: f64| UsageView { five_hour: Some(UsageWindow { pct: p as u8, precise: p, resets_at_ms: Some(3_600_000) }), ..usage(p, Some(1)) };
        assert!(notifies(&reduce(&mut st, Input::UsageChanged(mk(59.0)), 1)).is_empty());
        let fx = reduce(&mut st, Input::UsageChanged(mk(61.0)), 2);
        assert_eq!(notifies(&fx)[0].title, "5-hour limit at 61%");
        reduce(&mut st, Input::Prefs(Prefs { usage_warn_pct: 10, ..Prefs::default() }), 3);
        assert_eq!(st.prefs.usage_warn_pct, 50, "clamped");
    }
    #[test] fn burn_share_and_the_single_hot_session() {
        let mut st = State::default();
        for id in ["a", "b", "c"] {
            ev(&mut st, json!({"hook_event_name":"SessionStart","session_id":id,"cwd":"C:/p/x"}), 0);
        }
        let set = |st: &mut State, t: [u64; 3]| for (s, n) in st.sessions.iter_mut().zip(t) { s.metrics = Some(SessionMetrics { burn_tokens: n, ..Default::default() }); };
        let view = |st: &State| snapshot(st, 0, &SnapshotEnv::default()).sessions.iter().map(|s| (s.burn_share.map(|x| (x * 100.0).round() as u32), s.burn_hot)).collect::<Vec<_>>();
        assert_eq!(view(&st), [(None, false); 3], "no metrics: null, no flame");
        set(&mut st, [0, 0, 0]);
        assert_eq!(view(&st), [(None, false); 3], "total 0: null");
        set(&mut st, [600, 300, 100]);
        assert_eq!(view(&st), [(Some(60), true), (Some(30), false), (Some(10), false)]);
        set(&mut st, [500, 300, 200]);
        assert_eq!(view(&st)[0], (Some(50), true), "exactly 0.5 counts");
        set(&mut st, [400, 350, 250]);
        assert!(view(&st).iter().all(|v| !v.1), "top below half: no flame");
        set(&mut st, [900, 0, 0]);
        assert_eq!(view(&st), [(Some(100), false), (Some(0), false), (Some(0), false)], "one active session alone is not hot");
        set(&mut st, [500, 500, 0]);
        assert!(view(&st).iter().all(|v| !v.1), "a tie has no single top");
    }
    #[test] fn tick_stores_transcript_metrics_and_reports_the_change_once() {
        let mut st = started();
        let m = SessionMetrics { context_pct: Some(42), cache_hit_pct: Some(90), burn_tokens: 5 };
        let mut f = Facts::default();
        f.sessions.insert("s1".into(), SessionFacts { metrics: Some(m), ..Default::default() });
        assert!(!reduce(&mut st, Input::Tick(f.clone()), 1_000).is_empty());
        assert!(reduce(&mut st, Input::Tick(f), 2_000).is_empty());
        let v = &snapshot(&st, 0, &SnapshotEnv::default()).sessions[0];
        assert_eq!((v.context_pct, v.cache_hit_pct), (Some(42), Some(90)));
    }
    #[test] fn adopted_session_gets_its_saved_window_back_only_for_the_same_process() {
        let me = std::process::id();
        let created = crate::facts::process_created_ms(me).expect("own creation time");
        let saved = |c: u64| SavedWindow { session_id: "s1".into(), claude_pid: me, claude_created_ms: c, window_pid: 77, hwnd: 555 };
        let post = json!({"hook_event_name":"PostToolUse","session_id":"s1","tool_name":"Read","cwd":"C:/p/x"});
        // same process: restored
        let mut st = State { saved: vec![saved(created)], ..State::default() };
        ev(&mut st, post.clone(), 1);
        let s = sess(&st, "s1");
        assert_eq!((s.pid, s.created_ms, s.window), (Some(me), Some(created), Some(WindowRef { pid: 77, hwnd: 555 })));
        assert!(st.saved.is_empty());
        assert!(snapshot(&st, 1, &SnapshotEnv::default()).sessions[0].can_focus);
        // pid reused by another process (creation time differs): rejected, and the entry is discarded
        let mut st = State { saved: vec![saved(created + 60_000)], ..State::default() };
        ev(&mut st, post.clone(), 1);
        assert_eq!(sess(&st, "s1").window, None);
        assert!(st.saved.is_empty());
        // another session's entry is untouched, and a SessionStart keeps its own widget info
        let mut st = State { saved: vec![SavedWindow { session_id: "other".into(), ..saved(created) }], ..State::default() };
        ev(&mut st, post, 1);
        assert_eq!((sess(&st, "s1").window, st.saved.len()), (None, 1));
    }
    #[test] fn typing_a_prompt_rebinds_the_window_within_the_same_terminal() {
        let mut st = State::default();
        ev(&mut st, json!({"hook_event_name":"SessionStart","session_id":"s1","cwd":"C:/p/x","widget":{"claude_pid":null,"window_pid":9,"hwnd":500}}), 0);
        ev(&mut st, json!({"hook_event_name":"UserPromptSubmit","session_id":"s1","typed_in":{"pid":9,"hwnd":600}}), 10);
        assert_eq!(sess(&st, "s1").window, Some(WindowRef { pid: 9, hwnd: 600 }));
        ev(&mut st, json!({"hook_event_name":"UserPromptSubmit","session_id":"s1","typed_in":{"pid":77,"hwnd":700}}), 20);
        assert_eq!(sess(&st, "s1").window, Some(WindowRef { pid: 9, hwnd: 600 }), "another app in front: keep it");
    }

    #[test] fn leaving_the_terminal_after_a_visit_clears_its_prompt() {
        let mut st = State::default();
        ev(&mut st, json!({"hook_event_name":"SessionStart","session_id":"s1","cwd":"C:/p/x","widget":{"claude_pid":null,"window_pid":9,"hwnd":500}}), 0);
        plain(&mut st, "UserPromptSubmit", 100);
        ev(&mut st, json!({"hook_event_name":"PreToolUse","session_id":"s1","tool_name":"Bash","tool_use_id":"t","tool_input":{"command":"make"}}), 200);
        ev(&mut st, json!({"hook_event_name":"Notification","session_id":"s1","notification_type":"permission_prompt"}), 300);
        assert_eq!(sess(&st, "s1").own, NeedsPermission);
        reduce(&mut st, Input::Foreground(500), 1_000);
        reduce(&mut st, Input::Foreground(1), 1_500);
        assert_eq!(sess(&st, "s1").own, NeedsPermission, "a glance under a second is not an answer");
        reduce(&mut st, Input::Foreground(500), 2_000);
        reduce(&mut st, Input::Foreground(1), 4_000);
        assert_eq!(sess(&st, "s1").own, Running, "approved: the tool is running");
        assert!(sess(&st, "s1").pending.is_none());
    }

    #[test] fn unseen_done_sets_on_stop_and_clears_on_foreground_prompt_or_end() {
        let start = |st: &mut State, hwnd: i64| ev(st, json!({"hook_event_name":"SessionStart","session_id":"s1","cwd":"C:/p/x",
            "widget":{"claude_pid":null,"window_pid":9,"hwnd":hwnd}}), 0);
        let unseen = |st: &State| snapshot(st, 0, &SnapshotEnv::default()).sessions[0].unseen_done;
        let mut st = State::default();
        start(&mut st, 500);
        assert!(!unseen(&st));
        plain(&mut st, "UserPromptSubmit", 100);
        plain(&mut st, "Stop", 20_000);
        assert!(unseen(&st), "turn finished");
        reduce(&mut st, Input::Foreground(999), 21_000);
        assert!(unseen(&st), "another window in front: still unseen");
        tick_at(&mut st, 40_000, &[]);
        assert_eq!(sess(&st, "s1").own, Asleep);
        assert!(unseen(&st), "decaying to asleep does not clear it");
        assert!(!reduce(&mut st, Input::Foreground(500), 41_000).is_empty());
        assert!(!unseen(&st), "its window came to the front");
        // a new prompt clears it too
        reduce(&mut st, Input::Foreground(1), 49_000);
        plain(&mut st, "Stop", 50_000);
        assert!(unseen(&st));
        plain(&mut st, "UserPromptSubmit", 60_000);
        assert!(!unseen(&st));
        // finishing while its window is already in front is not news
        reduce(&mut st, Input::Foreground(500), 61_000);
        plain(&mut st, "Stop", 70_000);
        assert!(!unseen(&st));
        // background work keeps the turn open: not done, not unseen
        let mut st = State::default();
        start(&mut st, 500);
        ev(&mut st, json!({"hook_event_name":"Stop","session_id":"s1","background_tasks":[1]}), 5);
        assert!(!unseen(&st));
        // session end removes it
        plain(&mut st, "SessionEnd", 9);
        assert!(st.sessions.is_empty());
    }
    #[test] fn waiting_since_is_the_amber_start_and_null_otherwise() {
        let mut st = started();
        let w = |st: &State| snapshot(st, 0, &SnapshotEnv::default()).sessions[0].waiting_since_ms;
        assert_eq!(w(&st), None);
        ev(&mut st, json!({"hook_event_name":"PermissionRequest","session_id":"s1","tool_name":"Bash","tool_input":{"command":"x"}}), 1_000);
        assert_eq!(w(&st), None, "still inside the grace period");
        reduce(&mut st, Input::Refresh, 1_000 + PERMISSION_GRACE_MS);
        assert_eq!(w(&st), Some(1_000));
        reduce(&mut st, Input::Refresh, 9_000);
        assert_eq!(w(&st), Some(1_000), "stable while waiting");
        plain(&mut st, "Stop", 10_000);
        assert_eq!(w(&st), None);
    }
    fn bash_done(st: &mut State, event: &str, cmd: &str, resp: Value, now: u64) {
        ev(st, json!({"hook_event_name":event,"session_id":"s1","tool_name":"Bash","tool_use_id":"t","tool_input":{"command":cmd},"tool_response":resp}), now);
    }
    fn reaction(st: &State) -> Option<(ReactionKind, u64)> {
        snapshot(st, 0, &SnapshotEnv::default()).sessions[0].reaction.map(|r| (r.kind, r.at_ms))
    }
    #[test] fn reactions_detect_commit_push_tests_on_success_only() {
        use ReactionKind::*;
        let mut st = started();
        assert_eq!(reaction(&st), None);
        bash_done(&mut st, "PostToolUse", "git commit -m \"wip\"", json!({"stdout":"ok"}), 100);
        assert_eq!(reaction(&st), Some((Commit, 100)));
        bash_done(&mut st, "PostToolUse", "cargo test --lib", json!({}), 200);
        assert_eq!(reaction(&st), Some((Tests, 200)), "only the latest is kept");
        bash_done(&mut st, "PostToolUse", "git add -A && git commit -m x && git push origin main", json!({}), 300);
        assert_eq!(reaction(&st), Some((Push, 300)), "chained: push beats commit");
        bash_done(&mut st, "PostToolUse", "cd x && git  commit -am y && npm run test", json!({}), 400);
        assert_eq!(reaction(&st), Some((Commit, 400)), "commit beats tests, whitespace collapsed");
        // failures change nothing
        bash_done(&mut st, "PostToolUseFailure", "git push", json!({}), 500);
        bash_done(&mut st, "PostToolUse", "git push", json!({"is_error":true}), 600);
        bash_done(&mut st, "PostToolUse", "git push", json!({"interrupted":true}), 650);
        assert_eq!(reaction(&st), Some((Commit, 400)));
        // unrelated commands, lookalikes and other tools
        for c in ["git status", "git pushd", "echo hi", "cargo testing", "mypytest", "git log --grep push"] {
            bash_done(&mut st, "PostToolUse", c, json!({}), 700);
        }
        assert_eq!(reaction(&st), Some((Commit, 400)));
        ev(&mut st, json!({"hook_event_name":"PostToolUse","session_id":"s1","tool_name":"Read","tool_input":{"command":"git push"}}), 800);
        assert_eq!(reaction(&st), Some((Commit, 400)));
        for (c, k) in [("pytest -q", Tests), ("go test ./...", Tests), ("npx vitest run", Tests), ("dotnet test", Tests), ("pnpm test", Tests), ("yarn test", Tests), ("npx jest", Tests), ("mvn test", Tests), ("gradle test", Tests)] {
            assert_eq!(reaction_kind(c), Some(k), "{c}");
        }
        ev(&mut st, json!({"hook_event_name":"PostToolUse","session_id":"s1","tool_name":"PowerShell","tool_input":{"command":"git push"}}), 900);
        assert_eq!(reaction(&st), Some((Push, 900)), "PowerShell counts; a missing tool_response is a success");
    }
    #[test] fn sounds_input() {
        let mut st = State::default();
        reduce(&mut st, Input::Sounds(false), 0);
        assert!(!st.prefs.sounds_permission && !st.prefs.sounds_done);
    }
    #[test] fn aggregate_priority_and_tie_breaks() {
        let mut st = started();
        plain(&mut st, "UserPromptSubmit", 1);
        ev(&mut st, json!({"hook_event_name":"SubagentStart","session_id":"s1","agent_id":"a"}), 2);
        let agg = |st: &State| snapshot(st, 9, &SnapshotEnv::default()).sessions[0].state;
        assert_eq!(agg(&st), Thinking);
        ev(&mut st, json!({"hook_event_name":"PreToolUse","session_id":"s1","agent_id":"a","tool_name":"Grep"}), 3);
        assert_eq!(agg(&st), Searching, "active beats thinking");
        pre(&mut st, "Edit", "e", json!({}), 4);
        assert_eq!(agg(&st), Typing, "own tool wins ties");
        evp(&mut st, json!({"hook_event_name":"PermissionRequest","session_id":"s1","agent_id":"a","tool_name":"Bash"}), 5);
        assert_eq!(agg(&st), NeedsPermission);
        let mut st2 = started();
        plain(&mut st2, "StopFailure", 1);
        assert_eq!(agg(&st2), Error);
        plain(&mut st2, "Stop", 2);
        assert_eq!(agg(&st2), Done);
    }
    #[test] fn parse_rules() {
        assert!(Hook::parse(&json!([1])).is_err());
        assert!(Hook::parse(&json!({"session_id":"a"})).is_err());
        assert!(Hook::parse(&json!({"hook_event_name":"Stop"})).is_err());
        assert!(Hook::parse(&json!({"hook_event_name":"Weird","session_id":"a"})).unwrap().is_none());
        let h = Hook::parse(&json!({"hook_event_name":"Stop","session_id":"a","background_tasks":[],"session_crons":[1],"extra":1})).unwrap().unwrap();
        assert!(h.background_busy);
        let h = Hook::parse(&json!({"hook_event_name":"Stop","session_id":"a","background_tasks":[]})).unwrap().unwrap();
        assert!(!h.background_busy);
    }
}
