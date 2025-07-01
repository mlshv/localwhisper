use anyhow::Error;
use tauri::{
    menu::{Menu, MenuItem},
    tray::TrayIconBuilder,
    AppHandle,
};
use tracing::info;

pub fn create_tray(app: &AppHandle) -> Result<(), Error> {
    let quit_i = MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&quit_i])?;

    let _tray = TrayIconBuilder::new()
        .menu(&menu)
        .on_menu_event(|_app, event| match event.id.as_ref() {
            "quit" => {
                info!("quit menu item was clicked");
                std::process::exit(0x0);
            }
            _ => {
                info!("menu item {:?} not handled", event.id);
            }
        })
        .icon(app.default_window_icon().unwrap().clone())
        .build(app)?;

    Ok(())
}
