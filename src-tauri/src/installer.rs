//! Merges the widget's hooks into Claude Code and Codex hook files without touching anything else.
//! Safety order: validate -> backup -> write tmp -> re-parse and verify -> recheck original -> rename.
use crate::model::Source;
use serde_json::{json, Map, Value};
use std::fmt;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

pub struct InstallPlan { pub port: u16, pub token: String, pub exe: PathBuf }
#[derive(Debug, Default)]
pub struct Report { pub changed: bool, pub backup: Option<PathBuf>, pub events: Vec<String> }
impl Report {
    pub(crate) fn merge(&mut self, other: Report) {
        self.changed |= other.changed;
        self.backup = self.backup.take().or(other.backup);
        self.events.extend(other.events);
    }
}
#[derive(Debug, PartialEq)]
pub enum InstallStatus { NotInstalled, Installed, Partial(Vec<String>), PortOrTokenStale }
#[derive(Debug)]
pub enum InstallError { Invalid(String), Io(io::Error), Conflict, Verify(String) }
impl From<io::Error> for InstallError { fn from(e: io::Error) -> Self { InstallError::Io(e) } }
impl fmt::Display for InstallError {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Self::Invalid(s) => write!(f, "hook file not understood: {s}"),
            Self::Io(e) => write!(f, "{e}"),
            Self::Conflict => f.write_str("hook file changed while installing"),
            Self::Verify(s) => write!(f, "verification failed: {s}"),
        }
    }
}

/// (event, writes a "*" matcher)
const HTTP_EVENTS: [(&str, bool); 13] = [
    ("UserPromptSubmit", false), ("PreToolUse", true), ("PostToolUse", true), ("PostToolUseFailure", true),
    ("PermissionRequest", true), ("PermissionDenied", true), ("Notification", true), ("SubagentStart", false),
    ("SubagentStop", false), ("Stop", false), ("StopFailure", false), ("Interrupt", false), ("SessionEnd", false),
];

const CODEX_EVENTS: [&str; 10] = ["SessionStart", "UserPromptSubmit", "PreToolUse", "PermissionRequest",
    "PostToolUse", "SubagentStart", "SubagentStop", "Stop", "Interrupt", "SessionEnd"];

fn desired(event: &str, plan: &InstallPlan, source: Source) -> (Option<&'static str>, Value) {
    if source == Source::Codex || event == "SessionStart" {
        let exe = plan.exe.display().to_string();
        let cmd = match source {
            // macOS: both run hooks through sh
            Source::Codex if cfg!(not(windows)) => format!("\"{exe}\" --hook --codex"),
            // Codex runs hooks through PowerShell, where `"<path>" --args` is a parse error
            Source::Codex if exe.contains(' ') => format!("& \"{exe}\" --hook --codex"),
            Source::Codex => format!("{exe} --hook --codex"),
            Source::Claude => format!("\"{exe}\" --hook"),
        };
        return (None, json!({ "type": "command", "command": cmd, "timeout": 2 }));
    }
    let matcher = HTTP_EVENTS.iter().find(|e| e.0 == event).and_then(|e| e.1.then_some("*"));
    // token in a header, not the URL: Claude Code prints the URL when a hook fails
    (matcher, json!({ "type": "http", "url": format!("http://127.0.0.1:{}/h", plan.port), "timeout": 2,
        "headers": { "X-Taskbar-Token": plan.token } }))
}

fn all_events(source: Source) -> impl Iterator<Item = &'static str> {
    std::iter::once("SessionStart").chain(HTTP_EVENTS.iter().map(|e| e.0))
        .filter(move |ev| source == Source::Claude || CODEX_EVENTS.contains(ev))
}

