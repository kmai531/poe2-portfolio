//! GGG's public Currency Exchange history: one digest per hour of every traded pair in every
//! league (https://www.pathofexile.com/developer/docs/reference#currency-exchange). This module
//! fetches an hour, keeps one league, prices each item in Divine Orbs, and summarises the stored
//! hours into the figures the app shows. Everything but the fetch is pure and unit-tested.
//! Mirrors tools/collect.py.

use std::collections::{HashMap, HashSet};
use std::time::Duration;

use anyhow::{Context, Result};
use serde::Deserialize;

pub const API: &str = "https://web.poecdn.com/api/currency-exchange/poe2";
const UA: &str = concat!(
    "poe2-portfolio/",
    env!("CARGO_PKG_VERSION"),
    " (+https://github.com/kmai531/poe2-portfolio)"
);
pub const HOUR: i64 = 3600;
pub const DAY: i64 = 86_400;
const PREFIX: &str = "Metadata/Items/";
pub const DIV: &str = "Currency/CurrencyModValues";
pub const EX: &str = "Currency/CurrencyAddModToRare";
pub const CHAOS: &str = "Currency/CurrencyRerollRare";

pub fn client() -> reqwest::Client {
    reqwest::Client::builder()
        .user_agent(UA)
        .timeout(Duration::from_secs(60))
        .gzip(true)
        .build()
        .expect("http client")
}

pub fn short(id: &str) -> &str {
    id.strip_prefix(PREFIX).unwrap_or(id)
}

#[derive(Deserialize)]
struct Digest {
    next_change_id: i64,
    #[serde(default)]
    markets: Vec<RawMarket>,
}

#[derive(Deserialize)]
struct RawMarket {
    league: String,
    market_pair: Vec<String>,
    #[serde(default)]
    volume_traded: HashMap<String, f64>,
    #[serde(default)]
    lowest_stock: HashMap<String, f64>,
    #[serde(default)]
    highest_stock: HashMap<String, f64>,
    #[serde(default)]
    lowest_ratio: HashMap<String, f64>,
    #[serde(default)]
    highest_ratio: HashMap<String, f64>,
}

/// One market of one league in one hour. Ids are shortened; index 0/1 follow `pair`.
#[derive(Debug, Clone, Default)]
pub struct Market {
    pub pair: [String; 2],
    pub vol: [f64; 2],
    pub stock_lo: [f64; 2],
    pub stock_hi: [f64; 2],
    pub ratio_lo: [f64; 2],
    pub ratio_hi: [f64; 2],
}

/// `None` when the hour is not published yet (the stream's end).
pub fn parse_digest(body: &[u8], t: i64, league: &str) -> Result<Option<Vec<Market>>> {
    let d: Digest = serde_json::from_slice(body).context("exchange: bad JSON")?;
    if d.next_change_id <= t {
        return Ok(None);
    }
    Ok(Some(
        d.markets
            .into_iter()
            .filter(|m| m.league == league && m.market_pair.len() == 2)
            .map(|m| {
                let two = |h: &HashMap<String, f64>| {
                    [0, 1].map(|i| h.get(&m.market_pair[i]).copied().filter(|v| v.is_finite()).unwrap_or(0.0))
                };
                Market {
                    vol: two(&m.volume_traded),
                    stock_lo: two(&m.lowest_stock),
                    stock_hi: two(&m.highest_stock),
                    ratio_lo: two(&m.lowest_ratio),
                    ratio_hi: two(&m.highest_ratio),
                    pair: [0, 1].map(|i| short(&m.market_pair[i]).to_string()),
                }
            })
            .collect(),
    ))
}

pub enum Fetch {
    Ready(Vec<Market>),
    NotYet,
}

