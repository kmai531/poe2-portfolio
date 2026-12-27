//! PoE2 Portfolio: a local desktop app that values your Path of Exile 2 holdings with prices
//! from GGG's public Currency Exchange history. Strictly out-of-game: it only reads that public
//! data, no game client, account or session.

mod analog;
mod commands;
mod db;
mod exchange;
mod items;
mod legacy;
mod model;
mod state;
mod updater;

use std::path::PathBuf;

use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, WindowEvent};

use state::AppState;

fn show_main(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.unminimize();
        let _ = w.show();
        let _ = w.set_focus();
    }
}

/// Hide the window; the app keeps tracking prices in the tray (the close prompt explains this).
pub(crate) fn hide_to_tray(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.hide();
    }
}

/// `--import <old data folder>`: import the old tracker's files, then report the result in
/// `import.log` next to the database.
fn cli_import(app: &AppHandle, args: &[String]) {
    let Some(dir) = args.iter().position(|a| a == "--import").and_then(|i| args.get(i + 1)) else {
        return;
    };
    let st = app.state::<AppState>();
    let msg = match commands::import_dir(app, &st, dir) {
        Ok(r) => format!(
            "Imported from {dir}: {} holdings, {} alerts, {} value records, {} item price records",
            r.holdings, r.rules, r.snapshots, r.item_prices
        ),
        Err(e) => format!("Import from {dir} failed: {e}"),
    };
    let _ = std::fs::write(st.data_dir.join("import.log"), &msg);
}

/// Data folder: POE2_PORTFOLIO_DATA if set, otherwise the per-user app data folder.
fn data_dir(app: &AppHandle) -> PathBuf {
    match std::env::var_os("POE2_PORTFOLIO_DATA") {
        Some(p) if !p.is_empty() => PathBuf::from(p),
        _ => app.path().app_data_dir().expect("no app data dir"),
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        // Must be first: a second launch just focuses the running window.
        .plugin(tauri_plugin_single_instance::init(|app, args, _cwd| {
            cli_import(app, &args);
            show_main(app);
        }))
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_autostart::init(
            tauri_plugin_autostart::MacosLauncher::LaunchAgent,
            Some(vec!["--minimized"]),
        ))
        .setup(|app| {
            let handle = app.handle().clone();
            let st = AppState::load(data_dir(&handle))?;
            app.manage(st);
            cli_import(&handle, &std::env::args().collect::<Vec<_>>());

            let open = MenuItem::with_id(app, "open", "打开 / Open", true, None::<&str>)?;
            let quit = MenuItem::with_id(app, "quit", "退出 / Quit", true, None::<&str>)?;
            let sep = PredefinedMenuItem::separator(app)?;
            let menu = Menu::with_items(app, &[&open, &sep, &quit])?;
            TrayIconBuilder::with_id("main")
                .icon(app.default_window_icon().cloned().expect("window icon"))
                .tooltip("PoE2 Portfolio")
                .menu(&menu)
                .show_menu_on_left_click(false)
                .on_menu_event(|app, e| match e.id.as_ref() {
                    "open" => show_main(app),
                    "quit" => app.exit(0),
                    _ => {}
                })
                .on_tray_icon_event(|tray, e| {
                    if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = e {
                        show_main(tray.app_handle());
                    }
                })
                .build(app)?;

            if !std::env::args().any(|a| a == "--minimized") {
                show_main(&handle);
            }
            tauri::async_runtime::spawn(state::poller(handle));
            Ok(())
        })
        .on_window_event(|window, event| {
            // Closing the window: quit, keep running in the tray, or ask (the default).
            if let WindowEvent::CloseRequested { api, .. } = event {
                api.prevent_close();
                let app = window.app_handle();
                match commands::close_action(&app.state::<AppState>()).as_str() {
                    "quit" => app.exit(0),
                    "tray" => hide_to_tray(app),
                    _ => {
                        // Closed from the taskbar while minimized: bring it back to ask.
                        let _ = window.unminimize();
                        let _ = window.set_focus();
                        let _ = window.emit("close-requested", ());
                    }
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_state,
            commands::save_config,
            commands::set_lang,
            commands::set_autostart,
            commands::item_history,
            commands::close_window,
            commands::set_close_action,
            updater::check_update,
            updater::install_update,
        ])
        .run(tauri::generate_context!())
        .expect("error while running PoE2 Portfolio");
}
