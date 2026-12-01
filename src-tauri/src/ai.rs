//! AI providers for the optional summary / "Ask" features.
//!
//! Everything here is **text only**: notes and transcript text go in, Markdown comes out.
//! Audio never reaches any provider.
//!
//! | Provider        | How it connects                                   | Where the text goes        |
//! |-----------------|---------------------------------------------------|----------------------------|
//! | `ollama`        | local HTTP (`/api/chat`)                          | stays on this computer     |
//! | `openai_compat` | local HTTP (`/v1/chat/completions`): LM Studio,   | stays on this computer     |
//! |                 | llama.cpp server, Jan, vLLM, LocalAI…             |                            |
//! | `claude_code`   | the installed `claude` CLI, using its own login   | Anthropic (via the CLI)    |
//! | `codex`         | the installed `codex` CLI, using its own login    | OpenAI (via the CLI)       |
//! | `gemini`        | the installed `gemini` CLI, using its own login   | Google (via the CLI)       |
//! | `claude_api`    | Anthropic API with a key from the OS keychain     | Anthropic                  |
//!
//! The CLIs are run as plain text generators: tools disabled / read-only sandbox, an empty
//! temporary working directory, the prompt passed on stdin, no session saved.

use anyhow::{anyhow, Context, Result};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::OnceLock;
use std::time::Duration;
use tokio::io::AsyncWriteExt;

use crate::settings::Settings;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Msg {
    pub role: String, // "user" | "assistant"
    pub content: String,
}

impl Msg {
    pub fn user(c: impl Into<String>) -> Self {
        Self { role: "user".into(), content: c.into() }
    }
}

pub const PROVIDERS: &[(&str, &str)] = &[
    ("ollama", "Ollama"),
    ("openai_compat", "LM Studio / local server"),
    ("claude_code", "Claude Code"),
    ("codex", "Codex"),
    ("gemini", "Gemini CLI"),
    ("claude_api", "Claude API"),
    ("openai_api", "OpenAI API (GPT)"),
];

pub const OPENAI_API_URL: &str = "https://api.openai.com/v1";

pub fn provider_name(id: &str) -> &'static str {
    PROVIDERS.iter().find(|(p, _)| *p == id).map(|(_, n)| *n).unwrap_or("AI")
}

pub fn is_local_only(id: &str) -> bool {
    matches!(id, "ollama" | "openai_compat")
}

const TIMEOUT: Duration = Duration::from_secs(900);

/// Run a completion with whatever provider is selected in settings.
pub async fn complete(s: &Settings, system: &str, messages: &[Msg]) -> Result<String> {
    let model = s.ai_models.get(&s.ai_provider).cloned().unwrap_or_default();
    let model = model.trim();
    let out = match s.ai_provider.as_str() {
        "ollama" => ollama_chat(&s.ollama_url, model, system, messages, s.ai_context_tokens).await,
        "openai_compat" => openai_chat(&s.openai_url, model, &s.openai_key, system, messages).await,
        "claude_code" => {
            let mut args = vec![
                "-p".to_string(),
                "--output-format".into(), "text".into(),
                "--tools".into(), "".into(),
                "--strict-mcp-config".into(),
                "--no-session-persistence".into(),
            ];
            if !model.is_empty() {
                args.push("--model".into());
                args.push(model.into());
            }
            run_cli("claude", &args, &flatten(system, messages), None).await
        }
        "codex" => {
            let out_file = std::env::temp_dir().join(format!("gz-codex-{}.txt", uuid::Uuid::new_v4()));
            let mut args = vec![
                "exec".to_string(),
                "--skip-git-repo-check".into(),
                "--ephemeral".into(),
                "--sandbox".into(), "read-only".into(),
                "--color".into(), "never".into(),
                "-o".into(), out_file.to_string_lossy().into(),
            ];
            if !model.is_empty() {
                args.push("-m".into());
                args.push(model.into());
            }
            args.push("-".into());
            let r = run_cli("codex", &args, &flatten(system, messages), Some(&out_file)).await;
            let _ = std::fs::remove_file(&out_file);
            r
        }
        "gemini" => {
            let mut args = vec![
                "-p".to_string(),
                "Follow the instructions in the input above and reply with the requested Markdown only.".into(),
            ];
            if !model.is_empty() {
                args.push("-m".into());
                args.push(model.into());
            }
            run_cli("gemini", &args, &flatten(system, messages), None).await
        }
        "claude_api" => {
            let key = crate::settings::secrets::get_api_key()
                .ok_or_else(|| anyhow!("Add your Anthropic API key in Settings → AI."))?;
            let m = if s.claude_model.trim().is_empty() { "claude-sonnet-4-6" } else { s.claude_model.trim() };
            crate::summary::call_claude_api(&key, m, system, messages).await
        }
        "openai_api" => {
            let key = crate::settings::secrets::get(crate::settings::secrets::OPENAI)
                .ok_or_else(|| anyhow!("Add your OpenAI API key in Settings → AI."))?;
            openai_chat(OPENAI_API_URL, model, &key, system, messages).await
        }
        "" => Err(anyhow!("Choose an AI provider in Settings → AI.")),
        other => Err(anyhow!("Unknown AI provider '{other}'")),
    }?;
    let cleaned = strip_thinking(&out);
    if cleaned.trim().is_empty() {
        return Err(anyhow!("{} returned an empty response.", provider_name(&s.ai_provider)));
    }
    Ok(cleaned)
}

