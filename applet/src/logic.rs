// SPDX-License-Identifier: GPL-3.0-only
//! Pure logic shared by the panel and the settings window (no UI, unit-tested).
use std::path::PathBuf;

/// What the daemon is doing, from `$XDG_RUNTIME_DIR/holas/state` (`<state> <pid>`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    Off,
    Idle,
    Recording,
    Busy,
}

/// `alive`: the daemon holds its lock (a killed one leaves its last state behind).
pub fn parse_state(text: Option<&str>, alive: bool) -> State {
    match text.and_then(|t| t.split_whitespace().next()) {
        Some("idle") if alive => State::Idle,
        Some("recording") if alive => State::Recording,
        Some("busy") if alive => State::Busy,
        _ => State::Off,
    }
}

/// Inside Flatpak: then the daemon is ours to start, and lives in `/app`.
pub fn in_flatpak() -> bool {
    std::path::Path::new("/.flatpak-info").exists()
}

/// The daemon holds an flock on `lock` while it runs. Unlike its pid, the lock is seen
/// from every panel's Flatpak sandbox.
pub fn daemon_alive() -> bool {
    let Ok(f) = std::fs::File::open(run_dir().join("lock")) else {
        return false;
    };
    matches!(f.try_lock_shared(), Err(std::fs::TryLockError::WouldBlock))
}

/// Each panel runs its own Flatpak sandbox; `app/<id>` is the runtime dir they all share.
pub fn run_dir() -> PathBuf {
    let base =
        std::env::var_os("XDG_RUNTIME_DIR").map_or_else(|| PathBuf::from("/tmp"), PathBuf::from);
    match std::env::var("FLATPAK_ID") {
        Ok(id) => base.join("app").join(id),
        Err(_) => base.join("holas"),
    }
}

pub fn config_dir() -> PathBuf {
    std::env::var_os("HOME")
        .map_or_else(|| PathBuf::from("."), PathBuf::from)
        .join(".config")
}

pub fn config_path() -> PathBuf {
    config_dir().join("holas/config.toml")
}

pub fn dict_path() -> PathBuf {
    config_dir().join("holas/dict.txt")
}

pub fn shortcuts_path() -> PathBuf {
    config_dir().join("cosmic/com.system76.CosmicSettings.Shortcuts/v1/custom")
}

pub fn daemon_bin() -> PathBuf {
    if in_flatpak() {
        return PathBuf::from("/app/bin/holas");
    }
    config_dir().with_file_name(".local/bin/holas")
}

/// The daemon's config.toml as the applet shows it; defaults match `holas/config.py`.
#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    pub hotkey: String,
    pub paste_keys: String,
    pub model: String,
    pub min_duration: f64,
    pub enabled: bool,
    pub sounds: bool,
    pub postprocess_enabled: bool,
    pub postprocess: String,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            hotkey: "ctrl+shift+space".into(),
            paste_keys: "ctrl+shift+v".into(),
            model: "gigaam-v3-e2e-rnnt".into(),
            min_duration: 0.3,
            enabled: true,
            sounds: false,
            postprocess_enabled: false,
            postprocess: String::new(),
        }
    }
}

pub fn read_settings(text: &str) -> Result<Settings, String> {
    let t: toml::Table = text.parse().map_err(|e: toml::de::Error| e.to_string())?;
    let d = Settings::default();
    let s = |k: &str, d: String| t.get(k).and_then(|v| v.as_str()).map_or(d, String::from);
    let b = |k: &str, d: bool| t.get(k).and_then(toml::Value::as_bool).unwrap_or(d);
    Ok(Settings {
        hotkey: s("hotkey", d.hotkey),
        paste_keys: s("paste_keys", d.paste_keys),
        model: s("model", d.model),
        min_duration: t
            .get("min_duration")
            .and_then(|v| v.as_float().or_else(|| v.as_integer().map(|i| i as f64)))
            .unwrap_or(d.min_duration),
        enabled: b("enabled", d.enabled),
        sounds: b("sounds", d.sounds),
        postprocess_enabled: b("postprocess_enabled", d.postprocess_enabled),
        postprocess: s("postprocess", d.postprocess),
    })
}

