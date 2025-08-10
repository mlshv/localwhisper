#[cfg(target_os = "macos")]
extern crate objc;

use anyhow::Result;
use std::sync::{Arc, Mutex};
use std::thread;
use tokio::sync::Mutex as TokioMutex;

use tracing::{error, info, warn};
use tracing_appender::rolling::{RollingFileAppender, Rotation};
use tracing_subscriber::prelude::*;
use tracing_subscriber::EnvFilter;

use tauri::{AppHandle, Emitter, Manager};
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
mod whisper_model;
mod window;
mod window_ext;

use crate::core::{Core, CoreCallback, CoreState};
use crate::state::AppState;
use crate::storage_manager::StorageManager;
use crate::stt::TranscriptionResult;
use crate::tray::create_tray;
use crate::window::{
    hide_recording_window, prepare_recording_window, show_main_window, show_recording_window,
};

#[tauri::command]
fn hide_recording_window_command(app: AppHandle) {
    info!("hide_recording_window_command");
    hide_recording_window(&app);
}

#[tauri::command]
async fn get_state(state: tauri::State<'_, TokioMutex<AppState>>) -> Result<AppState, String> {
    Ok(AppState::get_state(&state).await)
}

#[tauri::command]
async fn download_whisper_model(app_handle: AppHandle) -> Result<(), String> {
    let storage_manager =
        StorageManager::new(&app_handle.path().app_data_dir().unwrap()).map_err(|e| e.to_string())?;

    let app = app_handle.clone();
    tokio::spawn(async move {
        let download_result = storage_manager
            .download_whisper_model(move |downloaded, total| {
                let progress = (downloaded as f64 / total as f64 * 100.0) as u8;
                let app = app.clone();

                tauri::async_runtime::spawn(async move {
                    if let Some(state) = app.try_state::<TokioMutex<AppState>>() {
                        AppState::set(&state, &app, |s| {
                            s.whisper_model_download_progress = progress;
                        }).await;
                    }
                });
            })
            .await;

        let app_handle_clone = app_handle.clone();
        if download_result.is_ok() {
            if let Some(state) = app_handle_clone.try_state::<tokio::sync::Mutex<AppState>>() {
                AppState::set(&state, &app_handle_clone, |s| {
                    s.is_whisper_model_downloaded = true
                })
                .await;
            }
            info!("Whisper model downloaded successfully.");
        } else {
            error!(
                "Failed to download whisper model: {}",
                download_result.err().unwrap()
            );
        }
    });

    Ok(())
}

#[tauri::command]
fn request_a11y_permission() -> bool {
    return utils::mac_integration::request_a11y_permission();
}

struct AppHandler {
    app_handle: AppHandle,
    core: Arc<Mutex<Core>>,
    #[cfg(target_os = "macos")]
    focused_element: Arc<Mutex<Option<utils::thread_safe_axuielement::ThreadSafeAXUIElement>>>,
}

