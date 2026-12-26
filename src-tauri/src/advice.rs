//! Tonight's advice: compare the portfolio's split (items vs Divine) with the regime target and
//! say what, if anything, to swap. Built for "preserve value, check once a night":
//!
//! - Within ±15 points of the target: do nothing (every swap costs 3–9% round trip).
//! - Below target: swap Divine into a basket of the most liquid items (equal weight, at most
//!   25% each and 50% per category), never more Divine than you hold.
//! - Above target: convert holdings back to Divine, cheapest-to-sell first. Never plan to sell
//!   more than 10% of an item's daily volume in one night; thin items are flagged early.

use std::collections::HashMap;

use serde::Serialize;

use crate::model::{Config, Price};
use crate::regime::{self, Regime, Track, Vote};

/// Do nothing while the split is this close to the target.
pub const BAND: f64 = 0.15;
const BASKET_MAX: usize = 8;
const CAP_ITEM: f64 = 0.25;
const CAP_CAT: f64 = 0.50;
/// Share of an item's daily volume one night of selling may take.
const NIGHT_SHARE: f64 = 0.10;
/// Below this daily volume an item is "hard to sell".
const THIN: f64 = 2_000.0;

#[derive(Debug, Clone, Serialize)]
pub struct BuyLine {
    pub id: String,
    pub name: String,
    pub cat: String,
    pub img: Option<String>,
    pub units: u64,
    pub spend: f64,
    pub vol: f64,
}

#[derive(Debug, Clone, Serialize)]
pub struct SellLine {
    pub id: String,
    pub name: String,
    pub img: Option<String>,
    pub qty: f64,
    pub value: f64,
    /// Estimated round-trip cost tier for this item, %.
    pub cost: f64,
    pub vol: Option<f64>,
    /// Nights needed to sell this without exceeding 10% of daily volume (None: unknown volume).
    pub nights: Option<u32>,
    pub hard: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(tag = "k", rename_all = "snake_case")]
pub enum Action {
    /// Close enough to the target.
    Hold,
    Buy { amount: f64, lines: Vec<BuyLine> },
    Sell { amount: f64, lines: Vec<SellLine> },
    /// Should buy, but there is no Divine in the holdings to swap.
    NoDivine,
    /// Some holdings have no price, so the split can't be computed.
    Unpriced,
}

#[derive(Debug, Clone, Serialize)]
pub struct Advice {
    /// Days since the current league's first day of history (None: no history yet).
    pub league_day: Option<usize>,
    /// Target share of the portfolio in items (0..1).
    pub target: f64,
    pub votes: Vec<Vote>,
    pub past_leagues: usize,
    /// Current share in items, and the total, in Divine.
    pub current: Option<f64>,
    pub total: Option<f64>,
    pub divine: f64,
    pub action: Action,
    /// Target for the next 28 league days.
    pub outlook: Vec<(usize, f64)>,
    pub track: Vec<Track>,
    /// Liquid basket for "if you swap Divine into items", independent of the holdings.
    pub basket: Vec<BuyLine>,
}

fn cost_of(vol: Option<f64>) -> f64 {
    match vol {
        Some(v) if v >= regime::MIN_VOL => 3.0,
        Some(v) if v >= THIN => 6.0,
        _ => 10.0,
    }
}

/// The most liquid items, for an amount of Divine.
pub fn basket(prices: &HashMap<String, Price>, amount: f64) -> Vec<BuyLine> {
    let mut liquid: Vec<&Price> = prices
        .values()
        .filter(|p| p.id != "divine" && p.div > 0.0 && p.vol.is_some_and(|v| v >= regime::MIN_VOL))
        .collect();
    liquid.sort_by(|a, b| b.vol.unwrap_or(0.0).total_cmp(&a.vol.unwrap_or(0.0)).then_with(|| a.id.cmp(&b.id)));
    let max_per_cat = ((CAP_CAT * BASKET_MAX as f64) as usize).max(1);
    let mut per_cat: HashMap<&str, usize> = HashMap::new();
    let mut picked: Vec<&Price> = vec![];
    for p in liquid {
        let n = per_cat.entry(p.cat.as_str()).or_default();
        if *n < max_per_cat {
            *n += 1;
            picked.push(p);
        }
        if picked.len() == BASKET_MAX {
            break;
        }
    }
    if picked.is_empty() {
        return vec![];
    }
    let w = (1.0 / picked.len() as f64).min(CAP_ITEM);
    picked
        .into_iter()
        .map(|p| {
            let units = (amount * w / p.div).floor().max(0.0);
            BuyLine {
                id: p.id.clone(),
                name: p.name.clone(),
                cat: p.cat.clone(),
                img: p.img.clone(),
                units: units as u64,
                spend: (units * p.div * 100.0).round() / 100.0,
                vol: p.vol.unwrap_or(0.0).round(),
            }
        })
        .collect()
}

