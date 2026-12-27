//! League analog for the holdings check: what each item did over the same league days in past
//! leagues. Backtested in research/analog.py (results in research/analog-results-*.md):
//! ranking items by it predicted the next league's relative returns in league days 0–28
//! (7-day rank IC +0.2 to +0.5), and hardly at all after day 28. The bottom of the ranking was
//! the most reliable part. Magnitudes from past leagues are not forecasts; only the ranking is.
//!
//! The data (assets/leagues.json) is built by tools/build_leagues.py from GGG's exchange archive:
//! per item and past league, a daily price and volume for the first `days` days.

use std::collections::HashMap;
use std::sync::OnceLock;

use serde::{Deserialize, Serialize};

const DAY: i64 = 86_400;
/// Horizon of the comparison, in days.
pub const H: usize = 14;
/// Past the end of this league day the analog had no measurable edge.
pub const LAST_DAY: i64 = 28;
/// An item counts in a past league only if this much Divine traded that day.
const MIN_VOL: f64 = 500.0;
/// Daily prices and volumes of one item in one league, indexed by league day.
type Series = [Vec<Option<f64>>; 2];

#[derive(Debug, Deserialize)]
struct League {
    name: String,
    start: i64,
    past: bool,
}

#[derive(Debug, Deserialize)]
struct File {
    days: usize,
    leagues: Vec<League>,
    /// item -> league -> [prices by day, volumes by day]
    items: HashMap<String, HashMap<String, Series>>,
}

fn data() -> &'static File {
    static F: OnceLock<File> = OnceLock::new();
    F.get_or_init(|| parse(include_str!("../assets/leagues.json")))
}

fn parse(s: &str) -> File {
    serde_json::from_str(s).expect("assets/leagues.json")
}

/// One past league's view of an item from `day` to `day + H`.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Past {
    pub league: String,
    /// The item's change over those days, in percent (vs Divine).
    pub change: f64,
    /// The median change of every item liquid that day in that league, in percent.
    pub market: f64,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Analog {
    pub past: Vec<Past>,
    /// Where the item ranks among all items with the same history: 0 = worst, 1 = best.
    pub rank: f64,
    /// How many items were ranked.
    pub of: usize,
}

/// What the holdings check knows about the league as a whole.
#[derive(Debug, Clone, Serialize, PartialEq, Default)]
pub struct LeagueInfo {
    /// Days since the current league started; None when this league is not in the data.
    pub day: Option<i64>,
    /// The past leagues compared against.
    pub past: Vec<String>,
}

fn log_change(series: &Series, d: usize) -> Option<f64> {
    let (p, v) = (&series[0], &series[1]);
    let (a, b) = (p.get(d).copied().flatten()?, p.get(d + H).copied().flatten()?);
    let vol = v.get(d).copied().flatten()?;
    (vol >= MIN_VOL && a > 0.0 && b > 0.0).then(|| (b / a).ln())
}

fn median(mut xs: Vec<f64>) -> Option<f64> {
    if xs.is_empty() {
        return None;
    }
    xs.sort_by(f64::total_cmp);
    let n = xs.len();
    Some(if n % 2 == 1 { xs[n / 2] } else { (xs[n / 2 - 1] + xs[n / 2]) / 2.0 })
}

pub struct Analogs {
    pub info: LeagueInfo,
    pub items: HashMap<String, Analog>,
}

/// The analog for every item, for the current league at time `now` (unix seconds).
pub fn analogs(league: &str, now: i64) -> Analogs {
    analogs_in(data(), league, now)
}

