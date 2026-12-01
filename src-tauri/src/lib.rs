mod ai;
mod audio;
mod commands;
mod db;
mod models;
mod recorder;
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
}

impl AppState {
    pub fn audio_dir(&self, meeting_id: &str) -> PathBuf {
        self.dir.join("audio").join(meeting_id)
    }
}

/// Exclude windows from screen capture/sharing so other participants never see the app.
pub fn apply_content_protection(app: &tauri::AppHandle) {
    let on = app.state::<AppState>().settings.read().hide_from_screen_share;
    for (_, w) in app.webview_windows() {
        let _ = w.set_content_protected(on);
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            let dir = app.path().app_data_dir()?;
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
            });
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
            commands::set_api_key,
            commands::clear_api_key,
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
        ])
        .run(tauri::generate_context!())
        .expect("error while running the app");
}
