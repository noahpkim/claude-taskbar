//! Hook setup and the separately opted-in Claude Code status line wrapper.
use crate::model::Source;
use crate::config::{self, Config};
use crate::installer::{self, InstallError, InstallPlan, InstallStatus, Report};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, PartialEq)]
pub enum HooksState { Installed, NotInstalled, Outdated, Failed(String) }

impl HooksState {
    pub fn text(&self) -> String {
        match self {
            Self::Installed if codex_path().is_some() => "Hooks installed. Review new or changed Codex hooks in /hooks.".into(),
            Self::Installed => "Hooks installed".into(),
            Self::NotInstalled => "Hooks not installed".into(),
            Self::Outdated => "Hooks out of date".into(),
            Self::Failed(e) => format!("Setup failed: {e}"),
        }
    }
}

/// %USERPROFILE%\.claude\settings.json; CLAUDE_TASKBAR_SETTINGS overrides it (tests, dry runs).
pub fn settings_path() -> PathBuf {
    if let Some(p) = std::env::var_os("CLAUDE_TASKBAR_SETTINGS") { return p.into(); }
    crate::config::home().join(".claude").join("settings.json")
}

pub fn plan(cfg: &Config) -> InstallPlan {
    InstallPlan { port: cfg.port, token: cfg.token.clone(), exe: std::env::current_exe().unwrap_or_default() }
}

fn codex_path() -> Option<PathBuf> {
    crate::codex_usage::home().filter(|p| p.is_dir()).map(|p| p.join("hooks.json"))
}

pub fn state(settings: &Path, plan: &InstallPlan) -> HooksState {
    let claude = installer::status(settings, plan);
    let codex = codex_path().map(|path| installer::status_for(&path, plan, Source::Codex));
    match (claude, codex) {
        (Err(e), _) => HooksState::Failed(e.to_string()),
        (_, Some(Err(e))) => HooksState::Failed(format!("Codex hooks.json: {e}")),
        (Ok(InstallStatus::Installed), None | Some(Ok(InstallStatus::Installed))) => HooksState::Installed,
        (Ok(InstallStatus::NotInstalled), None | Some(Ok(InstallStatus::NotInstalled))) => HooksState::NotInstalled,
        _ => HooksState::Outdated,
    }
}

fn rollback_on_error(writes: Vec<(&Path, Report, Vec<u8>)>, cause: InstallError) -> InstallError {
    let mut failures = vec![];
    for (path, report, written) in writes.into_iter().rev() {
        if !report.changed { continue; }
        let result = match fs::read(path) {
            Ok(current) if current == written => match report.backup {
                Some(backup) => fs::rename(backup, path),
                None => fs::remove_file(path), // created by this operation
            },
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
            _ => Err(std::io::Error::other("file changed since our write")),
        };
        if let Err(e) = result { failures.push(format!("{}: {e}", path.display())); }
    }
    if failures.is_empty() { return cause; }
    InstallError::Verify(format!("{cause}. Rollback needs a manual check: {}", failures.join(", ")))
}

fn save_config(cfg: &Config) -> Result<(), InstallError> {
    config::save(cfg).map_err(|e| { eprintln!("could not save config: {e}"); e.into() })
}

#[derive(PartialEq)]
enum Action { Install, Uninstall, CliUninstall }

fn change_hooks(settings: &Path, cfg: &mut Config, action: Action) -> Result<Report, InstallError> {
    let p = plan(cfg);
    let codex = codex_path();
    let files = [(Some(settings), Source::Claude), (codex.as_deref(), Source::Codex)];
    if action != Action::CliUninstall {
        for (path, source) in files {
            if let Some(path) = path { installer::status_for(path, &p, source)?; }
        }
    }
    let mut writes = vec![];
    let mut failures = vec![];
    for (path, source) in files {
        let Some(path) = path else { continue };
        let result = if action == Action::Install { installer::install_for(path, &p, source) }
            else { installer::uninstall_for(path, source) };
        match result {
            Ok((report, bytes)) => writes.push((path, report, bytes)),
            Err(e) if action == Action::CliUninstall => failures.push(format!("{}: {e}", path.display())),
            Err(e) => return Err(rollback_on_error(writes, e)),
        }
    }
    let before = cfg.first_run_done;
    cfg.first_run_done = action == Action::Install;
    if let Err(e) = save_config(cfg) {
        cfg.first_run_done = before;
        let err = rollback_on_error(writes, e);
        if action != Action::CliUninstall { return Err(err); }
        failures.push(format!("config.json: {err}"));
    } else if failures.is_empty() {
        let mut report = Report::default();
        for (_, r, _) in writes { report.merge(r); }
        return Ok(report);
    }
    Err(std::io::Error::other(failures.join("\n")).into())
}

