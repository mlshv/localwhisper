#[cfg(target_os = "macos")]
extern crate objc;

use std::thread;

use tauri::{AppHandle, Manager};
use tauri_plugin_global_shortcut::{Code, GlobalShortcutExt, Modifiers, Shortcut, ShortcutState};

mod audio;
// mod core;
// mod recording_manager;
mod tray;
mod window;
mod window_ext;

use tracing::info;

use crate::tray::create_tray;
use window::{hide_recording_window, show_recording_window};

#[tauri::command]
fn hide_recording_window_command(app: AppHandle) {
    info!("hide_recording_window_command");
    hide_recording_window(&app);
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_window_state::Builder::new().build())
        .setup(|app| {
            let app_handle = app.handle();

            create_tray(&app_handle)?;

            // let core = Core::new();

            let activation_shortcut = Shortcut::new(Some(Modifiers::ALT), Code::Space);
            let close_shortcut = Shortcut::new(None, Code::Escape);

            app_handle.plugin(
                tauri_plugin_global_shortcut::Builder::new()
                    .with_handler(move |app, shortcut, event| {
                        if let ShortcutState::Pressed = event.state() {
                            if shortcut == &activation_shortcut {
                                show_recording_window(&app);
                                // core.start_recording();
                                let app_clone = app.clone();
                                thread::spawn(move || {
                                    app_clone.global_shortcut().register(close_shortcut).ok();
                                });
                            } else if shortcut == &close_shortcut {
                                hide_recording_window(&app);
                                // core.stop_recording();
                                let app_clone = app.clone();
                                thread::spawn(move || {
                                    app_clone.global_shortcut().unregister(close_shortcut).ok();
                                });
                            }
                        }
                    })
                    .build(),
            )?;

            app_handle.global_shortcut().register(activation_shortcut)?;

            // it makes it possible to run the app in the background without dock icon
            Ok(app.set_activation_policy(tauri::ActivationPolicy::Accessory))
        })
        .invoke_handler(tauri::generate_handler![hide_recording_window_command])
        .build(tauri::generate_context!())
        .expect("error while running tauri application")
        .run(|app, event| match event {
            tauri::RunEvent::ExitRequested { api, .. } => {
                api.prevent_exit();
                for (_label, window) in app.webview_windows() {
                    window.close().unwrap();
                }
            }
            _ => (),
        });
}
