//! "Market movers": a cost- and risk-adjusted trend estimate per item. Informational only.
//!
//! This was the Phase 1 recommendation. Backtested on past leagues (research/backtest.py) it had
//! no reliable edge, so the app's advice now comes from `regime` + `advice`; this ranking is kept
//! as a market overview. Every number here is an unvalidated assumption.
//!
//! For each liquid item, from poe.ninja's 7-day sparkline (daily returns r₁..r₇, vs Divine):
//!
//! ```text
//! m   = mean of daily returns, each winsorised at ±15%      (robust to one-day spikes)
//! σ   = stdev of daily returns, floored at 2%               (daily risk)
//! μ   = m × τ² / (τ² + σ²/n)                                (shrunk expected daily return)
//! c   = 1% + 50% / √(daily volume in Divine)                 (estimated round-trip cost)
//! net = μ × H − c                                           (expected gain over H days)
//! score = net / (σ × √H)                                    (risk-adjusted, Sharpe-like)
//! ```
//!
//! The shrinkage is a normal–normal Bayesian posterior mean with prior μ ~ N(0, τ²): with only
//! n ≈ 7 noisy returns, a volatile item's recent trend is mostly noise and gets pulled toward
//! zero, while a steady item keeps more of it. Holding Divine has net = 0, so only items with
//! net > 0 are worth swapping into; most days there may be none.

use std::collections::HashMap;

use serde::Serialize;

use crate::model::Price;

/// Minimum daily traded volume (in Divine) to consider an item at all.
const MIN_VOL: f64 = 500.0;
/// Ignore very cheap items (hundreds of units per Divine).
const MIN_PRICE: f64 = 0.005;
/// Winsorise daily returns for the mean.
const CAP: f64 = 0.15;
/// Prior stdev of an item's true expected daily return vs Divine (1%/day).
const TAU: f64 = 0.01;
/// Floor for daily volatility, so near-flat series do not look riskless.
const SIGMA_FLOOR: f64 = 0.02;
/// Holding horizon in days (swap at logoff, swap back within a few days).
pub const HORIZON: f64 = 3.0;
/// Round-trip cost model: fixed spread + impact that shrinks with liquidity.
const COST_BASE: f64 = 0.01;
const COST_IMPACT: f64 = 0.5;

/// Machine-readable flag; the UI translates it.
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(tag = "k", rename_all = "snake_case")]
pub enum Flag {
    Pumped { chg7: f64 },
    Volatile,
    FellYesterday,
    Spike,
}

/// Percentages in this struct are in % (0.8 means 0.8%).
#[derive(Debug, Clone, Serialize)]
pub struct Rec {
    pub id: String,
    pub name: String,
    pub cat: String,
    pub div: f64,
    pub img: Option<String>,
    /// Risk-adjusted score: expected net gain over the horizon ÷ horizon risk.
    pub score: f64,
    /// Expected gain over the horizon after costs, %.
    pub exp_net: f64,
    /// Shrunk expected daily return, %.
    pub mu: f64,
    /// Daily volatility, %.
    pub sigma: f64,
    /// Estimated round-trip cost, %.
    pub cost: f64,
    /// Number of daily returns the estimate is based on.
    pub n: u32,
    pub trend: f64,
    pub d1: f64,
    pub chg7: Option<f64>,
    pub up: u32,
    pub vol: f64,
    pub flags: Vec<Flag>,
}

fn r2(x: f64) -> f64 {
    (x * 100.0).round() / 100.0
}