/// Flatten a system prompt + chat history into one prompt for CLI agents.
fn flatten(system: &str, messages: &[Msg]) -> String {
    let mut p = String::new();
    p.push_str(system.trim());
    p.push_str("\n\n");
    if messages.len() > 1 {
        p.push_str("<conversation_so_far>\n");
        for m in &messages[..messages.len() - 1] {
            p.push_str(if m.role == "assistant" { "Assistant: " } else { "User: " });
            p.push_str(m.content.trim());
            p.push_str("\n\n");
        }
        p.push_str("</conversation_so_far>\n\n");
    }
    if let Some(last) = messages.last() {
        p.push_str(last.content.trim());
    }
    p.push_str("\n\nDo not use any tools, do not read or write files, and do not run commands. Reply only with the answer text.");
    p
}

/// Remove `<think>…</think>` reasoning blocks emitted by models like Qwen3 / DeepSeek-R1.
pub fn strip_thinking(s: &str) -> String {
    let mut out = s.to_string();
    while let Some(a) = out.find("<think>") {
        match out[a..].find("</think>") {
            Some(b) => out.replace_range(a..a + b + "</think>".len(), ""),
            None => out.truncate(a),
        }
    }
    // Some servers drop the opening tag but keep the closing one.
    if let Some(b) = out.find("</think>") {
        out = out[b + "</think>".len()..].to_string();
    }
    out.trim().to_string()
}

// ---------------------------------------------------------------------------------------------
// Local model servers
// ---------------------------------------------------------------------------------------------

fn http() -> reqwest::Client {
    reqwest::Client::builder()
        .timeout(TIMEOUT)
        .connect_timeout(Duration::from_secs(5))
        .build()
        .expect("http client")
}

fn api_messages(system: &str, messages: &[Msg]) -> Vec<serde_json::Value> {
    let mut v = vec![serde_json::json!({ "role": "system", "content": system })];
    v.extend(messages.iter().map(|m| serde_json::json!({ "role": m.role, "content": m.content })));
    v
}

async fn ollama_chat(base: &str, model: &str, system: &str, messages: &[Msg], ctx: u32) -> Result<String> {
    if model.is_empty() {
        return Err(anyhow!("Pick an Ollama model in Settings → AI."));
    }
    let url = format!("{}/api/chat", base.trim_end_matches('/'));
    let resp = http()
        .post(&url)
        .json(&serde_json::json!({
            "model": model,
            "messages": api_messages(system, messages),
            "stream": false,
            // Ollama's default context is small; meeting transcripts are long.
            "options": { "num_ctx": ctx },
        }))
        .send()
        .await
        .map_err(|e| anyhow!("Can't reach Ollama at {base}. Is it running? ({e})"))?;
    let status = resp.status();
    let json: serde_json::Value = resp.json().await?;
    if !status.is_success() {
        return Err(anyhow!("Ollama error: {}", json["error"].as_str().unwrap_or("unknown error")));
    }
    Ok(json["message"]["content"].as_str().unwrap_or_default().to_string())
}