fn is_ours(h: &Value, source: Source) -> bool {
    match h.get("type").and_then(Value::as_str) {
        Some("http") if source == Source::Claude => h.get("url").and_then(Value::as_str).is_some_and(|u| {
            let Some(rest) = u.strip_prefix("http://127.0.0.1:") else { return false };
            let Some((port, tail)) = rest.split_once("/h") else { return false };
            // `/h` (current) or `/h/<32 hex>` (older installs)
            // a bare `/h` must also carry our token header, so another local tool's hook on the same path is left alone
            let tail_ok = (tail.is_empty() && h.pointer("/headers/X-Taskbar-Token").is_some()) || tail.strip_prefix('/').is_some_and(|t| t.len() == 32 && t.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)));
            !port.is_empty() && port.bytes().all(|b| b.is_ascii_digit()) && tail_ok
        }),
        Some("command") => h.get("command").and_then(Value::as_str).is_some_and(|c| {
            // `"<path>\claude-taskbar.exe" --hook`, unquoted or `& "<path>"` for Codex; underscores tolerated so cargo's test binaries count too
            let cmd = c.trim_end();
            let Some(exe) = cmd.strip_suffix(" --hook").or_else(|| cmd.strip_suffix(" --hook --codex")) else { return false };
            let file = exe.trim_start_matches("& ").trim_matches('"').rsplit(['\\', '/']).next().unwrap_or("").to_ascii_lowercase().replace('_', "-");
            let file = file.strip_suffix(".exe").unwrap_or(&file); // macOS binaries have no extension
            file == "claude-taskbar" || file.strip_prefix("claude-taskbar-")
                .is_some_and(|hash| hash.len() == 16 && hash.bytes().all(|b| b.is_ascii_hexdigit()))
        }),
        _ => false,
    }
}

fn handlers(group: &Value) -> &[Value] {
    group.get("hooks").and_then(Value::as_array).map_or(&[], Vec::as_slice)
}

fn current(arr: &[Value], source: Source, matcher: Option<&str>, handler: &Value) -> bool {
    arr.iter().flat_map(|g| handlers(g)).filter(|h| is_ours(h, source)).count() == 1
        && arr.iter().any(|g| handlers(g).contains(handler) && g.get("matcher").and_then(Value::as_str) == matcher)
}

/// Removes our handlers from `arr`, dropping groups that only became empty because of us. True if any removed.
fn strip_ours(arr: &mut Vec<Value>, source: Source) -> bool {
    let mut removed = false;
    arr.retain_mut(|g| {
        let Some(hs) = g.get_mut("hooks").and_then(Value::as_array_mut) else { return true };
        let n = hs.len();
        hs.retain(|h| !is_ours(h, source));
        if hs.len() == n { return true; }
        removed = true;
        !hs.is_empty()
    });
    removed
}

struct Loaded { root: Map<String, Value>, indent: Vec<u8>, newline: bool, raw: Option<Vec<u8>>, stamp: Option<(u64, SystemTime)> }

/// Note: a UTF-8 BOM is dropped and numbers/escapes are re-serialised, so the text may differ while every value is equal.
fn load(path: &Path) -> Result<Loaded, InstallError> {
    // Stat BEFORE reading: a write that lands between the two makes the stamp stale, which commit() detects.
    let (raw, stamp) = match fs::metadata(path) {
        Ok(m) => (Some(fs::read(path)?), Some((m.len(), m.modified()?))),
        Err(e) if e.kind() == io::ErrorKind::NotFound => (None, None),
        Err(e) => return Err(e.into()),
    };
    let Some(bytes) = &raw else {
        return Ok(Loaded { root: Map::new(), indent: b"  ".to_vec(), newline: true, raw, stamp });
    };
    let text = std::str::from_utf8(bytes).map_err(|_| InstallError::Invalid("not UTF-8".into()))?;
    if text.trim().is_empty() {
        return Ok(Loaded { root: Map::new(), indent: b"  ".to_vec(), newline: true, raw, stamp });
    }
    let root = match serde_json::from_str::<Value>(text.trim_start_matches('\u{feff}')) {
        Ok(Value::Object(m)) => m,
        Ok(_) => return Err(InstallError::Invalid("root is not an object".into())),
        Err(e) => return Err(InstallError::Invalid(e.to_string())),
    };
    if let Some(h) = root.get("hooks") {
        let o = h.as_object().ok_or_else(|| InstallError::Invalid("`hooks` is not an object".into()))?;
        if let Some((k, _)) = o.iter().find(|(_, v)| !v.is_array()) {
            return Err(InstallError::Invalid(format!("hooks.{k} is not an array")));
        }
    }
    let indent = text.lines().find_map(|l| {
        let ws: String = l.chars().take_while(|c| *c == ' ' || *c == '\t').collect();
        (!ws.is_empty() && l[ws.len()..].starts_with('"')).then(|| ws.into_bytes())
    }).unwrap_or_else(|| b"  ".to_vec());
    let newline = text.ends_with('\n');
    Ok(Loaded { root, indent, newline, raw, stamp })
}