/// Fetch the hour starting at `t`. The hour in progress answers 404 rather than the documented
/// end-of-stream reply, so a recent 404 means "not yet"; an older one is a real error.
pub async fn fetch_hour(http: &reqwest::Client, t: i64, league: &str, now: i64) -> Result<Fetch> {
    let r = http.get(format!("{API}/{t}")).send().await.context("exchange: request failed")?;
    if r.status() == reqwest::StatusCode::NOT_FOUND && t > now - 3 * HOUR {
        return Ok(Fetch::NotYet);
    }
    let body = r
        .error_for_status()
        .context("exchange: bad status")?
        .bytes()
        .await
        .context("exchange: download failed")?;
    Ok(match parse_digest(&body, t, league)? {
        Some(m) => Fetch::Ready(m),
        None => Fetch::NotYet,
    })
}

/// One item that traded in one hour. Missing measurements are `None`, never 0.
#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    pub item: String,
    /// Volume-weighted price in Divine, through its Divine / Exalted / Chaos pairs.
    pub div: f64,
    /// Divine value traded this hour, across all of the item's pairs.
    pub vol: f64,
    /// Units listed for sale against the base currencies (mid of the hour's low and high).
    pub supply: Option<f64>,
    /// Divine value of base currency listed to buy it (same mid).
    pub demand: Option<f64>,
    /// Highest/lowest traded ratio on its main pair, minus 1: an upper bound on the spread.
    pub range: Option<f64>,
}

pub fn price_hour(markets: &[Market]) -> Vec<Row> {
    // (x, other) -> (market, which side x is on)
    let mut pairs: HashMap<(&str, &str), (&Market, usize)> = HashMap::new();
    for m in markets {
        pairs.insert((&m.pair[0], &m.pair[1]), (m, 0));
        pairs.insert((&m.pair[1], &m.pair[0]), (m, 1));
    }
    let traded = |x: &str, b: &str| -> Option<(f64, f64)> {
        let &(m, i) = pairs.get(&(x, b))?;
        let (vx, vb) = (m.vol[i], m.vol[1 - i]);
        (vx > 0.0 && vb > 0.0).then_some((vx, vb))
    };

    // Units of each base currency per Divine, from this hour's Divine pairs.
    let mut per_div: Vec<(&str, f64)> = vec![(DIV, 1.0)];
    for b in [EX, CHAOS] {
        if let Some((vd, vb)) = traded(DIV, b) {
            per_div.push((b, vb / vd));
        }
    }
    let mut units: HashMap<&str, f64> = HashMap::new();
    for m in markets {
        if m.vol[0] > 0.0 && m.vol[1] > 0.0 {
            *units.entry(m.pair[0].as_str()).or_default() += m.vol[0];
            *units.entry(m.pair[1].as_str()).or_default() += m.vol[1];
        }
    }
    let items: HashSet<&str> = markets.iter().flat_map(|m| [m.pair[0].as_str(), m.pair[1].as_str()]).collect();

    let mut out = Vec::new();
    for x in items {
        let u = units.get(x).copied().unwrap_or(0.0);
        if u <= 0.0 {
            continue;
        }
        // Quotes: (base, price in Divine, Divine value traded through that base).
        let (price, quotes): (f64, Vec<(&str, f64, f64)>) = if x == DIV {
            (1.0, vec![])
        } else if let Some(&(_, k)) = per_div.iter().find(|(b, _)| *b == x) {
            let p = 1.0 / k;
            (p, traded(x, DIV).map(|(_, vd)| vec![(DIV, p, vd)]).unwrap_or_default())
        } else {
            let q: Vec<(&str, f64, f64)> = per_div
                .iter()
                .filter_map(|&(b, k)| traded(x, b).map(|(vx, vb)| (b, vb / vx / k, vb / k)))
                .collect();
            if q.is_empty() {
                continue;
            }
            let w: f64 = q.iter().map(|q| q.2).sum();
            ((q.iter().map(|q| q.1.ln() * q.2).sum::<f64>() / w).exp(), q)
        };

        let (mut supply, mut demand, mut range) = (None, None, None);
        if x != DIV {
            let (mut s, mut d, mut seen) = (0.0, 0.0, false);
            for &(b, k) in &per_div {
                if b == x {
                    continue;
                }
                if let Some(&(m, i)) = pairs.get(&(x, b)) {
                    seen = true;
                    s += (m.stock_lo[i] + m.stock_hi[i]) / 2.0;
                    d += (m.stock_lo[1 - i] + m.stock_hi[1 - i]) / 2.0 / k;
                }
            }
            if seen {
                supply = Some(s);
                demand = Some(d);
            }
            // The main pair is the one with the most Divine value traded (first on a tie).
            let main = quotes.iter().fold(None::<&(&str, f64, f64)>, |a, q| match a {
                Some(a) if a.2 >= q.2 => Some(a),
                _ => Some(q),
            });
            if let Some(&(b, _, _)) = main {
                let &(m, i) = &pairs[&(x, b)];
                range = ratio_range(m, i);
            }
        }
        out.push(Row { item: x.to_string(), div: price, vol: u * price, supply, demand, range });
    }
    out.sort_by(|a, b| a.item.cmp(&b.item));
    out
}

