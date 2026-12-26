//! "What to swap Divine into": scores items by poe.ninja's 7-day sparkline.
//!
//! sparkline.data holds 7 points: cumulative % change vs 7 days ago. After turning that into
//! daily returns r (each capped at ±15% for the trend terms):
//!
//! ```text
//!   3-day trend × 0.8 + 7-day median × 0.4      trending up, not on one day
//!   + (share of up days − 0.5) × 4               steady
//!   − stdev of daily returns × 0.3               choppy prices lose points
//!   + log10(daily volume / 500), at most +2.5    easy to sell back
//!   − 0.05 × (7-day change above 100%)           already pumped
//!   − 0.2 × (yesterday's drop beyond 5%)         starting to fall
//! ```
//!
//! Holding Divine itself scores 0, so only a score above 0 beats it.

use std::collections::HashMap;

use serde::Serialize;

use crate::model::Price;

const MIN_VOL: f64 = 500.0;
const MIN_PRICE: f64 = 0.005;
const CAP: f64 = 15.0;

/// Machine-readable flag; the UI translates it.
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(tag = "k", rename_all = "snake_case")]
pub enum Flag {
    Pumped { chg7: f64 },
    Volatile,
    FellYesterday,
    Spike,
}

#[derive(Debug, Clone, Serialize)]
pub struct Rec {
    pub id: String,
    pub name: String,
    pub cat: String,
    pub div: f64,
    pub img: Option<String>,
    pub score: f64,
    pub trend: f64,
    pub d1: f64,
    pub chg7: Option<f64>,
    pub up: u32,
    pub days: u32,
    pub volat: f64,
    pub vol: f64,
    pub flags: Vec<Flag>,
}

fn r2(x: f64) -> f64 {
    (x * 100.0).round() / 100.0
}

pub fn score(p: &Price) -> Option<Rec> {
    let vol = p.vol?;
    if p.id == "divine" || p.spark.len() < 7 || vol < MIN_VOL || p.div < MIN_PRICE {
        return None;
    }
    let lv: Vec<f64> = std::iter::once(1.0).chain(p.spark.iter().map(|x| 1.0 + x / 100.0)).collect();
    if lv.iter().any(|v| *v <= 0.0) {
        return None;
    }
    let rets: Vec<f64> = lv.windows(2).map(|w| (w[1] / w[0] - 1.0) * 100.0).collect();
    let n = rets.len() as f64;
    let capped: Vec<f64> = rets.iter().map(|r| r.clamp(-CAP, CAP)).collect();
    let trend = capped[capped.len() - 3..].iter().sum::<f64>() / 3.0;
    let mut sorted = capped.clone();
    sorted.sort_by(|a, b| a.total_cmp(b));
    let med = sorted[sorted.len() / 2];
    let mean = rets.iter().sum::<f64>() / n;
    let volat = (rets.iter().map(|r| (r - mean).powi(2)).sum::<f64>() / n).sqrt();
    let up_days = rets.iter().filter(|r| **r > 0.0).count();
    let up = up_days as f64 / n;
    let liq = (vol / MIN_VOL).log10().min(2.5);
    let chg7 = *p.spark.last()?;
    let last = *rets.last()?;
    let pumped = (chg7 - 100.0).max(0.0);
    let falling = (-last - 5.0).max(0.0);
    let s = trend * 0.8 + med * 0.4 + (up - 0.5) * 4.0 - volat * 0.3 + liq - pumped * 0.05 - falling * 0.2;

    let mut flags = vec![];
    if pumped > 0.0 {
        flags.push(Flag::Pumped { chg7: chg7.round() });
    }
    if volat > 15.0 {
        flags.push(Flag::Volatile);
    }
    if last < -5.0 {
        flags.push(Flag::FellYesterday);
    }
    if rets.iter().cloned().fold(f64::MIN, f64::max) > 40.0 {
        flags.push(Flag::Spike);
    }
    Some(Rec {
        id: p.id.clone(),
        name: p.name.clone(),
        cat: p.cat.clone(),
        div: p.div,
        img: p.img.clone(),
        score: r2(s),
        trend: r2(rets[rets.len() - 3..].iter().sum::<f64>() / 3.0),
        d1: r2(last),
        chg7: p.chg7,
        up: up_days as u32,
        days: rets.len() as u32,
        volat: r2(volat),
        vol: (vol * 10.0).round() / 10.0,
        flags,
    })
}

pub fn recommend(prices: &HashMap<String, Price>, limit: usize) -> Vec<Rec> {
    let mut out: Vec<Rec> = prices.values().filter_map(score).collect();
    out.sort_by(|a, b| b.score.total_cmp(&a.score).then_with(|| a.id.cmp(&b.id)));
    out.truncate(limit);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn price(id: &str, spark: Vec<f64>, vol: Option<f64>) -> Price {
        Price {
            id: id.into(),
            name: id.into(),
            cat: "Currency".into(),
            div: 1.0,
            chg7: spark.last().copied(),
            vol,
            img: None,
            spark,
        }
    }

    #[test]
    fn steady_riser_beats_divine_and_faller_does_not() {
        let up = score(&price("up", vec![2.0, 4.0, 6.0, 8.0, 10.0, 12.0, 14.0], Some(5000.0))).unwrap();
        assert!(up.score > 0.0);
        assert_eq!(up.up, 7);
        assert!(up.flags.is_empty());
        let down = score(&price("down", vec![-2.0, -4.0, -6.0, -8.0, -10.0, -12.0, -20.0], Some(5000.0))).unwrap();
        assert!(down.score < 0.0);
        assert!(down.flags.contains(&Flag::FellYesterday));
    }

    #[test]
    fn skips_illiquid_unknown_volume_and_divine() {
        assert!(score(&price("thin", vec![1.0; 7], Some(100.0))).is_none());
        assert!(score(&price("novol", vec![1.0; 7], None)).is_none());
        assert!(score(&price("divine", vec![1.0; 7], Some(1e6))).is_none());
        assert!(score(&price("short", vec![1.0; 3], Some(1e6))).is_none());
    }

    #[test]
    fn flags_pumps() {
        let r = score(&price("pump", vec![10.0, 30.0, 60.0, 90.0, 120.0, 150.0, 160.0], Some(5000.0))).unwrap();
        assert!(r.flags.contains(&Flag::Pumped { chg7: 160.0 }));
    }
}