async fn openai_chat(base: &str, model: &str, key: &str, system: &str, messages: &[Msg]) -> Result<String> {
    if model.is_empty() {
        return Err(anyhow!("Pick a model for your local server in Settings → AI."));
    }
    let url = format!("{}/chat/completions", base.trim_end_matches('/'));
    let mut req = http().post(&url).json(&serde_json::json!({
        "model": model,
        "messages": api_messages(system, messages),
        "stream": false,
    }));
    if !key.trim().is_empty() {
        req = req.bearer_auth(key.trim());
    }
    let resp = req
        .send()
        .await
        .map_err(|e| anyhow!("Can't reach the local model server at {base}. Is it running? ({e})"))?;
    let status = resp.status();
    let json: serde_json::Value = resp.json().await?;
    if !status.is_success() {
        let msg = json["error"]["message"].as_str().or(json["error"].as_str()).unwrap_or("unknown error");
        return Err(anyhow!("Local server error: {msg}"));
    }
    Ok(json["choices"][0]["message"]["content"].as_str().unwrap_or_default().to_string())
}

async fn list_ollama(base: &str) -> Option<Vec<String>> {
    let url = format!("{}/api/tags", base.trim_end_matches('/'));
    let c = reqwest::Client::builder().timeout(Duration::from_secs(2)).build().ok()?;
    let json: serde_json::Value = c.get(url).send().await.ok()?.json().await.ok()?;
    Some(
        json["models"]
            .as_array()?
            .iter()
            .filter_map(|m| m["name"].as_str().map(String::from))
            .collect(),
    )
}

async fn list_openai(base: &str, key: &str) -> Option<Vec<String>> {
    let url = format!("{}/models", base.trim_end_matches('/'));
    let c = reqwest::Client::builder().timeout(Duration::from_secs(2)).build().ok()?;
    let mut req = c.get(url);
    if !key.trim().is_empty() {
        req = req.bearer_auth(key.trim());
    }
    let json: serde_json::Value = req.send().await.ok()?.json().await.ok()?;
    Some(
        json["data"]
            .as_array()?
            .iter()
            .filter_map(|m| m["id"].as_str().map(String::from))
            .collect(),
    )
}

// ---------------------------------------------------------------------------------------------
// CLI agents
// ---------------------------------------------------------------------------------------------

/// PATH as a login shell / terminal would see it. GUI apps (especially on macOS) start with a
/// minimal PATH, so the CLIs people installed with npm, brew or installers would not be found.
fn search_path() -> &'static Vec<PathBuf> {
    static P: OnceLock<Vec<PathBuf>> = OnceLock::new();
    P.get_or_init(|| {
        let mut dirs: Vec<PathBuf> = Vec::new();
        #[cfg(unix)]
        {
            let shell = std::env::var("SHELL").unwrap_or_else(|_| "/bin/zsh".into());
            if let Ok(out) = std::process::Command::new(&shell)
                .args(["-ilc", "echo __PATH__$PATH"])
                .stdin(Stdio::null())
                .stderr(Stdio::null())
                .output()
            {
                let s = String::from_utf8_lossy(&out.stdout);
                if let Some(p) = s.lines().find_map(|l| l.strip_prefix("__PATH__")) {
                    dirs.extend(std::env::split_paths(p));
                }
            }
        }
        if let Some(p) = std::env::var_os("PATH") {
            dirs.extend(std::env::split_paths(&p));
        }
        let home = std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).map(PathBuf::from);
        if let Some(h) = &home {
            for d in [".local/bin", ".npm-global/bin", ".bun/bin", ".volta/bin", ".cargo/bin", ".claude/local"] {
                dirs.push(h.join(d));
            }
        }
        #[cfg(windows)]
        {
            if let Some(a) = std::env::var_os("APPDATA") {
                dirs.push(PathBuf::from(a).join("npm"));
            }
            if let Some(l) = std::env::var_os("LOCALAPPDATA") {
                let l = PathBuf::from(l);
                dirs.push(l.join("Programs").join("OpenAI").join("Codex").join("bin"));
                dirs.push(l.join("Programs").join("Ollama"));
            }
        }
        #[cfg(unix)]
        for d in ["/opt/homebrew/bin", "/usr/local/bin", "/usr/bin", "/snap/bin"] {
            dirs.push(PathBuf::from(d));
        }
        let mut seen = std::collections::HashSet::new();
        dirs.retain(|d| seen.insert(d.clone()));
        dirs
    })
}