/// `text` with `key` set to `value`; other keys are kept. Broken TOML is an error, never overwritten.
/// Edits in place, so the user's comments and key order survive.
pub fn write_setting(text: &str, key: &str, value: toml_edit::Value) -> Result<String, String> {
    let mut doc: toml_edit::DocumentMut = text
        .parse()
        .map_err(|e: toml_edit::TomlError| e.to_string())?;
    doc[key] = toml_edit::value(value);
    Ok(doc.to_string())
}

/// The daemon's `ctrl+shift+space` as COSMIC's shortcut modifiers and key.
pub fn cosmic_combo(combo: &str) -> Option<(Vec<&'static str>, String)> {
    let parts: Vec<&str> = combo.split('+').collect();
    let (key, mods) = parts.split_last()?;
    let mods = mods
        .iter()
        .map(|m| match *m {
            "ctrl" => Some("Ctrl"),
            "shift" => Some("Shift"),
            "alt" => Some("Alt"),
            "super" => Some("Super"),
            _ => None,
        })
        .collect::<Option<Vec<_>>>()?;
    let key = match *key {
        "space" => "space".to_string(),
        k if k.len() == 1 && k.chars().all(|c| c.is_ascii_alphanumeric()) => k.to_string(),
        k if k.starts_with('f') && k[1..].parse::<u8>().is_ok_and(|n| (1..=12).contains(&n)) => {
            k.to_uppercase()
        }
        _ => return None,
    };
    Some((mods, key))
}

/// The order COSMIC writes modifiers in.
const COSMIC_ORDER: [&str; 4] = ["Super", "Ctrl", "Alt", "Shift"];

/// The action of a system default shortcut (`defaults`, one entry per line:
/// `(modifiers: [Super, Alt], key: "Escape"): Terminate,`) on these modifiers and key.
fn default_taken(
    defaults: &str,
    same_mods: &dyn Fn(Vec<String>) -> bool,
    key: &str,
) -> Option<String> {
    defaults.lines().find_map(|l| {
        let l = l.trim();
        let rest = l.strip_prefix("(modifiers: [")?;
        let (mods, rest) = rest.split_once(']')?;
        let rest = rest.strip_prefix(", key: \"")?;
        let (k, rest) = rest.split_once('"')?;
        let action = rest.strip_prefix("): ")?.trim_end_matches(',');
        let mods = mods
            .split(',')
            .map(str::trim)
            .filter(|m| !m.is_empty())
            .map(String::from)
            .collect();
        (k == key && same_mods(mods)).then(|| action.to_string())
    })
}

pub fn defaults_path() -> PathBuf {
    PathBuf::from("/usr/share/cosmic/com.system76.CosmicSettings.Shortcuts/v1/defaults")
}

pub const SWALLOW_DESCRIPTION: &str = "holas (dictation, swallowed)";

#[derive(Debug, PartialEq, Eq)]
pub enum Swallow {
    /// Another shortcut (by its description, or its action) already uses the combo.
    Taken(String),
    /// The combo can't be written as a COSMIC shortcut.
    Unsupported,
}

/// One `(modifiers, key, description): action,` entry of COSMIC's `custom` shortcuts file.
struct Entry<'a> {
    lines: &'a [&'a str],
}