fn ratio_range(m: &Market, i: usize) -> Option<f64> {
    let rate = |r: &[f64; 2]| (r[i] > 0.0 && r[1 - i] > 0.0).then(|| r[1 - i] / r[i]);
    let (a, b) = (rate(&m.ratio_lo)?, rate(&m.ratio_hi)?);
    Some(a.max(b) / a.min(b) - 1.0)
}

/// A stored hour of one item (see db.rs `market_hours`).
#[derive(Debug, Clone, PartialEq)]
pub struct Stored {
    pub item: String,
    pub hour: i64,
    pub div: f64,
    pub vol: f64,
    pub supply: Option<f64>,
    pub demand: Option<f64>,
    pub range: Option<f64>,
}

/// What the app shows for one item, from up to 8 days of hours. Changes are in percent.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Stat {
    pub price: f64,
    pub ch24: Option<f64>,
    pub ch7: Option<f64>,
    pub vol24: f64,
    /// 24h volume against the 24 hours before, in percent.
    pub vol_ch: Option<f64>,
    pub hours24: u32,
    pub last_trade: i64,
    pub supply: Option<f64>,
    pub supply_ch: Option<f64>,
    pub demand: Option<f64>,
    pub demand_ch: Option<f64>,
    pub range: Option<f64>,
    /// Daily volume-weighted price for the last 7 days, oldest first.
    pub spark: Vec<Option<f64>>,
}

fn vwap<'a>(rows: impl IntoIterator<Item = &'a Stored>) -> Option<f64> {
    let (v, u) = rows.into_iter().fold((0.0, 0.0), |(v, u), r| (v + r.vol, u + r.vol / r.div));
    (u > 0.0).then_some(v / u)
}

fn pct(a: Option<f64>, b: Option<f64>) -> Option<f64> {
    match (a, b) {
        (Some(a), Some(b)) if b > 0.0 => Some((a / b - 1.0) * 100.0),
        _ => None,
    }
}

