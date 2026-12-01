use crate::db::{ChatMessage, Meeting, SearchHit, Segment};
use crate::recorder::{Recorder, RecorderStatus, StartOptions};
use crate::settings::{secrets, Settings};
use crate::transcriber::{self, Engine, Hardware, Opts};
use crate::{apply_content_protection, models, summary, tray, AppState};
use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use tauri::{AppHandle, Emitter, Manager, WebviewUrl, WebviewWindowBuilder};

type CmdResult<T> = Result<T, String>;

fn err<E: std::fmt::Display>(e: E) -> String {
    e.to_string()
}

#[derive(Serialize)]
pub struct Status {
    pub model_id: String,
    pub model_installed: bool,
    pub any_model_installed: bool,
    pub hardware: Hardware,
    pub recording: Option<RecorderStatus>,
    pub processing: Vec<String>,
    pub has_api_key: bool,
    pub ai_enabled: bool,
    pub ai_provider: String,
    pub ai_provider_name: String,
    pub ai_local_only: bool,
    pub data_dir: String,
    pub platform: String,
}

#[tauri::command]
pub fn get_status(app: AppHandle) -> Status {
    let st = app.state::<AppState>();
    let s = st.settings.read().clone();
    let recording = st.recorder.lock().as_ref().map(|r| r.status());
    let processing = st.processing.lock().iter().cloned().collect();
    Status {
        model_installed: models::is_installed(&st.dir, &s.model_id),
        any_model_installed: models::CATALOG.iter().any(|m| models::is_installed(&st.dir, m.id)),
        model_id: s.model_id,
        hardware: transcriber::hardware(),
        recording,
        processing,
        has_api_key: secrets::get_api_key().is_some(),
        ai_enabled: s.ai_enabled,
        ai_provider: s.ai_provider.clone(),
        ai_provider_name: crate::ai::provider_name(&s.ai_provider).into(),
        ai_local_only: crate::ai::is_local_only(&s.ai_provider),
        data_dir: st.dir.to_string_lossy().into(),
        platform: std::env::consts::OS.into(),
    }
}

// ---------------------------------------------------------------- models

#[tauri::command]
pub fn list_models(app: AppHandle) -> Vec<models::ModelStatus> {
    models::list(&app.state::<AppState>().dir)
}

#[tauri::command]
pub async fn download_model(app: AppHandle, id: String) -> CmdResult<()> {
    let st = app.state::<AppState>();
    let cancel = Arc::new(AtomicBool::new(false));
    st.downloads.lock().insert(id.clone(), cancel.clone());
    let dir = st.dir.clone();
    let res = models::download(app.clone(), dir, id.clone(), cancel).await;
    st.downloads.lock().remove(&id);
    res.map_err(err)
}

#[tauri::command]
pub fn cancel_download(app: AppHandle, id: String) {
    if let Some(c) = app.state::<AppState>().downloads.lock().get(&id) {
        c.store(true, Ordering::Relaxed);
    }
}

#[tauri::command]
pub fn delete_model(app: AppHandle, id: String) -> CmdResult<()> {
    let st = app.state::<AppState>();
    if st.engine.lock().as_ref().map(|e| e.model_id == id).unwrap_or(false) {
        if st.recorder.lock().is_some() {
            return Err("Stop recording before deleting the active model.".into());
        }
        *st.engine.lock() = None;
    }
    models::delete(&st.dir, &id).map_err(err)
}

// ---------------------------------------------------------------- settings

#[tauri::command]
pub fn get_settings(app: AppHandle) -> Settings {
    app.state::<AppState>().settings.read().clone()
}

#[tauri::command]
pub fn save_settings(app: AppHandle, settings: Settings) -> CmdResult<()> {
    let st = app.state::<AppState>();
    settings.save(&st.dir).map_err(err)?;
    *st.settings.write() = settings;
    apply_content_protection(&app);
    Ok(())
}

#[tauri::command]
pub fn list_devices() -> crate::audio::capture::DeviceList {
    crate::audio::capture::list_devices()
}

#[tauri::command]
pub fn set_api_key(key: String) -> CmdResult<()> {
    if !key.trim().starts_with("sk-ant-") {
        return Err("That doesn't look like an Anthropic API key (it should start with sk-ant-).".into());
    }
    secrets::set_api_key(&key).map_err(err)
}

