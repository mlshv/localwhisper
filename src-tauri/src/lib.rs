#[cfg(target_os = "macos")]
extern crate objc;

use std::sync::{Arc, Mutex};
use std::thread;

use tauri::{AppHandle, Manager};
use tauri_plugin_global_shortcut::{Code, GlobalShortcutExt, Modifiers, Shortcut, ShortcutState};

mod audio;
mod core;
mod models;
mod recording_manager;
mod stt;
mod transcription_manager;
mod tray;
mod utils;
mod window;
mod window_ext;

use tracing::{info, warn};

use crate::core::{Core, CoreState};
use crate::stt::TranscriptionResult;
use crate::transcription_manager::TranscriptionCallback;
use crate::tray::create_tray;
use window::{hide_recording_window, show_recording_window};

#[tauri::command]
fn hide_recording_window_command(app: AppHandle) {
    info!("hide_recording_window_command");
    hide_recording_window(&app);
}

struct AppTranscriptionCallback {
    app_handle: AppHandle,
    core: Arc<Mutex<Core>>,
}

impl TranscriptionCallback for AppTranscriptionCallback {
    fn on_transcription_result(&self, result: Option<TranscriptionResult>) {
        hide_recording_window(&self.app_handle);

        if let Ok(mut core) = self.core.lock() {
            core.state = CoreState::Idle;

            if let Some(result) = result {
                if let Some(pid) = core.focused_app_pid {
                    info!(
                        "Recording stopped, attempting to paste text to PID: {}",
                        pid
                    );

                    let _ = &self.app_handle.run_on_main_thread(move || {
                        info!("trying to paste to app: {:?}", pid);
                        #[cfg(target_os = "macos")]
                        utils::mac_integration::paste_text_to_app(pid, &result.transcription);
                    });
                } else {
                    warn!("No focused app PID stored, cannot paste text");
                }
            } else {
                info!("No transcription received");
            }
        }
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_window_state::Builder::new().build())
        .setup(|app| {
            let app_handle = app.handle();

            create_tray(&app_handle)?;

            let core = Arc::new(Mutex::new(Core::new()?));

            // create and set the transcription callback
            let callback = AppTranscriptionCallback {
                app_handle: app_handle.clone(),
                core: core.clone(),
            };

            if let Ok(mut core_instance) = core.lock() {
                core_instance.set_transcription_callback(Arc::new(callback));
            }

            let activation_shortcut = Shortcut::new(Some(Modifiers::ALT), Code::Space);
            let close_shortcut = Shortcut::new(None, Code::Escape);

            app_handle.plugin(
                tauri_plugin_global_shortcut::Builder::new()
                    .with_handler(move |app, shortcut, event| {
                        if event.state() != ShortcutState::Pressed {
                            return;
                        }

                        if let Ok(mut core) = core.lock() {
                            if shortcut == &activation_shortcut {
                                info!("Core: state is {:?}", core.state);

                                match core.state {
                                    CoreState::Idle => {
                                        if !utils::mac_integration::is_a11y_enabled() {
                                            warn!(
                                                "Accessibility is not enabled, cannot paste text"
                                            );
                                        } else {
                                            if let Some(pid) =
                                                utils::mac_integration::get_focused_app_pid()
                                            {
                                                info!("Storing focused app pid {}", pid);
                                                core.focused_app_pid = Some(pid);
                                            } else {
                                                info!("No focused app found");
                                            }
                                        }

                                        show_recording_window(&app);
                                        core.start_recording();

                                        let app_clone = app.clone();
                                        thread::spawn(move || {
                                            app_clone
                                                .global_shortcut()
                                                .register(close_shortcut)
                                                .ok();
                                        });
                                    }
                                    CoreState::Recording => {
                                        core.stop_recording();
                                        core.start_transcribing();
                                    }
                                    CoreState::Transcribing => {
                                        info!("Core: state is {:?}", core.state);
                                    }
                                }
                            } else if shortcut == &close_shortcut {
                                hide_recording_window(&app);
                                core.stop_recording();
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
