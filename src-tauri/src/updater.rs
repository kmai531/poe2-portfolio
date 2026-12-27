//! Updates: the app reads `latest.json` from the newest GitHub release, and if it names a newer
//! version, downloads that release's installer, checks its signature against the public key in
//! tauri.conf.json, and runs it (the installer closes and restarts the app). Nothing is
//! installed without the user clicking.

use serde::Serialize;
use tauri::{AppHandle, Emitter};
use tauri_plugin_updater::UpdaterExt;

#[derive(Debug, Clone, Serialize)]
pub struct UpdateInfo {
    pub version: String,
    pub current: String,
    pub notes: Option<String>,
}

fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}

/// The newer version on offer, or None when this is the newest.
#[tauri::command]
pub async fn check_update(app: AppHandle) -> Result<Option<UpdateInfo>, String> {
    let update = app.updater().map_err(err)?.check().await.map_err(err)?;
    Ok(update.map(|u| UpdateInfo { version: u.version.clone(), current: u.current_version.clone(), notes: u.body.clone() }))
}

/// Download and install the newer version. Sends `update-progress` events with
/// (bytes so far, total bytes if known). On Windows the installer exits the app itself.
#[tauri::command]
pub async fn install_update(app: AppHandle) -> Result<(), String> {
    let Some(update) = app.updater().map_err(err)?.check().await.map_err(err)? else {
        return Err("already up to date".into());
    };
    let progress = app.clone();
    let mut got = 0u64;
    update
        .download_and_install(
            move |chunk, total| {
                got += chunk as u64;
                let _ = progress.emit("update-progress", (got, total));
            },
            || {},
        )
        .await
        .map_err(err)?;
    app.restart();
}