#[tauri::command]
pub fn clear_api_key() {
    secrets::clear_api_key();
}

// ---------------------------------------------------------------- meetings

fn default_title() -> String {
    chrono::Local::now().format("Meeting · %b %-d, %-I:%M %p").to_string()
}

#[tauri::command]
pub fn create_meeting(app: AppHandle, title: Option<String>) -> CmdResult<Meeting> {
    let t = title.filter(|t| !t.trim().is_empty()).unwrap_or_else(default_title);
    app.state::<AppState>().db.create_meeting(&t).map_err(err)
}

#[tauri::command]
pub fn list_meetings(app: AppHandle) -> CmdResult<Vec<Meeting>> {
    app.state::<AppState>().db.list_meetings().map_err(err)
}

#[tauri::command]
pub fn search_meetings(app: AppHandle, query: String) -> CmdResult<Vec<SearchHit>> {
    app.state::<AppState>().db.search(&query).map_err(err)
}

#[derive(Serialize)]
pub struct MeetingDetail {
    pub meeting: Meeting,
    pub segments: Vec<Segment>,
    pub chat: Vec<ChatMessage>,
}

#[tauri::command]
pub fn get_meeting(app: AppHandle, id: String) -> CmdResult<MeetingDetail> {
    let db = &app.state::<AppState>().db;
    let meeting = db.get_meeting(&id).map_err(err)?.ok_or("Meeting not found")?;
    Ok(MeetingDetail {
        meeting,
        segments: db.segments(&id).map_err(err)?,
        chat: db.chat(&id).map_err(err)?,
    })
}

#[derive(Deserialize)]
pub struct MeetingUpdate {
    pub title: Option<String>,
    pub notes: Option<String>,
    pub summary: Option<String>,
}

#[tauri::command]
pub fn update_meeting(app: AppHandle, id: String, update: MeetingUpdate) -> CmdResult<()> {
    let db = &app.state::<AppState>().db;
    db.update_title_notes(&id, update.title.as_deref(), update.notes.as_deref()).map_err(err)?;
    if let Some(s) = update.summary {
        let src = db.get_meeting(&id).map_err(err)?.map(|m| m.summary_source).unwrap_or_default();
        db.set_summary(&id, &s, if src.is_empty() { "edited" } else { &src }).map_err(err)?;
    }
    Ok(())
}

#[tauri::command]
pub fn update_segment(app: AppHandle, meeting_id: String, id: i64, text: String) -> CmdResult<()> {
    let db = &app.state::<AppState>().db;
    db.update_segment_text(id, &text).map_err(err)?;
    db.reindex(&meeting_id).map_err(err)
}

#[tauri::command]
pub fn delete_meeting(app: AppHandle, id: String) -> CmdResult<()> {
    let st = app.state::<AppState>();
    if st.recorder.lock().as_ref().map(|r| r.meeting_id == id).unwrap_or(false) {
        return Err("Stop the recording first.".into());
    }
    let _ = std::fs::remove_dir_all(st.audio_dir(&id));
    st.db.delete_meeting(&id).map_err(err)
}

// ---------------------------------------------------------------- recording

fn opts_from(s: &Settings) -> Opts {
    Opts {
        language: s.effective_language(),
        vocabulary: s.vocabulary.clone(),
        threads: s.n_threads(),
        remove_echo: s.remove_echo,
    }
}

fn engine_for(app: &AppHandle) -> Result<Arc<Engine>, String> {
    let st = app.state::<AppState>();
    let model_id = st.settings.read().model_id.clone();
    let mut slot = st.engine.lock();
    if let Some(e) = slot.as_ref() {
        if e.model_id == model_id {
            return Ok(e.clone());
        }
    }
    let path = models::model_path(&st.dir, &model_id).ok_or("Unknown model")?;
    if !path.exists() {
        return Err(format!("The {model_id} model isn't downloaded yet. Open Settings → Models."));
    }
    let engine = Arc::new(Engine::load(&path, &model_id).map_err(err)?);
    *slot = Some(engine.clone());
    Ok(engine)
}

fn emit_recording_state(app: &AppHandle) {
    let status = app.state::<AppState>().recorder.lock().as_ref().map(|r| r.status());
    tray::set_recording(app, status.is_some());
    let _ = app.emit("recording-state", status);
}