pub fn cost(vol: f64) -> f64 {
    COST_BASE + COST_IMPACT / vol.max(1.0).sqrt()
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
    let rets: Vec<f64> = lv.windows(2).map(|w| w[1] / w[0] - 1.0).collect();
    let n = rets.len() as f64;
    let m = rets.iter().map(|r| r.clamp(-CAP, CAP)).sum::<f64>() / n;
    let mean = rets.iter().sum::<f64>() / n;
    let sd = (rets.iter().map(|r| (r - mean).powi(2)).sum::<f64>() / (n - 1.0)).sqrt();
    let sigma = sd.max(SIGMA_FLOOR);
    let mu = m * TAU * TAU / (TAU * TAU + sigma * sigma / n);
    let c = cost(vol);
    let net = mu * HORIZON - c;
    let s = net / (sigma * HORIZON.sqrt());

    let last = *rets.last()?;
    let chg7 = *p.spark.last()?;
    let mut flags = vec![];
    if chg7 > 100.0 {
        flags.push(Flag::Pumped { chg7: chg7.round() });
    }
    if sd > 0.15 {
        flags.push(Flag::Volatile);
    }
    if last < -0.05 {
        flags.push(Flag::FellYesterday);
    }
    if rets.iter().cloned().fold(f64::MIN, f64::max) > 0.40 {
        flags.push(Flag::Spike);
    }
    Some(Rec {
        id: p.id.clone(),
        name: p.name.clone(),
        cat: p.cat.clone(),
        div: p.div,
        img: p.img.clone(),
        score: r2(s),
        exp_net: r2(net * 100.0),
        mu: r2(mu * 100.0),
        sigma: r2(sigma * 100.0),
        cost: r2(c * 100.0),
        n: rets.len() as u32,
        trend: r2(rets[rets.len() - 3..].iter().sum::<f64>() / 3.0 * 100.0),
        d1: r2(last * 100.0),
        chg7: p.chg7,
        up: rets.iter().filter(|r| **r > 0.0).count() as u32,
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
        Price { id: id.into(), name: id.into(), cat: "Currency".into(), div: 1.0, chg7: spark.last().copied(), vol, img: None, spark, details: None, pair: None }
    }
    /// Cumulative sparkline from constant daily returns (in %).
    fn steady(daily: f64) -> Vec<f64> {
        (1..=7).map(|k| ((1.0 + daily / 100.0f64).powi(k) - 1.0) * 100.0).collect()
    }

    #[test]
    fn steady_liquid_riser_has_positive_net_after_costs() {
        let r = score(&price("up", steady(2.0), Some(50_000.0))).unwrap();
        assert!(r.exp_net > 0.0, "{r:?}");
        assert!(r.score > 0.0);
        assert_eq!(r.up, 7);
        assert_eq!(r.n, 7);
    }

    #[test]
    fn noisy_trend_is_shrunk_below_costs() {
        // Same average climb but swinging ±20% a day: mostly noise, so no edge after costs.
        let mut lv = 1.0;
        let spark: Vec<f64> = [0.22, -0.18, 0.24, -0.16, 0.22, -0.15, 0.2]
            .iter()
            .map(|r| { lv *= 1.0 + r; (lv - 1.0) * 100.0 })
            .collect();
        let r = score(&price("noisy", spark, Some(50_000.0))).unwrap();
        assert!(r.exp_net < 0.0, "{r:?}");
        assert!(r.flags.contains(&Flag::Volatile));
    }

    #[test]
    fn faller_is_negative_and_flagged() {
        let mut s = steady(-2.0);
        s[6] = -20.0;
        let r = score(&price("down", s, Some(5000.0))).unwrap();
        assert!(r.score < 0.0);
        assert!(r.flags.contains(&Flag::FellYesterday));
    }

    #[test]
    fn skips_illiquid_unknown_volume_and_divine() {
        assert!(score(&price("thin", steady(1.0), Some(100.0))).is_none());
        assert!(score(&price("novol", steady(1.0), None)).is_none());
        assert!(score(&price("divine", steady(1.0), Some(1e6))).is_none());
        assert!(score(&price("short", vec![1.0; 3], Some(1e6))).is_none());
    }

    #[test]
    fn costs_fall_with_liquidity() {
        assert!(cost(500.0) > cost(50_000.0));
        assert!((cost(10_000.0) - 0.015).abs() < 1e-12);
    }

}