impl Entry<'_> {
    fn field(&self, name: &str) -> Option<String> {
        self.lines.iter().find_map(|l| {
            let rest = l.trim().strip_prefix(name)?;
            let start = rest.find('"')? + 1;
            let end = start + rest[start..].find('"')?;
            Some(rest[start..end].to_string())
        })
    }

    fn mods(&self) -> Vec<String> {
        let mut out = Vec::new();
        let mut inside = false;
        for l in self.lines {
            let t = l.trim();
            if t.starts_with("modifiers:") {
                inside = !t.ends_with("],");
                continue;
            }
            if inside {
                if t.starts_with(']') {
                    inside = false;
                } else {
                    out.push(t.trim_end_matches(',').to_string());
                }
            }
        }
        out
    }

    fn label(&self) -> String {
        self.field("description:").unwrap_or_else(|| {
            let last = self.lines.last().map_or("", |l| l.trim());
            last.trim_start_matches("):")
                .trim()
                .trim_end_matches(',')
                .to_string()
        })
    }
}

/// COSMIC's shortcuts file with our "swallow" entry moved to `combo` (the compositor then eats
/// the combo, so a held Space isn't typed into apps; holas still sees it via evdev).
pub fn swallow(ron: &str, defaults: &str, combo: &str) -> Result<String, Swallow> {
    let (mut mods, key) = cosmic_combo(combo).ok_or(Swallow::Unsupported)?;
    mods.sort_by_key(|m| COSMIC_ORDER.iter().position(|o| o == m));
    let same_mods = |other: Vec<String>| {
        let mut other = other;
        other.sort();
        let mut ours: Vec<String> = mods.iter().map(|m| (*m).to_string()).collect();
        ours.sort();
        other == ours
    };
    if let Some(action) = default_taken(defaults, &same_mods, &key) {
        return Err(Swallow::Taken(action));
    }
    let lines: Vec<&str> = ron.lines().collect();
    let mut keep: Vec<&str> = Vec::new();
    let mut i = 0;
    while i < lines.len() {
        if lines[i].trim() == "(" {
            let end = (i..lines.len())
                .find(|&j| lines[j].trim_start().starts_with("):"))
                .unwrap_or(lines.len() - 1);
            let entry = Entry {
                lines: &lines[i..=end],
            };
            if entry.field("description:").as_deref() != Some(SWALLOW_DESCRIPTION) {
                if entry.field("key:").as_deref() == Some(key.as_str()) && same_mods(entry.mods()) {
                    return Err(Swallow::Taken(entry.label()));
                }
                keep.extend_from_slice(&lines[i..=end]);
            }
            i = end + 1;
        } else {
            keep.push(lines[i]);
            i += 1;
        }
    }
    let close = keep
        .iter()
        .rposition(|l| l.trim() == "}")
        .ok_or(Swallow::Unsupported)?;
    let mut block = String::from("    (\n        modifiers: [\n");
    for m in &mods {
        block += &format!("            {m},\n");
    }
    block += &format!(
        "        ],\n        key: \"{key}\",\n        description: Some(\"{SWALLOW_DESCRIPTION}\"),\n    ): Spawn(\"true\"),"
    );
    let mut out: Vec<String> = keep[..close].iter().map(|l| (*l).to_string()).collect();
    out.push(block);
    out.extend(keep[close..].iter().map(|l| (*l).to_string()));
    Ok(out.join("\n") + "\n")
}

#[derive(Debug)]
pub enum HotkeyError {
    Config(String),
    Shortcut(Swallow),
}

/// New config.toml and COSMIC `custom` texts for a dictation hotkey change, or why not.
/// Both are computed before either is written: a broken config must not leave the old
/// combo unswallowed and the new one eaten by the compositor with nothing behind it.
pub fn plan_hotkey_change(
    config: &str,
    custom: &str,
    defaults: &str,
    combo: &str,
) -> Result<(String, String), HotkeyError> {
    let config = write_setting(config, "hotkey", combo.into()).map_err(HotkeyError::Config)?;
    let custom = swallow(custom, defaults, combo).map_err(HotkeyError::Shortcut)?;
    Ok((config, custom))
}

/// The file's text, "" if it doesn't exist; any other read error is an error (never treat an
/// unreadable file as empty: writing it back would wipe it).
pub fn read_or_empty(path: &std::path::Path) -> Result<String, String> {
    match std::fs::read_to_string(path) {
        Ok(t) => Ok(t),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(String::new()),
        Err(e) => Err(format!("{}: {e}", path.display())),
    }
}

