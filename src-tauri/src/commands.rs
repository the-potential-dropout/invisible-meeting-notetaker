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
    pub recordings_dir: String,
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
        recordings_dir: st.recordings_root().to_string_lossy().into(),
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
    crate::apply_autostart(&app);
    Ok(())
}

#[tauri::command]
pub fn list_devices() -> crate::audio::capture::DeviceList {
    crate::audio::capture::list_devices()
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
    if update.title.is_some() {
        // Keep recording file names in step with the meeting title.
        if let Some(m) = db.get_meeting(&id).map_err(err)? {
            let paths = crate::recordings::decode_paths(&m.recording_path);
            if !paths.is_empty() {
                let renamed = crate::recordings::rename_all(&paths, &m);
                let _ = db.set_recording_path(&id, &crate::recordings::encode_paths(&renamed));
            }
        }
    }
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
    if let Ok(Some(m)) = st.db.get_meeting(&id) {
        for p in crate::recordings::decode_paths(&m.recording_path) {
            let _ = std::fs::remove_file(p);
        }
    }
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
    if let Some(w) = app.get_webview_window("main") {
        let title = match &status {
            Some(s) if s.paused => "❚❚ PAUSED — The Potential Dropout Notetaker",
            Some(_) => "● REC — The Potential Dropout Notetaker",
            None => "The Potential Dropout Notetaker",
        };
        let _ = w.set_title(title);
    }
    let _ = app.emit("recording-state", status);
}

pub fn show_main_window(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.show();
        let _ = w.unminimize();
        let _ = w.set_focus();
    }
}

const OVERLAY_W: f64 = 404.0;

fn overlay_height(app: &AppHandle) -> f64 {
    let st = app.state::<AppState>();
    let recording = st.recorder.lock().is_some();
    if recording {
        if st.settings.read().mini_show_transcript { 260.0 } else { 76.0 }
    } else {
        112.0 // "Meeting detected" prompt + consent reminder
    }
}

/// Show (or resize) the small always-on-top window: meeting prompt, or recorder + live transcript.
pub fn show_overlay(app: &AppHandle) {
    let protect = app.state::<AppState>().settings.read().hide_from_screen_share;
    let h = overlay_height(app);
    if let Some(w) = app.get_webview_window("mini") {
        let _ = w.set_size(tauri::LogicalSize::new(OVERLAY_W, h));
        let _ = w.show();
        return;
    }
    let mut builder = WebviewWindowBuilder::new(app, "mini", WebviewUrl::App("index.html#mini".into()))
        .title("Notetaker")
        .inner_size(OVERLAY_W, h)
        .resizable(false)
        .decorations(false)
        .always_on_top(true)
        .skip_taskbar(true)
        .focused(false)
        .content_protected(protect);
    if let Ok(Some(mon)) = app.primary_monitor() {
        let scale = mon.scale_factor();
        let size = mon.size().to_logical::<f64>(scale);
        builder = builder.position(size.width - OVERLAY_W - 20.0, 48.0);
    }
    let _ = builder.build();
}

/// Close the overlay unless it still has something to show.
pub fn hide_overlay_if_idle(app: &AppHandle) {
    let st = app.state::<AppState>();
    let busy = st.recorder.lock().is_some() || st.watch.lock().prompt.is_some();
    if !busy {
        if let Some(w) = app.get_webview_window("mini") {
            let _ = w.close();
        }
    }
}

fn show_mini(app: &AppHandle) {
    show_overlay(app);
}

fn hide_mini(app: &AppHandle) {
    hide_overlay_if_idle(app);
}

#[derive(Serialize)]
pub struct OverlayState {
    pub prompt: Option<crate::meeting_watch::MicUser>,
    pub recording: Option<RecorderStatus>,
    pub show_transcript: bool,
}

#[tauri::command]
pub fn get_overlay(app: AppHandle) -> OverlayState {
    let st = app.state::<AppState>();
    let recording = st.recorder.lock().as_ref().map(|r| r.status());
    let prompt = st.watch.lock().prompt.clone();
    let show_transcript = st.settings.read().mini_show_transcript;
    OverlayState { prompt, recording, show_transcript }
}

/// "Record" on the meeting-detected prompt: new meeting named after the app, start recording.
#[tauri::command]
pub async fn overlay_record(app: AppHandle) -> CmdResult<String> {
    let st = app.state::<AppState>();
    let detected = st.watch.lock().prompt.take();
    let title = match &detected {
        Some(d) if d.app == "Browser meeting" => chrono::Local::now().format("Web meeting · %b %-d, %-I:%M %p").to_string(),
        Some(d) => format!("{} meeting · {}", d.app, chrono::Local::now().format("%b %-d, %-I:%M %p")),
        None => default_title(),
    };
    let m = st.db.create_meeting(&title).map_err(err)?;
    let app2 = app.clone();
    let id = m.id.clone();
    tauri::async_runtime::spawn_blocking(move || start(&app2, &id)).await.map_err(err)??;
    if let Some(d) = detected {
        st.watch.lock().auto_key = Some(d.key);
    }
    show_overlay(&app);
    let _ = app.emit("navigate-meeting", m.id.clone());
    Ok(m.id)
}