pub fn find_exe(name: &str) -> Option<PathBuf> {
    let exts: &[&str] = if cfg!(windows) { &[".exe", ".cmd", ".bat", ""] } else { &[""] };
    for dir in search_path() {
        for ext in exts {
            let p = dir.join(format!("{name}{ext}"));
            if p.is_file() {
                return Some(p);
            }
        }
    }
    None
}

async fn run_cli(name: &str, args: &[String], stdin_text: &str, output_file: Option<&Path>) -> Result<String> {
    let exe = find_exe(name).ok_or_else(|| anyhow!("The `{name}` command isn't installed (or isn't on PATH)."))?;
    // An empty scratch directory: nothing for the agent to read or change.
    let workdir = std::env::temp_dir().join(format!("gz-ai-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&workdir)?;
    let joined = std::env::join_paths(search_path()).ok();

    let mut cmd = tokio::process::Command::new(&exe);
    cmd.args(args)
        .current_dir(&workdir)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    if let Some(p) = joined {
        cmd.env("PATH", p);
    }
    #[cfg(windows)]
    {
        // No console window flashing up from a GUI app.
        cmd.creation_flags(0x0800_0000);
    }
    let mut child = cmd.spawn().with_context(|| format!("could not start {}", exe.display()))?;
    if let Some(mut stdin) = child.stdin.take() {
        stdin.write_all(stdin_text.as_bytes()).await?;
        stdin.shutdown().await?;
    }
    let out = tokio::time::timeout(TIMEOUT, child.wait_with_output())
        .await
        .map_err(|_| anyhow!("{name} took too long and was stopped"))??;
    let _ = std::fs::remove_dir_all(&workdir);

    let stdout = String::from_utf8_lossy(&out.stdout).to_string();
    let stderr = String::from_utf8_lossy(&out.stderr).to_string();
    let text = match output_file {
        Some(f) => std::fs::read_to_string(f).unwrap_or_default(),
        None => stdout.clone(),
    };
    if !out.status.success() || text.trim().is_empty() {
        return Err(anyhow!("{name} failed: {}", cli_error(&stdout, &stderr)));
    }
    Ok(text)
}

/// Pull the most useful line out of a CLI's error output.
fn cli_error(stdout: &str, stderr: &str) -> String {
    let all = format!("{stderr}\n{stdout}");
    // Codex prints JSON error objects; prefer their message.
    if let Some(i) = all.find("\"message\":\"") {
        let rest = &all[i + 11..];
        if let Some(j) = rest.find('"') {
            return rest[..j].to_string();
        }
    }
    let line = all
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .rev()
        .find(|l| {
            let l = l.to_lowercase();
            l.contains("error") || l.contains("fail") || l.contains("auth") || l.contains("login") || l.contains("not ")
        })
        .or_else(|| all.lines().map(str::trim).filter(|l| !l.is_empty()).last())
        .unwrap_or("no output");
    line.chars().take(400).collect()
}

async fn cli_version(exe: &Path) -> Option<String> {
    let mut cmd = tokio::process::Command::new(exe);
    cmd.arg("--version").stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).kill_on_drop(true);
    #[cfg(windows)]
    cmd.creation_flags(0x0800_0000);
    let out = tokio::time::timeout(Duration::from_secs(8), cmd.output()).await.ok()?.ok()?;
    let v = String::from_utf8_lossy(&out.stdout).lines().next()?.trim().to_string();
    (!v.is_empty()).then_some(v)
}

// ---------------------------------------------------------------------------------------------
// Detection
// ---------------------------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize)]
pub struct DetectedProvider {
    pub id: String,
    pub name: String,
    /// "local" (text stays on this computer), "cli" (installed app, its vendor's cloud), "cloud".
    pub kind: String,
    pub available: bool,
    pub detail: String,
    pub models: Vec<String>,
    pub base_url: Option<String>,
    /// For installed AI apps: Some(true/false) when the app can report sign-in status.
    pub signed_in: Option<bool>,
    /// For Ollama: the `ollama` program is installed (even if not running).
    pub installed: bool,
}

/// Well-known local OpenAI-compatible servers.
pub const LOCAL_SERVERS: &[(&str, &str)] = &[
    ("LM Studio", "http://127.0.0.1:1234/v1"),
    ("llama.cpp server", "http://127.0.0.1:8080/v1"),
    ("Jan", "http://127.0.0.1:1337/v1"),
    ("vLLM", "http://127.0.0.1:8000/v1"),
    ("LocalAI", "http://127.0.0.1:8081/v1"),
];

pub async fn detect(s: &Settings) -> Vec<DetectedProvider> {
    let mut out = Vec::new();

    // Ollama
    let ollama = list_ollama(&s.ollama_url).await;
    out.push(DetectedProvider {
        id: "ollama".into(),
        name: "Ollama".into(),
        kind: "local".into(),
        available: ollama.as_ref().map(|m| !m.is_empty()).unwrap_or(false),
        detail: match &ollama {
            Some(m) if !m.is_empty() => format!("Running · {} model{}", m.len(), if m.len() == 1 { "" } else { "s" }),
            Some(_) => "Running, but no models pulled yet (try `ollama pull qwen3`)".into(),
            None if find_exe("ollama").is_some() => "Installed but not running (start Ollama)".into(),
            None => "Not found (ollama.com)".into(),
        },
        models: ollama.unwrap_or_default(),
        base_url: Some(s.ollama_url.clone()),
        signed_in: None,
        installed: find_exe("ollama").is_some(),
    });

    // OpenAI-compatible local server: the configured URL first, then well-known ports.
    let mut found: Option<(String, String, Vec<String>)> = None;
    if let Some(m) = list_openai(&s.openai_url, &s.openai_key).await {
        let name = LOCAL_SERVERS.iter().find(|(_, u)| *u == s.openai_url).map(|(n, _)| *n).unwrap_or("Local server");
        found = Some((name.into(), s.openai_url.clone(), m));
    } else {
        for (name, url) in LOCAL_SERVERS {
            if let Some(m) = list_openai(url, "").await {
                found = Some(((*name).into(), (*url).into(), m));
                break;
            }
        }
    }
    out.push(match found {
        Some((name, url, models)) => DetectedProvider {
            id: "openai_compat".into(),
            name: "LM Studio / local server".into(),
            kind: "local".into(),
            available: !models.is_empty(),
            detail: format!("{name} running at {url} · {} model{}", models.len(), if models.len() == 1 { "" } else { "s" }),
            models,
            base_url: Some(url),
            signed_in: None,
            installed: true,
        },
        None => DetectedProvider {
            id: "openai_compat".into(),
            name: "LM Studio / local server".into(),
            kind: "local".into(),
            available: false,
            detail: "No local server found (LM Studio, llama.cpp, Jan, vLLM)".into(),
            models: vec![],
            base_url: Some(s.openai_url.clone()),
            signed_in: None,
            installed: false,
        },
    });

    // CLI agents
    for (id, bin, name, hint) in [
        ("claude_code", "claude", "Claude Code", "claude.com/claude-code"),
        ("codex", "codex", "Codex", "developers.openai.com/codex"),
        ("gemini", "gemini", "Gemini CLI", "github.com/google-gemini/gemini-cli"),
    ] {
        let exe = find_exe(bin);
        let version = match &exe {
            Some(e) => cli_version(e).await,
            None => None,
        };
        let signed_in = match &exe {
            Some(e) => cli_signed_in(id, e).await,
            None => None,
        };
        out.push(DetectedProvider {
            id: id.into(),
            name: name.into(),
            kind: "cli".into(),
            available: exe.is_some(),
            detail: match (&exe, version) {
                (Some(_), Some(v)) => format!("Installed · {v} · uses its own sign-in"),
                (Some(e), None) => format!("Installed at {}", e.display()),
                (None, _) => format!("Not found ({hint})"),
            },
            models: vec![],
            base_url: None,
            signed_in,
            installed: exe.is_some(),
        });
    }

    out.push(DetectedProvider {
        id: "claude_api".into(),
        name: "Claude API".into(),
        kind: "cloud".into(),
        available: crate::settings::secrets::get_api_key().is_some(),
        detail: if crate::settings::secrets::get_api_key().is_some() {
            "API key saved in your OS keychain".into()
        } else {
            "Needs an Anthropic API key".into()
        },
        models: vec![],
        base_url: None,
        signed_in: None,
        installed: true,
    });

    let openai_key = crate::settings::secrets::get(crate::settings::secrets::OPENAI);
    let openai_models = match &openai_key {
        Some(k) => list_openai(OPENAI_API_URL, k).await.map(|mut m| {
            m.retain(|id| id.starts_with("gpt") || id.starts_with('o') || id.starts_with("chatgpt"));
            m.sort();
            m
        }),
        None => None,
    };
    out.push(DetectedProvider {
        id: "openai_api".into(),
        name: "OpenAI API (GPT)".into(),
        kind: "cloud".into(),
        available: openai_models.as_ref().map(|m| !m.is_empty()).unwrap_or(false),
        detail: match (&openai_key, &openai_models) {
            (None, _) => "Needs an OpenAI API key".into(),
            (Some(_), Some(m)) => format!("API key works · {} GPT models", m.len()),
            (Some(_), None) => "API key saved, but OpenAI didn't accept it (or you're offline)".into(),
        },
        models: openai_models.unwrap_or_default(),
        base_url: Some(OPENAI_API_URL.into()),
        signed_in: None,
        installed: true,
    });
    out
}

/// Ask an installed AI app whether it's signed in, without spending an AI request.
async fn cli_signed_in(id: &str, exe: &Path) -> Option<bool> {
    let args: &[&str] = match id {
        "claude_code" => &["auth", "status"],
        "codex" => &["login", "status"],
        _ => return None,
    };
    let mut cmd = tokio::process::Command::new(exe);
    cmd.args(args).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).kill_on_drop(true);
    #[cfg(windows)]
    cmd.creation_flags(0x0800_0000);
    let out = tokio::time::timeout(Duration::from_secs(10), cmd.output()).await.ok()?.ok()?;
    let text = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    Some(match id {
        "claude_code" => serde_json::from_str::<serde_json::Value>(text.trim())
            .ok()
            .and_then(|v| v["loggedIn"].as_bool())
            .unwrap_or(false),
        _ => out.status.success() && text.to_lowercase().contains("logged in"),
    })
}

