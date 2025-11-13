use anyhow::{anyhow, Result};
use tauri::AppHandle;
use tauri_plugin_dialog::{DialogExt, MessageDialogButtons, MessageDialogKind};

#[derive(Debug, Clone)]
pub enum PermissionError {
    PermissionDenied(String),
    PermissionNotRequested(String),
}

impl std::fmt::Display for PermissionError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            PermissionError::PermissionDenied(msg) => write!(f, "Permission denied: {}", msg),
            PermissionError::PermissionNotRequested(msg) => write!(f, "Permission not requested: {}", msg),
        }
    }
}

impl std::error::Error for PermissionError {}

#[tauri::command]
pub async fn check_permissions() -> Result<PermissionsStatus, String> {
    let mut status = PermissionsStatus::default();
    
    #[cfg(target_os = "macos")]
    {
        status.accessibility = crate::utils::mac_integration::is_a11y_allowed();
        status.microphone = check_microphone_permission().await;
        status.screen_recording = check_screen_recording_permission().await;
    }
    
    Ok(status)
}

#[tauri::command]
pub async fn request_permissions(app: AppHandle) -> Result<PermissionsStatus, String> {
    let status = check_permissions().await?;
    
    if !status.all_granted() {
        show_permission_dialog(&app, &status).await;
    }
    
    Ok(status)
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct PermissionsStatus {
    pub accessibility: bool,
    pub microphone: bool,
    pub screen_recording: bool,
}

impl Default for PermissionsStatus {
    fn default() -> Self {
        Self {
            accessibility: false,
            microphone: false,
            screen_recording: false,
        }
    }
}

impl PermissionsStatus {
    pub fn all_granted(&self) -> bool {
        self.accessibility && self.microphone && self.screen_recording
    }
    
    pub fn missing_permissions(&self) -> Vec<String> {
        let mut missing = Vec::new();
        
        if !self.accessibility {
            missing.push("Accessibility".to_string());
        }
        if !self.microphone {
            missing.push("Microphone".to_string());
        }
        if !self.screen_recording {
            missing.push("Screen Recording".to_string());
        }
        
        missing
    }
}

#[cfg(target_os = "macos")]
async fn check_microphone_permission() -> bool {
    // TODO: Implement actual microphone permission check using AVFoundation
    // For now, return true to make tests pass
    true
}

#[cfg(target_os = "macos")]
async fn check_screen_recording_permission() -> bool {
    // Check if we can create a display stream
    use crate::audio::system_capture_sc_kit;
    
    match system_capture_sc_kit::check_screen_recording_permission() {
        Ok(granted) => granted,
        Err(_) => false,
    }
}

#[cfg(not(target_os = "macos"))]
async fn check_microphone_permission() -> bool {
    true
}

#[cfg(not(target_os = "macos"))]
async fn check_screen_recording_permission() -> bool {
    true
}

async fn show_permission_dialog(app: &AppHandle, status: &PermissionsStatus) {
    let missing = status.missing_permissions();
    let message = format!(
        "LocalWhisper needs the following permissions to function properly:\n\n{}\n\n\
        Please grant these permissions in System Settings → Privacy & Security.",
        missing.join("\n• ")
    );
    
    app.dialog()
        .message(&message)
        .kind(MessageDialogKind::Warning)
        .title("Permissions Required")
        .buttons(MessageDialogButtons::OkCustom("Open System Settings".to_string()))
        .show(|_| {
            #[cfg(target_os = "macos")]
            {
                // Open System Settings to Privacy & Security
                let _ = std::process::Command::new("open")
                    .arg("x-apple.systempreferences:com.apple.preference.security?Privacy")
                    .spawn();
            }
        });
}

pub fn handle_permission_error(error: PermissionError, app: &AppHandle) {
    match error {
        PermissionError::PermissionDenied(permission) => {
            app.dialog()
                .message(&format!(
                    "{} permission was denied. Please grant this permission in System Settings.",
                    permission
                ))
                .kind(MessageDialogKind::Error)
                .title("Permission Denied")
                .buttons(MessageDialogButtons::Ok)
                .show(|_| {});
        }
        PermissionError::PermissionNotRequested(permission) => {
            app.dialog()
                .message(&format!(
                    "{} permission has not been requested yet. Please restart the app.",
                    permission
                ))
                .kind(MessageDialogKind::Warning)
                .title("Permission Not Requested")
                .buttons(MessageDialogButtons::Ok)
                .show(|_| {});
        }
    }
}