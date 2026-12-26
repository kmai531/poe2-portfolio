//! Daily price history from poe.ninja's per-item details API, for research and backtests.
//!
//! The details endpoint returns, for every trading pair of an item (Divine / Chaos / Exalted),
//! the rate and traded volume for each day of the league. poe.ninja's overview price is taken
//! from the item's most-traded pair and converted to Divine; we rebuild every day the same way,
//! converting with that day's Divine rates (from Divine's own details page). The direct Divine
//! pair rate is stored alongside: the gap between the two is a measured spread.
//!
//! The job is throttled (one request every 1.2 s), resumable (progress lives in SQLite), runs
//! in the background, and only needs the app to be open now and then: every pass fills
//! whatever days are missing. Past leagues are fetched once.

use std::collections::{BTreeMap, HashMap};
use std::time::Duration;

use anyhow::{anyhow, Context, Result};
use serde::Serialize;
use serde_json::Value;
use tauri::{AppHandle, Emitter, Manager};

use crate::ninja;
use crate::state::{now, AppState};

const DETAILS: &str = "https://poe.ninja/poe2/api/economy/exchange/current/details";
const OVERVIEW: &str = "https://poe.ninja/poe2/api/economy/exchange/current/overview";
const INDEX: &str = "https://poe.ninja/poe2/api/data/index-state";
/// Pause between requests: poe.ninja is a free community service.
const STEP: Duration = Duration::from_millis(1200);
/// Current-league items are refetched when their history is older than this.
const STALE: i64 = 20 * 3600;
/// How often the job looks for missing days.
const PASS_EVERY: Duration = Duration::from_secs(3 * 3600);
/// Give up a pass after this many failed requests in a row (offline, rate-limited...).
const MAX_FAILS: u32 = 5;
const DAY: i64 = 86_400;

/// Divine's value in Chaos and Exalted on one day.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct DayRates {
    pub chaos: Option<f64>,
    pub exalted: Option<f64>,
}

/// One day of one item. `div` is in Divine; `vol` is the priced pair's volume (as in the
/// overview), `vol_all` the sum over all pairs (both in Divine/day).
#[derive(Debug, Clone, PartialEq)]
pub struct DayRow {
    pub day: i64,
    pub div: f64,
    pub vol: Option<f64>,
    pub vol_all: Option<f64>,
    pub div_direct: Option<f64>,
}

/// Item to fetch: id, overview type, details id, preferred pair, name, image.
#[derive(Debug, Clone)]
pub struct ItemRef {
    pub id: String,
    pub typ: String,
    pub details: String,
    pub pair: Option<String>,
    pub name: String,
    pub img: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct HistStatus {
    pub running: bool,
    pub league: String,
    pub done: u32,
    pub total: u32,
    pub error: String,
    pub finished_at: f64,
    /// Leagues and how many items have history stored, for the settings page.
    pub stored: Vec<(String, i64)>,
}

/// Days since 1970-01-01 for a civil date (Howard Hinnant's algorithm).
fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// "2026-12-26T00:00:00Z" → Unix time of that UTC day's start.
pub fn parse_day(ts: &str) -> Option<i64> {
    let date = ts.get(..10)?;
    let mut it = date.split('-');
    let y: i64 = it.next()?.parse().ok()?;
    let m: i64 = it.next()?.parse().ok()?;
    let d: i64 = it.next()?.parse().ok()?;
    if !(1..=12).contains(&m) || !(1..=31).contains(&d) {
        return None;
    }
    Some(days_from_civil(y, m, d) * DAY)
}

fn num(v: &Value) -> Option<f64> {
    v.as_f64().filter(|x| x.is_finite() && *x > 0.0)
}

/// (day, rate, volume) points of one trading pair.
type PairHist = Vec<(i64, f64, Option<f64>)>;

/// pair id → its daily points
fn pairs(body: &Value) -> Vec<(String, PairHist)> {
    body.get("pairs")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|p| {
            let id = p.get("id")?.as_str()?.to_string();
            let hist = p
                .get("history")?
                .as_array()?
                .iter()
                .filter_map(|h| {
                    let day = parse_day(h.get("timestamp")?.as_str()?)?;
                    let rate = h.get("rate").and_then(num)?;
                    Some((day, rate, h.get("volumePrimaryValue").and_then(Value::as_f64).filter(|v| v.is_finite())))
                })
                .collect();
            Some((id, hist))
        })
        .collect()
}