/// Writes `text` through a temp file + rename: the daemon, polling the mtime, never reads
/// a half-written (truncated) file.
pub fn write_atomic(path: &std::path::Path, text: &str) -> Result<(), String> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    let tmp = path.with_extension("holas-tmp");
    std::fs::write(&tmp, text).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, path).map_err(|e| e.to_string())
}

/// Sets one key of the TOML file at `path`; a broken or unreadable file is left untouched.
pub fn save_setting_at(
    path: &std::path::Path,
    key: &str,
    value: toml_edit::Value,
) -> Result<(), String> {
    let text = read_or_empty(path)?;
    write_atomic(path, &write_setting(&text, key, value)?)
}

/// What `holas-applet --settings <page>` opens.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Page {
    General,
    Dictionary,
    Help,
    About,
    Donate,
}

impl Page {
    pub fn as_arg(self) -> &'static str {
        match self {
            Page::General => "general",
            Page::Dictionary => "dictionary",
            Page::Help => "help",
            Page::About => "about",
            Page::Donate => "donate",
        }
    }

    pub fn from_arg(arg: &str) -> Self {
        match arg {
            "dictionary" => Page::Dictionary,
            "help" => Page::Help,
            "about" => Page::About,
            "donate" => Page::Donate,
            _ => Page::General,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn page_arg_roundtrips() {
        for p in [
            Page::General,
            Page::Dictionary,
            Page::Help,
            Page::About,
            Page::Donate,
        ] {
            assert_eq!(Page::from_arg(p.as_arg()), p);
        }
        assert_eq!(Page::from_arg("nonsense"), Page::General);
    }

    const FIXTURE: &str = include_str!("shortcuts_fixture.ron");

    #[test]
    fn state_missing_is_off() {
        assert_eq!(parse_state(None, true), State::Off);
        assert_eq!(parse_state(Some("busy 42\n"), true), State::Busy);
        assert_eq!(parse_state(Some("idle 42"), false), State::Off); // daemon killed
        assert_eq!(parse_state(Some("garbage"), true), State::Off);
    }

    #[test]
    fn reads_settings_with_defaults() {
        let s = read_settings("enabled = false\nmin_duration = 0.5\n").unwrap();
        assert!(!s.enabled);
        assert!((s.min_duration - 0.5).abs() < 1e-9);
        assert_eq!(s.hotkey, "ctrl+shift+space");
        let p = read_settings("postprocess_enabled = true\npostprocess = \"sed 's/a/\\\\1/'\"\n")
            .unwrap();
        assert!(p.postprocess_enabled);
        assert_eq!(p.postprocess, r"sed 's/a/\1/'");
        assert_eq!(read_settings("").unwrap(), Settings::default());
    }

    #[test]
    fn keeps_unknown_keys() {
        let t = write_setting("foo = 1\nenabled = true\n", "enabled", false.into()).unwrap();
        assert!(t.contains("foo = 1") && t.contains("enabled = false"));
    }

    #[test]
    fn keeps_comments_and_order() {
        let src = "# my hotkey\nhotkey = \"ctrl+space\" # comment\nenabled = true\n";
        let t = write_setting(src, "enabled", false.into()).unwrap();
        assert_eq!(
            t,
            "# my hotkey\nhotkey = \"ctrl+space\" # comment\nenabled = false\n"
        );
    }

    #[test]
    fn broken_toml_not_overwritten() {
        assert!(write_setting("enabled = [", "enabled", true.into()).is_err());
    }

    #[test]
    fn cosmic_combo_maps() {
        assert_eq!(
            cosmic_combo("ctrl+shift+space"),
            Some((vec!["Ctrl", "Shift"], "space".into()))
        );
        assert_eq!(cosmic_combo("super+f5"), Some((vec!["Super"], "F5".into())));
        assert_eq!(cosmic_combo("ctrl+pause"), None);
    }

    #[test]
    fn swallow_replaces_ours() {
        let out = swallow(FIXTURE, "", "ctrl+alt+d").unwrap();
        assert!(out.contains("key: \"d\"") && !out.contains("key: \"space\""));
        assert!(out.contains("Clip Keep") && out.contains("System(Launcher)"));
        assert_eq!(out.matches("holas (dictation, swallowed)").count(), 1);
        assert!(out.trim_end().ends_with('}'));
    }

    #[test]
    fn swallow_adds_when_missing() {
        let base = "{\n}\n";
        let out = swallow(base, "", "ctrl+shift+space").unwrap();
        assert!(out.contains("Ctrl,") && out.contains("key: \"space\""));
    }

    const DEFAULTS: &str = "{\n    (modifiers: [Super, Alt], key: \"Escape\"): Terminate,\n    (modifiers: [Super], key: \"l\"): Focus(Right),\n    (modifiers: [Super, Shift], key: \"s\"): System(Screenshot),\n}\n";

    #[test]
    fn modifier_order_does_not_hide_a_conflict() {
        // COSMIC writes Super before Shift; the daemon captures shift+super.
        let custom = "{\n    (\n        modifiers: [\n            Super,\n            Shift,\n        ],\n        key: \"s\",\n    ): System(Screenshot),\n}\n";
        assert!(matches!(
            swallow(custom, "", "shift+super+s"),
            Err(Swallow::Taken(_))
        ));
    }

    #[test]
    fn system_default_shortcut_is_taken() {
        assert!(
            matches!(swallow("{\n}\n", DEFAULTS, "super+l"), Err(Swallow::Taken(d)) if d == "Focus(Right)")
        );
        assert!(swallow("{\n}\n", DEFAULTS, "ctrl+alt+d").is_ok());
    }

    #[test]
    fn ours_written_in_cosmic_order() {
        let out = swallow("{\n}\n", "", "shift+super+d").unwrap();
        assert!(out.find("Super,").unwrap() < out.find("Shift,").unwrap());
    }

    #[test]
    fn hotkey_change_with_broken_config_writes_nothing() {
        let r = plan_hotkey_change("enabled = [", FIXTURE, "", "ctrl+alt+d");
        assert!(matches!(r, Err(HotkeyError::Config(_))));
        let (cfg, sc) = plan_hotkey_change("foo = 1\n", FIXTURE, "", "ctrl+alt+d").unwrap();
        assert!(cfg.contains("hotkey = \"ctrl+alt+d\"") && cfg.contains("foo = 1"));
        assert!(sc.contains("key: \"d\""));
    }

    #[test]
    fn unreadable_file_is_an_error_not_empty() {
        let dir = std::env::temp_dir();
        assert!(read_or_empty(&dir).is_err()); // a directory: read fails, but not NotFound
        assert_eq!(read_or_empty(&dir.join("holas-no-such-file")).unwrap(), "");
    }

    #[test]
    fn broken_config_file_is_not_overwritten() {
        let path = std::env::temp_dir().join(format!("holas-test-{}.toml", std::process::id()));
        std::fs::write(&path, "enabled = [").unwrap();
        assert!(save_setting_at(&path, "enabled", false.into()).is_err());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "enabled = [");
        std::fs::write(&path, "foo = 1\n").unwrap();
        save_setting_at(&path, "enabled", false.into()).unwrap();
        assert!(
            std::fs::read_to_string(&path)
                .unwrap()
                .contains("enabled = false")
        );
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn taken_by_other_shortcut() {
        assert!(
            matches!(swallow(FIXTURE, "", "super+v"), Err(Swallow::Taken(d)) if d == "Clip Keep")
        );
        assert!(matches!(
            swallow(FIXTURE, "", "ctrl+pause"),
            Err(Swallow::Unsupported)
        ));
    }
}
