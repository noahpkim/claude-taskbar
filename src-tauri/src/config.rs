//! %APPDATA%\claude-taskbar\config.json (override the directory with CLAUDE_TASKBAR_DIR).
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum MeterStyle { #[default] A, B, C, D }

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Show { #[default] Both, Pips, Usage }

fn or_default<'de, D: serde::Deserializer<'de>, T: serde::de::DeserializeOwned + Default>(d: D) -> Result<T, D::Error> {
    Ok(serde_json::from_value(serde_json::Value::deserialize(d)?).unwrap_or_default())
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Placement { #[default] Auto, Left, Right }

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Config {
    pub port: u16, pub token: String, pub first_run_done: bool,
    pub hooks_prompted: bool,
    pub statusline_tap: bool,
    // Settings window (ARCHITECTURE 15.1)
    pub sounds_permission: bool, pub sounds_done: bool,
    pub toast_permission: bool, pub toast_done: bool, pub toast_usage: bool,
    pub usage_warn_pct: u8,
    pub placement: Placement,
    pub monitor: Option<String>,
    /// Logical offsets from the display's work area origin, keyed by device name.
    pub float_positions: std::collections::HashMap<String, (i32, i32)>,
    /// project name -> accessory name
    pub accessories: std::collections::HashMap<String, String>,
    pub accessories_enabled: bool,
    #[serde(deserialize_with = "or_default")]
    pub show: Show,
    #[serde(deserialize_with = "or_default")]
    pub meter_style: MeterStyle,
}

impl Default for Config {
    fn default() -> Self {
        Config { placement: Placement::Auto, monitor: None, float_positions: Default::default(),
            port: 47800, token: String::new(), first_run_done: false, hooks_prompted: false, sounds_permission: true, sounds_done: true,
            toast_permission: true, toast_done: true, toast_usage: true, usage_warn_pct: 80, accessories: Default::default(),
            accessories_enabled: false, show: Show::Both, meter_style: MeterStyle::A, statusline_tap: false }
    }
}

/// What the Settings page reads and writes; startWithWindows lives in the registry, not in config.json.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Settings {
    pub sounds_permission: bool, pub sounds_done: bool,
    pub toast_permission: bool, pub toast_done: bool, pub toast_usage: bool,
    pub usage_warn_pct: u8, pub start_with_windows: bool,
    #[serde(default)]
    pub statusline_tap: bool,
    #[serde(default)]
    pub placement: Placement,
    #[serde(default)]
    pub monitor: Option<String>,
    #[serde(default)]
    pub accessories: std::collections::HashMap<String, String>,
    #[serde(default)]
    pub accessories_enabled: bool,
    #[serde(default)]
    pub show: Show,
    #[serde(default)]
    pub meter_style: MeterStyle,
}

impl Config {
    pub fn settings(&self, start_with_windows: bool) -> Settings {
        Settings { sounds_permission: self.sounds_permission, sounds_done: self.sounds_done, toast_permission: self.toast_permission,
            toast_done: self.toast_done, toast_usage: self.toast_usage, usage_warn_pct: self.usage_warn_pct.clamp(50, 95), start_with_windows,
            placement: self.placement, monitor: self.monitor.clone(), accessories: self.accessories.clone(),
            accessories_enabled: self.accessories_enabled, show: self.show, meter_style: self.meter_style, statusline_tap: self.statusline_tap }
    }
    pub fn apply(&mut self, s: &Settings) {
        self.sounds_permission = s.sounds_permission; self.sounds_done = s.sounds_done;
        self.toast_permission = s.toast_permission; self.toast_done = s.toast_done; self.toast_usage = s.toast_usage;
        self.usage_warn_pct = s.usage_warn_pct.clamp(50, 95);
        self.statusline_tap = s.statusline_tap;
        self.placement = s.placement;
        self.show = s.show;
        self.accessories_enabled = s.accessories_enabled; self.meter_style = s.meter_style;
        self.monitor = s.monitor.clone().filter(|id| !id.is_empty() && id.encode_utf16().count() < 32);
        // shortcut: bounded so a runaway page cannot grow config.json; 200 projects is plenty
        self.accessories = s.accessories.iter().take(200).map(|(k, v)| (k.chars().take(120).collect(), v.chars().take(40).collect())).collect();
    }
}

pub fn dir() -> PathBuf {
    if let Some(d) = std::env::var_os("CLAUDE_TASKBAR_DIR") { return d.into(); }
    #[cfg(target_os = "macos")]
    let base = home().join("Library/Application Support");
    #[cfg(not(target_os = "macos"))]
    let base = PathBuf::from(std::env::var_os("APPDATA").unwrap_or_default());
    base.join("claude-taskbar")
}

/// The user's home folder (empty when unset).
pub fn home() -> PathBuf {
    std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).unwrap_or_default().into()
}

#[cfg(windows)]
pub fn random_hex32() -> String {
    #[link(name = "advapi32")]
    extern "system" { fn SystemFunction036(buf: *mut u8, len: u32) -> u8; } // RtlGenRandom
    let mut b = [0u8; 16];
    let ok = unsafe { SystemFunction036(b.as_mut_ptr(), 16) };
    assert!(ok != 0, "OS RNG failed");
    b.iter().map(|x| format!("{x:02x}")).collect()
}
#[cfg(not(windows))]
pub fn random_hex32() -> String {
    let mut b = [0u8; 16];
    std::fs::File::open("/dev/urandom").and_then(|mut f| std::io::Read::read_exact(&mut f, &mut b)).expect("OS RNG failed");
    b.iter().map(|x| format!("{x:02x}")).collect()
}

/// Atomic write: tmp file + rename.
pub fn write_atomic(path: &std::path::Path, bytes: &[u8]) -> std::io::Result<()> {
    if let Some(d) = path.parent() { std::fs::create_dir_all(d)?; }
    let tmp = path.with_extension("tmp");
    let mut f = std::fs::File::create(&tmp)?;
    std::io::Write::write_all(&mut f, bytes)?;
    f.sync_all()?; // a crash must not leave an empty file that loads as defaults
    std::fs::rename(&tmp, path)
}

pub fn save(c: &Config) -> std::io::Result<()> {
    write_atomic(&dir().join("config.json"), &serde_json::to_vec_pretty(c)?)
}

fn valid_token(t: &str) -> bool {
    t.len() == 32 && t.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// Missing or unreadable file => defaults. The token is stable: config.json wins, then the token the last
/// run published in endpoint.json (so a lost config does not orphan installed hooks), and only then a new one.
pub fn load() -> Config { load_in(&dir()) }

fn load_in(dir: &std::path::Path) -> Config {
    let path = dir.join("config.json");
    let bytes = std::fs::read(&path).ok();
    // PowerShell 5.1 and some editors write a UTF-8 BOM
    let raw = bytes.as_deref().and_then(|b| serde_json::from_slice::<serde_json::Value>(b.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(b)).ok());
    if bytes.is_some() && raw.is_none() {
        // keep an unreadable file for the user instead of silently overwriting their settings with defaults
        let _ = std::fs::copy(&path, dir.join("config.json.unreadable"));
    }
    let mut c: Config = raw.clone().and_then(|v| serde_json::from_value(v).ok()).unwrap_or_default();
    if raw.as_ref().is_some_and(|v| v.get("accessoriesEnabled").is_none()) {
        c.accessories_enabled = !c.accessories.is_empty();
    }
    // the old single Sounds switch becomes both sound flags
    if let Some(old) = raw.as_ref().and_then(|v| v["sounds"].as_bool()).filter(|_| raw.as_ref().is_some_and(|v| v.get("soundsPermission").is_none())) {
        c.sounds_permission = old; c.sounds_done = old;
    }
    c.usage_warn_pct = c.usage_warn_pct.clamp(50, 95);
    if !valid_token(&c.token) {
        let old = std::fs::read(dir.join("endpoint.json")).ok()
            .and_then(|b| serde_json::from_slice::<serde_json::Value>(&b).ok())
            .and_then(|v| v["token"].as_str().map(str::to_owned))
            .filter(|t| valid_token(t));
        c.token = old.unwrap_or_else(random_hex32);
        if let Err(e) = write_atomic(&dir.join("config.json"), &serde_json::to_vec_pretty(&c).unwrap_or_default()) {
            eprintln!("could not save generated token: {e}");
        }
    }
    c
}

#[cfg(test)]
mod tests {
    use super::*;
    fn load_json(json: &str) -> Config {
        let dir = std::env::temp_dir().join(format!("ct-cfg-{}", random_hex32()));
        write_atomic(&dir.join("config.json"), json.as_bytes()).unwrap();
        let c = load_in(&dir);
        std::fs::remove_dir_all(dir).unwrap();
        c
    }
    #[test] fn hooks_prompted_defaults_off_and_survives_uninstall() {
        let mut c = load_json(r#"{"firstRunDone":true}"#);
        assert!(!c.hooks_prompted);
        c.hooks_prompted = true;
        c.first_run_done = false;
        assert!(load_json(&serde_json::to_string(&c).unwrap()).hooks_prompted);
    }
    #[test] fn bom_config_loads_and_unreadable_config_is_kept() {
        let dir = std::env::temp_dir().join(format!("ct-bom-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("config.json"), b"\xEF\xBB\xBF{\"meterStyle\":\"d\",\"firstRunDone\":true}").unwrap();
        let c = load_in(&dir);
        assert_eq!((c.meter_style, c.first_run_done), (MeterStyle::D, true));
        std::fs::write(dir.join("config.json"), b"{ broken").unwrap();
        load_in(&dir);
        assert_eq!(std::fs::read(dir.join("config.json.unreadable")).unwrap(), b"{ broken");
        std::fs::remove_dir_all(dir).unwrap();
    }
    #[test] fn legacy_config_with_accessories_enables_them() {
        let c = load_json(r#"{"accessories":{"api":"headphones"}}"#);
        assert!(c.settings(false).accessories_enabled);
        assert_eq!(c.accessories["api"], "headphones");
    }
    #[test] fn legacy_config_without_accessories_stays_off() {
        assert!(!load_json("{}").accessories_enabled);
        assert!(!load_json(r#"{"accessories":{}}"#).accessories_enabled);
        assert!(load_json(r#"{"accessoriesEnabled":true}"#).accessories_enabled);
    }
    #[test] fn explicit_accessories_enabled_false_wins_over_non_empty_map() {
        let c = load_json(r#"{"accessoriesEnabled":false,"accessories":{"api":"headphones"}}"#);
        assert!(!c.accessories_enabled);
        assert_eq!(c.accessories["api"], "headphones");
    }
    #[test] fn show_defaults_to_both_and_round_trips_through_settings() {
        let mut c = load_json(r#"{"port":1234}"#);
        assert_eq!((c.settings(false).show, c.port), (Show::Both, 1234));
        for (show, wire) in [(Show::Pips, "pips"), (Show::Usage, "usage"), (Show::Both, "both")] {
            c.apply(&Settings { show, ..c.settings(false) });
            let json = serde_json::to_value(&c).unwrap();
            assert_eq!(json["show"], wire);
            assert_eq!(load_json(&json.to_string()).settings(false).show, show);
        }
        let c = load_json(r#"{"show":"future","port":1234}"#);
        assert_eq!((c.show, c.port), (Show::Both, 1234));
    }
    #[test] fn meter_style_defaults_to_a_and_round_trips_c_and_d() {
        let mut c = load_json("{}");
        assert_eq!(c.meter_style, MeterStyle::A);
        for (style, wire) in [(MeterStyle::B, "b"), (MeterStyle::C, "c"), (MeterStyle::D, "d")] {
            c.apply(&Settings { meter_style: style, ..c.settings(false) });
            let json = serde_json::to_value(&c).unwrap();
            assert_eq!(json["meterStyle"], wire);
            assert_eq!(load_json(&json.to_string()).settings(false).meter_style, style);
        }
    }
    #[test] fn unknown_meter_style_falls_back_to_default() {
        for bad in [r#""future""#, "null", "42"] {
            let c = load_json(&format!(r#"{{"meterStyle":{bad},"port":1234}}"#));
            assert_eq!((c.meter_style, c.port), (MeterStyle::A, 1234));
        }
    }
    #[test] fn statusline_tap_defaults_off_and_round_trips() {
        let mut c = load_json("{}");
        assert!(!c.settings(false).statusline_tap);
        for enabled in [true, false] {
            let mut wire = serde_json::to_value(c.settings(false)).unwrap();
            wire["statuslineTap"] = enabled.into();
            c.apply(&serde_json::from_value(wire).unwrap());
            let stored = load_json(&serde_json::to_string(&c).unwrap()).settings(false);
            assert_eq!(serde_json::to_value(stored).unwrap()["statuslineTap"], enabled);
        }
    }
    #[test] fn placement_defaults_and_round_trips() {
        let mut c: Config = serde_json::from_str("{}").unwrap();
        assert_eq!((c.placement, &c.monitor), (Placement::Auto, &None));
        let mut s = c.settings(false);
        s.placement = Placement::Right;
        s.monitor = Some(r"\\.\DISPLAY2".into());
        c.apply(&s);
        let back: Config = serde_json::from_value(serde_json::to_value(c).unwrap()).unwrap();
        assert_eq!(back.settings(false), s);
        assert_eq!(serde_json::to_value(s).unwrap()["placement"], "right");
    }
    #[test] fn accessories_round_trip_through_settings_and_config_json() {
        let mut c = Config::default();
        assert!(c.settings(false).accessories.is_empty(), "default {{}}");
        let mut s = c.settings(false);
        s.accessories.insert("api-server".into(), "headphones".into());
        c.apply(&s);
        let back: Config = serde_json::from_str(&serde_json::to_string(&c).unwrap()).unwrap();
        assert_eq!(back.settings(true).accessories, s.accessories);
        let wire = serde_json::to_value(back.settings(true)).unwrap();
        assert_eq!(wire["accessories"]["api-server"], "headphones");
        // a page that does not know the field leaves it empty; an old config.json without it loads as {}
        let old: Settings = serde_json::from_str(r#"{"soundsPermission":true,"soundsDone":true,"toastPermission":true,"toastDone":true,"toastUsage":true,"usageWarnPct":80,"startWithWindows":false}"#).unwrap();
        assert!(old.accessories.is_empty());
        assert_eq!(old.show, Show::Both);
        assert!(!old.statusline_tap);
        assert!(serde_json::from_str::<Config>(r#"{"port":1}"#).unwrap().accessories.is_empty());
    }
    #[test] fn token_is_32_lower_hex() {
        let t = random_hex32();
        assert!(t.len() == 32 && t.bytes().all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase()));
        assert_ne!(t, random_hex32());
    }
    #[test] fn token_survives_a_lost_config_via_endpoint_json_and_never_rotates() {
        let d = std::env::temp_dir().join(format!("ct-cfg-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let first = load_in(&d).token;
        assert_eq!(load_in(&d).token, first, "stable across loads");
        std::fs::remove_file(d.join("config.json")).unwrap();
        std::fs::write(d.join("endpoint.json"), format!(r#"{{"port":1,"token":"{first}","pid":1}}"#)).unwrap();
        assert_eq!(load_in(&d).token, first, "recovered from endpoint.json");
        std::fs::write(d.join("config.json"), b"{ broken").unwrap();
        assert_eq!(load_in(&d).token, first, "corrupt config does not rotate it either");
    }
    #[test] fn defaults_fill_missing_keys() {
        let c: Config = serde_json::from_str(r#"{"port":1}"#).unwrap();
        assert_eq!((c.port, c.sounds_done, c.toast_usage, c.usage_warn_pct, c.first_run_done), (1, true, true, 80, false));
    }
    #[test] fn legacy_sounds_off_silences_both_chimes_and_warn_pct_is_clamped() {
        let d = std::env::temp_dir().join(format!("ct-cfg2-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join("config.json"), r#"{"sounds":false,"usageWarnPct":10}"#).unwrap();
        let c = load_in(&d);
        assert_eq!((c.sounds_permission, c.sounds_done, c.toast_done, c.usage_warn_pct), (false, false, true, 50));
        let mut c = c;
        c.apply(&Settings { usage_warn_pct: 200, sounds_done: true, ..c.settings(false) });
        assert_eq!((c.usage_warn_pct, c.sounds_done, c.sounds_permission), (95, true, false));
    }
}
