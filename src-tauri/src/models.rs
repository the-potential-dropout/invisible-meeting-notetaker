//! Whisper model manager: downloads GGML models from Hugging Face into the app data folder.

use anyhow::{anyhow, Result};
use futures_util::StreamExt;
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use tauri::{AppHandle, Emitter};
use tokio::io::AsyncWriteExt;

#[derive(Debug, Clone, Serialize)]
pub struct ModelInfo {
    pub id: &'static str,
    pub name: &'static str,
    pub file: &'static str,
    pub size_mb: u32,
    pub english_only: bool,
    pub description: &'static str,
    pub recommended: bool,
}

const HF_BASE: &str = "https://huggingface.co/ggerganov/whisper.cpp/resolve/main/";

pub const CATALOG: &[ModelInfo] = &[
    ModelInfo { id: "base.en", name: "Base (English)", file: "ggml-base.en.bin", size_mb: 142, english_only: true,
        description: "Fastest. Good for older laptops; noticeably less accurate.", recommended: false },
    ModelInfo { id: "small.en", name: "Small (English)", file: "ggml-small.en.bin", size_mb: 466, english_only: true,
        description: "Best balance of speed and accuracy for English meetings.", recommended: true },
    ModelInfo { id: "medium.en", name: "Medium (English)", file: "ggml-medium.en.bin", size_mb: 1530, english_only: true,
        description: "More accurate on accents and jargon. Wants a GPU or a fast CPU.", recommended: false },
    ModelInfo { id: "large-v3-turbo", name: "Large v3 Turbo (multilingual)", file: "ggml-large-v3-turbo.bin", size_mb: 1620, english_only: false,
        description: "Highest accuracy, 99 languages. Best with GPU acceleration.", recommended: false },
    ModelInfo { id: "large-v3-turbo-q5_0", name: "Large v3 Turbo, quantized (multilingual)", file: "ggml-large-v3-turbo-q5_0.bin", size_mb: 574, english_only: false,
        description: "Near large-v3-turbo accuracy at a third of the size and memory.", recommended: false },
    ModelInfo { id: "small", name: "Small (multilingual)", file: "ggml-small.bin", size_mb: 466, english_only: false,
        description: "Like Small, for non-English or mixed-language meetings.", recommended: false },
];

pub fn find(id: &str) -> Option<&'static ModelInfo> {
    CATALOG.iter().find(|m| m.id == id)
}

pub fn models_dir(app_dir: &Path) -> PathBuf {
    app_dir.join("models")
}

pub fn model_path(app_dir: &Path, id: &str) -> Option<PathBuf> {
    find(id).map(|m| models_dir(app_dir).join(m.file))
}

pub fn is_installed(app_dir: &Path, id: &str) -> bool {
    model_path(app_dir, id).map(|p| p.exists()).unwrap_or(false)
}

#[derive(Debug, Clone, Serialize)]
pub struct ModelStatus {
    #[serde(flatten)]
    pub info: ModelInfo,
    pub installed: bool,
}

pub fn list(app_dir: &Path) -> Vec<ModelStatus> {
    CATALOG
        .iter()
        .map(|m| ModelStatus {
            info: m.clone(),
            installed: is_installed(app_dir, m.id),
        })
        .collect()
}

#[derive(Clone, Serialize)]
struct Progress {
    id: String,
    downloaded: u64,
    total: u64,
    done: bool,
    error: Option<String>,
}

async fn fetch(url: &str, dest: &Path, id: &str, app: &AppHandle, cancel: &AtomicBool) -> Result<()> {
    if dest.exists() {
        return Ok(());
    }
    tokio::fs::create_dir_all(dest.parent().unwrap()).await?;
    let tmp = dest.with_extension("part");
    let client = reqwest::Client::builder()
        .user_agent("the-potential-dropout-notetaker")
        .build()?;
    let resp = client.get(url).send().await?.error_for_status()?;
    let total = resp.content_length().unwrap_or(0);
    let mut file = tokio::fs::File::create(&tmp).await?;
    let mut downloaded = 0u64;
    let mut last_emit = 0u64;
    let mut stream = resp.bytes_stream();
    while let Some(chunk) = stream.next().await {
        if cancel.load(Ordering::Relaxed) {
            drop(file);
            let _ = tokio::fs::remove_file(&tmp).await;
            return Err(anyhow!("cancelled"));
        }
        let chunk = chunk?;
        file.write_all(&chunk).await?;
        downloaded += chunk.len() as u64;
        if downloaded - last_emit > 512 * 1024 || downloaded == total {
            last_emit = downloaded;
            let _ = app.emit(
                "model-download-progress",
                Progress { id: id.into(), downloaded, total, done: false, error: None },
            );
        }
    }
    file.flush().await?;
    drop(file);
    if total > 0 && downloaded != total {
        let _ = tokio::fs::remove_file(&tmp).await;
        return Err(anyhow!("download incomplete ({downloaded} of {total} bytes)"));
    }
    tokio::fs::rename(&tmp, dest).await?;
    Ok(())
}

/// Download a whisper model.
pub async fn download(app: AppHandle, app_dir: PathBuf, id: String, cancel: Arc<AtomicBool>) -> Result<()> {
    let info = find(&id).ok_or_else(|| anyhow!("unknown model {id}"))?;
    let dest = models_dir(&app_dir).join(info.file);
    let result = async {
        fetch(&format!("{HF_BASE}{}", info.file), &dest, &id, &app, &cancel).await
    }
    .await;
    let _ = app.emit(
        "model-download-progress",
        Progress {
            id: id.clone(),
            downloaded: 0,
            total: 0,
            done: true,
            error: result.as_ref().err().map(|e| e.to_string()),
        },
    );
    result
}

pub fn delete(app_dir: &Path, id: &str) -> Result<()> {
    if let Some(p) = model_path(app_dir, id) {
        if p.exists() {
            std::fs::remove_file(p)?;
        }
    }
    Ok(())
}
