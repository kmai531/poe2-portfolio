//! In-memory app state and the background price poller.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_notification::NotificationExt;
use tokio::sync::Notify;

use crate::db::Db;
use crate::history::HistStatus;
use crate::model::{Config, Price, Rates, Rule, CHAOS_PER_DIV};
use crate::ninja;
use crate::recommend::{self, Rec};
use crate::regime::Regime;

/// Full catalog (all 15 categories, used for search and picks) is refetched this often.
const CATALOG_EVERY: f64 = 3600.0;
/// Never write two snapshots closer than this.
const MIN_SNAPSHOT_GAP: i64 = 60;
pub const MANUAL_COOLDOWN: f64 = 30.0;
/// Full-market research snapshots are written at most this often.
const MARKET_GAP: i64 = 50 * 60;

pub fn now() -> f64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs_f64()).unwrap_or(0.0)
}

pub struct Inner {
    pub cfg: Config,
    pub prices: HashMap<String, Price>,
    pub rates: Rates,
    pub primary: String,
    pub fetched_at: f64,
    pub catalog_at: f64,
    pub error: String,
    pub last_manual: f64,
    pub last_hits: HashSet<String>,
    pub lang: String,
    pub recs: Vec<Rec>,
    pub hist: HistStatus,
}

pub struct AppState {
    pub inner: Mutex<Inner>,
    /// League-phase model, rebuilt from the stored history (see regime.rs). Lock after inner.
    pub regime: Mutex<Option<Regime>>,
    pub db: Mutex<Db>,
    pub wake: Notify,
    pub http: reqwest::Client,
    pub data_dir: PathBuf,
}

/// Last fetched prices, persisted so the app shows values instantly on the next launch.
#[derive(Serialize, Deserialize)]
struct PriceCache {
    fetched_at: f64,
    catalog_at: f64,
    primary: String,
    rates: Rates,
    prices: HashMap<String, Price>,
}

impl AppState {
    pub fn load(data_dir: PathBuf) -> anyhow::Result<AppState> {
        let mut db = Db::open(&data_dir.join("portfolio.sqlite3"))?;
        let cfg = match db.load_config()? {
            Some(c) => c,
            None => {
                let c = Config::default();
                db.save_config(&c, &HashMap::new(), now() as i64)?;
                c
            }
        };
        let lang = db.meta("lang")?.filter(|l| l == "en" || l == "zh").unwrap_or_else(|| "en".into());
        let last_hits = db
            .meta("last_hits")?
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default();
        let cache: Option<PriceCache> = db.meta("price_cache")?.and_then(|s| serde_json::from_str(&s).ok());
        let mut inner = Inner {
            cfg,
            prices: HashMap::new(),
            rates: Rates::default(),
            primary: "divine".into(),
            fetched_at: 0.0,
            catalog_at: 0.0,
            error: String::new(),
            last_manual: 0.0,
            last_hits,
            lang,
            recs: vec![],
            hist: HistStatus { stored: db.hist_summary().unwrap_or_default(), ..Default::default() },
        };
        if let Some(c) = cache {
            inner.prices = c.prices;
            inner.rates = c.rates;
            inner.primary = c.primary;
            inner.fetched_at = c.fetched_at;
            inner.catalog_at = c.catalog_at;
            inner.recs = recommend::recommend(&inner.prices, 20);
        }
        Ok(AppState {
            inner: Mutex::new(inner),
            regime: Mutex::new(None),
            db: Mutex::new(db),
            wake: Notify::new(),
            http: ninja::client(),
            data_dir,
        })
    }
}

/// Current price of a rule's target (an item, or the Chaos-per-Divine rate).
pub fn rule_price(r: &Rule, prices: &HashMap<String, Price>, rates: &Rates) -> Option<f64> {
    if r.id == CHAOS_PER_DIV {
        rates.chaos
    } else {
        prices.get(&r.id).map(|p| p.div)
    }
}

