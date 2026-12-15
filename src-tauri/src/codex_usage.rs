//! Local Codex rate limits from live transcripts, falling back to recent rollouts.
use crate::model::{CodexUsage, Input, UsageWindow};
use serde_json::Value;
use std::collections::HashMap;
use std::fs::{self, File};
use std::io::{self, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};

pub(crate) fn home() -> Option<PathBuf> {
    std::env::var_os("CODEX_HOME").filter(|v| !v.is_empty()).map(PathBuf::from)
        .or_else(|| Some(crate::config::home()).filter(|h| !h.as_os_str().is_empty()).map(|h| h.join(".codex")))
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

fn recent_rollouts(root: &Path) -> impl Iterator<Item = PathBuf> {
    let mut rollouts: Vec<_> = dirs(root, 4).flat_map(|y| dirs(&y, 2)).flat_map(|m| dirs(&m, 2)).take(3)
        .flat_map(|day| fs::read_dir(day).into_iter().flatten().flatten())
        .filter_map(|e| {
            let name = e.file_name();
            let s = name.to_str()?;
            if !s.starts_with("rollout-") || !s.ends_with(".jsonl") || !e.file_type().ok()?.is_file() { return None; }
            Some((e.metadata().ok()?.modified().ok()?, e.path()))
        }).collect();
    rollouts.sort_unstable();
    let base = root.canonicalize().ok();
    rollouts.into_iter().rev().take(20).filter_map(move |(_, path)| {
        let base = base.as_ref()?;
        let path = path.canonicalize().ok()?;
        path.starts_with(base).then_some(path)
    })
}

fn under(path: &Path, root: &Path) -> bool {
    if !cfg!(windows) { return path.starts_with(root); }
    let mut parts = path.components();
    root.components().all(|r| parts.next().is_some_and(|p| {
        p == r || p.as_os_str().to_string_lossy().to_lowercase() == r.as_os_str().to_string_lossy().to_lowercase()
    }))
}

fn live_sources(paths: &[PathBuf], root: &Path) -> impl Iterator<Item = PathBuf> {
    let base = root.canonicalize().ok();
    let mut live: Vec<_> = paths.iter().filter_map(|p| {
        let base = base.as_ref()?;
        // Reject unrelated hook paths before probing them, then check resolved links too.
        if !under(p, root) && !under(p, base) { return None; }
        let resolved = p.canonicalize().ok()?;
        if !resolved.starts_with(base) { return None; }
        let meta = resolved.metadata().ok()?;
        if !meta.is_file() { return None; }
        Some((meta.modified().ok()?, resolved))
    }).collect();
    live.sort_unstable();
    live.into_iter().rev().map(|(_, path)| path)
}

fn sources<'a>(paths: &[PathBuf], root: &'a Path) -> impl Iterator<Item = PathBuf> + 'a {
    live_sources(paths, root).chain(std::iter::once(root).flat_map(recent_rollouts))
}

fn window(v: &Value, minutes: u64) -> Option<UsageWindow> {
    if v["window_minutes"].as_u64()? != minutes { return None; }
    let precise = v["used_percent"].as_f64()?.clamp(0.0, 100.0);
    let resets_at_ms = v["resets_at"].as_u64().and_then(|t| t.checked_mul(1000));
    Some(UsageWindow { pct: precise.round() as u8, precise, resets_at_ms })
}