/// Divine's details page: Chaos and Exalted per Divine for each day.
pub fn parse_rates(body: &Value) -> BTreeMap<i64, DayRates> {
    let mut out: BTreeMap<i64, DayRates> = BTreeMap::new();
    for (id, hist) in pairs(body) {
        for (day, rate, _) in hist {
            let e = out.entry(day).or_default();
            match id.as_str() {
                "chaos" => e.chaos = Some(rate),
                "exalted" => e.exalted = Some(rate),
                _ => {}
            }
        }
    }
    out
}

/// One item's details page → daily rows in Divine. Days that cannot be converted (no Divine
/// rate for that day) are left out, never filled with 0.
pub fn parse_item(body: &Value, pair: Option<&str>, rates: &BTreeMap<i64, DayRates>) -> Vec<DayRow> {
    let ps: Vec<_> = pairs(body).into_iter().filter(|(id, _)| matches!(id.as_str(), "divine" | "chaos" | "exalted")).collect();
    let total_vol = |h: &PairHist| h.iter().filter_map(|x| x.2).sum::<f64>();
    let chosen = pair
        .and_then(|want| ps.iter().find(|(id, _)| id == want))
        .or_else(|| ps.iter().max_by(|a, b| total_vol(&a.1).total_cmp(&total_vol(&b.1))));
    let Some((pid, hist)) = chosen else { return vec![] };
    let direct: HashMap<i64, f64> = ps
        .iter()
        .find(|(id, _)| id == "divine")
        .map(|(_, h)| h.iter().map(|x| (x.0, x.1)).collect())
        .unwrap_or_default();
    let mut all: HashMap<i64, f64> = HashMap::new();
    for (_, h) in &ps {
        for (day, _, v) in h {
            if let Some(v) = v {
                *all.entry(*day).or_default() += v;
            }
        }
    }
    let mut rows: Vec<DayRow> = hist
        .iter()
        .filter_map(|&(day, rate, vol)| {
            let div = match pid.as_str() {
                "divine" => Some(rate),
                "chaos" => rates.get(&day).and_then(|r| r.chaos).map(|c| rate / c),
                "exalted" => rates.get(&day).and_then(|r| r.exalted).map(|e| rate / e),
                _ => None,
            }?;
            div.is_finite().then(|| DayRow {
                day,
                div,
                vol,
                vol_all: all.get(&day).copied(),
                div_direct: direct.get(&day).copied(),
            })
        })
        .collect();
    rows.sort_by_key(|r| r.day);
    rows
}

enum Got {
    Json(Value),
    NotFound,
}

async fn get(http: &reqwest::Client, url: &str, q: &[(&str, &str)]) -> Result<Got> {
    let r = http.get(url).query(q).header("Accept", "application/json").send().await.context("request failed")?;
    let s = r.status();
    if s == reqwest::StatusCode::NOT_FOUND || s == reqwest::StatusCode::BAD_REQUEST {
        return Ok(Got::NotFound);
    }
    if !s.is_success() {
        return Err(anyhow!("HTTP {s}"));
    }
    Ok(Got::Json(r.json().await.context("bad JSON")?))
}

/// Softcore leagues poe.ninja has economy data for: the configured one first, then past ones.
async fn leagues(http: &reqwest::Client, current: &str) -> Result<Vec<(String, bool)>> {
    let mut out = vec![(current.to_string(), true)];
    if let Got::Json(v) = get(http, INDEX, &[]).await? {
        for l in v.get("oldEconomyLeagues").and_then(Value::as_array).into_iter().flatten() {
            let hc = l.get("hardcore").and_then(Value::as_bool).unwrap_or(false);
            if let (Some(name), false) = (l.get("name").and_then(Value::as_str), hc) {
                if name != current {
                    out.push((name.to_string(), false));
                }
            }
        }
    }
    Ok(out)
}

struct Job<'a> {
    app: &'a AppHandle,
    fails: u32,
    last_emit: f64,
    retry_soon: bool,
    last_req: Option<std::time::Instant>,
}