fn serialize(root: &Map<String, Value>, indent: &[u8], newline: bool) -> Vec<u8> {
    use serde::Serialize;
    let mut out = Vec::new();
    let mut ser = serde_json::Serializer::with_formatter(&mut out, serde_json::ser::PrettyFormatter::with_indent(indent));
    root.serialize(&mut ser).expect("serialize to Vec");
    if newline { out.push(b'\n'); }
    out
}

fn foreign_handlers(root: &Map<String, Value>, source: Source) -> Vec<(String, Value)> {
    let Some(hooks) = root.get("hooks").and_then(Value::as_object) else { return vec![] };
    hooks.iter().flat_map(|(ev, arr)| {
        arr.as_array().into_iter().flatten().flat_map(|g| handlers(g)).filter(|h| !is_ours(h, source)).map(move |h| (ev.clone(), h.clone()))
    }).collect()
}

fn timestamp() -> String {
    static SEQ: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let ms = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().subsec_millis();
    let n = SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed) % 1000;
    format!("{}-{ms:03}-{n:03}", timestamp_secs())
}

fn timestamp_secs() -> String {
    // UTC, yyyyMMdd-HHmmss (civil-from-days, no date crate)
    let secs = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs() as i64;
    let (days, rem) = (secs.div_euclid(86_400), secs.rem_euclid(86_400));
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + (m <= 2) as i64;
    format!("{y:04}{m:02}{d:02}-{:02}{:02}{:02}", rem / 3600, rem / 60 % 60, rem % 60)
}

fn backup(path: &Path, raw: &[u8]) -> Result<PathBuf, InstallError> {
    let name = path.file_name().unwrap().to_string_lossy().into_owned();
    let prefix = format!("{name}.claude-taskbar.bak.");
    // The very first original is kept forever (never rotated, never overwritten).
    let orig = path.with_file_name(format!("{name}.claude-taskbar.orig"));
    if !orig.exists() { fs::write(&orig, raw)?; }
    let bak = path.with_file_name(format!("{prefix}{}", timestamp()));
    fs::write(&bak, raw)?;
    let mut all: Vec<PathBuf> = fs::read_dir(path.parent().unwrap())?.flatten().map(|e| e.path())
        .filter(|p| p.file_name().is_some_and(|f| f.to_string_lossy().starts_with(&prefix))).collect();
    all.sort();
    for old in all.iter().rev().skip(3) { let _ = fs::remove_file(old); }
    Ok(bak)
}

/// Applies `edit` to a fresh read of the file and replaces it safely. `edit` returns the touched events.
fn commit(path: &Path, source: Source, edit: &dyn Fn(&mut Map<String, Value>) -> Vec<String>) -> Result<(Report, Vec<u8>), InstallError> {
    commit_key_with(path, source, "hooks", |l, root| {
        let events = edit(root);
        Ok((events, serialize(root, &l.indent, l.newline)))
    }, &|| {})
}