impl CodexUsage {
    pub fn at(mut self, now: u64) -> Self {
        self.age_ms = now.saturating_sub(self.observed_at_ms);
        self.stale = self.age_ms > 600_000;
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

const SCAN_LIMIT: u64 = 4 * 1024 * 1024;

fn latest(mut file: File) -> io::Result<Option<CodexUsage>> {
    let mut pos = file.metadata()?.len();
    let start = pos.saturating_sub(SCAN_LIMIT);
    let mut buf = [0; 32768];
    let mut line = Vec::new();
    while pos > start {
        let n = (pos - start).min(buf.len() as u64) as usize;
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
    if start != 0 { return Ok(None); } // the first line in the tail may be incomplete
    line.reverse();
    Ok(parse(&line))
}

type Cache = HashMap<(PathBuf, u64, SystemTime), Option<CodexUsage>>;

fn read_usage(paths: &[PathBuf], root: &Path, cache: &mut Cache) -> io::Result<Option<CodexUsage>> {
    // Retain only sources visited this pass, including those with no limits.
    let previous = std::mem::take(cache);
    let mut read = |path: &Path| -> io::Result<Option<CodexUsage>> {
        let meta = path.metadata()?;
        let key = (path.to_owned(), meta.len(), meta.modified()?);
        let usage = match previous.get(&key).or_else(|| cache.get(&key)) {
            Some(value) => *value,
            None => latest(File::open(path)?)?,
        };
        cache.insert(key, usage);
        Ok(usage)
    };
    let mut error = None;
    for path in sources(paths, root) {
        match read(&path) {
            Ok(Some(usage)) => return Ok(Some(usage)),
            Ok(None) => {}
            Err(err) => { error.get_or_insert(err); }
        }
    }
    error.map_or(Ok(None), Err)
}

pub fn spawn(tx: std::sync::mpsc::Sender<Input>, paths: Arc<Mutex<Vec<PathBuf>>>) {
    let Some(root) = home().map(|h| h.join("sessions")) else { return };
    std::thread::spawn(move || {
        let mut previous = None;
        let mut cache = Cache::new();
        loop {
            let live = paths.lock().unwrap().clone();
            if let Ok(usage) = read_usage(&live, &root, &mut cache) {
                if usage != previous && tx.send(Input::CodexUsageChanged(usage)).is_err() { break; }
                previous = usage;
            }
            std::thread::sleep(Duration::from_secs(60));
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn with_rollout(check: impl FnOnce(&Path, PathBuf)) {
        let dir = std::env::temp_dir().join(format!("ct-source-{}", crate::config::random_hex32()));
        let root = dir.join("sessions");
        let rollout = root.join("2026/01/01/rollout-test.jsonl");
        fs::create_dir_all(rollout.parent().unwrap()).unwrap();
        fs::write(&rollout, include_bytes!("../tests/fixtures/rollout-codex.jsonl")).unwrap();
        check(&root, rollout.canonicalize().unwrap());
        fs::remove_dir_all(dir).unwrap();
    }

    fn transcript(root: &Path, name: &str, seconds: u64) -> PathBuf {
        let path = root.join(name);
        File::create(&path).unwrap().set_modified(SystemTime::UNIX_EPOCH + Duration::from_secs(seconds)).unwrap();
        path
    }

    #[test] fn pick_source_prefers_session_transcript_over_newer_rollout() {
        with_rollout(|root, _| {
            let live = transcript(root, "live.jsonl", 100);
            assert_eq!(sources(std::slice::from_ref(&live), root).next(), Some(live.canonicalize().unwrap()));
        });
    }
    #[test] fn pick_source_picks_most_recently_modified_of_several() {
        with_rollout(|root, _| {
            let live = transcript(root, "a.jsonl", 200);
            let expected = live.canonicalize().unwrap();
            assert_eq!(sources(&[live, transcript(root, "z.jsonl", 100)], root).next(), Some(expected));
        });
    }
    #[test] fn pick_source_falls_back_to_newest_rollout_when_no_session_path() {
        with_rollout(|root, rollout| assert_eq!(sources(&[], root).next(), Some(rollout)));
    }
    #[test] fn pick_source_ignores_missing_transcript_file() {
        with_rollout(|root, rollout| assert_eq!(sources(&[root.join("missing")], root).next(), Some(rollout)));
    }
    #[test] fn pick_source_rejects_path_outside_codex_home() {
        with_rollout(|root, rollout| {
            let outside = transcript(root, "../outside.jsonl", 100);
            assert_eq!(sources(&[outside], root).next(), Some(rollout));
        });
    }
    #[cfg(windows)]
    #[test] fn live_path_ignores_windows_case_and_separator_differences() {
        with_rollout(|root, _| {
            let live = transcript(root, "live.jsonl", 100);
            let mixed = live.to_str().unwrap().replace("sessions", "SESSIONS").replace('\\', "/");
            assert_eq!(sources(&[mixed.into()], root).next(), Some(live.canonicalize().unwrap()));
        });
    }
    #[test] fn unchanged_rollout_reuses_cached_miss_until_metadata_changes() {
        with_rollout(|root, path| {
            let mut cache = Cache::new();
            let data = fs::read(&path).unwrap();
            fs::write(&path, vec![b' '; data.len()]).unwrap();
            let stamp = path.metadata().unwrap().modified().unwrap();
            assert_eq!(read_usage(&[], root, &mut cache).unwrap(), None);
            fs::write(&path, data).unwrap();
            let set_time = |time| File::options().write(true).open(&path).unwrap().set_modified(time).unwrap();
            set_time(stamp);
            assert_eq!(read_usage(&[], root, &mut cache).unwrap(), None);
            set_time(stamp + Duration::from_secs(10));
            assert_eq!(read_usage(&[], root, &mut cache).unwrap().unwrap().five_hour.unwrap().pct, 43);
        });
    }
    #[test] fn empty_newest_rollout_preserves_the_older_observation() {
        with_rollout(|root, path| {
            let older = root.join("2026/01/01/rollout-older.jsonl");
            fs::rename(path, &older).unwrap();
            File::options().write(true).open(&older).unwrap().set_modified(SystemTime::UNIX_EPOCH).unwrap();
            let next_day = root.join("2026/01/02");
            fs::create_dir_all(&next_day).unwrap();
            transcript(&next_day, "rollout-newest.jsonl", 100);
            let usage = read_usage(&[], root, &mut Cache::new()).unwrap().unwrap();
            assert_eq!(usage.five_hour.unwrap().pct, 43);
            assert_eq!(usage.observed_at_ms, 1_700_000_000_123);
            assert!(usage.at(1_700_000_601_123).stale);
        });
    }
    #[test] fn rollout_search_stops_after_twenty_files() {
        with_rollout(|root, path| {
            File::options().write(true).open(&path).unwrap().set_modified(SystemTime::UNIX_EPOCH).unwrap();
            for seconds in 1..=20 {
                transcript(path.parent().unwrap(), &format!("rollout-{seconds}.jsonl"), seconds);
            }
            let mut cache = Cache::new();
            assert_eq!(read_usage(&[], root, &mut cache).unwrap(), None);
            assert_eq!(cache.len(), 20);
        });
    }
    #[test] fn huge_tail_without_limits_stops_before_older_reading() {
        with_rollout(|_, path| {
            File::options().write(true).open(&path).unwrap().set_len(12 * SCAN_LIMIT).unwrap();
            let mut file = File::open(path).unwrap();
            assert_eq!(latest(file.try_clone().unwrap()).unwrap(), None);
            assert_eq!(file.stream_position().unwrap(), 11 * SCAN_LIMIT + 32768);
        });
    }
    #[test] fn empty_session_transcript_falls_back_to_rollout_limits() {
        with_rollout(|root, _| {
            let usage = read_usage(&[transcript(root, "empty.jsonl", 100)], root, &mut Cache::new()).unwrap().unwrap();
            assert_eq!(usage.five_hour.unwrap().pct, 43);
        });
    }
    #[test] fn empty_newest_session_tries_other_live_limits_before_rollout() {
        with_rollout(|root, _| {
            let older = root.join("older.jsonl");
            fs::write(&older, include_str!("../tests/fixtures/rollout-codex.jsonl").lines().next().unwrap()).unwrap();
            File::options().write(true).open(&older).unwrap().set_modified(SystemTime::UNIX_EPOCH).unwrap();
            let usage = read_usage(&[older, transcript(root, "empty.jsonl", 100)], root, &mut Cache::new()).unwrap().unwrap();
            assert_eq!(usage.five_hour.unwrap().pct, 1);
        });
    }

    #[test]
    fn codex_usage_at_sets_age_and_stale_after_10_min() {
        let u = latest(File::open("tests/fixtures/rollout-codex.jsonl").unwrap()).unwrap().unwrap();
        for age in [599_000, 600_000, 601_000] {
            let view = u.at(u.observed_at_ms + age);
            assert_eq!((view.age_ms, view.stale), (age, age > 600_000));
        }
    }

    #[test]
    fn codex_usage_age_never_underflows_on_future_observed_at() {
        let u = latest(File::open("tests/fixtures/rollout-codex.jsonl").unwrap()).unwrap().unwrap();
        assert_eq!(u.at(u.observed_at_ms - 1).age_ms, 0);
    }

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
        assert_eq!(recent_rollouts(&root).next(), Some(path.canonicalize().unwrap()));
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