// ---------------------------------------------------------------------------------------------
// Guided setup helpers
// ---------------------------------------------------------------------------------------------

/// Start the local Ollama server if it's installed but not running.
pub async fn start_ollama(base: &str) -> Result<()> {
    if list_ollama(base).await.is_some() {
        return Ok(());
    }
    let exe = find_exe("ollama").ok_or_else(|| anyhow!("Ollama isn't installed yet. Click Install first."))?;
    let mut cmd = std::process::Command::new(exe);
    cmd.arg("serve").stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000 | 0x0000_0008); // no window, detached
    }
    cmd.spawn().context("could not start Ollama")?;
    for _ in 0..40 {
        tokio::time::sleep(Duration::from_millis(250)).await;
        if list_ollama(base).await.is_some() {
            return Ok(());
        }
    }
    Err(anyhow!("Ollama didn't start. Try opening the Ollama app."))
}

#[derive(Clone, Serialize)]
pub struct PullProgress {
    pub model: String,
    pub status: String,
    pub completed: u64,
    pub total: u64,
    pub done: bool,
    pub error: Option<String>,
}

/// Download a model into Ollama, reporting progress.
pub async fn ollama_pull(base: &str, model: &str, mut progress: impl FnMut(PullProgress)) -> Result<()> {
    use futures_util::StreamExt;
    let url = format!("{}/api/pull", base.trim_end_matches('/'));
    let resp = reqwest::Client::new()
        .post(url)
        .json(&serde_json::json!({ "model": model, "stream": true }))
        .send()
        .await
        .map_err(|e| anyhow!("Can't reach Ollama. Is it running? ({e})"))?;
    let mut stream = resp.bytes_stream();
    let mut buf = Vec::new();
    while let Some(chunk) = stream.next().await {
        buf.extend_from_slice(&chunk?);
        while let Some(i) = buf.iter().position(|b| *b == b'\n') {
            let line: Vec<u8> = buf.drain(..=i).collect();
            let Ok(v) = serde_json::from_slice::<serde_json::Value>(&line) else { continue };
            if let Some(e) = v["error"].as_str() {
                return Err(anyhow!("Ollama: {e}"));
            }
            progress(PullProgress {
                model: model.into(),
                status: v["status"].as_str().unwrap_or("").into(),
                completed: v["completed"].as_u64().unwrap_or(0),
                total: v["total"].as_u64().unwrap_or(0),
                done: v["status"] == "success",
                error: None,
            });
        }
    }
    Ok(())
}

