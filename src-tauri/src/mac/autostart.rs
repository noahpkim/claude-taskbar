//! Start at login via a per-user LaunchAgent.
use std::path::PathBuf;

fn plist() -> PathBuf { crate::config::home().join("Library/LaunchAgents/dev.claudetaskbar.widget.plist") }

pub fn is_enabled() -> bool { plist().is_file() }

pub fn set(enabled: bool) -> Result<(), String> {
    let path = plist();
    if !enabled {
        return match std::fs::remove_file(&path) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(format!("could not remove login item: {e}")),
            _ => Ok(()),
        };
    }
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    crate::config::write_atomic(&path, render(&exe.display().to_string()).as_bytes()).map_err(|e| format!("could not add login item: {e}"))
}

fn render(exe: &str) -> String {
    let exe = exe.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;");
    format!(r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
  <key>Label</key><string>dev.claudetaskbar.widget</string>
  <key>ProgramArguments</key><array><string>{exe}</string></array>
  <key>RunAtLoad</key><true/>
</dict></plist>
"#)
}

#[test]
fn path_is_xml_escaped() { assert!(render("/A & B/x").contains("<string>/A &amp; B/x</string>")); }
