//! Shared data types. Missing market data stays `None` (shown as a gap), never 0.

use serde::{Deserialize, Serialize};

pub const DEFAULT_LEAGUE: &str = "Conquerors of Wraeclast";
/// Rule target that watches the Chaos-per-Divine rate instead of an item price.
pub const CHAOS_PER_DIV: &str = "@chaos_per_div";

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Holding {
    pub id: String,
    #[serde(default)]
    pub cat: String,
    pub qty: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Rule {
    pub id: String,
    pub op: String,
    pub value: f64,
    #[serde(default)]
    pub action: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Config {
    pub league: String,
    pub refresh_minutes: f64,
    pub holdings: Vec<Holding>,
    pub rules: Vec<Rule>,
}

impl Default for Config {
    fn default() -> Self {
        let r = |id: &str, op: &str, value: f64, action: &str| Rule {
            id: id.into(),
            op: op.into(),
            value,
            action: action.into(),
        };
        Config {
            league: DEFAULT_LEAGUE.into(),
            refresh_minutes: 5.0,
            holdings: vec![],
            rules: vec![
                r(CHAOS_PER_DIV, ">", 28.0, "混沌石在贬值：换一部分回神圣石"),
            ],
        }
    }
}

/// One priced item from poe.ninja. `div` is the price in Divine Orbs.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Price {
    pub id: String,
    pub name: String,
    pub cat: String,
    pub div: f64,
    pub chg7: Option<f64>,
    pub vol: Option<f64>,
    pub img: Option<String>,
    #[serde(default)]
    pub spark: Vec<f64>,
    /// poe.ninja's id for the item's details page (needed for its price history).
    #[serde(default)]
    pub details: Option<String>,
    /// The trading pair poe.ninja prices the item through (its most-traded currency).
    #[serde(default)]
    pub pair: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Rates {
    pub chaos: Option<f64>,
    pub exalted: Option<f64>,
}

impl Config {
    /// Validate and clamp a config coming from the UI (mirrors the old tracker's clean_cfg).
    pub fn sanitized(mut self) -> Result<Config, String> {
        self.league = self.league.trim().chars().take(80).collect();
        if self.league.is_empty() {
            self.league = DEFAULT_LEAGUE.into();
        }
        if !self.refresh_minutes.is_finite() {
            return Err("refresh_minutes must be a number".into());
        }
        self.refresh_minutes = self.refresh_minutes.clamp(1.0, 120.0);
        let mut seen = std::collections::HashSet::new();
        self.holdings = self
            .holdings
            .into_iter()
            .take(200)
            .filter_map(|h| {
                let id: String = h.id.chars().take(120).collect();
                if id.is_empty() || !seen.insert(id.clone()) {
                    return None;
                }
                let qty = if h.qty.is_finite() { h.qty.max(0.0) } else { 0.0 };
                Some(Holding { id, cat: h.cat.chars().take(40).collect(), qty })
            })
            .collect();
        self.rules = self
            .rules
            .into_iter()
            .take(100)
            .filter(|r| (r.op == "<" || r.op == ">") && !r.id.is_empty() && r.value.is_finite())
            .map(|r| Rule {
                id: r.id.chars().take(120).collect(),
                op: r.op,
                value: r.value,
                action: r.action.chars().take(120).collect(),
            })
            .collect();
        Ok(self)
    }
}