/// Things the app may open in a terminal window for the user. Fixed list: nothing else can run.
pub fn terminal_command(action: &str) -> Option<&'static str> {
    Some(match action {
        "claude_login" => "claude auth login",
        "codex_login" => "codex login",
        "gemini_login" => "gemini",
        "install_codex" => "npm install -g @openai/codex",
        "install_gemini" => "npm install -g @google/gemini-cli",
        _ => return None,
    })
}

/// Open a visible terminal running one of the fixed commands above.
pub fn open_terminal(action: &str) -> Result<()> {
    let command = terminal_command(action).ok_or_else(|| anyhow!("unknown action"))?;
    let path = std::env::join_paths(search_path()).ok();
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        let mut c = std::process::Command::new("cmd");
        c.raw_arg(format!("/c start \"GenZineers setup\" cmd /k {command}"));
        if let Some(p) = path {
            c.env("PATH", p);
        }
        c.creation_flags(0x0800_0000);
        c.spawn()?;
    }
    #[cfg(target_os = "macos")]
    {
        let _ = path;
        let script = format!("tell application \"Terminal\"\nactivate\ndo script \"{command}\"\nend tell");
        std::process::Command::new("osascript").arg("-e").arg(script).spawn()?;
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let shell = format!("{command}; exec $SHELL");
        let tries: [(&str, Vec<&str>); 4] = [
            ("x-terminal-emulator", vec!["-e", "sh", "-c", &shell]),
            ("gnome-terminal", vec!["--", "sh", "-c", &shell]),
            ("konsole", vec!["-e", "sh", "-c", &shell]),
            ("xterm", vec!["-e", "sh", "-c", &shell]),
        ];
        let mut ok = false;
        for (t, args) in tries {
            let mut c = std::process::Command::new(t);
            c.args(&args);
            if let Some(p) = &path {
                c.env("PATH", p);
            }
            if c.spawn().is_ok() {
                ok = true;
                break;
            }
        }
        if !ok {
            return Err(anyhow!("No terminal app found. Run `{command}` in a terminal."));
        }
    }
    Ok(())
}