pub fn rule_hit(r: &Rule, prices: &HashMap<String, Price>, rates: &Rates) -> bool {
    match rule_price(r, prices, rates) {
        Some(v) if r.op == "<" => v < r.value,
        Some(v) if r.op == ">" => v > r.value,
        _ => false,
    }
}

pub fn rule_key(r: &Rule) -> String {
    format!("{}{}{}", r.id, r.op, r.value)
}

/// Total value in Divine, only when every holding has a price (otherwise the chart would show
/// a fake crash).
pub fn total(cfg: &Config, prices: &HashMap<String, Price>) -> Option<f64> {
    cfg.holdings
        .iter()
        .map(|h| prices.get(&h.id).map(|p| h.qty * p.div))
        .sum::<Option<f64>>()
}

fn zh_name(id: &str) -> Option<&'static str> {
    match id {
        "divine" => Some("神圣石"),
        "chaos" => Some("混沌石"),
        "exalted" => Some("崇高石"),
        "annul" => Some("剥离石"),
        _ => None,
    }
}

fn action_en(a: &str) -> &str {
    match a {
        "卖一半换混沌石" => "Sell half for Chaos",
        "卖掉换混沌石" => "Sell for Chaos",
        "混沌石在贬值：换一部分回神圣石" => "Chaos is weakening: swap some back to Divine",
        other => other,
    }
}

fn alert_text(r: &Rule, prices: &HashMap<String, Price>, lang: &str) -> (String, String) {
    let en = lang == "en";
    let who = if r.id == CHAOS_PER_DIV {
        if en { "Chaos rate".to_string() } else { "混沌石比价".to_string() }
    } else {
        let name = prices.get(&r.id).map(|p| p.name.clone()).unwrap_or_else(|| r.id.clone());
        if en { name } else { zh_name(&r.id).map(str::to_string).unwrap_or(name) }
    };
    let title = if en { "PoE2 asset alert" } else { "PoE2 资产提醒" };
    let body = if en {
        format!("{who}: {}", action_en(&r.action))
    } else {
        format!("{who}：{}", r.action)
    };
    (title.into(), body)
}

/// Rebuild the league-phase model from the stored history (reads ~150k rows: off the UI thread).
pub async fn rebuild_regime(app: &AppHandle) {
    let a = app.clone();
    let built = tauri::async_runtime::spawn_blocking(move || {
        let st = a.state::<AppState>();
        let league = st.inner.lock().unwrap().cfg.league.clone();
        let db = st.db.lock().unwrap();
        Regime::build(&db, &league)
    })
    .await;
    match built {
        Ok(Ok(r)) => {
            *app.state::<AppState>().regime.lock().unwrap() = Some(r);
            let _ = app.emit("state-changed", ());
        }
        Ok(Err(e)) => eprintln!("[regime] {e:#}"),
        Err(e) => eprintln!("[regime] task: {e}"),
    }
}

pub async fn poller(app: AppHandle) {
    loop {
        let (full, mins) = {
            let st = app.state::<AppState>();
            let i = st.inner.lock().unwrap();
            // Also do a full fetch straight away if this league has no market history yet,
            // so research data starts on the first run instead of up to an hour later.
            let no_market = st.db.lock().unwrap().last_market_t(&i.cfg.league).ok().flatten().is_none();
            // (At most every 10 minutes, so a category that keeps failing can't cause a loop.)
            // Same when the cached catalog predates details ids (needed for the history backfill).
            let no_details = !i.prices.values().any(|p| p.details.is_some());
            let age = now() - i.catalog_at;
            (age >= CATALOG_EVERY || ((no_market || no_details) && age >= 600.0), i.cfg.refresh_minutes.max(1.0))
        };
        refresh(&app, full).await;
        let st = app.state::<AppState>();
        tokio::select! {
            _ = tokio::time::sleep(Duration::from_secs_f64(mins * 60.0)) => {}
            _ = st.wake.notified() => {}
        }
    }
}