fn commit_key(path: &Path, source: Source, key: &str,
    edit: impl Fn(&Loaded, &mut Map<String, Value>) -> Result<(Vec<String>, Vec<u8>), InstallError>,
) -> Result<Report, InstallError> {
    commit_key_with(path, source, key, edit, &|| {}).map(|(report, _)| report)
}

/// Keep the written bytes separate from the logged report for rollback checks.
/// `before_replace` runs right after the backup, before the final bytes check (a test seam).
fn commit_key_with(path: &Path, source: Source, key: &str,
    edit: impl Fn(&Loaded, &mut Map<String, Value>) -> Result<(Vec<String>, Vec<u8>), InstallError>,
    before_replace: &dyn Fn(),
) -> Result<(Report, Vec<u8>), InstallError> {
    for attempt in 0..2 {
        let l = load(path)?;
        let mut new_root = l.root.clone();
        let (events, bytes) = edit(&l, &mut new_root)?;
        if new_root == l.root { return Ok((Report::default(), vec![])); }

        let tmp = path.with_extension("json.claude-taskbar.tmp");
        let result = (|| -> Result<Option<PathBuf>, InstallError> {
            if let Some(d) = path.parent() { fs::create_dir_all(d)?; }
            {
                let f = fs::File::create(&tmp)?;
                io::Write::write_all(&mut &f, &bytes)?;
                f.sync_all()?;
            }
            let back = load(&tmp)?.root;
            if back != new_root || back.iter().any(|(k, v)| k != key && l.root.get(k) != Some(v))
                || l.root.keys().any(|k| k != key && !back.contains_key(k)) {
                return Err(InstallError::Verify(format!("unexpected edits to {key} or adjacent keys")));
            }
            if foreign_handlers(&back, source) != foreign_handlers(&l.root, source) {
                return Err(InstallError::Verify("foreign hooks differ".into()));
            }
            let now = fs::metadata(path).ok().and_then(|m| Some((m.len(), m.modified().ok()?)));
            if now != l.stamp { return Err(InstallError::Conflict); }
            let bak = l.raw.as_deref().map(|r| backup(path, r)).transpose()?;
            before_replace();
            // The backup copy takes time: re-read so an edit made meanwhile is never overwritten.
            if fs::read(path).ok() != l.raw { return Err(InstallError::Conflict); }
            fs::rename(&tmp, path)?;
            Ok(bak)
        })();
        match result {
            Ok(backup) => return Ok((Report { changed: true, backup, events }, bytes)),
            Err(InstallError::Conflict) if attempt == 0 => { let _ = fs::remove_file(&tmp); }
            Err(e) => { let _ = fs::remove_file(&tmp); return Err(e); }
        }
    }
    Err(InstallError::Conflict)
}

// Find the original spelling (including escapes) without retaining unrelated settings in AppData.
fn statusline_span(text: &str) -> Result<std::ops::Range<usize>, InstallError> {
    let invalid = || InstallError::Invalid("cannot locate statusLine".into());
    let mut rest = text.split_once('{').ok_or_else(invalid)?.1;
    loop {
        let mut keys = serde_json::Deserializer::from_str(rest).into_iter::<String>();
        let key = keys.next().and_then(Result::ok).ok_or_else(invalid)?;
        rest = rest[keys.byte_offset()..].trim_start().strip_prefix(':').ok_or_else(invalid)?.trim_start();
        let mut values = serde_json::Deserializer::from_str(rest).into_iter::<serde::de::IgnoredAny>();
        values.next().and_then(Result::ok).ok_or_else(invalid)?;
        let start = text.len() - rest.len();
        if key == "statusLine" { return Ok(start..start + values.byte_offset()); }
        rest = rest[values.byte_offset()..].trim_start().strip_prefix(',').ok_or_else(invalid)?;
    }
}