/// Official download pages for the "Install" buttons.
pub fn install_url(id: &str) -> Option<&'static str> {
    Some(match id {
        "ollama" => "https://ollama.com/download",
        "openai_compat" => "https://lmstudio.ai",
        "claude_code" => "https://claude.com/product/claude-code",
        "codex" => "https://developers.openai.com/codex/cli",
        "gemini" => "https://github.com/google-gemini/gemini-cli",
        "claude_api" => "https://platform.claude.com/settings/keys",
        "openai_api" => "https://platform.openai.com/api-keys",
        _ => return None,
    })
}

pub fn open_url(url: &str) -> Result<()> {
    if !url.starts_with("https://") {
        return Err(anyhow!("refusing to open non-https URL"));
    }
    #[cfg(target_os = "windows")]
    std::process::Command::new("explorer").arg(url).spawn()?;
    #[cfg(target_os = "macos")]
    std::process::Command::new("open").arg(url).spawn()?;
    #[cfg(all(unix, not(target_os = "macos")))]
    std::process::Command::new("xdg-open").arg(url).spawn()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strips_reasoning_blocks() {
        assert_eq!(strip_thinking("<think>hmm\nok</think>\n\n## Summary\n- a"), "## Summary\n- a");
        assert_eq!(strip_thinking("reasoning…</think>Answer"), "Answer");
        assert_eq!(strip_thinking("Plain answer"), "Plain answer");
    }

    #[test]
    fn flattens_history_for_cli() {
        let p = flatten(
            "SYSTEM",
            &[Msg::user("q1"), Msg { role: "assistant".into(), content: "a1".into() }, Msg::user("q2")],
        );
        assert!(p.starts_with("SYSTEM"));
        assert!(p.contains("User: q1"));
        assert!(p.contains("Assistant: a1"));
        assert!(p.contains("q2\n\nDo not use any tools"));
    }

    #[test]
    fn picks_useful_cli_error() {
        let e = cli_error("", "workdir: x\nERROR: {\"type\":\"error\",\"error\":{\"message\":\"The model is not supported\"}}");
        assert_eq!(e, "The model is not supported");
        let e = cli_error("", "Failed to authenticate: OAuth session expired");
        assert_eq!(e, "Failed to authenticate: OAuth session expired");
    }
}

