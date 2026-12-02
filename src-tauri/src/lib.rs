mod ai;
mod audio;
mod commands;
mod db;
mod meeting_watch;
mod models;
mod recorder;
mod recordings;
mod settings;
mod summary;
mod transcriber;
mod tray;

use db::Db;
use parking_lot::{Mutex, RwLock};
use settings::Settings;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;
use tauri::{Manager, WindowEvent};

pub struct AppState {
    pub dir: PathBuf,
    pub db: Arc<Db>,
    pub settings: RwLock<Settings>,
    pub recorder: Mutex<Option<recorder::Recorder>>,
    pub engine: Mutex<Option<Arc<transcriber::Engine>>>,
    pub downloads: Mutex<HashMap<String, Arc<AtomicBool>>>,
    /// Meetings whose final pass is running.
    pub processing: Mutex<std::collections::HashSet<String>>,
    pub documents_dir: Option<PathBuf>,
    pub watch: Mutex<meeting_watch::WatchState>,
}

impl AppState {
    pub fn audio_dir(&self, meeting_id: &str) -> PathBuf {
        self.dir.join("audio").join(meeting_id)
    }

    pub fn recordings_root(&self) -> PathBuf {
        let custom = self.settings.read().recordings_dir.trim().to_string();
        if custom.is_empty() {
            recordings::default_root(self.documents_dir.clone(), &self.dir)
        } else {
            PathBuf::from(custom)
        }
    }
}

/// Exclude windows from screen capture/sharing so other participants never see the app.
pub fn apply_content_protection(app: &tauri::AppHandle) {
    let on = app.state::<AppState>().settings.read().hide_from_screen_share;
    for (_, w) in app.webview_windows() {
        let _ = w.set_content_protected(on);
    }
}

/// Register / unregister "launch at login" to match settings.
pub fn apply_autostart(app: &tauri::AppHandle) {
    use tauri_plugin_autostart::ManagerExt;
    let want = app.state::<AppState>().settings.read().launch_at_login;
    let al = app.autolaunch();
    let is = al.is_enabled().unwrap_or(false);
    if want && !is {
        let _ = al.enable();
    } else if !want && is {
        let _ = al.disable();
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_autostart::init(
            tauri_plugin_autostart::MacosLauncher::LaunchAgent,
            Some(vec!["--background"]),
        ))
        .setup(|app| {
            let dir = app.path().app_data_dir()?;
            // Versions named "GenZineers Notetaker" kept data in com.genzineers.notetaker: move it over.
            if !dir.exists() {
                if let Some(old) = dir.parent().map(|p| p.join("com.genzineers.notetaker")) {
                    if old.exists() {
                        let _ = std::fs::rename(&old, &dir);
                    }
                }
            }
            std::fs::create_dir_all(&dir)?;
            let db = Arc::new(Db::open(&dir.join("vault.db"))?);
            let settings = Settings::load(&dir);
            app.manage(AppState {
                dir,
                db,
                settings: RwLock::new(settings),
                recorder: Mutex::new(None),
                engine: Mutex::new(None),
                downloads: Mutex::new(HashMap::new()),
                processing: Mutex::new(Default::default()),
                documents_dir: app.path().document_dir().ok(),
                watch: Mutex::new(Default::default()),
            });
            apply_autostart(app.handle());
            // Launched at login: stay quietly in the tray.
            if std::env::args().any(|a| a == "--background") {
                if let Some(w) = app.get_webview_window("main") {
                    let _ = w.hide();
                }
            }
            meeting_watch::spawn(app.handle().clone());
            commands::backfill_recordings(app.handle().clone());
            tray::create(app.handle())?;
            apply_content_protection(app.handle());
            Ok(())
        })
        .on_window_event(|window, event| {
            // Closing the main window hides it to the tray so recording keeps running.
            if let WindowEvent::CloseRequested { api, .. } = event {
                if window.label() == "main" {
                    api.prevent_close();
                    let _ = window.hide();
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_status,
            commands::list_models,
            commands::download_model,
            commands::cancel_download,
            commands::delete_model,
            commands::get_settings,
            commands::save_settings,
            commands::list_devices,
            commands::set_secret,
            commands::clear_secret,
            commands::ai_open_install,
            commands::ai_open_terminal,
            commands::ai_start_ollama,
            commands::ai_ollama_pull,
            commands::create_meeting,
            commands::list_meetings,
            commands::search_meetings,
            commands::get_meeting,
            commands::update_meeting,
            commands::update_segment,
            commands::delete_meeting,
            commands::start_recording,
            commands::pause_recording,
            commands::stop_recording,
            commands::retranscribe,
            commands::summarize_local,
            commands::summarize_ai,
            commands::detect_ai,
            commands::test_ai,
            commands::ask_meeting,
            commands::export_markdown,
            commands::show_main,
            commands::open_data_folder,
            commands::accept_terms,
            commands::quit_app,
            commands::open_support,
            commands::support_prompt_answer,
            commands::open_recordings_folder,
            commands::reveal_recording,
            commands::pick_recordings_folder,
            commands::get_overlay,
            commands::overlay_record,
            commands::overlay_dismiss,
            commands::set_overlay_transcript,
        ])
        .run(tauri::generate_context!())
        .expect("error while running the app");
}
