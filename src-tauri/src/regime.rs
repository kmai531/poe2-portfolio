//! v2 "what to hold": how much of the portfolio to keep in items vs Divine, by league phase.
//!
//! Backtests on past leagues (research/backtest.py, research/phase.py) found no reliable edge in
//! picking single items, but a strong, repeated league-phase pattern: in the first weeks of a
//! league a basket of liquid items gains on Divine; later it loses to Divine. So:
//!
//! ```text
//! curve_L(d) = equal-weight return of items trading ≥ 10,000 Div/day on league day d,
//!              held 14 days, minus a 3% round trip              (one curve per past league)
//! vote_L(d)  = median of curve_L over d±3  > 0                   (needs ≥ 3 values)
//! target(d)  = share of past leagues that vote "items beat Divine"   (none → 0: hold Divine)
//! ```
//!
//! The rule has no fitted numbers beyond the liquidity tier and its measured cost, and it updates
//! itself as leagues end. `track` replays it on each past league using only the *other* leagues.

use std::collections::HashMap;

use anyhow::Result;
use serde::Serialize;

use crate::db::Db;

pub const DAY: i64 = 86_400;
/// Liquidity tier used for the basket, and its measured round-trip cost.
pub const MIN_VOL: f64 = 10_000.0;
pub const COST: f64 = 0.03;
/// Holding period the rule judges (days).
pub const HOLD: usize = 14;
const WINDOW: usize = 3;
const MIN_ITEMS: usize = 5;
/// Single returns are capped at +100% (one manipulated item must not decide a basket).
const CLIP: f64 = 1.0;

/// (price in Divine, daily volume) of one item on one day; None = no data that day.
pub type Point = Option<(f64, Option<f64>)>;

/// One league's daily prices: sorted full days and item → day index → point.
pub struct Series {
    pub days: Vec<i64>,
    pub items: HashMap<String, Vec<Point>>,
}

impl Series {
    pub fn load(db: &Db, league: &str, drop_last: bool) -> Result<Series> {
        let rows = db.daily_rows(league)?;
        let mut days: Vec<i64> = rows.iter().map(|r| r.1).collect();
        days.sort_unstable();
        days.dedup();
        if drop_last {
            days.pop(); // newest day is partial
        }
        let idx: HashMap<i64, usize> = days.iter().enumerate().map(|(i, d)| (*d, i)).collect();
        let mut items: HashMap<String, Vec<Point>> = HashMap::new();
        for (id, day, div, vol) in rows {
            if id == "divine" {
                continue;
            }
            if let Some(&i) = idx.get(&day) {
                items.entry(id).or_insert_with(|| vec![None; days.len()])[i] = Some((div, vol));
            }
        }
        Ok(Series { days, items })
    }

    /// Equal-weight return from day i to day j of items liquid on day i.
    pub fn basket(&self, i: usize, j: usize) -> Option<f64> {
        let mut sum = 0.0;
        let mut n = 0;
        for s in self.items.values() {
            let (Some(Some((p0, Some(v)))), Some(Some((p1, _)))) = (s.get(i), s.get(j)) else { continue };
            if *v >= MIN_VOL && *p0 > 0.0 {
                sum += (p1 / p0 - 1.0).min(CLIP);
                n += 1;
            }
        }
        (n >= MIN_ITEMS).then_some(sum / n.max(1) as f64)
    }