/// Dormant until a Settings action explicitly requests installation.
pub fn install_statusline(settings: &Path, dir: &Path, exe: &Path, cfg: &crate::config::Config, user_toggled: bool)
    -> Result<Report, InstallError> {
    if !cfg.statusline_tap || !user_toggled { return Ok(Report::default()); }
    let saved = dir.join("statusline-orig.json");
    let wrapper = format!("\"{}\" --statusline", exe.display());
    commit_key(settings, Source::Claude, "statusLine", |l, root| {
        let mut text = String::from_utf8(l.raw.clone().unwrap_or_default()).map_err(|e| InstallError::Invalid(e.to_string()))?;
        let mut line = root.get("statusLine").cloned().unwrap_or_else(|| json!({"type":"command"}));
        let command = line["command"].as_str();
        if command == Some(&wrapper) && saved.is_file() { return Ok((vec![], vec![])); }
        if root.contains_key("statusLine") && (line["type"] != "command" || command.is_none_or(|c| c.trim_end().ends_with(" --statusline"))) {
            return Err(InstallError::Invalid("unsupported or already wrapped statusLine".into()));
        }
        let span = root.contains_key("statusLine").then(|| statusline_span(&text)).transpose()?;
        let original = span.clone().map(|r| &text[r]);
        let command = command.map(str::to_owned);
        line["command"] = json!(wrapper);
        let record = json!({"command": command, "original": original, "wrapper": line,
            "empty": (l.raw.is_some() && text.trim().is_empty()).then_some(&text)}).to_string();
        if let Some(r) = span {
            text.replace_range(r, &line.to_string());
        } else {
            if text.trim().is_empty() { text = "{}".into(); }
            let comma = if root.is_empty() { "" } else { "," };
            text.insert_str(text.find('{').unwrap() + 1, &format!("\"statusLine\":{line}{comma}"));
        }
        root.insert("statusLine".into(), line);
        // Not wrapped here, so any record on disk is stale (e.g. kept as a leftover); replace it.
        crate::config::write_atomic(&saved, record.as_bytes())?;
        Ok((vec!["statusLine".into()], text.into_bytes()))
    })
}

pub fn uninstall_statusline(settings: &Path, dir: &Path, cfg: &crate::config::Config, user_toggled: bool)
    -> Result<Report, InstallError> {
    let saved = dir.join("statusline-orig.json");
    if !cfg.statusline_tap || !user_toggled || !saved.try_exists()? { return Ok(Report::default()); }
    let invalid = |e: serde_json::Error| InstallError::Invalid(e.to_string());
    let record: Value = serde_json::from_slice(&fs::read(&saved)?).map_err(invalid)?;
    let report = commit_key(settings, Source::Claude, "statusLine", |l, root| {
        let line = root.get("statusLine").ok_or(InstallError::Conflict)?;
        if line != &record["wrapper"] || !line["command"].as_str().is_some_and(|s| s.ends_with(" --statusline")) {
            return Err(InstallError::Conflict);
        }
        let mut text = String::from_utf8(l.raw.clone().unwrap()).map_err(|e| InstallError::Invalid(e.to_string()))?;
        let span = statusline_span(&text)?;
        let original = record.get("original").ok_or(InstallError::Conflict)?;
        if let Some(raw) = original.as_str() {
            let old: Value = serde_json::from_str(raw).map_err(invalid)?;
            if !old["command"].is_string() || old["command"] != record["command"] { return Err(InstallError::Conflict); }
            text.replace_range(span, raw);
            root.insert("statusLine".into(), old);
        } else {
            if !original.is_null() || !record["command"].is_null() { return Err(InstallError::Conflict); }
            root.remove("statusLine");
            let start = text.find('{').unwrap() + 1;
            if let Some(empty) = record["empty"].as_str().filter(|s| root.is_empty() && s.trim().is_empty()) {
                text = empty.into();
            } else if &text[start..span.start] == "\"statusLine\":" && (root.is_empty() || text[span.end..].starts_with(',')) {
                text.replace_range(start..span.end + usize::from(text[span.end..].starts_with(',')), "");
            } else {
                return Ok((vec!["statusLine".into()], serialize(root, &l.indent, l.newline)));
            }
        }
        Ok((vec!["statusLine".into()], text.into_bytes()))
    })?;
    // Keep the record for wrappers already running.
    fs::rename(&saved, dir.join("statusline-orig.json.old"))?;
    Ok(report)
}