pub fn show_main_window(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.show();
        let _ = w.unminimize();
        let _ = w.set_focus();
    }
}

fn show_mini(app: &AppHandle) {
    let protect = app.state::<AppState>().settings.read().hide_from_screen_share;
    if let Some(w) = app.get_webview_window("mini") {
        let _ = w.show();
        return;
    }
    let mut builder = WebviewWindowBuilder::new(app, "mini", WebviewUrl::App("index.html#mini".into()))
        .title("Recorder")
        .inner_size(300.0, 76.0)
        .resizable(false)
        .decorations(false)
        .always_on_top(true)
        .skip_taskbar(true)
        .focused(false)
        .content_protected(protect);
    if let Ok(Some(mon)) = app.primary_monitor() {
        let scale = mon.scale_factor();
        let size = mon.size().to_logical::<f64>(scale);
        builder = builder.position(size.width - 320.0, 48.0);
    }
    let _ = builder.build();
}

fn hide_mini(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("mini") {
        let _ = w.close();
    }
}

pub fn start(app: &AppHandle, meeting_id: &str) -> Result<(), String> {
    let st = app.state::<AppState>();
    if st.recorder.lock().is_some() {
        return Err("Already recording.".into());
    }
    if st.processing.lock().contains(meeting_id) {
        return Err("This meeting is still being transcribed. Try again in a moment.".into());
    }
    let engine = engine_for(app)?;
    let s = st.settings.read().clone();
    // Resuming a finished meeting appends to a new audio take so earlier audio isn't overwritten.
    let take = chrono::Utc::now().timestamp_millis();
    let audio_dir = st.audio_dir(meeting_id).join(take.to_string());
    let last = st.db.last_end_ms(meeting_id).map_err(err)?;
    let time_offset_ms = if last > 0 { last + 2000 } else { 0 };
    let rec = Recorder::start(
        app.clone(),
        st.db.clone(),
        engine,
        StartOptions {
            meeting_id: meeting_id.into(),
            audio_dir,
            capture_mic: s.capture_mic,
            capture_system: s.capture_system,
            mic_device: s.mic_device.clone(),
            system_device: s.system_device.clone(),
            opts: opts_from(&s),
            time_offset_ms,
        },
    )
    .map_err(err)?;
    st.db.mark_started(meeting_id).map_err(err)?;
    *st.recorder.lock() = Some(rec);
    if s.show_mini_recorder {
        show_mini(app);
    }
    emit_recording_state(app);
    Ok(())
}

pub async fn quick_start(app: &AppHandle) -> Result<String, String> {
    let m = create_meeting(app.clone(), None)?;
    let app2 = app.clone();
    let id = m.id.clone();
    tauri::async_runtime::spawn_blocking(move || start(&app2, &id))
        .await
        .map_err(err)??;
    Ok(m.id)
}

pub fn set_paused(app: &AppHandle, paused: bool) -> Result<(), String> {
    let st = app.state::<AppState>();
    let mut r = st.recorder.lock();
    let rec = r.as_mut().ok_or("Not recording")?;
    rec.set_paused(paused);
    let id = rec.meeting_id.clone();
    drop(r);
    let _ = st.db.set_status(&id, if paused { "paused" } else { "recording" });
    emit_recording_state(app);
    Ok(())
}

#[derive(Clone, Serialize)]
struct MeetingUpdated {
    meeting_id: String,
}

/// Stop recording; transcription finishes and the final pass runs in the background.
pub fn stop(app: &AppHandle) -> Result<Option<String>, String> {
    let st = app.state::<AppState>();
    let Some(rec) = st.recorder.lock().take() else { return Ok(None) };
    let meeting_id = rec.meeting_id.clone();
    let audio_dir = rec.audio_dir.clone();
    let _ = st.db.set_status(&meeting_id, "processing");
    st.processing.lock().insert(meeting_id.clone());
    hide_mini(app);
    emit_recording_state(app);

    let app = app.clone();
    let id = meeting_id.clone();
    std::thread::spawn(move || {
        let st = app.state::<AppState>();
        let elapsed = rec.finish();
        let s = st.settings.read().clone();
        let _ = st.db.mark_stopped(&id, elapsed.as_millis() as i64, true);
        let _ = app.emit("meeting-updated", MeetingUpdated { meeting_id: id.clone() });

        if s.final_pass {
            finalize_take(&app, &id, &audio_dir, &s);
        }
        if !s.keep_audio {
            let _ = std::fs::remove_dir_all(&audio_dir);
            let any_left = std::fs::read_dir(st.audio_dir(&id)).map(|mut d| d.next().is_some()).unwrap_or(false);
            if !any_left {
                let _ = std::fs::remove_dir_all(st.audio_dir(&id));
            }
            let _ = st.db.set_has_audio(&id, any_left);
        }
        let _ = st.db.set_status(&id, "done");
        let _ = st.db.reindex(&id);
        st.processing.lock().remove(&id);
        let _ = app.emit("meeting-updated", MeetingUpdated { meeting_id: id });
    });
    Ok(Some(meeting_id))
}