impl Job<'_> {
    fn st(&self) -> tauri::State<'_, AppState> {
        self.app.state::<AppState>()
    }

    fn status(&mut self, f: impl FnOnce(&mut HistStatus), force: bool) {
        f(&mut self.st().inner.lock().unwrap().hist);
        let t = now();
        if force || t - self.last_emit > 5.0 {
            self.last_emit = t;
            let _ = self.app.emit("state-changed", ());
        }
    }

    /// One request, throttled, with failure counting. Ok(None) = poe.ninja has no such page.
    async fn fetch(&mut self, url: &str, q: &[(&str, &str)]) -> Result<Option<Value>> {
        // At most one request per STEP (the request's own time counts toward it).
        if let Some(last) = self.last_req {
            tokio::time::sleep(STEP.saturating_sub(last.elapsed())).await;
        }
        self.last_req = Some(std::time::Instant::now());
        let http = self.st().http.clone();
        match get(&http, url, q).await {
            Ok(Got::Json(v)) => {
                self.fails = 0;
                Ok(Some(v))
            }
            Ok(Got::NotFound) => {
                self.fails = 0;
                Ok(None)
            }
            Err(e) => {
                self.fails += 1;
                if self.fails >= MAX_FAILS {
                    return Err(e.context("poe.ninja keeps failing; will retry later"));
                }
                // Back off before the next request.
                tokio::time::sleep(Duration::from_secs(20 * self.fails as u64)).await;
                Ok(None)
            }
        }
    }

    async fn items_for(&mut self, league: &str, current: bool) -> Result<Vec<ItemRef>> {
        let from_prices = |prices: &HashMap<String, crate::model::Price>| -> Vec<ItemRef> {
            prices
                .values()
                .filter_map(|p| {
                    Some(ItemRef {
                        id: p.id.clone(),
                        typ: p.cat.clone(),
                        details: p.details.clone()?,
                        pair: p.pair.clone(),
                        name: p.name.clone(),
                        img: p.img.clone(),
                    })
                })
                .collect()
        };
        if current {
            return Ok(from_prices(&self.st().inner.lock().unwrap().prices));
        }
        let mut all = HashMap::new();
        for typ in ninja::ALL_TYPES {
            if let Some(v) = self.fetch(OVERVIEW, &[("league", league), ("type", typ)]).await? {
                all.extend(ninja::parse_page(&v, typ).prices);
            }
        }
        Ok(from_prices(&all))
    }

    async fn league(&mut self, league: &str, current: bool) -> Result<()> {
        if !current && self.st().db.lock().unwrap().league_done(league)? {
            return Ok(());
        }
        self.status(|h| {
            h.league = league.into();
            h.done = 0;
            h.total = 0;
        }, true);
        let mut items = self.items_for(league, current).await?;
        if items.is_empty() {
            // No item list yet (e.g. prices cached by an older version): try again soon, and
            // never mark a league done on no data.
            self.retry_soon = true;
            return Ok(());
        }
        let divine = items.iter().find(|i| i.id == "divine").map(|i| i.details.clone()).unwrap_or_else(|| "divine-orb".into());
        let t = now() as i64;
        let fetched = self.st().db.lock().unwrap().hist_fetched(league)?;
        items.retain(|i| i.id != "divine");
        let due: Vec<ItemRef> = items
            .into_iter()
            .filter(|i| match fetched.get(&i.id) {
                None => true,
                Some(at) => current && t - at >= STALE,
            })
            .collect();
        if due.is_empty() {
            if !current {
                self.st().db.lock().unwrap().set_league_done(league)?;
            }
            return Ok(());
        }
        // Divine's own rates first: every other item is converted with them.
        let Some(dv) = self.fetch(DETAILS, &[("league", league), ("type", "Currency"), ("id", &divine)]).await? else {
            return Err(anyhow!("{league}: no Divine history"));
        };
        let rates = parse_rates(&dv);
        self.st().db.lock().unwrap().store_rates(league, &rates)?;
        self.status(|h| h.total = due.len() as u32, true);
        let mut stored = 0;
        for (k, it) in due.iter().enumerate() {
            let got = self.fetch(DETAILS, &[("league", league), ("type", &it.typ), ("id", &it.details)]).await?;
            // Only mark as fetched on an answer (a page or a clean "not found"), so a network
            // hiccup is retried next pass.
            if self.fails == 0 {
                let rows = got.as_ref().map(|v| parse_item(v, it.pair.as_deref(), &rates)).unwrap_or_default();
                self.st().db.lock().unwrap().store_history(league, it, &rows, now() as i64)?;
                stored += 1;
            }
            self.status(|h| h.done = k as u32 + 1, false);
        }
        if !current && stored == due.len() {
            self.st().db.lock().unwrap().set_league_done(league)?;
        }
        Ok(())
    }

    async fn pass(&mut self) -> Result<()> {
        let league = self.st().inner.lock().unwrap().cfg.league.clone();
        let http = self.st().http.clone();
        let ls = leagues(&http, &league).await?;
        for (name, current) in ls {
            self.league(&name, current).await?;
        }
        Ok(())
    }
}