#[tauri::command]
pub fn overlay_dismiss(app: AppHandle) {
    let st = app.state::<AppState>();
    {
        let mut w = st.watch.lock();
        if let Some(p) = w.prompt.take() {
            w.dismissed.insert(p.key);
        }
    }
    hide_overlay_if_idle(&app);
}

#[tauri::command]
pub fn set_overlay_transcript(app: AppHandle, show: bool) -> CmdResult<()> {
    let st = app.state::<AppState>();
    {
        let mut s = st.settings.write();
        s.mini_show_transcript = show;
        s.save(&st.dir).map_err(err)?;
    }
    show_overlay(&app);
    Ok(())
}

pub fn start(app: &AppHandle, meeting_id: &str) -> Result<(), String> {
    let st = app.state::<AppState>();
    if !st.settings.read().terms_accepted() {
        show_main_window(app);
        return Err("Please review and accept the Terms and the recording-consent notice in the app before recording.".into());
    }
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
    {
        // Don't re-offer to record a call the user just stopped recording.
        let mut w = st.watch.lock();
        w.prompt = None;
        w.auto_key = None;
        w.dismissed.extend(crate::meeting_watch::meeting_mic_users().into_iter().map(|u| u.key));
    }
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
        if s.keep_audio {
            export_recording(&app, &id, &audio_dir);
        } else {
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

/// Send a tiny prompt to a provider (the selected one by default) to check it works.
#[tauri::command]
pub async fn test_ai(app: AppHandle, provider: Option<String>, model: Option<String>) -> CmdResult<AiTest> {
    let mut s = app.state::<AppState>().settings.read().clone();
    if let Some(p) = provider.filter(|p| !p.is_empty()) {
        s.ai_provider = p;
    }
    if let Some(m) = model {
        s.ai_models.insert(s.ai_provider.clone(), m);
    }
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
pub fn ai_open_install(id: String) -> CmdResult<()> {
    let url = crate::ai::install_url(&id).ok_or("No install page for this provider")?;
    crate::ai::open_url(url).map_err(err)
}

#[tauri::command]
pub fn ai_open_terminal(action: String) -> CmdResult<String> {
    crate::ai::open_terminal(&action).map_err(err)?;
    Ok(crate::ai::terminal_command(&action).unwrap_or_default().to_string())
}

#[tauri::command]
pub async fn ai_start_ollama(app: AppHandle) -> CmdResult<()> {
    let base = app.state::<AppState>().settings.read().ollama_url.clone();
    crate::ai::start_ollama(&base).await.map_err(err)
}

#[tauri::command]
pub async fn ai_ollama_pull(app: AppHandle, model: String) -> CmdResult<()> {
    let base = app.state::<AppState>().settings.read().ollama_url.clone();
    let model = model.trim().to_string();
    if model.is_empty() || model.contains(char::is_whitespace) {
        return Err("Enter a model name like qwen3:8b".into());
    }
    let app2 = app.clone();
    let r = crate::ai::ollama_pull(&base, &model, move |p| {
        let _ = app2.emit("ollama-pull-progress", p);
    })
    .await;
    let _ = app.emit(
        "ollama-pull-progress",
        crate::ai::PullProgress {
            model: model.clone(),
            status: if r.is_ok() { "success".into() } else { "error".into() },
            completed: 0,
            total: 0,
            done: true,
            error: r.as_ref().err().map(|e| e.to_string()),
        },
    );
    r.map_err(err)
}

#[tauri::command]
pub fn set_secret(name: String, key: String) -> CmdResult<()> {
    let key = key.trim();
    match name.as_str() {
        "anthropic" => {
            if !key.starts_with("sk-ant-") {
                return Err("That doesn't look like an Anthropic API key (it starts with sk-ant-).".into());
            }
            secrets::set(secrets::ANTHROPIC, key).map_err(err)
        }
        "openai" => {
            if !key.starts_with("sk-") {
                return Err("That doesn't look like an OpenAI API key (it starts with sk-).".into());
            }
            secrets::set(secrets::OPENAI, key).map_err(err)
        }
        _ => Err("unknown key".into()),
    }
}

#[tauri::command]
pub fn clear_secret(name: String) {
    match name.as_str() {
        "anthropic" => secrets::clear(secrets::ANTHROPIC),
        "openai" => secrets::clear(secrets::OPENAI),
        _ => {}
    }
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

/// Mix a finished take into a dated, readable file in the Recordings folder.
fn export_recording(app: &AppHandle, id: &str, take: &std::path::Path) {
    let st = app.state::<AppState>();
    let Ok(Some(m)) = st.db.get_meeting(id) else { return };
    let mut paths = crate::recordings::decode_paths(&m.recording_path);
    paths.retain(|p| p.exists());
    let takes = list_takes(&st.audio_dir(id));
    let part = if takes.len() > 1 { takes.iter().position(|(t, _)| t == take).map(|i| i + 1) } else { None };
    // When a second take appears, label the first file "(part 1)".
    if part == Some(2) && paths.len() == 1 {
        let first = &paths[0];
        if let (Some(dir), Some(stem)) = (first.parent(), first.file_stem()) {
            let renamed = dir.join(format!("{} (part 1).wav", stem.to_string_lossy()));
            if std::fs::rename(first, &renamed).is_ok() {
                paths[0] = renamed;
            }
        }
    }
    match crate::recordings::export_take(&st.recordings_root(), &m, take, part) {
        Ok(Some(p)) => {
            paths.push(p);
            let _ = st.db.set_recording_path(id, &crate::recordings::encode_paths(&paths));
        }
        Ok(None) => {}
        Err(e) => {
            let _ = app.emit("app-error", format!("Couldn't save the recording file: {e}"));
        }
    }
}

/// On startup: export kept audio from meetings recorded before recordings existed.
pub fn backfill_recordings(app: AppHandle) {
    std::thread::spawn(move || {
        let st = app.state::<AppState>();
        if !st.settings.read().keep_audio {
            return;
        }
        let Ok(meetings) = st.db.list_meetings() else { return };
        for m in meetings.into_iter().filter(|m| m.has_audio && m.recording_path.trim().is_empty() && m.status == "done") {
            for (take, _) in list_takes(&st.audio_dir(&m.id)) {
                export_recording(&app, &m.id, &take);
            }
        }
    });
}

#[tauri::command]
pub fn open_recordings_folder(app: AppHandle) -> CmdResult<String> {
    let root = app.state::<AppState>().recordings_root();
    std::fs::create_dir_all(&root).map_err(err)?;
    crate::recordings::reveal(&root).map_err(err)?;
    Ok(root.to_string_lossy().into())
}

/// Show this meeting's recording selected in Explorer / Finder.
#[tauri::command]
pub fn reveal_recording(app: AppHandle, id: String) -> CmdResult<()> {
    let st = app.state::<AppState>();
    let m = st.db.get_meeting(&id).map_err(err)?.ok_or("Meeting not found")?;
    let path = crate::recordings::decode_paths(&m.recording_path).into_iter().find(|p| p.exists());
    match path {
        Some(p) => crate::recordings::reveal(&p).map_err(err),
        None => Err("This meeting has no saved recording. Turn on \"Keep audio\" in Settings → Privacy & storage to save recordings.".into()),
    }
}

/// Let the user choose a different Recordings folder; existing files stay where they are.
#[tauri::command]
pub async fn pick_recordings_folder(app: AppHandle) -> CmdResult<Option<String>> {
    use tauri_plugin_dialog::DialogExt;
    let start = app.state::<AppState>().recordings_root();
    let (tx, rx) = tokio::sync::oneshot::channel();
    app.dialog()
        .file()
        .set_title("Choose where to save recordings")
        .set_directory(start)
        .pick_folder(move |p| {
            let _ = tx.send(p);
        });
    let Some(folder) = rx.await.map_err(err)? else { return Ok(None) };
    let path = folder.into_path().map_err(err)?;
    let st = app.state::<AppState>();
    let mut s = st.settings.read().clone();
    s.recordings_dir = path.to_string_lossy().into();
    s.save(&st.dir).map_err(err)?;
    *st.settings.write() = s;
    Ok(Some(path.to_string_lossy().into()))
}

pub const SUPPORT_URL: &str = "https://www.patreon.com/cw/ThePotentialDropout";

/// Open the creator's Patreon page (fixed link).
#[tauri::command]
pub fn open_support() -> CmdResult<()> {
    crate::ai::open_url(SUPPORT_URL).map_err(err)
}

/// "Maybe later" (snooze for 14 days) or "Don't ask again".
#[tauri::command]
pub fn support_prompt_answer(app: AppHandle, never: bool) -> CmdResult<()> {
    let st = app.state::<AppState>();
    let mut s = st.settings.write();
    if never {
        s.support_prompt_dismissed = true;
    } else {
        s.support_prompt_snooze_until = chrono::Utc::now().timestamp_millis() + 14 * 24 * 3600 * 1000;
    }
    s.save(&st.dir).map_err(err)
}

/// Record that the user accepted the Terms, Privacy Policy and recording-consent duty.
#[tauri::command]
pub fn accept_terms(app: AppHandle, version: u32) -> CmdResult<()> {
    let st = app.state::<AppState>();
    let mut s = st.settings.write();
    s.terms_accepted_version = version;
    s.terms_accepted_at = chrono::Utc::now().timestamp_millis();
    s.save(&st.dir).map_err(err)
}

#[tauri::command]
pub fn quit_app(app: AppHandle) {
    let _ = stop(&app);
    app.exit(0);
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
