use anyhow::Result;
use std::sync::{Arc, Mutex};
use tokio::sync::Mutex as TokioMutex;

use tracing::{error, info};
use tracing_appender::rolling::{RollingFileAppender, Rotation};
use tracing_subscriber::prelude::*;
use tracing_subscriber::EnvFilter;

use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_dialog::{DialogExt, MessageDialogButtons, MessageDialogKind};

mod audio;
mod commands;
mod core;
mod models;
mod recording_manager;
pub mod speaker;
mod state;
mod storage_manager;
mod stt;
mod transcription_manager;
pub mod transcription;
pub mod utils;
mod whisper_model;
mod window;
mod window_ext;
pub mod recorder;
mod permissions;

// minimal public re-exports for isolated agent testing
pub use crate::audio::raw_audio;
#[cfg(target_os = "macos")]
pub use crate::audio::system_capture_sc_kit;
pub use crate::audio::system_capture;

// Export UI command types and functions for testing
pub use crate::commands::{
    AudioSourceConfig, RecordingEntry, AudioSourceInfo,
    start_audio_source, stop_audio_source, list_recordings,
    transcribe_recording, export_recording_to_m4a, get_available_audio_sources
};

use crate::core::{Core, CoreCallback, CoreState};
use crate::state::AppState;
use crate::storage_manager::StorageManager;
use crate::stt::TranscriptionResult;
use crate::window::{hide_recording_window, show_main_window};
use crate::permissions::{check_permissions, request_permissions, handle_permission_error, PermissionError};

#[tauri::command]
fn hide_recording_window_command(app: AppHandle) { hide_recording_window(&app); }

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
                        AppState::set(&state, &app, |s| s.whisper_model_download_progress = progress).await;
                    }
                });
            })
            .await;

        let app_handle_clone = app_handle.clone();
        if download_result.is_ok() {
            if let Some(state) = app_handle_clone.try_state::<tokio::sync::Mutex<AppState>>() {
                AppState::set(&state, &app_handle_clone, |s| s.is_whisper_model_downloaded = true).await;
            }
            info!("Whisper model downloaded successfully.");
        } else {
            error!("Failed to download whisper model: {}", download_result.err().unwrap());
        }
    });

    Ok(())
}

#[tauri::command]
fn request_a11y_permission() -> bool { utils::mac_integration::request_a11y_permission() }

struct AppHandler {
    app_handle: AppHandle,
    core: Arc<Mutex<Core>>, // retained for future use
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
                        let transcription = result.transcription.clone();
                        if let Err(e) = element.paste_text(&transcription) { error!("Failed to paste text to element: {}", e); }
                    } else {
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
                    let app = self.app_handle.clone();
                    let text = result.transcription.clone();
                    tauri::async_runtime::spawn(async move {
                        if let Some(state) = app.try_state::<tokio::sync::Mutex<AppState>>() {
                            AppState::set(&state, &app, |s| s.transcription = Some(text)).await;
                        }
                    });
                }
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

    fn on_audio_level(&self, payload: f32) { let _ = self.app_handle.emit("audio-level", payload); }
}

fn setup_logging(app: AppHandle) -> Result<()> {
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
        let mut file = OpenOptions::new().create(true).append(true).open(panic_logs_path.join("panic.log")).unwrap();
        writeln!(file, "Panic occurred: {:?}", info).unwrap();
    }));

    let file_appender = RollingFileAppender::builder()
        .rotation(Rotation::DAILY)
        .filename_prefix("localwhisper")
        .filename_suffix("log")
        .max_log_files(5)
        .build(logs_path)?;

    let file_layer = tracing_subscriber::fmt::layer().with_writer(file_appender).with_ansi(false).with_filter(EnvFilter::new("info"));
    let console_layer = tracing_subscriber::fmt::layer().with_writer(std::io::stdout).with_filter(EnvFilter::from_default_env());

    tracing_subscriber::registry().with(file_layer).with(console_layer).init();
    Ok(())
}

// no explicit app shell info command; tests inspect windows directly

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

            // app shell refactor: no tray, no global shortcuts, show main window immediately
            show_main_window(&app_handle);

            let storage_manager = match StorageManager::new(
                &app_handle.path().app_data_dir().expect("Could not resolve app data dir"),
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

            let is_whisper_model_downloaded = storage_manager.is_whisper_model_downloaded;
            let is_a11y_allowed = utils::mac_integration::is_a11y_allowed();

            // Check permissions on startup
            let app_for_permissions = app_handle.clone();
            tauri::async_runtime::spawn(async move {
                match check_permissions().await {
                    Ok(status) => {
                        if !status.all_granted() {
                            let _ = request_permissions(app_for_permissions.clone()).await;
                        }
                    }
                    Err(e) => {
                        error!("Failed to check permissions: {}", e);
                        handle_permission_error(
                            PermissionError::PermissionDenied("Unable to check permissions".to_string()),
                            &app_for_permissions
                        );
                    }
                }
            });

            let app_ = app_handle.clone();
            tauri::async_runtime::spawn(async move {
                if let Some(state) = app_.try_state::<tokio::sync::Mutex<AppState>>() {
                    AppState::set(&state, &app_, |s| {
                        s.is_whisper_model_downloaded = is_whisper_model_downloaded;
                        s.is_a11y_allowed = is_a11y_allowed;
                    }).await;
                }
            });

            // initialize core but do not wire global shortcuts
            let core = Arc::new(Mutex::new(Core::new(whisper_model_path)?));
            let app_handler = Arc::new(AppHandler {
                app_handle: app_handle.clone(),
                core: core.clone(),
                #[cfg(target_os = "macos")]
                focused_element: Arc::new(Mutex::new(None)),
            });
            if let Ok(mut core_instance) = core.lock() { core_instance.set_callback(app_handler.clone()); }

            // ensure Regular activation (dock app)
            Ok(app.set_activation_policy(tauri::ActivationPolicy::Regular))
        })
        .invoke_handler(tauri::generate_handler![
            hide_recording_window_command,
            get_state,
            download_whisper_model,
            request_a11y_permission,
            start_audio_source,
            stop_audio_source,
            list_recordings,
            transcribe_recording,
            export_recording_to_m4a,
            get_available_audio_sources,
            check_permissions,
            request_permissions,
        ])
        .build(tauri::generate_context!())
        .expect("error while running tauri application")
        .run(|app, event| match event {
            tauri::RunEvent::ExitRequested { api, .. } => {
                api.prevent_exit();
                for (_label, window) in app.webview_windows() { let _ = window.close(); }
            }
            _ => (),
        });
}


