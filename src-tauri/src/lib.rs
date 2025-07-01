#[cfg(target_os = "macos")]
extern crate objc;

mod window_ext;
mod window;

use window_ext::WindowExt;

use tauri::menu::{Menu, MenuItem};
use tauri::tray::TrayIconBuilder;
use tauri::{AppHandle, Manager, WebviewUrl, WebviewWindowBuilder};
use tauri_plugin_global_shortcut::{Code, GlobalShortcutExt, Modifiers, Shortcut, ShortcutState};

const RECORDING_WINDOW_NAME: &str = "recording";

fn show_window(app: &AppHandle) {
    let window = match app.get_webview_window(RECORDING_WINDOW_NAME) {
        Some(window) => Some(window),
        None => {
            let window_builder = WebviewWindowBuilder::new(
                app,
                RECORDING_WINDOW_NAME,
                WebviewUrl::App("index.html".into()),
            )
            .title("")
            .transparent(true)
            .shadow(false)
            .center()
            .inner_size(600.0, 128.0)
            .resizable(false)
            .always_on_top(true)
            .visible(false);

            match window_builder.build() {
                Ok(window) => Some(window),
                Err(e) => {
                    println!("Error building window: {}", e);
                    None
                }
            }
        }
    };

    if let Some(window) = window {
        window.set_transparent_titlebar(true, true);
        window.show().ok();
        window.set_always_on_top(true).ok();
        window.set_focus().ok();
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_window_state::Builder::new().build())
        .setup(|app| {
            let app_handle = app.handle();

            let quit_i = MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)?;
            let menu = Menu::with_items(app, &[&quit_i])?;

            let _tray = TrayIconBuilder::new()
                .menu(&menu)
                .on_menu_event(|_app, event| match event.id.as_ref() {
                    "quit" => {
                        println!("quit menu item was clicked");
                        std::process::exit(0x0);
                    }
                    _ => {
                        println!("menu item {:?} not handled", event.id);
                    }
                })
                .icon(app.default_window_icon().unwrap().clone())
                .build(app)?;

            let activation_shortcut = Shortcut::new(Some(Modifiers::ALT), Code::Space);
            let close_shortcut = Shortcut::new(None, Code::Escape);

            app_handle.plugin(
                tauri_plugin_global_shortcut::Builder::new()
                    .with_handler(move |app, shortcut, event| {
                        if let ShortcutState::Pressed = event.state() {
                            if shortcut == &activation_shortcut {
                                show_window(&app);
                            } else if shortcut == &close_shortcut {
                                if let Some(window) = app.get_webview_window(RECORDING_WINDOW_NAME)
                                {
                                    window.close().ok();
                                }
                            }
                        }
                    })
                    .build(),
            )?;

            app_handle.global_shortcut().register(activation_shortcut)?;
            app_handle.global_shortcut().register(close_shortcut)?;

            // it makes it possible to run the app in the background without dock icon
            Ok(app.set_activation_policy(tauri::ActivationPolicy::Accessory))
        })
        .invoke_handler(tauri::generate_handler![])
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