pub async fn run(app: AppHandle) {
    crate::state::rebuild_regime(&app).await;
    // Let the first price fetch finish (it provides the current league's item list).
    tokio::time::sleep(Duration::from_secs(40)).await;
    loop {
        let mut job = Job { app: &app, fails: 0, last_emit: 0.0, retry_soon: false, last_req: None };
        job.status(|h| {
            h.running = true;
            h.error.clear();
        }, true);
        let res = job.pass().await;
        let stored = app.state::<AppState>().db.lock().unwrap().hist_summary().unwrap_or_default();
        crate::state::rebuild_regime(&app).await;
        job.status(|h| {
            h.running = false;
            h.finished_at = now();
            h.stored = stored;
            if let Err(e) = &res {
                h.error = format!("{e:#}");
            }
        }, true);
        let wait = if job.retry_soon || res.is_err() { Duration::from_secs(600) } else { PASS_EVERY };
        tokio::time::sleep(wait).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn parses_utc_days() {
        assert_eq!(parse_day("1970-01-02T00:00:00Z"), Some(DAY));
        assert_eq!(parse_day("2026-12-26T00:00:00Z"), Some(1_798_243_200));
        assert_eq!(parse_day("2024-02-29T00:00:00Z").map(|d| d % DAY), Some(0));
        assert_eq!(parse_day("garbage"), None);
    }

    fn h(day: &str, rate: f64, vol: f64) -> Value {
        json!({"timestamp": format!("2026-12-{day}T00:00:00Z"), "rate": rate, "volumePrimaryValue": vol})
    }

    #[test]
    fn converts_through_the_priced_pair_with_that_days_rates() {
        let divine = json!({"pairs": [
            {"id": "chaos", "history": [h("25", 25.0, 1.0), h("26", 20.0, 1.0)]},
            {"id": "exalted", "history": [h("25", 300.0, 1.0)]}
        ]});
        let rates = parse_rates(&divine);
        assert_eq!(rates.len(), 2);
        let item = json!({"pairs": [
            {"id": "divine", "history": [h("25", 0.005, 50.0), h("26", 0.006, 40.0)]},
            {"id": "chaos", "history": [h("25", 0.1, 200.0), h("26", 0.1, 100.0), h("24", 0.1, 9.0)]},
            {"id": "exalted", "history": [h("26", 1.0, 5.0)]}
        ]});
        let rows = parse_item(&item, Some("chaos"), &rates);
        // 12-24 has no Divine rate: left out, not zero.
        assert_eq!(rows.len(), 2);
        assert!((rows[0].div - 0.004).abs() < 1e-12); // 0.1 chaos ÷ 25 chaos/div
        assert!((rows[1].div - 0.005).abs() < 1e-12); // 0.1 ÷ 20
        assert_eq!(rows[0].vol, Some(200.0));
        assert_eq!(rows[1].vol_all, Some(145.0));
        assert_eq!(rows[0].div_direct, Some(0.005));
        // Unknown preferred pair: falls back to the most-traded one (chaos here).
        assert_eq!(parse_item(&item, Some("nope"), &rates).len(), 2);
        // No usable pairs: nothing.
        assert!(parse_item(&json!({"pairs": []}), None, &rates).is_empty());
    }
}
