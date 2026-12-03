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

static BLINKING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// The app icon with a solid dot (red = recording, amber = paused) in the bottom-right corner.
fn badge_icon(base: &tauri::image::Image<'_>, rgb: [u8; 3]) -> tauri::image::Image<'static> {
    let (w, h) = (base.width(), base.height());
    let mut px = base.rgba().to_vec();
    let r = w.min(h) as f32 * 0.30;
    let ring = (w.min(h) as f32 * 0.07).max(1.0);
    let (cx, cy) = (w as f32 - r - ring, h as f32 - r - ring);
    for y in 0..h {
        for x in 0..w {
            let d = ((x as f32 + 0.5 - cx).powi(2) + (y as f32 + 0.5 - cy).powi(2)).sqrt();
            let i = ((y * w + x) * 4) as usize;
            if d <= r {
                px[i..i + 4].copy_from_slice(&[rgb[0], rgb[1], rgb[2], 255]);
            } else if d <= r + ring {
                px[i..i + 4].copy_from_slice(&[255, 255, 255, 255]);
            }
        }
    }
    tauri::image::Image::new_owned(px, w, h)
}

/// Tray tooltip + a blinking red dot on the tray icon while recording (steady amber when paused).
pub fn set_recording(app: &AppHandle, recording: bool) {
    use std::sync::atomic::Ordering;
    if let Some(tray) = app.tray_by_id(TRAY_ID) {
        let _ = tray.set_tooltip(Some(if recording {
            "● REC — The Potential Dropout Notetaker is recording"
        } else {
            "The Potential Dropout Notetaker"
        }));
    }
    if !recording {
        BLINKING.store(false, Ordering::Relaxed);
        return;
    }
    if BLINKING.swap(true, Ordering::Relaxed) {
        return; // already blinking
    }
    let app = app.clone();
    std::thread::spawn(move || {
        let Some(normal) = app.default_window_icon().map(|i| i.clone().to_owned()) else { return };
        let red = badge_icon(&normal, [229, 29, 29]);
        let amber = badge_icon(&normal, [245, 158, 11]);
        let mut on = true;
        while BLINKING.load(Ordering::Relaxed) {
            let paused = app
                .state::<AppState>()
                .recorder
                .lock()
                .as_ref()
                .map(|r| r.is_paused())
                .unwrap_or(false);
            let icon = if paused { amber.clone() } else if on { red.clone() } else { normal.clone() };
            if let Some(tray) = app.tray_by_id(TRAY_ID) {
                let _ = tray.set_icon(Some(icon));
            }
            on = !on;
            std::thread::sleep(std::time::Duration::from_millis(550));
        }
        if let Some(tray) = app.tray_by_id(TRAY_ID) {
            let _ = tray.set_icon(Some(normal));
        }
    });
}
