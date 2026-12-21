use crate::asr::{Apostrophe, Script};
use crate::platform::InsertMode;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum Lang {
    #[default]
    Uz,
    Ru,
    En,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum Theme {
    #[default]
    Light,
    Dark,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum EngineKind {
    #[default]
    Local,
    Eleven,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum HotkeyMode {
    #[default]
    Toggle,
    Hold,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub lang: Lang,
    pub theme: Theme,
    pub hotkey: String,
    pub hotkey_mode: HotkeyMode,
    pub mic: String,
    pub insert_mode: InsertMode,
    pub restore_clipboard: bool,
    pub autostart: bool,
    pub close_to_tray: bool,
    pub script: Script,
    pub apostrophe: Apostrophe,
    pub hotwords: String,
    pub engine: EngineKind,
    pub eleven_key: String,
    pub eleven_model: String,
    pub diarize: bool,
    pub num_speakers: usize,
    pub export: crate::export::Opts,
    pub cookies_browser: String,
    pub cookies_file: String,
    pub last_dir: String,
    pub threads: usize,
    pub first_run_done: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            lang: Lang::Uz,
            theme: Theme::Light,
            hotkey: "control+alt+KeyD".into(),
            hotkey_mode: HotkeyMode::Toggle,
            mic: String::new(),
            insert_mode: InsertMode::Paste,
            restore_clipboard: true,
            autostart: false,
            close_to_tray: true,
            script: Script::Latin,
            apostrophe: Apostrophe::Ascii,
            hotwords: "ElevenLabs\nTelegram\nInstagram\nYouTube\nTikTok\nPremiere Pro".into(),
            engine: EngineKind::Local,
            eleven_key: String::new(),
            eleven_model: "scribe_v2".into(),
            diarize: false,
            num_speakers: 0,
            export: Default::default(),
            cookies_browser: String::new(),
            cookies_file: String::new(),
            last_dir: String::new(),
            threads: 0,
            first_run_done: false,
        }
    }
}

fn path() -> std::path::PathBuf {
    crate::tools::data_dir().join("settings.json")
}

impl Settings {
    pub fn load() -> Settings {
        std::fs::read_to_string(path()).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()
    }
    pub fn save(&self) {
        if let Ok(s) = serde_json::to_string_pretty(self) {
            let tmp = path().with_extension("tmp");
            if std::fs::write(&tmp, s).is_ok() {
                let _ = std::fs::rename(tmp, path());
            }
        }
    }
    pub fn hotword_list(&self) -> Vec<String> {
        self.hotwords.lines().map(|l| l.trim().to_string()).filter(|l| !l.is_empty()).collect()
    }
    pub fn thread_count(&self) -> usize {
        if self.threads > 0 {
            return self.threads;
        }
        std::thread::available_parallelism().map(|n| n.get()).unwrap_or(2).clamp(1, 8)
    }
}

/// "control+alt+KeyD" -> "Ctrl + Alt + D"
pub fn hotkey_display(s: &str) -> String {
    s.split('+')
        .map(|p| match p.to_lowercase().as_str() {
            "control" | "ctrl" => "Ctrl".to_string(),
            "alt" => "Alt".to_string(),
            "shift" => "Shift".to_string(),
            "super" | "meta" | "win" => "Win".to_string(),
            _ => p.strip_prefix("Key").or_else(|| p.strip_prefix("Digit")).unwrap_or(p).to_string(),
        })
        .collect::<Vec<_>>()
        .join(" + ")
}
