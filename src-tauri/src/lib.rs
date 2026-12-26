//! PoE2 Portfolio: a local desktop app that values your Path of Exile 2 holdings with
//! live poe.ninja prices. Strictly out-of-game: it only reads poe.ninja's public API.

mod advice;
mod commands;
mod db;
mod history;
mod legacy;
mod model;
mod ninja;
mod recommend;
mod regime;
mod state;

use std::path::PathBuf;

use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Manager, WindowEvent};
use tauri_plugin_notification::NotificationExt;

use state::AppState;

fn show_main(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.unminimize();
        let _ = w.show();
        let _ = w.set_focus();
    }
}

/// `--import <old data folder>`: import the old tracker's files, then report the result as a
/// notification and in `import.log` next to the database.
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
    let _ = app.notification().builder().title("PoE2 Portfolio").body(&msg).show();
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
        .plugin(tauri_plugin_notification::init())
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
            let refresh = MenuItem::with_id(app, "refresh", "立即刷新 / Refresh now", true, None::<&str>)?;
            let quit = MenuItem::with_id(app, "quit", "退出 / Quit", true, None::<&str>)?;
            let sep = PredefinedMenuItem::separator(app)?;
            let menu = Menu::with_items(app, &[&open, &refresh, &sep, &quit])?;
            TrayIconBuilder::with_id("main")
                .icon(app.default_window_icon().cloned().expect("window icon"))
                .tooltip("PoE2 Portfolio")
                .menu(&menu)
                .show_menu_on_left_click(false)
                .on_menu_event(|app, e| match e.id.as_ref() {
                    "open" => show_main(app),
                    "refresh" => app.state::<AppState>().wake.notify_one(),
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
            tauri::async_runtime::spawn(history::run(handle.clone()));
            tauri::async_runtime::spawn(state::poller(handle));
            Ok(())
        })
        .on_window_event(|window, event| {
            // Closing the window keeps the app (and price tracking) running in the tray.
            if let WindowEvent::CloseRequested { api, .. } = event {
                api.prevent_close();
                let _ = window.hide();
                let app = window.app_handle();
                let st = app.state::<AppState>();
                let first = {
                    let db = st.db.lock().unwrap();
                    let seen = db.meta("tray_hint").ok().flatten().is_some();
                    if !seen {
                        let _ = db.set_meta("tray_hint", "1");
                    }
                    !seen
                };
                if first {
                    let en = st.inner.lock().unwrap().lang == "en";
                    let (t, b) = if en {
                        ("PoE2 Portfolio is still running", "It keeps tracking prices in the tray. Right-click the tray icon to quit.")
                    } else {
                        ("PoE2 资产还在后台运行", "关掉窗口后仍在托盘里记录价格。右键托盘图标可以退出。")
                    };
                    let _ = app.notification().builder().title(t).body(b).show();
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_state,
            commands::save_config,
            commands::refresh_now,
            commands::set_lang,
            commands::set_autostart,
            commands::item_history,
            commands::import_legacy,
        ])
        .run(tauri::generate_context!())
        .expect("error while running PoE2 Portfolio");
}
