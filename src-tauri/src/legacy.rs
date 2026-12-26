//! One-time import from the old Python tracker's data folder
//! (portfolio.json + history.json).

use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::model::{Config, Holding, Rule, DEFAULT_LEAGUE};

#[derive(Deserialize, Default)]
#[serde(default)]
struct OldCfg {
    league: Option<String>,
    refresh_minutes: Option<f64>,
    holdings: Vec<Holding>,
    rules: Vec<Rule>,
}

#[derive(Deserialize)]
struct OldEntry {
    t: f64,
    div: Option<f64>,
    chaos: Option<f64>,
    ex: Option<f64>,
    #[serde(default)]
    p: std::collections::HashMap<String, f64>,
}

#[derive(Serialize, Debug, Default)]
pub struct ImportReport {
    pub holdings: usize,
    pub rules: usize,
    pub snapshots: usize,
    pub item_prices: usize,
}

pub struct Parsed {
    pub cfg: Option<Config>,
    pub snapshots: Vec<(i64, f64, Option<f64>, Option<f64>)>,
    pub items: Vec<(String, i64, f64)>,
}

pub fn read(dir: &Path) -> Result<Parsed, String> {
    let pf = dir.join("portfolio.json");
    let hf = dir.join("history.json");
    if !pf.exists() && !hf.exists() {
        return Err(format!("no portfolio.json or history.json in {}", dir.display()));
    }
    let cfg = if pf.exists() {
        let txt = std::fs::read_to_string(&pf).map_err(|e| format!("portfolio.json: {e}"))?;
        let old: OldCfg = serde_json::from_str(&txt).map_err(|e| format!("portfolio.json: {e}"))?;
        Some(
            Config {
                league: old.league.unwrap_or_else(|| DEFAULT_LEAGUE.into()),
                refresh_minutes: old.refresh_minutes.unwrap_or(5.0),
                holdings: old.holdings,
                rules: old.rules,
            }
            .sanitized()?,
        )
    } else {
        None
    };
    let mut snapshots = vec![];
    let mut items = vec![];
    if hf.exists() {
        let txt = std::fs::read_to_string(&hf).map_err(|e| format!("history.json: {e}"))?;
        let entries: Vec<OldEntry> = serde_json::from_str(&txt).map_err(|e| format!("history.json: {e}"))?;
        for e in entries {
            let t = e.t.round() as i64;
            if let Some(d) = e.div.filter(|d| d.is_finite() && *d > 0.0) {
                snapshots.push((t, d, e.chaos, e.ex));
            }
            for (id, v) in e.p {
                if v.is_finite() && v > 0.0 {
                    items.push((id, t, v));
                }
            }
        }
    }
    Ok(Parsed { cfg, snapshots, items })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_old_tracker_files() {
        let dir = std::env::temp_dir().join(format!("p2p-legacy-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("portfolio.json"),
            r#"{"league":"X","refresh_minutes":5.0,"holdings":[{"id":"chaos","cat":"Currency","qty":10}],
               "rules":[{"id":"annul","op":"<","value":0.35,"action":"a"}],"baseline_div":3}"#,
        )
        .unwrap();
        std::fs::write(
            dir.join("history.json"),
            r#"[{"t":100,"div":5.5,"chaos":25,"ex":300,"p":{"chaos":0.04}},{"t":200,"div":6.0}]"#,
        )
        .unwrap();
        let p = read(&dir).unwrap();
        let cfg = p.cfg.unwrap();
        assert_eq!(cfg.league, "X");
        assert_eq!(cfg.holdings.len(), 1);
        assert_eq!(cfg.rules.len(), 1);
        assert_eq!(p.snapshots, vec![(100, 5.5, Some(25.0), Some(300.0)), (200, 6.0, None, None)]);
        assert_eq!(p.items, vec![("chaos".to_string(), 100, 0.04)]);
        std::fs::remove_dir_all(&dir).ok();
    }

    /// Smoke test against a real old data folder: `LEGACY_DIR=... cargo test real_legacy -- --nocapture`.
    #[test]
    fn real_legacy() {
        let Ok(dir) = std::env::var("LEGACY_DIR") else { return };
        let p = read(Path::new(&dir)).unwrap();
        let cfg = p.cfg.unwrap();
        println!(
            "league={} holdings={} rules={} snapshots={} item_prices={}",
            cfg.league, cfg.holdings.len(), cfg.rules.len(), p.snapshots.len(), p.items.len()
        );
        assert!(!cfg.holdings.is_empty());
    }
}
