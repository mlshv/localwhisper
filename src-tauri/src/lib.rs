#[cfg(target_os = "macos")]
extern crate objc;

use std::sync::{Arc, Mutex};
use std::thread;
use tokio::sync::Mutex as TokioMutex;

use tauri::{AppHandle, Manager};
use tauri_plugin_dialog::{DialogExt, MessageDialogButtons, MessageDialogKind};
use tauri_plugin_global_shortcut::{Code, GlobalShortcutExt, Modifiers, Shortcut, ShortcutState};

mod audio;
mod core;
mod models;
mod recording_manager;
mod state;
mod storage_manager;
mod stt;
mod transcription_manager;
mod tray;
mod utils;
mod window;
mod window_ext;

use tracing::{info, warn};

use crate::core::{Core, CoreCallback, CoreState};
use crate::state::AppState;
use crate::storage_manager::StorageManager;
use crate::stt::TranscriptionResult;
use crate::tray::create_tray;
use crate::window::prepare_recording_window;
use window::{hide_recording_window, show_recording_window};

#[tauri::command]
fn hide_recording_window_command(app: AppHandle) {
    info!("hide_recording_window_command");
    hide_recording_window(&app);
}

#[tauri::command]
async fn get_state(state: tauri::State<'_, TokioMutex<AppState>>) -> Result<AppState, String> {
    Ok(AppState::get_state(&state).await)
}

struct AppCoreCallback {
    app_handle: AppHandle,
    core: Arc<Mutex<Core>>,
}

impl CoreCallback for AppCoreCallback {
    fn on_transcription_result(&self, result: Option<TranscriptionResult>) {
        if let Ok(mut core) = self.core.lock() {
            core.set_state(CoreState::Idle);

            if let Some(result) = result {
                if let Some(pid) = core.focused_app_pid {
                    core.focused_app_pid = None;
                    hide_recording_window(&self.app_handle);

                    let app = self.app_handle.clone();
                    let close_shortcut = Shortcut::new(None, Code::Escape);
                    thread::spawn(move || {
                        app.global_shortcut().unregister(close_shortcut).ok();
                    });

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
                    let app = self.app_handle.clone();
                    let text = result.transcription.clone();

                    info!("Setting app state");

                    tauri::async_runtime::spawn(async move {
                        if let Some(state) = app.try_state::<tokio::sync::Mutex<AppState>>() {
                            AppState::set(&state, &app, |s| s.transcription = Some(text)).await;
                        }
                    });
                }
            } else {
                info!("No transcription received");
            }
        }
    }

    fn on_state_change(&self, new_state: CoreState) {
        let app = self.app_handle.clone();
        tauri::async_runtime::spawn(async move {
            if let Some(state) = app.try_state::<TokioMutex<AppState>>() {
                AppState::set(&state, &app, |s| s.core_state = new_state).await;
            }
        });
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_window_state::Builder::new().build())
        .manage(TokioMutex::new(AppState::default()))
        .setup(|app| {
            let app_handle = app.handle();

            create_tray(&app_handle)?;
            prepare_recording_window(&app_handle);

            let storage_manager = match StorageManager::new(
                &app_handle
                    .path()
                    .app_data_dir()
                    .expect("Could not resolve app data dir"),
            ) {
                Ok(sm) => sm,
                Err(e) => {
                    app.dialog()
                        .message(&format!("Unable to initialize storage manager: {}", e))
                        .kind(MessageDialogKind::Error)
                        .title("Error")
                        .buttons(MessageDialogButtons::OkCustom("Okay".to_string()))
                        .blocking_show();

                    std::process::exit(0x1);
                }
            };

            info!(
                "is_whisper_model_downloaded: {}",
                storage_manager.is_whisper_model_downloaded
            );

            let core = Arc::new(Mutex::new(Core::new()?));

            let callback = AppCoreCallback {
                app_handle: app_handle.clone(),
                core: core.clone(),
            };

            if let Ok(mut core_instance) = core.lock() {
                core_instance.set_callback(Arc::new(callback));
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

                                let app_ = app.clone();
                                tauri::async_runtime::spawn(async move {
                                    if let Some(state) =
                                        app_.try_state::<tokio::sync::Mutex<AppState>>()
                                    {
                                        AppState::set(&state, &app_, |s| s.transcription = None)
                                            .await;
                                    }
                                });

                                let app = app.clone();
                                thread::spawn(move || {
                                    app.global_shortcut().unregister(close_shortcut).ok();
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
        .invoke_handler(tauri::generate_handler![
            hide_recording_window_command,
            get_state
        ])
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