fn take_offset(take: &std::path::Path) -> i64 {
    std::fs::read_to_string(take.join("offset_ms")).ok().and_then(|s| s.trim().parse().ok()).unwrap_or(0)
}

/// Each recording session of a meeting is a "take" in its own folder, starting at a time offset.
fn list_takes(dir: &std::path::Path) -> Vec<(std::path::PathBuf, i64)> {
    let mut v: Vec<_> = std::fs::read_dir(dir)
        .map(|d| d.filter_map(|e| e.ok()).map(|e| e.path()).filter(|p| p.is_dir()).collect::<Vec<_>>())
        .unwrap_or_default()
        .into_iter()
        .map(|p| { let o = take_offset(&p); (p, o) })
        .collect();
    v.sort_by_key(|(_, o)| *o);
    v
}

/// High-accuracy pass over one take: replaces that take's live segments with beam-search output.
fn finalize_take(app: &AppHandle, id: &str, take: &std::path::Path, s: &Settings) {
    let st = app.state::<AppState>();
    let Ok(engine) = engine_for(app) else { return };
    let opts = opts_from(s);
    let offset = take_offset(take);
    let next = list_takes(&st.audio_dir(id)).into_iter().map(|(_, o)| o).find(|o| *o > offset);
    match transcriber::run_final_pass(app, &st.db, &engine, id, take, &opts, s.final_beam_size, offset, next) {
        Ok(n) if n > 0 => {
            let _ = app.emit("transcript-replaced", MeetingUpdated { meeting_id: id.into() });
        }
        Ok(_) => {}
        Err(e) => {
            log::error!("final pass failed: {e}");
            let _ = app.emit("app-error", format!("High-accuracy pass failed, keeping the live transcript: {e}"));
        }
    }
}

#[tauri::command]
pub async fn start_recording(app: AppHandle, meeting_id: String) -> CmdResult<()> {
    tauri::async_runtime::spawn_blocking(move || start(&app, &meeting_id))
        .await
        .map_err(err)?
}

#[tauri::command]
pub fn pause_recording(app: AppHandle, paused: bool) -> CmdResult<()> {
    set_paused(&app, paused)
}

#[tauri::command]
pub fn stop_recording(app: AppHandle) -> CmdResult<Option<String>> {
    stop(&app)
}

/// Re-run the high-accuracy pass (only possible when audio was kept).
#[tauri::command]
pub async fn retranscribe(app: AppHandle, id: String) -> CmdResult<()> {
    let st = app.state::<AppState>();
    let takes = list_takes(&st.audio_dir(&id));
    if takes.is_empty() {
        return Err("No audio was kept for this meeting. Turn on \"Keep audio\" in Settings to allow re-transcribing.".into());
    }
    if !st.processing.lock().insert(id.clone()) {
        return Err("Already processing.".into());
    }
    let _ = st.db.set_status(&id, "processing");
    let app2 = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let st = app2.state::<AppState>();
        let s = st.settings.read().clone();
        for (take, _) in &takes {
            finalize_take(&app2, &id, take, &s);
        }
        let _ = st.db.set_status(&id, "done");
        let _ = st.db.reindex(&id);
        st.processing.lock().remove(&id);
        let _ = app2.emit("meeting-updated", MeetingUpdated { meeting_id: id });
    })
    .await
    .map_err(err)
}

// ---------------------------------------------------------------- summaries

