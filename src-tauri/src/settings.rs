use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// Whisper model id from the catalog (see `models.rs`).
    pub model_id: String,
    /// "auto" for detection, or an ISO code like "en", "de", "es".
    pub language: String,
    /// Names, acronyms and jargon to bias whisper toward (fed as the initial prompt).
    pub vocabulary: String,
    pub mic_device: Option<String>,
    pub system_device: Option<String>,
    pub capture_mic: bool,
    pub capture_system: bool,
    /// Re-transcribe the full recording with longer windows + beam search when a meeting ends.
    pub final_pass: bool,
    /// Beam size for the final pass (1 = greedy).
    pub final_beam_size: i32,
    /// Remove mic segments that are just your speakers leaking into the mic.
    pub remove_echo: bool,
    /// Keep the 16 kHz WAV files after transcription. Off = text only.
    pub keep_audio: bool,
    /// Worker threads for whisper (0 = auto).
    pub threads: u32,
    /// Exclude app windows from screen sharing / screenshots (Windows & macOS).
    pub hide_from_screen_share: bool,
    /// Show the floating always-on-top recorder while recording.
    pub show_mini_recorder: bool,
    /// Optional cloud features (Claude). Off by default: nothing leaves the machine.
    pub ai_enabled: bool,
    pub claude_model: String,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            model_id: "small.en".into(),
            language: "en".into(),
            vocabulary: String::new(),
            mic_device: None,
            system_device: None,
            capture_mic: true,
            capture_system: true,
            final_pass: true,
            final_beam_size: 5,
            remove_echo: true,
            keep_audio: false,
            threads: 0,
            hide_from_screen_share: true,
            show_mini_recorder: true,
            ai_enabled: false,
            claude_model: "claude-sonnet-4-6".into(),
        }
    }
}

impl Settings {
    pub fn path(dir: &Path) -> PathBuf {
        dir.join("settings.json")
    }

    pub fn load(dir: &Path) -> Self {
        std::fs::read_to_string(Self::path(dir))
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default()
    }

    pub fn save(&self, dir: &Path) -> anyhow::Result<()> {
        std::fs::create_dir_all(dir)?;
        std::fs::write(Self::path(dir), serde_json::to_string_pretty(self)?)?;
        Ok(())
    }

    pub fn n_threads(&self) -> i32 {
        if self.threads > 0 {
            self.threads as i32
        } else {
            (num_cpus::get_physical().max(1) as i32).clamp(1, 8)
        }
    }

    /// Model ids ending in ".en" are English-only.
    pub fn effective_language(&self) -> String {
        if self.model_id.contains(".en") {
            "en".into()
        } else if self.language.trim().is_empty() {
            "auto".into()
        } else {
            self.language.trim().to_lowercase()
        }
    }
}

/// API key storage in the OS keychain (Keychain / Credential Manager / Secret Service).
pub mod secrets {
    const SERVICE: &str = "invisible-meeting-notetaker";
    const USER: &str = "anthropic_api_key";

    fn entry() -> Option<keyring::Entry> {
        keyring::Entry::new(SERVICE, USER).ok()
    }

    pub fn get_api_key() -> Option<String> {
        if let Some(k) = entry().and_then(|e| e.get_password().ok()) {
            if !k.trim().is_empty() {
                return Some(k);
            }
        }
        std::env::var("ANTHROPIC_API_KEY").ok().filter(|k| !k.trim().is_empty())
    }

    pub fn set_api_key(key: &str) -> anyhow::Result<()> {
        let e = entry().ok_or_else(|| anyhow::anyhow!("OS keychain unavailable"))?;
        e.set_password(key.trim())
            .map_err(|err| anyhow::anyhow!("could not save to keychain: {err}"))
    }

    pub fn clear_api_key() {
        if let Some(e) = entry() {
            let _ = e.delete_credential();
        }
    }
}