/// Live checks against real providers. Run with:
/// IMN_AI_MOCK=http://127.0.0.1:18434 cargo test --lib ai::live -- --ignored --nocapture
#[cfg(test)]
mod live {
    use super::*;

    fn settings(provider: &str) -> Settings {
        let mut s = Settings::default();
        s.ai_enabled = true;
        s.ai_provider = provider.into();
        if let Ok(base) = std::env::var("IMN_AI_MOCK") {
            s.ollama_url = base.clone();
            s.openai_url = format!("{base}/v1");
        }
        s
    }

    #[tokio::test]
    #[ignore]
    async fn local_servers_and_clis() {
        let mut s = settings("ollama");
        let found = detect(&s).await;
        for d in &found {
            println!("detect {:<14} available={} {} {:?}", d.id, d.available, d.detail, d.models);
        }
        if std::env::var("IMN_AI_MOCK").is_ok() {
            s.ai_models.insert("ollama".into(), "qwen3:8b".into());
            let r = complete(&s, "SYS", &[Msg::user("hi")]).await.unwrap();
            println!("ollama -> {r}");
            assert_eq!(r, "OLLAMA model=qwen3:8b ctx=32768 system=True msgs=2");

            let mut s = settings("openai_compat");
            s.ai_models.insert("openai_compat".into(), "qwen2.5-7b-instruct".into());
            let r = complete(&s, "SYS", &[Msg::user("a"), Msg { role: "assistant".into(), content: "b".into() }, Msg::user("c")]).await.unwrap();
            println!("openai -> {r}");
            assert_eq!(r, "OPENAI model=qwen2.5-7b-instruct system=True msgs=4");
        }
        for p in ["claude_code", "codex"] {
            match complete(&settings(p), "You are a connectivity check.", &[Msg::user("Reply with exactly: PONG")]).await {
                Ok(r) => println!("{p} -> OK {r}"),
                Err(e) => println!("{p} -> ERR {e}"),
            }
        }
    }
}
