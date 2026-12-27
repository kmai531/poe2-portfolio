//! In-memory app state and the background market sync.
//!
//! Prices come from GGG's hourly exchange history (exchange.rs). The app keeps the last
//! `WINDOW_HOURS` hours of the chosen league in its database: on start it fetches any missing
//! hours (newest first, so prices show up after the first request), then one new hour each hour.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};
use tokio::sync::Notify;

use crate::db::Db;
use crate::exchange::{self, Fetch, CHAOS, DAY, EX, HOUR};
use crate::items;
use crate::model::{Config, Price, Rates, Rule, CHAOS_PER_DIV};

/// Hours kept fresh: a week, enough for the 7-day change.
pub const WINDOW_HOURS: i64 = 168;
/// Stored hours older than this are deleted. Nothing reads further back than 8 days
/// (`market_rows` from `newest - 8 * DAY`), so keeping more would only fill the disk.
const KEEP_DAYS: i64 = 8;
/// Pause between requests to GGG's CDN.
const STEP: Duration = Duration::from_millis(1000);
/// When the newest hour is not published yet, or a request failed, try again after this.
const RETRY: f64 = 300.0;

pub fn now() -> f64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs_f64()).unwrap_or(0.0)
}

/// Progress of the exchange sync, shown in the header and the settings page.
#[derive(Debug, Clone, Default, Serialize)]
pub struct SyncStatus {
    pub running: bool,
    pub done: usize,
    pub total: usize,
    /// Hours of the last week stored for this league.
    pub stored: usize,
    pub error: String,
    /// When the next check is due (unix seconds).
    pub next_check: f64,
}

pub struct Inner {
    pub cfg: Config,
    pub prices: HashMap<String, Price>,
    pub rates: Rates,
    /// Start of the newest hour the prices include.
    pub data_hour: Option<i64>,
    /// When the prices were last recomputed with a new hour.
    pub fetched_at: f64,
    pub last_hits: HashSet<String>,
    pub lang: String,
    pub sync: SyncStatus,
}