    /// Net 14-day basket return for every league day.
    pub fn curve(&self) -> Vec<Option<f64>> {
        (0..self.days.len())
            .map(|i| if i + HOLD < self.days.len() { self.basket(i, i + HOLD).map(|r| r - COST) } else { None })
            .collect()
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct Vote {
    pub league: String,
    /// Median net 14-day basket return vs Divine around this league day, %.
    pub median: f64,
    /// Share of those start days where the basket lost to Divine.
    pub lost: f64,
    pub beat: bool,
}

pub fn vote(league: &str, curve: &[Option<f64>], d: usize) -> Option<Vote> {
    let lo = d.saturating_sub(WINDOW);
    let mut vals: Vec<f64> = (lo..=d + WINDOW).filter_map(|i| curve.get(i).copied().flatten()).collect();
    if vals.len() < 3 {
        return None;
    }
    vals.sort_by(f64::total_cmp);
    let n = vals.len();
    let median = if n % 2 == 1 { vals[n / 2] } else { (vals[n / 2 - 1] + vals[n / 2]) / 2.0 };
    Some(Vote {
        league: league.to_string(),
        median: (median * 1000.0).round() / 10.0,
        lost: vals.iter().filter(|v| **v < 0.0).count() as f64 / n as f64,
        beat: median > 0.0,
    })
}

/// Target share in items from a set of votes; no votes → 0 (hold Divine).
pub fn target(votes: &[Vote]) -> f64 {
    if votes.is_empty() {
        0.0
    } else {
        votes.iter().filter(|v| v.beat).count() as f64 / votes.len() as f64
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct Track {
    pub league: String,
    /// Following the rule (built from the other leagues), total vs holding Divine, %.
    pub follow: f64,
    pub follow_dd: f64,
    /// Always holding the liquid basket, for comparison.
    pub always: f64,
    pub always_dd: f64,
    pub days: usize,
    pub days_in: usize,
}

struct Past {
    league: String,
    series: Series,
    curve: Vec<Option<f64>>,
}

/// Everything the advice needs that only changes when history does.
pub struct Regime {
    past: Vec<Past>,
    /// UTC day the current league's history starts (league day 0).
    pub current_start: Option<i64>,
    pub track: Vec<Track>,
}

fn replay(s: &Series, mut exposure: impl FnMut(usize) -> f64) -> (f64, f64, usize) {
    let (mut eq, mut peak, mut mdd, mut prev, mut inside) = (1.0f64, 1.0f64, 0.0f64, 0.0f64, 0usize);
    for i in 0..s.days.len().saturating_sub(1) {
        let e = exposure(i);
        eq *= 1.0 - COST / 2.0 * (e - prev).abs();
        prev = e;
        eq *= 1.0 + e * s.basket(i, i + 1).unwrap_or(0.0);
        inside += (e > 0.0) as usize;
        peak = peak.max(eq);
        mdd = mdd.min(eq / peak - 1.0);
    }
    eq *= 1.0 - COST / 2.0 * prev;
    (eq - 1.0, mdd, inside)
}

fn r1(x: f64) -> f64 {
    (x * 1000.0).round() / 10.0
}

impl Regime {
    pub fn build(db: &Db, current: &str) -> Result<Regime> {
        let mut past = vec![];
        for league in db.daily_leagues()? {
            if league == current {
                continue;
            }
            let series = Series::load(db, &league, true)?;
            if series.days.len() > HOLD + WINDOW * 2 {
                let curve = series.curve();
                past.push(Past { league, series, curve });
            }
        }
        let mut track = vec![];
        for p in &past {
            let others: Vec<&Past> = past.iter().filter(|o| o.league != p.league).collect();
            if others.is_empty() {
                continue;
            }
            let (f, fdd, inside) = replay(&p.series, |i| {
                let votes: Vec<Vote> = others.iter().filter_map(|o| vote(&o.league, &o.curve, i)).collect();
                target(&votes)
            });
            let (a, add, _) = replay(&p.series, |_| 1.0);
            track.push(Track {
                league: p.league.clone(),
                follow: r1(f),
                follow_dd: r1(fdd),
                always: r1(a),
                always_dd: r1(add),
                days: p.series.days.len().saturating_sub(1),
                days_in: inside,
            });
        }
        Ok(Regime { past, current_start: db.daily_first_day(current)?, track })
    }

    pub fn league_day(&self, now: i64) -> Option<usize> {
        let start = self.current_start?;
        let today = now - now.rem_euclid(DAY);
        (today >= start).then_some(((today - start) / DAY) as usize)
    }

    pub fn votes(&self, d: usize) -> Vec<Vote> {
        self.past.iter().filter_map(|p| vote(&p.league, &p.curve, d)).collect()
    }

    /// Target for each of the next `n` league days (to show when the rule expects to switch).
    pub fn outlook(&self, d: usize, n: usize) -> Vec<(usize, f64)> {
        (d..d + n).map(|k| (k, target(&self.votes(k)))).collect()
    }

    pub fn past_leagues(&self) -> usize {
        self.past.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A league whose 10 liquid items all move by `daily(i)` per day.
    fn series(days: usize, daily: impl Fn(usize) -> f64) -> Series {
        let mut items = HashMap::new();
        for k in 0..10 {
            let mut p = 1.0;
            let v: Vec<_> = (0..days)
                .map(|i| {
                    if i > 0 {
                        p *= 1.0 + daily(i);
                    }
                    Some((p, Some(20_000.0)))
                })
                .collect();
            items.insert(format!("i{k}"), v);
        }
        Series { days: (0..days as i64).map(|d| d * DAY).collect(), items }
    }

    #[test]
    fn curve_votes_items_early_and_divine_late() {
        // +1%/day for 30 days, then −1%/day.
        let s = series(80, |i| if i <= 30 { 0.01 } else { -0.01 });
        let c = s.curve();
        assert!(c[0].unwrap() > 0.10, "14 × 1% minus 3% cost");
        assert!(c[40].unwrap() < 0.0);
        assert!(c[79].is_none(), "no 14 days left");
        assert!(vote("L", &c, 5).unwrap().beat);
        assert!(!vote("L", &c, 45).unwrap().beat);
        assert!(vote("L", &c, 78).is_none());
    }

    #[test]
    fn target_is_share_of_beating_leagues_and_zero_without_history() {
        let v = |beat| Vote { league: "x".into(), median: 0.0, lost: 0.0, beat };
        assert_eq!(target(&[]), 0.0);
        assert_eq!(target(&[v(true), v(false)]), 0.5);
        assert_eq!(target(&[v(true), v(true)]), 1.0);
    }

    #[test]
    fn small_moves_below_cost_do_not_count_as_beating_divine() {
        // +0.1%/day = +1.4% over 14 days, below the 3% round trip.
        let s = series(40, |_| 0.001);
        assert!(!vote("L", &s.curve(), 5).unwrap().beat);
    }

    #[test]
    fn thin_items_are_not_in_the_basket() {
        let mut s = series(30, |_| 0.01);
        for v in s.items.values_mut() {
            for x in v.iter_mut() {
                *x = x.map(|(p, _)| (p, Some(500.0)));
            }
        }
        assert!(s.basket(0, 1).is_none());
    }

    /// Runs only with REGIME_DB=<copy of portfolio.sqlite3>; prints what the app will show.
    #[test]
    fn real_regime() {
        let Some(p) = std::env::var_os("REGIME_DB") else { return };
        let db = Db::open(std::path::Path::new(&p)).unwrap();
        let r = Regime::build(&db, crate::model::DEFAULT_LEAGUE).unwrap();
        for t in &r.track {
            eprintln!("track {t:?}");
        }
        let d = r.league_day(crate::state::now() as i64);
        eprintln!("league day {d:?}, votes {:?}", d.map(|d| r.votes(d)));
        eprintln!("outlook {:?}", d.map(|d| r.outlook(d, 28)));
        assert_eq!(r.past_leagues(), 2);
    }

    #[test]
    fn replay_charges_costs_on_switches() {
        let s = series(10, |_| 0.0);
        let (r, dd, inside) = replay(&s, |i| if i < 5 { 1.0 } else { 0.0 });
        assert!((r - (-0.03)).abs() < 1e-3, "one round trip, flat market: {r}");
        assert!(dd < 0.0);
        assert_eq!(inside, 5);
    }
}
