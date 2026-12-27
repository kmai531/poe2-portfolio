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

/// One priced item, from GGG's exchange history (see exchange.rs). `div` is the price in
/// Divine Orbs; changes are in percent; anything not measured is `None`.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct Price {
    pub id: String,
    pub name: String,
    pub cat: String,
    pub div: f64,
    /// Last 24 h vs the 24 h before, and vs the same 24 h a week earlier.
    pub ch24: Option<f64>,
    pub ch7: Option<f64>,
    /// Divine value traded in the last 24 h, across all of the item's pairs.
    pub vol: Option<f64>,
    /// That volume against the 24 h before, in percent.
    pub vol_ch: Option<f64>,
    /// Hours with trades in the last 24 h, and the newest such hour (start, unix seconds).
    pub hours: u32,
    pub last_trade: i64,
    /// Order book, each a 24 h mean, and its change against the 24 h before (percent):
    /// units of the item listed for sale, and Divine value listed to buy it.
    pub supply: Option<f64>,
    pub supply_ch: Option<f64>,
    pub demand: Option<f64>,
    pub demand_ch: Option<f64>,
    pub range: Option<f64>,
    pub img: Option<String>,
    /// Daily price for the last 7 days, oldest first.
    pub spark: Vec<Option<f64>>,
}

/// Chaos and Exalted per Divine.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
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
