use tauri::{AppHandle, Manager, WebviewUrl, WebviewWindow, WebviewWindowBuilder};
use tracing::error;

use super::window_ext::WindowExt;

const MAIN_WINDOW_NAME: &str = "main";
const RECORDING_WINDOW_NAME: &str = "recording";

pub fn prepare_recording_window(app: &AppHandle) -> Option<WebviewWindow> {
    let window = match app.get_webview_window(RECORDING_WINDOW_NAME) {
        Some(window) => Some(window),
        None => {
            let window_builder = WebviewWindowBuilder::new(
                app,
                RECORDING_WINDOW_NAME,
                WebviewUrl::App("recording.html".into()),
            )
            .title("")
            .transparent(true)
            .shadow(false)
            .center()
            .inner_size(600.0, 128.0)
            .resizable(false)
            .visible(false);

            match window_builder.build() {
                Ok(window) => {
                    window.set_transparent_titlebar(true, true);
                    window.hide().ok();

                    Some(window)
                }
                Err(e) => {
                    error!("Error building window: {}", e);
                    None
                }
            }
        }
    };

    return window;
}

pub fn show_recording_window(app: &AppHandle) {
    if let Some(window) = prepare_recording_window(&app) {
        window.set_transparent_titlebar(true, true);
        window.set_always_on_top(true).ok();
        window.show().ok();
        // window.set_focus().ok();
    }
}

pub fn hide_recording_window(app: &AppHandle) {
    if let Some(window) = app.get_webview_window(RECORDING_WINDOW_NAME) {
        window.hide().ok();
    }
}

pub fn show_main_window(app: &AppHandle) {
    let window = match app.get_webview_window(MAIN_WINDOW_NAME) {
        Some(window) => window,
        None => {
            let window_builder = WebviewWindowBuilder::new(
                app,
                MAIN_WINDOW_NAME,
                WebviewUrl::App("main.html".into()),
            )
            .title("localwhisper")
            .center()
            .inner_size(800.0, 600.0)
            .resizable(true)
            .visible(false);

            match window_builder.build() {
                Ok(window) => window,
                Err(e) => {
                    error!("Error building main window: {}", e);
                    return;
                }
            }
        }
    };
    window.show().ok();
    window.set_focus().ok();
}