pub async fn refresh(app: &AppHandle, full: bool) {
    let st = app.state::<AppState>();
    let cfg = st.inner.lock().unwrap().cfg.clone();
    let types: Vec<String> = if full {
        ninja::ALL_TYPES.iter().map(|s| s.to_string()).collect()
    } else {
        let mut t: Vec<String> = cfg.holdings.iter().map(|h| h.cat.clone()).filter(|c| !c.is_empty()).collect();
        // Unknown category (e.g. right after an import): fall back to a full fetch.
        if cfg.holdings.iter().any(|h| h.cat.is_empty()) {
            t = ninja::ALL_TYPES.iter().map(|s| s.to_string()).collect();
        }
        t.push("Currency".into());
        t.sort();
        t.dedup();
        t
    };
    let mut new: HashMap<String, Price> = HashMap::new();
    let mut rates: Option<(Rates, String)> = None;
    let mut errs = vec![];
    for (i, typ) in types.iter().enumerate() {
        match ninja::fetch_type(&st.http, &cfg.league, typ).await {
            Ok(page) => {
                if typ == "Currency" {
                    rates = Some((page.rates, page.primary));
                }
                new.extend(page.prices);
            }
            Err(e) => errs.push(format!("{e:#}")),
        }
        if types.len() > 3 && i + 1 < types.len() {
            tokio::time::sleep(Duration::from_millis(800)).await;
        }
    }

    let t = now();
    let mut notes: Vec<(String, String)> = vec![];
    let all_fetched = types.len() == ninja::ALL_TYPES.len();
    let advice_row: Option<(i64, f64, Option<f64>)>;
    let (tot, cache, snapshot_items, rates_now, hits_json, recs) = {
        let mut i = st.inner.lock().unwrap();
        let got = !new.is_empty();
        i.prices.extend(new);
        if let Some((r, p)) = rates {
            if r.chaos.is_some() {
                i.rates = r;
            }
            i.primary = p;
        }
        if got {
            i.fetched_at = t;
            if all_fetched {
                i.catalog_at = t;
            }
        }
        // Fill in categories for holdings that did not have one yet.
        let cats: Vec<(usize, String)> = i
            .cfg
            .holdings
            .iter()
            .enumerate()
            .filter(|(_, h)| h.cat.is_empty())
            .filter_map(|(k, h)| i.prices.get(&h.id).map(|p| (k, p.cat.clone())))
            .collect();
        for (k, c) in cats {
            i.cfg.holdings[k].cat = c;
        }
        i.error = errs.join("; ");
        i.recs = recommend::recommend(&i.prices, 20);
        // Lock order: inner, then regime.
        let adv = crate::advice::advise(&i.cfg, &i.prices, st.regime.lock().unwrap().as_ref(), t as i64);
        advice_row = adv.league_day.map(|d| (d as i64, adv.target, adv.current));

        // Alerts: notify once when a rule starts firing.
        let hits: Vec<Rule> = i.cfg.rules.iter().filter(|r| rule_hit(r, &i.prices, &i.rates)).cloned().collect();
        let keys: HashSet<String> = hits.iter().map(rule_key).collect();
        for r in &hits {
            if !i.last_hits.contains(&rule_key(r)) {
                notes.push(alert_text(r, &i.prices, &i.lang));
            }
        }
        i.last_hits = keys;

        let tot = if got && i.rates.chaos.is_some() && !i.cfg.holdings.is_empty() {
            total(&i.cfg, &i.prices)
        } else {
            None
        };
        let mut watched: Vec<String> = i.cfg.holdings.iter().map(|h| h.id.clone()).collect();
        watched.extend(i.cfg.rules.iter().map(|r| r.id.clone()));
        watched.sort();
        watched.dedup();
        let items: Vec<(String, f64, Option<f64>)> = watched
            .iter()
            .filter_map(|id| i.prices.get(id).map(|p| (id.clone(), p.div, p.vol)))
            .collect();
        let cache = PriceCache {
            fetched_at: i.fetched_at,
            catalog_at: i.catalog_at,
            primary: i.primary.clone(),
            rates: i.rates.clone(),
            prices: i.prices.clone(),
        };
        (
            tot,
            cache,
            if got { items } else { vec![] },
            i.rates.clone(),
            serde_json::to_string(&i.last_hits).ok(),
            i.recs.clone(),
        )
    };

    {
        let mut db = st.db.lock().unwrap();
        let ti = t.round() as i64;
        // Research data: the whole market, at most about once an hour.
        // Only complete fetches, so a failed category never looks like items vanishing.
        if all_fetched && errs.is_empty() && !cache.prices.is_empty() {
            let due = db.last_market_t(&cfg.league).ok().flatten().is_none_or(|last| ti - last >= MARKET_GAP);
            if due {
                if let Err(e) = db.record_market(&cfg.league, ti, &cache.prices) {
                    eprintln!("[db] record_market: {e:#}");
                }
                if let Err(e) = db.log_recs(&cfg.league, ti, &recs) {
                    eprintln!("[db] log_recs: {e:#}");
                }
            }
        }
        if let Some((d, target, current)) = advice_row {
            let day = ti - ti.rem_euclid(86_400);
            if let Err(e) = db.log_advice(day, &cfg.league, Some(d), target, current) {
                eprintln!("[db] log_advice: {e:#}");
            }
        }
        let cache_json = serde_json::to_string(&cache).ok();
        let due = db.last_snapshot_t().ok().flatten().is_none_or(|last| ti - last >= MIN_SNAPSHOT_GAP);
        if due && !snapshot_items.is_empty() {
            let items: Vec<(&str, f64, Option<f64>)> =
                snapshot_items.iter().map(|(id, d, v)| (id.as_str(), *d, *v)).collect();
            if let Err(e) = db.record_poll(ti, tot, rates_now.chaos, rates_now.exalted, &items) {
                eprintln!("[db] record_poll: {e:#}");
            }
        }
        if let Some(c) = cache_json {
            let _ = db.set_meta("price_cache", &c);
        }
        if let Some(h) = hits_json {
            let _ = db.set_meta("last_hits", &h);
        }
    }

    for (title, body) in notes {
        let _ = app.notification().builder().title(title).body(body).show();
    }
    if let (Some(tray), Some(v)) = (app.tray_by_id("main"), tot) {
        let _ = tray.set_tooltip(Some(format!("PoE2 Portfolio · {v:.1} Divine")));
    }
    let _ = app.emit("state-changed", ());
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Holding;

    fn p(id: &str, div: f64) -> Price {
        Price { id: id.into(), name: id.into(), cat: "Currency".into(), div, chg7: None, vol: None, img: None, spark: vec![], details: None, pair: None }
    }

    #[test]
    fn total_is_none_when_any_holding_is_unpriced() {
        let cfg = Config {
            holdings: vec![
                Holding { id: "chaos".into(), cat: "Currency".into(), qty: 100.0 },
                Holding { id: "annul".into(), cat: "Currency".into(), qty: 2.0 },
            ],
            ..Config::default()
        };
        let mut prices = HashMap::from([("chaos".to_string(), p("chaos", 0.04))]);
        assert_eq!(total(&cfg, &prices), None);
        prices.insert("annul".into(), p("annul", 0.5));
        assert!((total(&cfg, &prices).unwrap() - 5.0).abs() < 1e-9);
    }

    #[test]
    fn rules_fire_on_items_and_chaos_rate() {
        let prices = HashMap::from([("annul".to_string(), p("annul", 0.3))]);
        let rates = Rates { chaos: Some(29.0), exalted: None };
        let r = |id: &str, op: &str, v: f64| Rule { id: id.into(), op: op.into(), value: v, action: String::new() };
        assert!(rule_hit(&r("annul", "<", 0.35), &prices, &rates));
        assert!(!rule_hit(&r("annul", ">", 0.35), &prices, &rates));
        assert!(rule_hit(&r(CHAOS_PER_DIV, ">", 28.0), &prices, &rates));
        assert!(!rule_hit(&r("missing", "<", 99.0), &prices, &rates), "no price never fires");
    }
}