pub fn install(settings: &Path, plan: &InstallPlan) -> Result<Report, InstallError> {
    install_for(settings, plan, Source::Claude).map(|(report, _)| report)
}

pub(crate) fn install_for(settings: &Path, plan: &InstallPlan, source: Source) -> Result<(Report, Vec<u8>), InstallError> {
    commit(settings, source, &|root| {
        let hooks = root.entry("hooks").or_insert_with(|| Value::Object(Map::new())).as_object_mut().unwrap();
        let mut touched = vec![];
        for ev in all_events(source) {
            let (matcher, handler) = desired(ev, plan, source);
            let arr = hooks.entry(ev).or_insert_with(|| json!([])).as_array_mut().unwrap();
            if current(arr, source, matcher, &handler) { continue; }
            strip_ours(arr, source);
            let mut g = Map::new();
            if let Some(m) = matcher { g.insert("matcher".into(), json!(m)); }
            g.insert("hooks".into(), json!([handler]));
            arr.push(Value::Object(g));
            touched.push(ev.to_string());
        }
        touched
    })
}

pub fn uninstall(settings: &Path) -> Result<Report, InstallError> {
    uninstall_for(settings, Source::Claude).map(|(report, _)| report)
}

pub(crate) fn uninstall_for(settings: &Path, source: Source) -> Result<(Report, Vec<u8>), InstallError> {
    commit(settings, source, &|root| {
        let Some(hooks) = root.get_mut("hooks").and_then(Value::as_object_mut) else { return vec![] };
        let mut touched = vec![];
        for (ev, arr) in hooks.iter_mut() {
            if let Some(a) = arr.as_array_mut() { if strip_ours(a, source) { touched.push(ev.clone()); } }
        }
        // shortcut: an event array or `hooks` object that was already empty before us is dropped too
        for ev in &touched { if hooks.get(ev).and_then(Value::as_array).is_some_and(Vec::is_empty) { hooks.remove(ev); } }
        if !touched.is_empty() && hooks.is_empty() { root.remove("hooks"); }
        touched
    })
}

pub fn status(settings: &Path, plan: &InstallPlan) -> Result<InstallStatus, InstallError> {
    status_for(settings, plan, Source::Claude)
}

pub(crate) fn status_for(settings: &Path, plan: &InstallPlan, source: Source) -> Result<InstallStatus, InstallError> {
    let l = load(settings)?;
    let hooks = l.root.get("hooks").and_then(Value::as_object);
    let (mut any, mut stale, mut missing) = (false, false, vec![]);
    for ev in all_events(source) {
        let arr = hooks.and_then(|h| h.get(ev)).and_then(Value::as_array).map_or(&[][..], Vec::as_slice);
        if arr.iter().flat_map(handlers).any(|h| is_ours(h, source)) {
            any = true;
            let (matcher, handler) = desired(ev, plan, source);
            stale |= !current(arr, source, matcher, &handler);
        } else { missing.push(ev.to_string()); }
    }
    Ok(if !any { InstallStatus::NotInstalled } else if stale { InstallStatus::PortOrTokenStale }
       else if !missing.is_empty() { InstallStatus::Partial(missing) } else { InstallStatus::Installed })
}

#[cfg(test)]
mod tests {
    #[test]
    fn foreign_localhost_hook_without_our_token_is_not_ours() {
        use serde_json::json;
        let ours = json!({"type": "http", "url": "http://127.0.0.1:4545/h", "headers": {"X-Taskbar-Token": "t"}});
        let foreign = json!({"type": "http", "url": "http://127.0.0.1:4545/h"});
        assert!(super::is_ours(&ours, super::Source::Claude));
        assert!(!super::is_ours(&foreign, super::Source::Claude));
    }