fn analogs_in(f: &File, league: &str, now: i64) -> Analogs {
    let past: Vec<&League> = f.leagues.iter().filter(|l| l.past && l.name != league).collect();
    let day = f.leagues.iter().find(|l| l.name == league && !l.past).map(|l| (now - l.start).div_euclid(DAY));
    let info = LeagueInfo { day, past: past.iter().map(|l| l.name.clone()).collect() };
    let mut items = HashMap::new();
    let Some(d) = day.filter(|d| (0..=LAST_DAY).contains(d)).map(|d| d as usize) else {
        return Analogs { info, items };
    };
    if d + H >= f.days || past.is_empty() {
        return Analogs { info, items };
    }
    // Every item that was liquid on day d in all past leagues, with its change in each.
    let mut rows: Vec<(&String, Vec<f64>)> = vec![];
    for (id, by) in &f.items {
        let ch: Vec<f64> = past.iter().filter_map(|l| by.get(&l.name).and_then(|s| log_change(s, d))).collect();
        if ch.len() == past.len() {
            rows.push((id, ch));
        }
    }
    let markets: Vec<f64> = (0..past.len()).map(|k| median(rows.iter().map(|r| r.1[k]).collect()).unwrap_or(0.0)).collect();
    let mut order: Vec<(f64, &String)> = rows.iter().map(|(id, ch)| (ch.iter().sum::<f64>() / ch.len() as f64, *id)).collect();
    order.sort_by(|a, b| a.0.total_cmp(&b.0));
    let n = order.len();
    let pct = |x: f64| (x.exp() - 1.0) * 100.0;
    for (k, (_, id)) in order.iter().enumerate() {
        let ch = &rows.iter().find(|r| r.0 == *id).expect("row").1;
        items.insert(
            (*id).clone(),
            Analog {
                past: past
                    .iter()
                    .enumerate()
                    .map(|(j, l)| Past { league: l.name.clone(), change: pct(ch[j]), market: pct(markets[j]) })
                    .collect(),
                rank: if n > 1 { k as f64 / (n - 1) as f64 } else { 0.5 },
                of: n,
            },
        );
    }
    Analogs { info, items }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file() -> File {
        // Three items over 20 days in two past leagues; "a" falls in both, "c" rises in both.
        let mk = |end: f64| -> Series {
            let p = (0..20).map(|d| Some(if d < 5 { 1.0 } else { end })).collect();
            [p, vec![Some(1000.0); 20]]
        };
        let mut items = HashMap::new();
        for (id, ends) in [("a", [0.5, 0.6]), ("b", [1.0, 1.1]), ("c", [2.0, 3.0])] {
            let mut by = HashMap::new();
            by.insert("Old".to_string(), mk(ends[0]));
            by.insert("Older".to_string(), mk(ends[1]));
            items.insert(id.to_string(), by);
        }
        File {
            days: 20,
            leagues: vec![
                League { name: "Older".into(), start: 0, past: true },
                League { name: "Old".into(), start: 0, past: true },
                League { name: "Now".into(), start: 10 * DAY, past: false },
            ],
            items,
        }
    }

    #[test]
    fn ranks_by_past_leagues_on_the_same_days() {
        let f = file();
        let a = analogs_in(&f, "Now", 10 * DAY + 2 * DAY + 5); // league day 2
        assert_eq!(a.info.day, Some(2));
        assert_eq!(a.items.len(), 3);
        assert_eq!(a.items["a"].rank, 0.0);
        assert_eq!(a.items["c"].rank, 1.0);
        let older = a.items["a"].past.iter().find(|p| p.league == "Older").unwrap();
        assert!((older.change + 40.0).abs() < 1e-9);
        assert!((older.market - 10.0).abs() < 1e-9, "median of -40%, +10%, +200%");
    }

    #[test]
    fn nothing_after_the_window_or_for_unknown_leagues() {
        let f = file();
        assert!(analogs_in(&f, "Now", 10 * DAY + 7 * DAY).items.is_empty(), "day 7 + 14 is past the 20 days of data");
        let none = analogs_in(&f, "Elsewhere", 0);
        assert_eq!(none.info.day, None);
        assert!(none.items.is_empty());
    }

    #[test]
    fn bundled_file_parses() {
        let f = data();
        assert!(f.days > H);
        assert!(f.leagues.iter().any(|l| l.past));
    }
}