/// Explicit user action. Remembers the approval so later launches may repair stale entries.
pub fn install(settings: &Path, cfg: &mut Config) -> Result<Report, InstallError> {
    change_hooks(settings, cfg, Action::Install)
}

pub fn uninstall(settings: &Path, cfg: &mut Config) -> Result<Report, InstallError> {
    change_hooks(settings, cfg, Action::Uninstall)
}

/// At startup: if the user approved the hooks before but port/token/exe changed, repair them.
/// Never installs from scratch (that needs the explicit action above).
pub fn repair_if_approved(settings: &Path, cfg: &Config) -> Option<Result<Report, InstallError>> {
    if !cfg.first_run_done { return None; }
    let p = plan(cfg);
    let mut report = None;
    for (path, source) in [(Some(settings.to_owned()), Source::Claude), (codex_path(), Source::Codex)] {
        let Some(path) = path else { continue };
        if matches!(installer::status_for(&path, &p, source), Ok(InstallStatus::PortOrTokenStale | InstallStatus::Partial(_))) {
            match installer::install_for(&path, &p, source) {
                Ok((r, _)) => report.get_or_insert_with(Report::default).merge(r),
                Err(e) => return Some(Err(e)),
            }
        }
    }
    report.map(Ok)
}

/// Both installer gates need approval, including while restoring the original command.
pub fn change_statusline(settings: &Path, cfg: &mut Config, enabled: bool) -> Result<Report, InstallError> {
    let mut approved = cfg.clone();
    approved.statusline_tap = true;
    let report = if enabled {
        installer::install_statusline(settings, &config::dir(), &std::env::current_exe()?, &approved, true)?
    } else {
        installer::uninstall_statusline(settings, &config::dir(), &approved, true)?
    };
    cfg.statusline_tap = enabled;
    Ok(report)
}

/// Apply settings and persist them; if the save fails, undo any status line change so disk and settings.json agree.
pub fn apply_and_save(path: &Path, cfg: &mut Config, s: &config::Settings, save: impl FnOnce(&Config) -> std::io::Result<()>) -> Result<(), String> {
    let before = cfg.clone();
    let tap_changed = s.statusline_tap != cfg.statusline_tap;
    if tap_changed {
        change_statusline(path, cfg, s.statusline_tap).map_err(|e| format!("Status line setup failed: {e}"))?;
    }
    cfg.apply(s);
    if let Err(e) = save(cfg) {
        if tap_changed {
            if let Err(u) = change_statusline(path, cfg, before.statusline_tap) { eprintln!("could not undo status line change: {u}"); }
        }
        *cfg = before;
        return Err(format!("could not save settings: {e}"));
    }
    Ok(())
}