impl CoreCallback for AppHandler {
    fn on_transcription_result(&self, result: Option<TranscriptionResult>) {
        if let Ok(mut core) = self.core.lock() {
            core.set_state(CoreState::Idle);

            if let Some(result) = result {
                #[cfg(target_os = "macos")]
                if let Ok(mut focused_elem) = self.focused_element.lock() {
                    if let Some(element) = focused_elem.take() {
                        hide_recording_window(&self.app_handle);

                        let app = self.app_handle.clone();
                        let close_shortcut = Shortcut::new(None, Code::Escape);
                        thread::spawn(move || {
                            app.global_shortcut().unregister(close_shortcut).ok();
                        });

                        info!("Recording stopped, attempting to paste text to stored element");

                        let transcription = result.transcription.clone();
                        info!("trying to paste to stored element");
                        if let Err(e) = element.paste_text(&transcription) {
                            error!("Failed to paste text to element: {}", e);
                        }
                    } else {
                        info!("No stored focused element, showing transcription in UI");
                        let app = self.app_handle.clone();
                        let text = result.transcription.clone();

                        tauri::async_runtime::spawn(async move {
                            if let Some(state) = app.try_state::<tokio::sync::Mutex<AppState>>() {
                                AppState::set(&state, &app, |s| s.transcription = Some(text)).await;
                            }
                        });
                    }
                }
                
                #[cfg(not(target_os = "macos"))]
                {
                    info!("Non-macOS platform, showing transcription in UI");
                    let app = self.app_handle.clone();
                    let text = result.transcription.clone();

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

    fn on_audio_level(&self, payload: f32) {
        if let Err(e) = self.app_handle.emit("audio-level", payload) {
            eprintln!("Failed to emit audio-level event: {}", e);
        }
    }
}

fn setup_logging(app: AppHandle) -> Result<()> {
    // set up rolling file appender
    let logs_path = app
        .path()
        .home_dir()
        .unwrap()
        .join("Library")
        .join("Logs")
        .join("app.localwhisper");

    let panic_logs_path = logs_path.clone();
    std::panic::set_hook(Box::new(move |info| {
        use std::fs::OpenOptions;
        use std::io::Write;
        let mut file = OpenOptions::new()
            .create(true)
            .append(true)
            .open(panic_logs_path.join("panic.log"))
            .unwrap();
        writeln!(file, "Panic occurred: {:?}", info).unwrap();
    }));

    let file_appender = RollingFileAppender::builder()
        .rotation(Rotation::DAILY)
        .filename_prefix("localwhisper")
        .filename_suffix("log")
        .max_log_files(5)
        .build(logs_path)?;

    // Create a custom layer for file logging
    let file_layer = tracing_subscriber::fmt::layer()
        .with_writer(file_appender)
        .with_ansi(false)
        .with_filter(EnvFilter::new("info"));

    // Create a custom layer for console logging
    let console_layer = tracing_subscriber::fmt::layer()
        .with_writer(std::io::stdout)
        .with_filter(EnvFilter::from_default_env());

    // Initialize the tracing subscriber with both layers
    tracing_subscriber::registry()
        .with(file_layer)
        .with(console_layer)
        .init();

    Ok(())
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

            setup_logging(app_handle.clone()).ok();
            info!("\n┌─────────────────────────────────────────┐\n│              localwhisper               │\n└─────────────────────────────────────────┘");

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

            let whisper_model_path = storage_manager.get_whisper_model_path();

            // check onboarding conditions: model download and accessibility permission
            let is_whisper_model_downloaded = storage_manager.is_whisper_model_downloaded;
            let is_a11y_allowed = utils::mac_integration::is_a11y_allowed();

            let app_ = app_handle.clone();
            tauri::async_runtime::spawn(async move {
                if let Some(state) = app_.try_state::<tokio::sync::Mutex<AppState>>() {
                    AppState::set(&state, &app_, |s| {
                        s.is_whisper_model_downloaded = is_whisper_model_downloaded;
                        s.is_a11y_allowed = is_a11y_allowed;
                }).await;
                }
            });
            // if model or a11y not ready, show main window and skip recording hotkey
            if !is_whisper_model_downloaded || !is_a11y_allowed {
                info!("Showing main window");
                show_main_window(&app_handle);
                return Ok(());
            }

            info!("All good, launching the app");

            if !is_whisper_model_downloaded {
                let app_handle_clone = app_handle.clone();
                app_handle
                    .dialog()
                    .message("Whisper model not found. It will be downloaded in the background.")
                    .kind(MessageDialogKind::Info)
                    .title("Model download")
                    .buttons(MessageDialogButtons::OkCustom("Okay".to_string()))
                    .show(move |_| {
                        info!("Starting whisper model download");
                        let rt = tokio::runtime::Runtime::new().unwrap();
                        rt.block_on(async {
                            match storage_manager.download_whisper_model(|_, _ | {}).await {
                                Ok(_) => {
                                    app_handle_clone
                                        .dialog()
                                        .message(
                                            "Whisper model has been downloaded. Please restart the app",
                                        )
                                        .kind(MessageDialogKind::Info)
                                        .title("Model downloaded")
                                        .buttons(MessageDialogButtons::OkCustom("Okay".to_string()))
                                        .blocking_show();

                                    std::process::exit(0x0);
                                }
                                Err(e) => {
                                    error!("Failed to download whisper model: {}", e);
                                    app_handle_clone
                                        .dialog()
                                        .message(&format!("Failed to download whisper model: {}", e))
                                        .kind(MessageDialogKind::Error)
                                        .title("Error")
                                        .buttons(MessageDialogButtons::OkCustom("Okay".to_string()))
                                        .blocking_show();
                                }
                            }
                        });
                    });
            }

            let core = Arc::new(Mutex::new(Core::new(whisper_model_path)?));

            let app_handler = Arc::new(AppHandler {
                app_handle: app_handle.clone(),
                core: core.clone(),
                #[cfg(target_os = "macos")]
                focused_element: Arc::new(Mutex::new(None)),
            });

            if let Ok(mut core_instance) = core.lock() {
                core_instance.set_callback(app_handler.clone());
            }

            let activation_shortcut = Shortcut::new(Some(Modifiers::ALT), Code::Space);
            let close_shortcut = Shortcut::new(None, Code::Escape);

            let app_handler_for_shortcut = app_handler.clone();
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
                                        let current_thread = std::thread::current();
                                        let thread_name = current_thread.name().unwrap_or("unknown");
                                        info!("Thread name: {}", thread_name);
                                        if !utils::mac_integration::request_a11y_permission() {
                                            warn!(
                                                "Accessibility is not enabled, cannot paste text"
                                            );
                                        } else {
                                            info!("a11y is enabled");
                                            #[cfg(target_os = "macos")]
                                            if let Some(element) =
                                                utils::mac_integration::get_focused_element_for_text_input()
                                            {
                                                info!("Storing focused element");
                                                let thread_safe_element = utils::thread_safe_axuielement::ThreadSafeAXUIElement::new(element);
                                                if let Ok(mut focused_elem) = app_handler_for_shortcut.focused_element.lock() {
                                                    *focused_elem = Some(thread_safe_element);
                                                }
                                            } else {
                                                info!("No focused text input element found");
                                            }
                                        }

                                        info!("Showing recording window");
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

                                // Clear the stored focused element since we're canceling
                                #[cfg(target_os = "macos")]
                                if let Ok(mut focused_elem) = app_handler_for_shortcut.focused_element.lock() {
                                    *focused_elem = None;
                                }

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
            get_state,
            download_whisper_model,
            request_a11y_permission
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
