//! Local Codex rate limits. Only the latest rollout in the three newest day folders is read.
use crate::model::{CodexUsage, Input, UsageWindow};
use serde_json::Value;
use std::fs::{self, File};
use std::io::{self, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

pub(crate) fn home() -> Option<PathBuf> {
    std::env::var_os("CODEX_HOME").filter(|v| !v.is_empty()).map(PathBuf::from)
        .or_else(|| Some(PathBuf::from(std::env::var_os("USERPROFILE")?).join(".codex")))
}

fn dirs(root: &Path, width: usize) -> impl Iterator<Item = PathBuf> {
    let mut paths: Vec<_> = fs::read_dir(root).into_iter().flatten().flatten().filter_map(|e| {
        let name = e.file_name();
        let s = name.to_str()?;
        (s.len() == width && s.bytes().all(|b| b.is_ascii_digit()) && e.file_type().ok()?.is_dir()).then(|| e.path())
    }).collect();
    paths.sort_unstable();
    paths.into_iter().rev()
}

fn newest(root: &Path) -> Option<(SystemTime, PathBuf)> {
    dirs(root, 4).flat_map(|y| dirs(&y, 2)).flat_map(|m| dirs(&m, 2)).take(3)
        .flat_map(|day| fs::read_dir(day).into_iter().flatten().flatten())
        .filter_map(|e| {
            let name = e.file_name();
            let s = name.to_str()?;
            if !s.starts_with("rollout-") || !s.ends_with(".jsonl") || !e.file_type().ok()?.is_file() { return None; }
            Some((e.metadata().ok()?.modified().ok()?, e.path()))
        }).max()
}

fn window(v: &Value, minutes: u64) -> Option<UsageWindow> {
    if v["window_minutes"].as_u64()? != minutes { return None; }
    let precise = v["used_percent"].as_f64()?.clamp(0.0, 100.0);
    let resets_at_ms = v["resets_at"].as_u64().and_then(|t| t.checked_mul(1000));
    Some(UsageWindow { pct: precise.round() as u8, precise, resets_at_ms })
}

impl CodexUsage {
    pub fn at(mut self, now: u64) -> Self {
        for w in [&mut self.five_hour, &mut self.seven_day].into_iter().flatten() {
            if w.resets_at_ms.is_some_and(|t| t <= now) { w.pct = 0; w.precise = 0.0; }
        }
        self
    }
}

fn parse(line: &[u8]) -> Option<CodexUsage> {
    if !line.windows(11).any(|w| w == b"token_count") { return None; }
    let row: Value = serde_json::from_slice(line).ok()?;
    let p = &row["payload"];
    if row["type"] != "event_msg" || p["type"] != "token_count" { return None; }
    let limits = &p["rate_limits"];
    let five_hour = window(&limits["primary"], 300);
    let seven_day = window(&limits["secondary"], 10080);
    if five_hour.is_none() && seven_day.is_none() { return None; }
    let timestamp = row["timestamp"].as_str()?;
    if !timestamp.is_ascii() { return None; }
    let observed_at_ms = crate::usage::parse_rfc3339_ms(timestamp)?;
    Some(CodexUsage { five_hour, seven_day, observed_at_ms, age_ms: 0, stale: false })
}

fn latest(mut file: File) -> io::Result<Option<CodexUsage>> {
    let mut pos = file.metadata()?.len();
    let mut buf = [0; 32768];
    let mut line = Vec::new();
    while pos > 0 {
        let n = pos.min(buf.len() as u64) as usize;
        pos -= n as u64;
        file.seek(SeekFrom::Start(pos))?;
        file.read_exact(&mut buf[..n])?;
        for &byte in buf[..n].iter().rev() {
            if byte == b'\n' {
                line.reverse();
                if let Some(u) = parse(&line) { return Ok(Some(u)); }
                line.clear();
            } else if line.len() < 1 << 20 {
                // Large tool outputs need not be buffered beyond 1 MiB.
                line.push(byte);
            }
        }
    }
    line.reverse();
    Ok(parse(&line))
}

pub fn spawn(tx: std::sync::mpsc::Sender<Input>) {
    let Some(root) = home().map(|h| h.join("sessions")) else { return };
    std::thread::spawn(move || {
        let mut previous = None;
        loop {
            let current = newest(&root);
            if current != previous {
                let result = match &current {
                    Some((_, path)) => File::open(path).and_then(latest),
                    None => Ok(None),
                };
                if let Ok(usage) = result {
                    if tx.send(Input::CodexUsageChanged(usage)).is_err() { break; }
                    previous = current;
                }
            }
            std::thread::sleep(Duration::from_secs(60));
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recent_days_cross_year_boundary_and_reverse_read_crosses_blocks() {
        let root = std::env::temp_dir().join(format!("ct-rollouts-{}", std::process::id()));
        for day in ["2025/12/29", "2025/12/30", "2025/12/31", "2026/01/01"] {
            fs::create_dir_all(root.join(day)).unwrap();
        }
        let path = root.join("2025/12/31/rollout-active.jsonl");
        let mut text = include_str!("../tests/fixtures/rollout-codex.jsonl").to_owned();
        text.push_str(&"x".repeat(65536));
        fs::write(&path, text).unwrap();
        fs::write(root.join("2025/12/29/rollout-old.jsonl"), "").unwrap();
        fs::write(root.join("2026/01/01/unrelated.jsonl"), "").unwrap();
        assert_eq!(newest(&root).unwrap().1, path);
        assert_eq!(latest(File::open(path).unwrap()).unwrap().unwrap().five_hour.unwrap().pct, 43);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn last_observation_survives_partial_tail_and_expires_without_new_writes() {
        let u = latest(File::open("tests/fixtures/rollout-codex.jsonl").unwrap()).unwrap().unwrap();
        assert_eq!(u.observed_at_ms, 1_700_000_000_123);
        assert_eq!(u.five_hour.unwrap().pct, 43);
        let expired = u.at(1_700_001_000_000);
        assert_eq!(expired.five_hour.unwrap().precise, 0.0);
        assert_eq!(expired.seven_day.unwrap().pct, 19);
        assert_eq!(u.at(1_700_100_000_000).seven_day.unwrap().pct, 0);
    }
}