pub fn advise(cfg: &Config, prices: &HashMap<String, Price>, reg: Option<&Regime>, now: i64) -> Advice {
    let league_day = reg.and_then(|r| r.league_day(now));
    let votes = match (reg, league_day) {
        (Some(r), Some(d)) => r.votes(d),
        _ => vec![],
    };
    let target = regime::target(&votes);
    let outlook = match (reg, league_day) {
        (Some(r), Some(d)) => r.outlook(d, 28),
        _ => vec![],
    };

    let divine: f64 = cfg.holdings.iter().filter(|h| h.id == "divine").map(|h| h.qty).sum();
    let valued: Option<Vec<(&crate::model::Holding, &Price)>> =
        cfg.holdings.iter().filter(|h| h.qty > 0.0).map(|h| prices.get(&h.id).map(|p| (h, p))).collect();
    let (current, total, action) = match valued {
        None => (None, None, Action::Unpriced),
        Some(v) if v.is_empty() => (None, None, Action::Hold),
        Some(v) => {
            let total: f64 = v.iter().map(|(h, p)| h.qty * p.div).sum();
            let items: f64 = total - divine;
            let cur = if total > 0.0 { items / total } else { 0.0 };
            let gap = target - cur;
            let action = if gap.abs() <= BAND {
                Action::Hold
            } else if gap > 0.0 {
                let amount = (gap * total).min(divine);
                if amount < 1.0 {
                    Action::NoDivine
                } else {
                    Action::Buy { amount: (amount * 10.0).round() / 10.0, lines: basket(prices, amount) }
                }
            } else {
                Action::Sell { amount: (-gap * total * 10.0).round() / 10.0, lines: sell_list(&v, -gap * total) }
            };
            (Some(cur), Some(total), action)
        }
    };
    Advice {
        league_day,
        target,
        votes,
        past_leagues: reg.map_or(0, |r| r.past_leagues()),
        current,
        total,
        divine,
        action,
        outlook,
        track: reg.map(|r| r.track.clone()).unwrap_or_default(),
        basket: basket(prices, 100.0),
    }
}

/// Holdings to convert to Divine, cheapest-to-sell first, until `amount` Divine is reached.
fn sell_list(v: &[(&crate::model::Holding, &Price)], amount: f64) -> Vec<SellLine> {
    let mut hs: Vec<_> = v.iter().filter(|(h, _)| h.id != "divine").collect();
    hs.sort_by(|a, b| {
        cost_of(a.1.vol)
            .total_cmp(&cost_of(b.1.vol))
            .then_with(|| (b.0.qty * b.1.div).total_cmp(&(a.0.qty * a.1.div)))
    });
    let mut left = amount;
    let mut out = vec![];
    for (h, p) in hs {
        if left <= 0.0 {
            break;
        }
        let value = h.qty * p.div;
        let take = value.min(left);
        // Whole units, at least one.
        let qty = (take / p.div).ceil().min(h.qty).max(1.0);
        let val = qty * p.div;
        left -= val;
        out.push(SellLine {
            id: p.id.clone(),
            name: p.name.clone(),
            img: p.img.clone(),
            qty,
            value: (val * 100.0).round() / 100.0,
            cost: cost_of(p.vol),
            vol: p.vol,
            nights: p.vol.filter(|v| *v > 0.0).map(|v| (val / (NIGHT_SHARE * v)).ceil().max(1.0) as u32),
            hard: p.vol.is_none_or(|v| v < THIN),
        });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Holding;

    fn price(id: &str, cat: &str, div: f64, vol: Option<f64>) -> Price {
        Price { id: id.into(), name: id.into(), cat: cat.into(), div, chg7: None, vol, img: None, spark: vec![], details: None, pair: None }
    }
    fn cfg(h: &[(&str, f64)]) -> Config {
        Config { holdings: h.iter().map(|(id, qty)| Holding { id: (*id).into(), cat: String::new(), qty: *qty }).collect(), ..Config::default() }
    }
    fn prices() -> HashMap<String, Price> {
        let mut m = HashMap::new();
        for p in [
            price("divine", "Currency", 1.0, None),
            price("a", "Currency", 2.0, Some(50_000.0)),
            price("b", "Currency", 1.0, Some(40_000.0)),
            price("c", "Currency", 1.0, Some(30_000.0)),
            price("d", "Currency", 1.0, Some(20_000.0)),
            price("e", "Currency", 1.0, Some(15_000.0)),
            price("f", "Ritual", 1.0, Some(12_000.0)),
            price("thin", "Runes", 5.0, Some(100.0)),
            price("nov", "Runes", 5.0, None),
        ] {
            m.insert(p.id.clone(), p);
        }
        m
    }

    #[test]
    fn basket_is_liquid_capped_and_diversified() {
        let b = basket(&prices(), 100.0);
        assert!(b.iter().all(|l| l.vol >= regime::MIN_VOL));
        assert!(!b.iter().any(|l| l.id == "thin" || l.id == "divine"));
        let cur = b.iter().filter(|l| l.cat == "Currency").count();
        assert!(cur <= 4, "category cap: {cur}");
        assert!(b.iter().all(|l| l.spend <= 25.0 + 1e-9), "item cap");
    }

    #[test]
    fn no_regime_means_hold_divine_and_sell_items() {
        let a = advise(&cfg(&[("divine", 50.0), ("a", 10.0), ("thin", 6.0)]), &prices(), None, 0);
        assert_eq!(a.target, 0.0);
        // 20 + 30 = 50 Div in items out of 100: sell 50 Div.
        assert!((a.current.unwrap() - 0.5).abs() < 1e-9);
        let Action::Sell { amount, lines } = a.action else { panic!("expected sell") };
        assert!((amount - 50.0).abs() < 1e-9);
        assert_eq!(lines[0].id, "a", "most liquid first");
        assert!(!lines[0].hard);
        let thin = lines.iter().find(|l| l.id == "thin").unwrap();
        assert!(thin.hard);
        assert!(thin.nights.unwrap() > 1, "30 Div at 10% of 100/day takes 3 nights");
    }

    #[test]
    fn within_band_does_nothing_and_unpriced_is_explicit() {
        let a = advise(&cfg(&[("divine", 95.0), ("b", 5.0)]), &prices(), None, 0);
        assert!(matches!(a.action, Action::Hold), "5% items vs 0% target is inside the band");
        let u = advise(&cfg(&[("divine", 10.0), ("unknown", 1.0)]), &prices(), None, 0);
        assert!(matches!(u.action, Action::Unpriced));
        assert!(u.current.is_none());
    }
}