pub struct AppState {
    pub inner: Mutex<Inner>,
    pub db: Mutex<Db>,
    pub wake: Notify,
    pub http: reqwest::Client,
    pub data_dir: PathBuf,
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
        Ok(AppState {
            inner: Mutex::new(Inner {
                cfg,
                prices: HashMap::new(),
                rates: Rates::default(),
                data_hour: None,
                fetched_at: 0.0,
                last_hits,
                lang,
                sync: SyncStatus::default(),
            }),
            db: Mutex::new(db),
            wake: Notify::new(),
            http: exchange::client(),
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

/// Prices keyed by the app's item ids, plus Chaos and Exalted per Divine.
pub fn build_prices(stats: &HashMap<String, exchange::Stat>) -> (HashMap<String, Price>, Rates) {
    let mut prices: HashMap<String, Price> = HashMap::new();
    for (ex_id, s) in stats {
        let it = items::lookup(ex_id);
        let p = Price {
            id: it.id.clone(),
            name: it.name,
            cat: it.cat,
            div: s.price,
            ch24: s.ch24,
            ch7: s.ch7,
            vol: Some(s.vol24),
            vol_ch: s.vol_ch,
            hours: s.hours24,
            last_trade: s.last_trade,
            supply: s.supply,
            supply_ch: s.supply_ch,
            demand: s.demand,
            demand_ch: s.demand_ch,
            range: s.range,
            img: it.img,
            spark: s.spark.clone(),
        };
        // Old and new versions of an item can share an app id: keep the one that trades more.
        match prices.get(&it.id) {
            Some(q) if q.vol >= p.vol => {}
            _ => {
                prices.insert(it.id, p);
            }
        }
    }
    let per_div = |id: &str| stats.get(id).map(|s| 1.0 / s.price).filter(|x| x.is_finite());
    (prices, Rates { chaos: per_div(CHAOS), exalted: per_div(EX) })
}

/// Tray tooltip: the total, and how many alerts are firing (shown while the window is hidden,
/// since alerts no longer pop up as system notifications).
fn tray_tip(total: Option<f64>, hits: usize, lang: &str) -> String {
    let en = lang == "en";
    let mut s = String::from("PoE2 Portfolio");
    if let Some(v) = total {
        s += &if en { format!(" · {v:.1} Divine") } else { format!(" · {v:.1} 神圣石") };
    }
    if hits > 0 {
        s += &if en { format!(" · ⚠ {hits} alert{} triggered", if hits == 1 { "" } else { "s" }) } else { format!(" · ⚠ {hits} 个提醒触发") };
    }
    s
}

fn set_sync(app: &AppHandle, f: impl FnOnce(&mut SyncStatus)) {
    f(&mut app.state::<AppState>().inner.lock().unwrap().sync);
    let _ = app.emit("state-changed", ());
}

/// Recompute prices from the stored hours. With `settle`, also check alerts and record the
/// portfolio value (done once a sync finishes, not for the early previews during a catch-up).
pub fn refresh_prices(app: &AppHandle, settle: bool) {
    let st = app.state::<AppState>();
    let league = st.inner.lock().unwrap().cfg.league.clone();
    let (rows, newest, stored) = {
        let db = st.db.lock().unwrap();
        let newest = db.newest_hour(&league).ok().flatten();
        let rows = match newest {
            Some(n) => db.market_rows(&league, n - 8 * DAY + HOUR).unwrap_or_default(),
            None => vec![],
        };
        let t = now() as i64;
        let first = t / HOUR * HOUR - WINDOW_HOURS * HOUR;
        let stored = db.done_hours(&league, first).map(|h| h.len()).unwrap_or(0);
        (rows, newest, stored)
    };
    let stats = newest.map(|n| exchange::snapshot(&rows, n)).unwrap_or_default();
    let (prices, rates) = build_prices(&stats);

    let t = now();
    let (record, tot, items_now, rates_now, hits_json, tip) = {
        let mut i = st.inner.lock().unwrap();
        if i.cfg.league != league {
            return; // switched while computing; the next sync recomputes
        }
        let new_hour = newest.is_some() && newest != i.data_hour;
        if new_hour {
            i.fetched_at = t;
        }
        i.prices = prices;
        i.rates = rates;
        i.data_hour = newest;
        i.sync.stored = stored;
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
        let mut hits_json = None;
        if settle && !i.prices.is_empty() {
            // Alerts show inside the app (the page computes them from the same prices); here we
            // only keep the set that is firing, for the tray tooltip.
            let hits: Vec<Rule> = i.cfg.rules.iter().filter(|r| rule_hit(r, &i.prices, &i.rates)).cloned().collect();
            i.last_hits = hits.iter().map(rule_key).collect();
            hits_json = serde_json::to_string(&i.last_hits).ok();
        }
        let tot = if i.cfg.holdings.is_empty() { None } else { total(&i.cfg, &i.prices) };
        let mut watched: Vec<String> = i.cfg.holdings.iter().map(|h| h.id.clone()).collect();
        watched.extend(i.cfg.rules.iter().map(|r| r.id.clone()));
        watched.sort();
        watched.dedup();
        let items_now: Vec<(String, f64, Option<f64>)> = watched
            .iter()
            .filter_map(|id| i.prices.get(id).map(|p| (id.clone(), p.div, p.vol)))
            .collect();
        let tip = tray_tip(tot, i.last_hits.len(), &i.lang);
        (settle, tot, items_now, i.rates.clone(), hits_json, tip)
    };

    {
        let db = st.db.lock().unwrap();
        if let Some(h) = hits_json {
            let _ = db.set_meta("last_hits", &h);
        }
    }
    // One value record per new exchange hour (prices only change when an hour arrives).
    if record {
        let mut db = st.db.lock().unwrap();
        let key = format!("{league}|{}", newest.unwrap_or(0));
        let done = db.meta("recorded_hour").ok().flatten().as_deref() == Some(key.as_str());
        if newest.is_some() && !done && !items_now.is_empty() {
            let items: Vec<(&str, f64, Option<f64>)> = items_now.iter().map(|(id, d, v)| (id.as_str(), *d, *v)).collect();
            match db.record_poll(t.round() as i64, tot, rates_now.chaos, rates_now.exalted, &items) {
                Ok(()) => {
                    let _ = db.set_meta("recorded_hour", &key);
                }
                Err(e) => eprintln!("[db] record_poll: {e:#}"),
            }
        }
    }

    if let Some(tray) = app.tray_by_id("main") {
        let _ = tray.set_tooltip(Some(tip));
    }
    let _ = app.emit("state-changed", ());
}

/// Fetch every missing hour of the last week, newest first. Returns true when the newest
/// complete hour is stored and nothing failed.
async fn sync(app: &AppHandle) -> bool {
    let st = app.state::<AppState>();
    let league = st.inner.lock().unwrap().cfg.league.clone();
    let t = now() as i64;
    let last = t / HOUR * HOUR - HOUR; // newest complete hour
    let first = last - (WINDOW_HOURS - 1) * HOUR;
    let done = match st.db.lock().unwrap().done_hours(&league, first) {
        Ok(d) => d,
        Err(e) => {
            set_sync(app, |s| s.error = format!("{e:#}"));
            return false;
        }
    };
    let missing: Vec<i64> = (0..WINDOW_HOURS).map(|k| last - k * HOUR).filter(|h| !done.contains(h)).collect();
    if missing.is_empty() {
        set_sync(app, |s| s.error.clear());
        return true;
    }
    set_sync(app, |s| {
        s.running = true;
        s.done = 0;
        s.total = missing.len();
        s.error.clear();
    });

    let mut newest_ok = done.contains(&last);
    let mut error = String::new();
    let mut since_preview = 0;
    for (k, &h) in missing.iter().enumerate() {
        if k > 0 {
            tokio::time::sleep(STEP).await;
        }
        if st.inner.lock().unwrap().cfg.league != league {
            break; // league changed: the next sync starts over for the new one
        }
        match exchange::fetch_hour(&st.http, h, &league, now() as i64).await {
            Ok(Fetch::Ready(markets)) => {
                let rows = exchange::price_hour(&markets);
                if let Err(e) = st.db.lock().unwrap().store_hour(&league, h, &rows) {
                    error = format!("{e:#}");
                    break;
                }
                newest_ok |= h == last;
                since_preview += 1;
            }
            Ok(Fetch::NotYet) => {}
            Err(e) => {
                error = format!("{e:#}");
                break;
            }
        }
        // Show prices after the first hour, then refresh them as more of the week arrives.
        if (k == 0 || since_preview >= 12) && since_preview > 0 {
            since_preview = 0;
            set_sync(app, |s| s.done = k + 1);
            refresh_prices(app, false);
        } else {
            set_sync(app, |s| s.done = k + 1);
        }
    }
    {
        let db = st.db.lock().unwrap();
        if let Err(e) = db.prune_market(t - KEEP_DAYS * DAY) {
            eprintln!("[db] prune: {e:#}");
        }
    }
    let ok = error.is_empty() && newest_ok;
    set_sync(app, |s| {
        s.running = false;
        s.error = error;
    });
    refresh_prices(app, true);
    ok
}

pub async fn poller(app: AppHandle) {
    // Show what is already stored straight away.
    refresh_prices(&app, false);
    loop {
        let caught_up = sync(&app).await;
        let t = now();
        // The hour now running is published shortly after it ends.
        let next_hour = ((t as i64 / HOUR) + 1) * HOUR + 120;
        let next = if caught_up { next_hour as f64 } else { (t + RETRY).min(next_hour as f64) };
        set_sync(&app, |s| s.next_check = next);
        let st = app.state::<AppState>();
        tokio::select! {
            _ = tokio::time::sleep(Duration::from_secs_f64((next - t).max(5.0))) => {}
            _ = st.wake.notified() => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::exchange::{Stat, DIV};
    use crate::model::Holding;

    fn p(id: &str, div: f64) -> Price {
        Price { id: id.into(), name: id.into(), cat: "Currency".into(), div, ..Default::default() }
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

    /// End to end against the real exchange, into a scratch database:
    /// `LIVE_HOURS=30 LIVE_OUT=prices.json cargo test live_sync -- --nocapture`.
    #[test]
    fn live_sync() {
        let (Ok(hours), Ok(out)) = (std::env::var("LIVE_HOURS"), std::env::var("LIVE_OUT")) else { return };
        let league = std::env::var("LIVE_LEAGUE").unwrap_or_else(|_| crate::model::DEFAULT_LEAGUE.into());
        let hours: i64 = hours.parse().unwrap();
        let mut db = Db::memory();
        let http = exchange::client();
        let t = now() as i64;
        let last = t / HOUR * HOUR - HOUR;
        let started = std::time::Instant::now();
        tauri::async_runtime::block_on(async {
            for k in 0..hours {
                let h = last - k * HOUR;
                match exchange::fetch_hour(&http, h, &league, t).await.unwrap() {
                    Fetch::Ready(m) => db.store_hour(&league, h, &exchange::price_hour(&m)).unwrap(),
                    Fetch::NotYet => println!("hour {h} not published yet"),
                }
                tokio::time::sleep(STEP).await;
            }
        });
        let newest = db.newest_hour(&league).unwrap().unwrap();
        let rows = db.market_rows(&league, newest - 8 * DAY + HOUR).unwrap();
        let (prices, rates) = build_prices(&exchange::snapshot(&rows, newest));
        println!("{hours} hours in {:?}; {} items; {rates:?}", started.elapsed(), prices.len());
        type Out<'a> = HashMap<&'a String, (f64, Option<f64>, Option<f64>, u32)>;
        let json: Out = prices.iter().map(|(k, p)| (k, (p.div, p.ch24, p.vol, p.hours))).collect();
        std::fs::write(out, serde_json::to_string(&json).unwrap()).unwrap();
    }

    #[test]
    fn prices_use_app_ids_and_rates_come_from_chaos_and_exalted() {
        let s = |price: f64, vol: f64| Stat { price, vol24: vol, ..Default::default() };
        let stats = HashMap::from([
            (DIV.to_string(), s(1.0, 100.0)),
            (CHAOS.to_string(), s(0.04, 50.0)),
            (EX.to_string(), s(1.0 / 380.0, 10.0)),
            ("Currency/CurrencyBrandNew".to_string(), s(3.0, 1.0)),
        ]);
        let (prices, rates) = build_prices(&stats);
        assert_eq!(prices["chaos"].name, "Chaos Orb");
        assert_eq!(prices["divine"].div, 1.0);
        assert!(prices.contains_key("Currency/CurrencyBrandNew"), "unknown items keep their exchange id");
        assert!((rates.chaos.unwrap() - 25.0).abs() < 1e-9);
        assert!((rates.exalted.unwrap() - 380.0).abs() < 1e-9);
    }
}
