//! Commands the frontend calls through Tauri IPC.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;

use serde::Serialize;
use tauri::{AppHandle, Emitter, State};
use tauri_plugin_autostart::ManagerExt;

use crate::history::HistStatus;
use crate::legacy::{self, ImportReport};
use crate::model::{Config, Price, Rates};
use crate::advice::{self, Advice};
use crate::recommend::Rec;
use crate::state::{now, AppState, MANUAL_COOLDOWN};

/// Catalog row: [id, name, category, price in Divine, image].
type CatalogRow = (String, String, String, f64, Option<String>);

#[derive(Serialize)]
pub struct Snapshot {
    cfg: Config,
    prices: HashMap<String, Price>,
    catalog: Vec<CatalogRow>,
    recs: Vec<Rec>,
    catalog_at: f64,
    rates: Rates,
    primary: String,
    fetched_at: f64,
    error: String,
    history: Vec<(i64, f64)>,
    now: f64,
    lang: String,
    autostart: bool,
    data_dir: String,
    hist: HistStatus,
    advice: Advice,
}

fn err<E: std::fmt::Display>(e: E) -> String {
    e.to_string()
}

#[tauri::command]
pub fn get_state(app: AppHandle, state: State<'_, AppState>) -> Result<Snapshot, String> {
    let history = state.db.lock().unwrap().history(20_000).map_err(err)?;
    let i = state.inner.lock().unwrap();
    let watched: HashSet<&str> = i
        .cfg
        .holdings
        .iter()
        .map(|h| h.id.as_str())
        .chain(i.cfg.rules.iter().map(|r| r.id.as_str()))
        .collect();
    let mut catalog: Vec<CatalogRow> = i
        .prices
        .values()
        .map(|p| (p.id.clone(), p.name.clone(), p.cat.clone(), p.div, p.img.clone()))
        .collect();
    catalog.sort_by(|a, b| a.0.cmp(&b.0));
    // Lock order: inner, then regime.
    let advice = advice::advise(&i.cfg, &i.prices, state.regime.lock().unwrap().as_ref(), now() as i64);
    Ok(Snapshot {
        cfg: i.cfg.clone(),
        prices: i
            .prices
            .iter()
            .filter(|(k, _)| watched.contains(k.as_str()))
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect(),
        catalog,
        recs: i.recs.clone(),
        catalog_at: i.catalog_at,
        rates: i.rates.clone(),
        primary: i.primary.clone(),
        fetched_at: i.fetched_at,
        error: i.error.clone(),
        history,
        now: now(),
        lang: i.lang.clone(),
        autostart: app.autolaunch().is_enabled().unwrap_or(false),
        data_dir: state.data_dir.display().to_string(),
        hist: i.hist.clone(),
        advice,
    })
}

#[tauri::command]
pub fn save_config(app: AppHandle, state: State<'_, AppState>, cfg: Config) -> Result<(), String> {
    let cfg = cfg.sanitized()?;
    let need_fetch = {
        let i = state.inner.lock().unwrap();
        state.db.lock().unwrap().save_config(&cfg, &i.prices, now() as i64).map_err(err)?;
        cfg.league != i.cfg.league || cfg.holdings.iter().any(|h| !i.prices.contains_key(&h.id))
    };
    state.inner.lock().unwrap().cfg = cfg;
    if need_fetch {
        state.wake.notify_one();
    }
    let _ = app.emit("state-changed", ());
    Ok(())
}

#[derive(Serialize)]
pub struct RefreshResult {
    ok: bool,
    /// "cooldown" when asked again within 30 s.
    reason: Option<String>,
}

#[tauri::command]
pub fn refresh_now(state: State<'_, AppState>) -> RefreshResult {
    let mut i = state.inner.lock().unwrap();
    let t = now();
    if t - i.last_manual < MANUAL_COOLDOWN {
        return RefreshResult { ok: false, reason: Some("cooldown".into()) };
    }
    i.last_manual = t;
    state.wake.notify_one();
    RefreshResult { ok: true, reason: None }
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

#[tauri::command]
pub fn import_legacy(app: AppHandle, state: State<'_, AppState>, dir: String) -> Result<ImportReport, String> {
    import_dir(&app, &state, &dir)
}

/// Import the old tracker's data folder into the database (used by the command and by `--import`).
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