#[tauri::command]
pub fn summarize_local(app: AppHandle, id: String) -> CmdResult<String> {
    let db = &app.state::<AppState>().db;
    let m = db.get_meeting(&id).map_err(err)?.ok_or("Meeting not found")?;
    let segs = db.segments(&id).map_err(err)?;
    let md = summary::local_summary(&m, &segs);
    db.set_summary(&id, &md, "local").map_err(err)?;
    Ok(md)
}

fn ai_ready(app: &AppHandle) -> Result<Settings, String> {
    let s = app.state::<AppState>().settings.read().clone();
    if !s.ai_enabled {
        return Err("AI features are turned off. Enable them in Settings → AI (optional).".into());
    }
    if s.ai_provider.is_empty() {
        return Err("Choose an AI provider in Settings → AI.".into());
    }
    Ok(s)
}

#[tauri::command]
pub async fn summarize_ai(app: AppHandle, id: String) -> CmdResult<String> {
    let s = ai_ready(&app)?;
    let db = app.state::<AppState>().db.clone();
    let m = db.get_meeting(&id).map_err(err)?.ok_or("Meeting not found")?;
    let segs = db.segments(&id).map_err(err)?;
    if segs.is_empty() && m.notes.trim().is_empty() {
        return Err("Nothing to summarize yet.".into());
    }
    let md = summary::enhance(&s, &m, &segs).await.map_err(err)?;
    db.set_summary(&id, &md, &s.ai_provider).map_err(err)?;
    Ok(md)
}

#[tauri::command]
pub async fn ask_meeting(app: AppHandle, id: String, question: String) -> CmdResult<Vec<ChatMessage>> {
    let s = ai_ready(&app)?;
    let db = app.state::<AppState>().db.clone();
    let m = db.get_meeting(&id).map_err(err)?.ok_or("Meeting not found")?;
    let segs = db.segments(&id).map_err(err)?;
    let history = db.chat(&id).map_err(err)?;
    let answer = summary::ask(&s, &m, &segs, &history, &question).await.map_err(err)?;
    db.add_chat(&id, "user", &question).map_err(err)?;
    db.add_chat(&id, "assistant", &answer).map_err(err)?;
    db.chat(&id).map_err(err)
}

#[tauri::command]
pub async fn detect_ai(app: AppHandle) -> Vec<crate::ai::DetectedProvider> {
    let s = app.state::<AppState>().settings.read().clone();
    crate::ai::detect(&s).await
}

#[derive(Serialize)]
pub struct AiTest {
    pub ok: bool,
    pub reply: String,
    pub millis: u128,
}

/// Send a tiny prompt to the selected provider to check it works.
#[tauri::command]
pub async fn test_ai(app: AppHandle) -> CmdResult<AiTest> {
    let mut s = app.state::<AppState>().settings.read().clone();
    if s.ai_provider.is_empty() {
        return Err("Choose an AI provider first.".into());
    }
    s.ai_enabled = true;
    let t = std::time::Instant::now();
    let r = crate::ai::complete(
        &s,
        "You are a connectivity check. Reply with one short sentence.",
        &[crate::ai::Msg::user("Say hello and name the model you are, in under 15 words.")],
    )
    .await;
    Ok(match r {
        Ok(reply) => AiTest { ok: true, reply, millis: t.elapsed().as_millis() },
        Err(e) => AiTest { ok: false, reply: e.to_string(), millis: t.elapsed().as_millis() },
    })
}

#[tauri::command]
pub fn export_markdown(app: AppHandle, id: String, path: String) -> CmdResult<()> {
    let db = &app.state::<AppState>().db;
    let m = db.get_meeting(&id).map_err(err)?.ok_or("Meeting not found")?;
    let segs = db.segments(&id).map_err(err)?;
    std::fs::write(path, summary::export_markdown(&m, &segs)).map_err(err)
}

#[tauri::command]
pub fn show_main(app: AppHandle) {
    show_main_window(&app);
}

#[tauri::command]
pub fn open_data_folder(app: AppHandle) -> CmdResult<()> {
    let dir = app.state::<AppState>().dir.clone();
    #[cfg(target_os = "windows")]
    let cmd = "explorer";
    #[cfg(target_os = "macos")]
    let cmd = "open";
    #[cfg(all(unix, not(target_os = "macos")))]
    let cmd = "xdg-open";
    std::process::Command::new(cmd).arg(dir).spawn().map_err(err)?;
    Ok(())
}
