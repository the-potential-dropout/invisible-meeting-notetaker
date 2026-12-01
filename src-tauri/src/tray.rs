use crate::commands;
use crate::AppState;
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager};

pub const TRAY_ID: &str = "main-tray";

pub fn create(app: &AppHandle) -> tauri::Result<()> {
    let show = MenuItem::with_id(app, "show", "Open The Potential Dropout Notetaker", true, None::<&str>)?;
    let start = MenuItem::with_id(app, "start", "Start Recording", true, None::<&str>)?;
    let pause = MenuItem::with_id(app, "pause", "Pause / Resume", true, None::<&str>)?;
    let stop = MenuItem::with_id(app, "stop", "Stop Recording", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)?;
    let sep = PredefinedMenuItem::separator(app)?;
    let sep2 = PredefinedMenuItem::separator(app)?;
    let menu = Menu::with_items(app, &[&show, &sep, &start, &pause, &stop, &sep2, &quit])?;

    TrayIconBuilder::with_id(TRAY_ID)
        .icon(app.default_window_icon().cloned().expect("app icon"))
        .tooltip("The Potential Dropout Notetaker")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| {
            let app = app.clone();
            match event.id.as_ref() {
                "show" => commands::show_main_window(&app),
                "start" => {
                    tauri::async_runtime::spawn(async move {
                        match commands::quick_start(&app).await {
                            Ok(id) => {
                                commands::show_main_window(&app);
                                let _ = app.emit("navigate-meeting", id);
                            }
                            Err(e) => {
                                commands::show_main_window(&app);
                                let _ = app.emit("app-error", e);
                            }
                        }
                    });
                }
                "pause" => {
                    let state = app.state::<AppState>();
                    let paused = state.recorder.lock().as_ref().map(|r| r.is_paused());
                    if let Some(p) = paused {
                        let _ = commands::set_paused(&app, !p);
                    }
                }
                "stop" => {
                    let _ = commands::stop(&app);
                }
                "quit" => {
                    let _ = commands::stop(&app);
                    app.exit(0);
                }
                _ => {}
            }
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = event {
                commands::show_main_window(tray.app_handle());
            }
        })
        .build(app)?;
    Ok(())
}

pub fn set_recording(app: &AppHandle, recording: bool) {
    if let Some(tray) = app.tray_by_id(TRAY_ID) {
        let _ = tray.set_tooltip(Some(if recording {
            "The Potential Dropout Notetaker — recording"
        } else {
            "The Potential Dropout Notetaker"
        }));
    }
}