/// `rows` sorted by item, then hour; `newest` is the start of the newest stored hour.
pub fn snapshot(rows: &[Stored], newest: i64) -> HashMap<String, Stat> {
    let end = newest + HOUR;
    let mut out = HashMap::new();
    for item_rows in rows.chunk_by(|a, b| a.item == b.item) {
        let rs: Vec<&Stored> = item_rows.iter().filter(|r| r.div > 0.0 && r.vol > 0.0).collect();
        let Some(last) = rs.last() else { continue };
        // Rows from `a` hours to `b` hours before the end of the newest hour.
        fn within<'a>(rs: &'a [&'a Stored], end: i64, a: i64, b: i64) -> impl Iterator<Item = &'a Stored> + 'a {
            rs.iter().copied().filter(move |r| end - a * HOUR <= r.hour && r.hour < end - b * HOUR)
        }
        let win = |a: i64, b: i64| within(&rs, end, a, b);
        let d0: Vec<&Stored> = win(24, 0).collect();
        let d1: Vec<&Stored> = win(48, 24).collect();
        let p24 = vwap(d0.iter().copied());
        // Price: last 6 hours, else last 24 h, else the day up to its last trade (thin items).
        let price = vwap(win(6, 0))
            .or(p24)
            .or_else(|| vwap(rs.iter().copied().filter(|r| r.hour > last.hour - DAY)));
        let Some(price) = price else { continue };
        // Order book: the mean over a whole day. One hour's stock is too noisy to compare
        // (an hour's buy side barely agrees with the same measure 6 hours later); a day's mean
        // is stable. Needs at least half the day's hours, else blank.
        let mean = |w: &[&Stored], f: fn(&Stored) -> Option<f64>| -> Option<f64> {
            let xs: Vec<f64> = w.iter().filter_map(|r| f(r)).collect();
            (xs.len() >= 12).then(|| xs.iter().sum::<f64>() / xs.len() as f64)
        };
        let (sup0, sup1) = (mean(&d0, |r| r.supply), mean(&d1, |r| r.supply));
        let (dem0, dem1) = (mean(&d0, |r| r.demand), mean(&d1, |r| r.demand));
        let vol24: f64 = d0.iter().map(|r| r.vol).sum();
        let vol_prev: f64 = d1.iter().map(|r| r.vol).sum();
        let mut ranges: Vec<f64> = d0.iter().filter_map(|r| r.range).collect();
        ranges.sort_by(f64::total_cmp);
        out.insert(
            last.item.clone(),
            Stat {
                price,
                ch24: pct(p24, vwap(d1.iter().copied())),
                ch7: pct(p24, vwap(win(168, 144))),
                vol24,
                vol_ch: pct(Some(vol24), (vol_prev > 0.0).then_some(vol_prev)),
                hours24: d0.len() as u32,
                last_trade: last.hour,
                supply: sup0,
                supply_ch: pct(sup0, sup1),
                demand: dem0,
                demand_ch: pct(dem0, dem1),
                range: ranges.get(ranges.len() / 2).copied(),
                spark: (0..7).rev().map(|k| vwap(win(24 * (k + 1), 24 * k))).collect(),
            },
        );
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mk(a: &str, b: &str, va: f64, vb: f64) -> Market {
        Market { pair: [a.into(), b.into()], vol: [va, vb], ..Default::default() }
    }

    /// 25 Chaos and 380 Exalted per Divine; "Orb" at 0.2 Divine through Chaos and Exalted.
    fn hour() -> Vec<Market> {
        let mut x_chaos = mk("Orb", CHAOS, 10.0, 50.0);
        x_chaos.stock_lo = [40.0, 100.0];
        x_chaos.stock_hi = [60.0, 300.0];
        x_chaos.ratio_lo = [1.0, 4.0];
        x_chaos.ratio_hi = [1.0, 6.0];
        vec![
            mk(CHAOS, DIV, 2500.0, 100.0),
            mk(DIV, EX, 100.0, 38_000.0),
            x_chaos,
            mk("Orb", EX, 5.0, 380.0),
            mk("Unsold", DIV, 0.0, 0.0),
        ]
    }

    #[test]
    fn prices_through_each_base_with_that_hours_rates() {
        let rows = price_hour(&hour());
        let get = |id: &str| rows.iter().find(|r| r.item == id).unwrap();
        assert!((get(CHAOS).div - 1.0 / 25.0).abs() < 1e-12);
        assert!((get(EX).div - 1.0 / 380.0).abs() < 1e-12);
        let x = get("Orb");
        assert!((x.div - 0.2).abs() < 1e-12);
        assert!((x.vol - 15.0 * 0.2).abs() < 1e-12, "10 + 5 units traded");
        assert_eq!(x.supply, Some(50.0));
        assert!((x.demand.unwrap() - 200.0 / 25.0).abs() < 1e-12);
        assert!((x.range.unwrap() - 0.5).abs() < 1e-12);
        assert!(rows.iter().all(|r| r.item != "Unsold"), "untraded items are left out");
        let d = get(DIV);
        assert_eq!((d.div, d.supply, d.demand), (1.0, None, None), "Divine has no depth, not 0");
    }

    #[test]
    fn parses_one_league_and_detects_the_stream_end() {
        let body = br#"{"next_change_id": 7200, "markets": [
            {"league": "L", "market_pair": ["Metadata/Items/Currency/CurrencyRerollRare", "Metadata/Items/Currency/CurrencyModValues"],
             "volume_traded": {"Metadata/Items/Currency/CurrencyRerollRare": 250, "Metadata/Items/Currency/CurrencyModValues": 10}},
            {"league": "Other", "market_pair": ["a", "b"]}]}"#;
        let m = parse_digest(body, 3600, "L").unwrap().unwrap();
        assert_eq!(m.len(), 1);
        assert_eq!(m[0].pair, [CHAOS.to_string(), DIV.to_string()]);
        assert_eq!(m[0].vol, [250.0, 10.0]);
        assert_eq!(m[0].stock_lo, [0.0, 0.0]);
        assert!(parse_digest(br#"{"next_change_id": 3600, "markets": []}"#, 3600, "L").unwrap().is_none());
    }

    fn row(item: &str, hour: i64, div: f64, supply: Option<f64>) -> Stored {
        Stored { item: item.into(), hour: hour * HOUR, div, vol: 10.0, supply, demand: None, range: Some(0.1) }
    }

    #[test]
    fn snapshot_compares_full_day_windows() {
        let rows: Vec<Stored> = (0..48)
            .map(|h| row("i", h, if h < 24 { 1.0 } else { 1.5 }, Some(if h < 24 { 100.0 } else { 50.0 })))
            .collect();
        let s = &snapshot(&rows, 47 * HOUR)["i"];
        assert!((s.price - 1.5).abs() < 1e-12);
        assert!((s.ch24.unwrap() - 50.0).abs() < 1e-9);
        assert!((s.supply_ch.unwrap() + 50.0).abs() < 1e-9);
        assert_eq!(s.ch7, None, "no data a week back");
        assert_eq!(s.demand, None);
        assert_eq!((s.hours24, s.vol24), (24, 240.0));
        assert_eq!(s.vol_ch, Some(0.0));
        assert_eq!(s.range, Some(0.1));
        assert_eq!(s.spark.len(), 7);
        assert_eq!(s.spark[6], Some(1.5));
        assert_eq!(s.spark[5], Some(1.0));
    }

    #[test]
    fn order_book_needs_half_a_day() {
        // 11 hours with a book in the newest day: too few to compare, so blank (not 0).
        let rows: Vec<Stored> = (0..48)
            .map(|h| row("i", h, 1.0, if h < 35 { Some(10.0) } else { None }))
            .collect();
        let s = &snapshot(&rows, 47 * HOUR)["i"];
        assert_eq!((s.supply, s.supply_ch), (None, None));
    }

    /// Prices a saved real hour, for comparing with tools/collect.py:
    /// `CX_FILE=hour.json CX_LEAGUE="..." cargo test real_hour -- --nocapture`.
    #[test]
    fn real_hour() {
        let (Ok(path), Ok(league)) = (std::env::var("CX_FILE"), std::env::var("CX_LEAGUE")) else { return };
        let body = std::fs::read(path).unwrap();
        let d: serde_json::Value = serde_json::from_slice(&body).unwrap();
        let t = d["next_change_id"].as_i64().unwrap() - HOUR;
        for r in price_hour(&parse_digest(&body, t, &league).unwrap().unwrap()) {
            println!("ROW\t{}\t{:.9e}\t{:.9e}\t{:?}\t{:?}\t{:?}", r.item, r.div, r.vol, r.supply, r.demand, r.range);
        }
    }

    #[test]
    fn thin_items_keep_their_last_price() {
        // Last traded 3 days before the newest hour: priced, but no 24h figures.
        let rows = vec![row("thin", 0, 2.0, None), row("thin", 1, 4.0, None)];
        let s = &snapshot(&rows, 72 * HOUR)["thin"];
        assert!((s.price - 8.0 / 3.0).abs() < 1e-9, "volume-weighted over its last day");
        assert_eq!((s.ch24, s.hours24, s.vol24, s.last_trade), (None, 0, 0.0, HOUR));
    }
}