/// Scriptable setup, usable when the widget cannot start.
pub fn cli(args: &[String]) -> i32 {
    #[cfg(windows)]
    unsafe { crate::win32::AttachConsole(0xFFFF_FFFF); } // print into the parent console, if any
    let enable = args.iter().any(|a| a == "--install-statusline");
    let disable = args.iter().any(|a| a == "--uninstall-statusline");
    let installing = args.iter().any(|a| a == "--install-hooks");
    let removing = args.iter().any(|a| a == "--uninstall-hooks");
    if (enable && disable) || ((enable || disable) && (installing || removing)) {
        println!("failed: conflicting setup flags");
        return 1;
    }
    let mut cfg = config::load();
    let path = settings_path();
    let res = if enable || disable {
        change_statusline(&path, &mut cfg, enable).and_then(|r| { config::save(&cfg)?; Ok(r) })
    } else if installing { install(&path, &mut cfg) } else { change_hooks(&path, &mut cfg, Action::CliUninstall) };
    match res {
        Ok(r) => {
            println!("ok: changed={} backup={:?} file={}", r.changed, r.backup, path.display());
            if installing { println!("{}", HooksState::Installed.text()); }
            0
        }
        Err(e) => { println!("failed: {e}"); 1 }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    // These tests share process-wide settings overrides.
    static ENV: std::sync::Mutex<()> = std::sync::Mutex::new(());
    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("ct-hooks-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        std::env::set_var("CODEX_HOME", d.join("codex"));
        std::env::set_var("CLAUDE_TASKBAR_DIR", &d);
        d.join("settings.json")
    }
    fn cfg(token: &str) -> Config { Config { token: token.into(), ..Config::default() } }
    const T1: &str = "11111111111111111111111111111111";
    const T2: &str = "22222222222222222222222222222222";

    #[test] fn statusline_toggle_wraps_and_restores_only_on_success() {
        let _guard = ENV.lock().unwrap();
        let path = tmp("statusline");
        let mut c = cfg(T1);
        std::fs::write(&path, "{ broken").unwrap();
        assert!(change_statusline(&path, &mut c, true).is_err());
        assert!(!c.settings(false).statusline_tap);
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "{ broken");

        let original = r#"{"statusLine": { "type": "command", "command": "echo hi" }, "theme":"dark"}"#;
        std::fs::write(&path, original).unwrap();
        assert!(change_statusline(&path, &mut c, true).unwrap().changed);
        assert!(c.settings(false).statusline_tap);
        let wrapped = std::fs::read_to_string(&path).unwrap();
        assert!(wrapped.contains(" --statusline"));
        std::fs::write(&path, original).unwrap();
        assert!(change_statusline(&path, &mut c, false).is_err());
        assert!(c.statusline_tap);
        std::fs::write(&path, wrapped).unwrap();
        assert!(change_statusline(&path, &mut c, false).unwrap().changed);
        assert!(!c.settings(false).statusline_tap);
        assert_eq!(std::fs::read_to_string(path).unwrap(), original);
    }

    #[test] fn failed_save_undoes_statusline_change() {
        let _guard = ENV.lock().unwrap();
        let path = tmp("save-rollback");
        let original = r#"{"theme":"dark"}"#;
        std::fs::write(&path, original).unwrap();
        let mut c = cfg(T1);
        let mut s = c.settings(false);
        s.statusline_tap = true;
        let fail = |_: &Config| Err(std::io::Error::other("disk full"));
        assert!(apply_and_save(&path, &mut c, &s, fail).unwrap_err().contains("could not save"));
        assert!(!c.statusline_tap);
        assert_eq!(std::fs::read_to_string(&path).unwrap(), original);
        assert!(apply_and_save(&path, &mut c, &s, |_| Ok(())).is_ok());
        assert!(c.statusline_tap);
        assert!(std::fs::read_to_string(&path).unwrap().contains(" --statusline"));
    }

    #[test] fn statusline_cli_persists_only_successful_changes() {
        let _guard = ENV.lock().unwrap();
        let path = tmp("statusline-cli");
        let previous = std::env::var_os("CLAUDE_TASKBAR_SETTINGS");
        std::env::set_var("CLAUDE_TASKBAR_SETTINGS", &path);
        let install = || cli(&["--install-statusline".into()]);
        std::fs::write(&path, "invalid").unwrap();
        assert_eq!(install(), 1);
        assert!(!config::load().statusline_tap);
        std::fs::write(&path, "{}").unwrap();
        assert_eq!(install(), 0);
        assert!(config::load().statusline_tap);
        assert_eq!(cli(&["--uninstall-statusline".into()]), 0);
        assert!(!config::load().statusline_tap);
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "{}");
        if let Some(p) = previous { std::env::set_var("CLAUDE_TASKBAR_SETTINGS", p); }
        else { std::env::remove_var("CLAUDE_TASKBAR_SETTINGS"); }
    }

    #[test] fn install_needs_the_explicit_call_and_uninstall_restores() {
        let _guard = ENV.lock().unwrap();
        let p = tmp("flow");
        let original = r#"{"theme":"dark","hooks":{"Stop":[{"hooks":[{"type":"command","command":"echo hi"}]}]}}"#;
        std::fs::write(&p, original).unwrap();
        let mut c = cfg(T1);
        assert_eq!(state(&p, &plan(&c)), HooksState::NotInstalled);
        assert!(repair_if_approved(&p, &c).is_none(), "never installs on its own");
        assert_eq!(std::fs::read_to_string(&p).unwrap(), original, "untouched");
        install(&p, &mut c).unwrap();
        assert!(c.first_run_done);
        assert_eq!(state(&p, &plan(&c)), HooksState::Installed);
        uninstall(&p, &mut c).unwrap();
        assert!(!c.first_run_done);
        let a: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&p).unwrap()).unwrap();
        let b: serde_json::Value = serde_json::from_str(original).unwrap();
        assert_eq!(a, b, "uninstall leaves the user's settings as they were");
    }

    #[test] fn repair_only_after_approval_and_only_when_stale() {
        let _guard = ENV.lock().unwrap();
        let p = tmp("repair");
        std::fs::write(&p, "{}").unwrap();
        let mut c = cfg(T1);
        install(&p, &mut c).unwrap();
        assert!(repair_if_approved(&p, &c).is_none(), "up to date: nothing to do");
        let mut moved = cfg(T2);
        moved.first_run_done = true;
        assert_eq!(state(&p, &plan(&moved)), HooksState::Outdated);
        assert!(repair_if_approved(&p, &moved).unwrap().unwrap().changed);
        assert_eq!(state(&p, &plan(&moved)), HooksState::Installed);
        moved.first_run_done = false; // user uninstalled: stale entries are left alone
        let mut other = cfg(T1);
        other.first_run_done = false;
        assert!(repair_if_approved(&p, &other).is_none());
    }

    #[test] fn codex_merges_repairs_and_removes_only_widget_commands() {
        use serde_json::{json, Value};
        let _guard = ENV.lock().unwrap();
        let p = tmp("codex");
        let mut c = cfg(T1);
        let home = p.parent().unwrap().join("codex");
        install(&p, &mut c).unwrap();
        assert!(!home.exists());
        std::fs::create_dir(&home).unwrap();
        let file = home.join("hooks.json");
        let foreign = json!({"type":"command","command":"other-tool.exe --hook"});
        let old = json!({"hooks":{"SessionStart":[{"hooks":[foreign,
            {"type":"command","command":"\"C:\\old\\claude-taskbar.exe\" --hook"}]}]}});
        let original = old.to_string();
        std::fs::write(&file, &original).unwrap();
        let read = || serde_json::from_slice::<Value>(&std::fs::read(&file).unwrap()).unwrap();
        assert_eq!(state(&p, &plan(&c)), HooksState::Outdated);
        let r = repair_if_approved(&p, &c).unwrap().unwrap();
        assert_eq!(std::fs::read_to_string(r.backup.unwrap()).unwrap(), original);
        let installed = read();
        let hooks = installed["hooks"].as_object().unwrap();
        assert_eq!(hooks.len(), 10);
        let exe = plan(&c).exe.display().to_string();
        let cmd = if cfg!(windows) { format!("{exe} --hook --codex") } else { format!("\"{exe}\" --hook --codex") };
        for event in ["SessionStart","UserPromptSubmit","PreToolUse","PermissionRequest","PostToolUse","SubagentStart","SubagentStop","Stop","Interrupt","SessionEnd"] {
            assert_eq!(hooks[event].as_array().unwrap().last().unwrap(),
                &json!({"hooks":[{"type":"command","command":cmd,"timeout":2}]}));
        }
        assert_eq!(hooks["SessionStart"][0]["hooks"], json!([foreign]));
        assert!(!install(&p, &mut c).unwrap().changed);
        assert!(repair_if_approved(&p, &c).is_none());
        assert_eq!(state(&p, &plan(&c)), HooksState::Installed);
        uninstall(&p, &mut c).unwrap();
        assert_eq!(read(), json!({"hooks":{"SessionStart":[{"hooks":[foreign]}]}}));
        assert!(!uninstall(&p, &mut c).unwrap().changed);
    }

    #[test] fn broken_settings_reports_failure_and_stays_untouched() {
        let _guard = ENV.lock().unwrap();
        let p = tmp("broken");
        std::fs::write(&p, "{ not json").unwrap();
        let c = cfg(T1);
        assert!(matches!(state(&p, &plan(&c)), HooksState::Failed(_)));
        let mut c = c;
        assert!(install(&p, &mut c).is_err());
        assert_eq!(std::fs::read_to_string(&p).unwrap(), "{ not json");
        assert!(!c.first_run_done);
    }

    #[test] fn malformed_codex_hooks_fail_before_claude_settings_change() {
        let _guard = ENV.lock().unwrap();
        let p = tmp("codex-bad");
        let original = r#"{"theme":"dark"}"#;
        std::fs::write(&p, original).unwrap();
        let home = p.parent().unwrap().join("codex");
        std::fs::create_dir(&home).unwrap();
        std::fs::write(home.join("hooks.json"), "{ not json").unwrap();
        let mut c = cfg(T1);
        assert!(install(&p, &mut c).is_err());
        assert!(!c.first_run_done);
        assert_eq!(std::fs::read_to_string(&p).unwrap(), original);
        assert_eq!(std::fs::read_to_string(home.join("hooks.json")).unwrap(), "{ not json");
        assert!(uninstall(&p, &mut c).is_err());
        assert_eq!(std::fs::read_to_string(&p).unwrap(), original);
    }

    #[test] fn rollback_preserves_edits_to_existing_and_new_files() {
        let _guard = ENV.lock().unwrap();
        let path = tmp("edited");
        let p = plan(&cfg(T1));
        for existing in [false, true] {
            if existing { fs::write(&path, "{}").unwrap(); }
            let (report, written) = installer::install_for(&path, &p, Source::Claude).unwrap();
            let mut edited = written.clone();
            edited.push(b' ');
            fs::write(&path, &edited).unwrap();
            let cause = InstallError::Invalid("broken hooks.json".into());
            let err = rollback_on_error(vec![(&path, report, written)], cause).to_string();
            assert!(err.contains("settings.json") && err.contains("file changed") && err.contains("manual check"));
            assert_eq!(fs::read(&path).unwrap(), edited);
        }
    }

    #[test] fn cli_uninstall_removes_hooks_from_each_valid_file() {
        let _guard = ENV.lock().unwrap();
        let path = tmp("cli-uninstall");
        let home = path.parent().unwrap().join("codex");
        fs::create_dir(&home).unwrap();
        let hooks = home.join("hooks.json");
        let previous = std::env::var_os("CLAUDE_TASKBAR_SETTINGS");
        std::env::set_var("CLAUDE_TASKBAR_SETTINGS", &path);
        for (bad, good) in [(&hooks, &path), (&path, &hooks)] {
            install(&path, &mut cfg(T1)).unwrap();
            fs::write(bad, "{ broken").unwrap();
            assert_eq!(cli(&["--uninstall-hooks".into()]), 1);
            assert_eq!(fs::read_to_string(bad).unwrap(), "{ broken");
            assert_eq!(fs::read_to_string(good).unwrap().trim(), "{}");
            assert!(!config::load().first_run_done);
            fs::write(bad, "{}").unwrap();
        }
        if let Some(p) = previous { std::env::set_var("CLAUDE_TASKBAR_SETTINGS", p); }
        else { std::env::remove_var("CLAUDE_TASKBAR_SETTINGS"); }
    }

    #[test] fn failed_config_save_restores_both_files_and_approval() {
        let _guard = ENV.lock().unwrap();
        let path = tmp("config-failure");
        let home = path.parent().unwrap().join("codex");
        fs::create_dir(&home).unwrap();
        let hooks = home.join("hooks.json");
        let original = r#"{"theme":"dark"}"#;
        fs::write(&path, original).unwrap();
        let mut c = cfg(T1);
        let blocked = config::dir().join("config.tmp");
        fs::create_dir(&blocked).unwrap();
        assert!(install(&path, &mut c).is_err());
        assert!(!c.first_run_done && !hooks.exists());
        assert_eq!(fs::read_to_string(&path).unwrap(), original);

        fs::remove_dir(&blocked).unwrap();
        install(&path, &mut c).unwrap();
        let installed = [fs::read(&path).unwrap(), fs::read(&hooks).unwrap()];
        fs::create_dir(&blocked).unwrap();
        assert!(uninstall(&path, &mut c).is_err());
        assert!(c.first_run_done && config::load().first_run_done);
        assert_eq!([fs::read(&path).unwrap(), fs::read(&hooks).unwrap()], installed);
    }

    #[test] fn failed_second_write_restores_the_first_file() {
        let _guard = ENV.lock().unwrap();
        let p = tmp("codex-write");
        let home = p.parent().unwrap().join("codex");
        std::fs::create_dir(&home).unwrap();
        let hooks = home.join("hooks.json");
        std::fs::write(&hooks, "{}").unwrap();
        // a directory squats on the temp file name, so the Codex write fails after the Claude one succeeded
        std::fs::create_dir(home.join("hooks.json.claude-taskbar.tmp")).unwrap();
        let mut c = cfg(T1);
        let original = r#"{"theme":"dark"}"#;
        std::fs::write(&p, original).unwrap();
        assert!(install(&p, &mut c).is_err());
        assert_eq!(std::fs::read_to_string(&p).unwrap(), original);
        assert_eq!(std::fs::read_to_string(&hooks).unwrap(), "{}");
        // same for a Claude file that did not exist before
        std::fs::remove_file(&p).unwrap();
        assert!(install(&p, &mut c).is_err());
        assert!(!p.exists());
        // and for uninstall
        std::fs::remove_dir(home.join("hooks.json.claude-taskbar.tmp")).unwrap();
        std::fs::write(&p, original).unwrap();
        install(&p, &mut c).unwrap();
        let installed = std::fs::read(&p).unwrap();
        std::fs::create_dir(home.join("hooks.json.claude-taskbar.tmp")).unwrap();
        assert!(uninstall(&p, &mut c).is_err());
        assert_eq!(std::fs::read(&p).unwrap(), installed);
    }
}
