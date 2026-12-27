//! Commands the frontend calls through Tauri IPC.

use std::collections::HashMap;
use std::path::PathBuf;

use serde::Serialize;
use tauri::{AppHandle, Emitter, State};
use tauri_plugin_autostart::ManagerExt;

use crate::analog::{self, Analog, LeagueInfo};
use crate::legacy::{self, ImportReport};
use crate::model::{Config, Price, Rates};
use crate::state::{now, AppState, SyncStatus};

#[derive(Serialize)]
pub struct Snapshot {
    cfg: Config,
    /// Every item that traded in the league this week, keyed by app id.
    prices: HashMap<String, Price>,
    rates: Rates,
    /// Start of the newest exchange hour the prices include.
    data_hour: Option<i64>,
    fetched_at: f64,
    sync: SyncStatus,
    history: Vec<(i64, f64)>,
    now: f64,
    lang: String,
    autostart: bool,
    data_dir: String,
    /// What closing the window does: "ask", "tray" or "quit".
    close_action: String,
    /// This build's version, e.g. "0.3.0".
    version: String,
    /// Holdings check: the league day, and each held item's past-league analog (analog.rs).
    league: LeagueInfo,
    analog: HashMap<String, Analog>,
}

fn err<E: std::fmt::Display>(e: E) -> String {
    e.to_string()
}

#[tauri::command]
pub fn get_state(app: AppHandle, state: State<'_, AppState>) -> Result<Snapshot, String> {
    let history = state.db.lock().unwrap().history(20_000).map_err(err)?;
    let (league, held): (String, Vec<String>) = {
        let i = state.inner.lock().unwrap();
        (i.cfg.league.clone(), i.cfg.holdings.iter().map(|h| h.id.clone()).collect())
    };
    let an = analog::analogs(&league, now() as i64);
    let held_analog = held.iter().filter_map(|id| an.items.get(id).map(|a| (id.clone(), a.clone()))).collect();
    let i = state.inner.lock().unwrap();
    Ok(Snapshot {
        cfg: i.cfg.clone(),
        prices: i.prices.clone(),
        rates: i.rates.clone(),
        data_hour: i.data_hour,
        fetched_at: i.fetched_at,
        sync: i.sync.clone(),
        history,
        now: now(),
        lang: i.lang.clone(),
        autostart: app.autolaunch().is_enabled().unwrap_or(false),
        data_dir: state.data_dir.display().to_string(),
        close_action: close_action(&state),
        version: app.package_info().version.to_string(),
        league: an.info,
        analog: held_analog,
    })
}

/// The saved choice for closing the window; "ask" when none was saved.
pub fn close_action(state: &AppState) -> String {
    state
        .db
        .lock()
        .unwrap()
        .meta("close_action")
        .ok()
        .flatten()
        .filter(|a| a == "tray" || a == "quit")
        .unwrap_or_else(|| "ask".into())
}

#[tauri::command]
pub fn set_close_action(app: AppHandle, state: State<'_, AppState>, action: String) -> Result<(), String> {
    let action = match action.as_str() {
        "tray" | "quit" => action,
        _ => "ask".into(),
    };
    state.db.lock().unwrap().set_meta("close_action", &action).map_err(err)?;
    let _ = app.emit("state-changed", ());
    Ok(())
}

/// The answer to the close prompt: "quit" or "tray", optionally remembered for next time.
#[tauri::command]
pub fn close_window(app: AppHandle, state: State<'_, AppState>, action: String, remember: bool) -> Result<(), String> {
    if remember {
        set_close_action(app.clone(), state, action.clone())?;
    }
    if action == "quit" {
        app.exit(0);
    } else {
        crate::hide_to_tray(&app);
    }
    Ok(())
}

#[tauri::command]
pub fn save_config(app: AppHandle, state: State<'_, AppState>, cfg: Config) -> Result<(), String> {
    let cfg = cfg.sanitized()?;
    let league_changed = {
        let i = state.inner.lock().unwrap();
        state.db.lock().unwrap().save_config(&cfg, &i.prices, now() as i64).map_err(err)?;
        cfg.league != i.cfg.league
    };
    {
        let mut i = state.inner.lock().unwrap();
        if league_changed {
            i.prices.clear();
            i.data_hour = None;
        }
        i.cfg = cfg;
    }
    if league_changed {
        state.wake.notify_one();
    }
    let _ = app.emit("state-changed", ());
    Ok(())
}

#[tauri::command]
pub fn set_lang(state: State<'_, AppState>, lang: String) -> Result<(), String> {
    let lang = if lang == "zh" { "zh" } else { "en" };
    state.db.lock().unwrap().set_meta("lang", lang).map_err(err)?;
    state.inner.lock().unwrap().lang = lang.into();
    Ok(())
}

#[tauri::command]
pub fn set_autostart(app: AppHandle, enabled: bool) -> Result<bool, String> {
    let al = app.autolaunch();
    if enabled { al.enable() } else { al.disable() }.map_err(err)?;
    al.is_enabled().map_err(err)
}

#[tauri::command]
pub fn item_history(state: State<'_, AppState>, id: String, since: i64) -> Result<Vec<(i64, f64)>, String> {
    state.db.lock().unwrap().item_history(&id, since).map_err(err)
}

/// Import the old tracker's data folder into the database (`--import <folder>`).
pub fn import_dir(app: &AppHandle, state: &AppState, dir: &str) -> Result<ImportReport, String> {
    let parsed = legacy::read(&PathBuf::from(dir.trim().trim_matches('"')))?;
    let mut report = ImportReport::default();
    // Lock order everywhere: inner before db, never both the other way round.
    let prices = state.inner.lock().unwrap().prices.clone();
    {
        let mut db = state.db.lock().unwrap();
        let (a, b) = db.import_snapshots(&parsed.snapshots, &parsed.items).map_err(err)?;
        report.snapshots = a;
        report.item_prices = b;
        if let Some(cfg) = &parsed.cfg {
            db.save_config(cfg, &prices, now() as i64).map_err(err)?;
            report.holdings = cfg.holdings.len();
            report.rules = cfg.rules.len();
        }
    }
    if let Some(cfg) = parsed.cfg {
        state.inner.lock().unwrap().cfg = cfg;
        state.wake.notify_one();
    }
    let _ = app.emit("state-changed", ());
    Ok(report)
}