    #[cfg(not(windows))]
    #[test] fn codex_hook_command_is_quoted_for_sh_and_recognised() {
        let plan = InstallPlan { port: 1, token: "t".into(), exe: "/Applications/My Apps/claude-taskbar.app/Contents/MacOS/claude-taskbar".into() };
        for source in [Source::Claude, Source::Codex] {
            let (_, h) = desired("SessionStart", &plan, source);
            assert!(h["command"].as_str().unwrap().starts_with("\"/Applications/My Apps/"));
            assert!(is_ours(&h, source));
        }
        assert!(!is_ours(&json!({"type":"command","command":"/usr/local/bin/other --hook"}), Source::Claude));
    }
    #[cfg(windows)]
    #[test] fn codex_hook_command_parses_in_powershell_and_old_form_is_still_ours() {
        let plan = |exe: &str| InstallPlan { port: 1, token: "t".into(), exe: exe.into() };
        let cmd = |exe: &str| desired("Stop", &plan(exe), Source::Codex).1["command"].as_str().unwrap().to_owned();
        assert_eq!(cmd(r"C:\apps\claude-taskbar.exe"), r"C:\apps\claude-taskbar.exe --hook --codex");
        assert_eq!(cmd(r"C:\My Apps\claude-taskbar.exe"), r#"& "C:\My Apps\claude-taskbar.exe" --hook --codex"#);
        for c in [cmd(r"C:\apps\claude-taskbar.exe"), cmd(r"C:\My Apps\claude-taskbar.exe"), r#""C:\old\claude-taskbar.exe" --hook --codex"#.into()] {
            assert!(is_ours(&json!({"type": "command", "command": c}), Source::Codex), "{c}");
        }
    }
    use super::*;

    #[test] fn codex_repairs_missing_subagent_hooks() {
        let dir = std::env::temp_dir().join(format!("ct-codex-hooks-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("hooks.json");
        let plan = InstallPlan { port: 1, token: "t".into(), exe: "claude-taskbar.exe".into() };
        let (_, bytes) = install_for(&path, &plan, Source::Codex).unwrap();
        let mut installed: Value = serde_json::from_slice(&bytes).unwrap();
        let hooks = installed["hooks"].as_object_mut().unwrap();
        for event in ["SubagentStart", "SubagentStop"] {
            assert_eq!(hooks.remove(event).unwrap(), hooks["SessionStart"]);
        }
        fs::write(&path, installed.to_string()).unwrap();
        let missing = vec!["SubagentStart".to_owned(), "SubagentStop".to_owned()];
        assert_eq!(status_for(&path, &plan, Source::Codex).unwrap(), InstallStatus::Partial(missing.clone()));
        assert_eq!(install_for(&path, &plan, Source::Codex).unwrap().0.events, missing);
        assert_eq!(status_for(&path, &plan, Source::Codex).unwrap(), InstallStatus::Installed);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn external_edit_before_replace_conflicts_without_writing() {
        let dir = std::env::temp_dir().join(format!("ct-race-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("settings.json");
        fs::write(&path, "{\"a\":1}").unwrap();
        let n = std::cell::Cell::new(0);
        // changes on every attempt, so the retry also loses the race
        let external = || { n.set(n.get() + 1); format!("{{\"a\":1,\"n\":{}}}", n.get()) };
        let r = commit_key_with(&path, Source::Claude, "statusLine", |l, root| {
            root.insert("statusLine".into(), json!({"type": "command"}));
            Ok((vec![], serialize(root, &l.indent, l.newline)))
        }, &|| fs::write(&path, external()).unwrap());
        assert!(matches!(r, Err(InstallError::Conflict)));
        assert_eq!(fs::read_to_string(&path).unwrap(), format!("{{\"a\":1,\"n\":{}}}", n.get()));
        let _ = fs::remove_dir_all(&dir);
    }
}
