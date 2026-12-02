use serde::{Deserialize, Serialize};
use std::collections::HashMap;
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
    /// Keep meeting audio (saved to the Recordings folder). Off = text only.
    pub keep_audio: bool,
    /// Where readable recordings go. Empty = Documents/The Potential Dropout Notetaker/Recordings.
    pub recordings_dir: String,
    /// Worker threads for whisper (0 = auto).
    pub threads: u32,
    /// Exclude app windows from screen sharing / screenshots (Windows & macOS).
    pub hide_from_screen_share: bool,
    /// Show the floating always-on-top recorder (with live transcript) while recording.
    pub show_mini_recorder: bool,
    /// Show the live transcript inside the floating recorder.
    pub mini_show_transcript: bool,
    /// Watch for meetings (an app or browser using the mic) and offer to record.
    pub meeting_detection: bool,
    /// Stop a detected meeting's recording ~45 s after the meeting app releases the mic.
    pub auto_stop_when_meeting_ends: bool,
    /// Start quietly in the tray when you log in.
    pub launch_at_login: bool,
    /// Version of the Terms / consent acknowledgement the user accepted (0 = not yet).
    pub terms_accepted_version: u32,
    /// When it was accepted (ms since epoch).
    pub terms_accepted_at: i64,
    /// Text for the "Copy consent message" button.
    pub consent_message: String,
    /// Support prompt: never show again.
    pub support_prompt_dismissed: bool,
    /// Support prompt: hidden until this time (ms since epoch).
    pub support_prompt_snooze_until: i64,
    /// Optional AI features (summaries, Ask). Off by default.
    pub ai_enabled: bool,
    /// Which provider: ollama, openai_compat, claude_code, codex, gemini, claude_api.
    pub ai_provider: String,
    /// Model per provider (empty = the provider's default).
    pub ai_models: HashMap<String, String>,
    pub ollama_url: String,
    /// OpenAI-compatible local server (LM Studio, llama.cpp, Jan, vLLM…), including /v1.
    pub openai_url: String,
    /// Only needed if your local server requires one.
    pub openai_key: String,
    /// Context window requested from Ollama (transcripts are long).
    pub ai_context_tokens: u32,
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
            keep_audio: true,
            recordings_dir: String::new(),
            threads: 0,
            hide_from_screen_share: true,
            show_mini_recorder: true,
            mini_show_transcript: true,
            meeting_detection: true,
            auto_stop_when_meeting_ends: true,
            launch_at_login: true,
            terms_accepted_version: 0,
            terms_accepted_at: 0,
            consent_message: DEFAULT_CONSENT_MESSAGE.into(),
            support_prompt_dismissed: false,
            support_prompt_snooze_until: 0,
            ai_enabled: false,
            ai_provider: String::new(),
            ai_models: HashMap::new(),
            ollama_url: "http://127.0.0.1:11434".into(),
            openai_url: "http://127.0.0.1:1234/v1".into(),
            openai_key: String::new(),
            ai_context_tokens: 32768,
            claude_model: "claude-sonnet-4-6".into(),
        }
    }
}

pub const TERMS_VERSION: u32 = 1;

pub const DEFAULT_CONSENT_MESSAGE: &str = "Heads up: I'm using a notetaker app that records and transcribes this call on my computer so I can take accurate notes. It's not shared with anyone else. Is everyone okay with that? Let me know if you'd rather I didn't.";

impl Settings {
    pub fn terms_accepted(&self) -> bool {
        self.terms_accepted_version >= TERMS_VERSION
    }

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
    const SERVICE: &str = "thepotentialdropout-notetaker";
    /// Keys saved by versions named "GenZineers Notetaker" are moved over on first read.
    const LEGACY_SERVICE: &str = "genzineers-notetaker";
    pub const ANTHROPIC: &str = "anthropic_api_key";
    pub const OPENAI: &str = "openai_api_key";

    fn entry(name: &str) -> Option<keyring::Entry> {
        keyring::Entry::new(SERVICE, name).ok()
    }

    pub fn get(name: &str) -> Option<String> {
        if let Some(k) = entry(name).and_then(|e| e.get_password().ok()) {
            if !k.trim().is_empty() {
                return Some(k);
            }
        }
        if let Some(old) = keyring::Entry::new(LEGACY_SERVICE, name).ok() {
            if let Ok(k) = old.get_password() {
                if !k.trim().is_empty() && set(name, &k).is_ok() {
                    let _ = old.delete_credential();
                    return Some(k);
                }
            }
        }
        let env = if name == OPENAI { "OPENAI_API_KEY" } else { "ANTHROPIC_API_KEY" };
        std::env::var(env).ok().filter(|k| !k.trim().is_empty())
    }

    pub fn set(name: &str, key: &str) -> anyhow::Result<()> {
        let e = entry(name).ok_or_else(|| anyhow::anyhow!("OS keychain unavailable"))?;
        e.set_password(key.trim())
            .map_err(|err| anyhow::anyhow!("could not save to keychain: {err}"))
    }

    pub fn clear(name: &str) {
        if let Some(e) = entry(name) {
            let _ = e.delete_credential();
        }
    }

    pub fn get_api_key() -> Option<String> {
        get(ANTHROPIC)
    }
}
