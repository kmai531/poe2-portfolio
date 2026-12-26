//! poe.ninja PoE2 exchange client (public API, international realm).

use std::collections::HashMap;
use std::time::Duration;

use anyhow::{Context, Result};
use serde_json::Value;

use crate::model::{Price, Rates};

const API: &str = "https://poe.ninja/poe2/api/economy/exchange/current/overview";
const UA: &str = concat!("poe2-portfolio/", env!("CARGO_PKG_VERSION"));

pub const ALL_TYPES: &[&str] = &[
    "Currency", "Ritual", "Fragments", "Runes", "Abyss", "Expedition",
    "LineageSupportGems", "Essences", "SoulCores", "Delirium", "Breach",
    "Idols", "Forgemarks", "Verisium", "UncutGems",
];

pub struct TypePage {
    pub prices: HashMap<String, Price>,
    pub rates: Rates,
    pub primary: String,
}

pub fn client() -> reqwest::Client {
    reqwest::Client::builder()
        .user_agent(UA)
        .timeout(Duration::from_secs(25))
        .build()
        .expect("http client")
}

pub async fn fetch_type(http: &reqwest::Client, league: &str, typ: &str) -> Result<TypePage> {
    let body: Value = http
        .get(API)
        .query(&[("league", league), ("type", typ)])
        .header("Accept", "application/json")
        .send()
        .await
        .with_context(|| format!("{typ}: request failed"))?
        .error_for_status()
        .with_context(|| format!("{typ}: bad status"))?
        .json()
        .await
        .with_context(|| format!("{typ}: bad JSON"))?;
    Ok(parse_page(&body, typ))
}

fn num(v: &Value) -> Option<f64> {
    v.as_f64().filter(|x| x.is_finite())
}

/// Turn one overview response into prices. Pure, so it can be unit-tested.
pub fn parse_page(body: &Value, typ: &str) -> TypePage {
    let core = body.get("core").cloned().unwrap_or(Value::Null);
    let mut meta: HashMap<String, Value> = HashMap::new();
    for list in [core.get("items"), body.get("items")].into_iter().flatten() {
        for it in list.as_array().into_iter().flatten() {
            if let Some(id) = it.get("id").and_then(Value::as_str) {
                meta.insert(id.to_string(), it.clone());
            }
        }
    }
    let img = |id: &str| -> Option<String> {
        meta.get(id)
            .and_then(|m| m.get("image"))
            .and_then(Value::as_str)
            .filter(|u| u.starts_with("https://"))
            .map(str::to_string)
    };
    let details = |id: &str| -> Option<String> {
        meta.get(id).and_then(|m| m.get("detailsId")).and_then(Value::as_str).map(str::to_string)
    };
    let name = |id: &str| -> String {
        meta.get(id)
            .and_then(|m| m.get("name"))
            .and_then(Value::as_str)
            .unwrap_or(id)
            .to_string()
    };

    let mut prices = HashMap::new();
    for ln in body.get("lines").and_then(Value::as_array).into_iter().flatten() {
        let (Some(id), Some(div)) = (
            ln.get("id").and_then(Value::as_str),
            ln.get("primaryValue").and_then(num),
        ) else {
            continue;
        };
        let spark = ln.get("sparkline");
        prices.insert(
            id.to_string(),
            Price {
                id: id.to_string(),
                name: name(id),
                cat: typ.to_string(),
                div,
                chg7: spark.and_then(|s| s.get("totalChange")).and_then(num),
                vol: ln.get("volumePrimaryValue").and_then(num),
                img: img(id),
                spark: spark
                    .and_then(|s| s.get("data"))
                    .and_then(Value::as_array)
                    .map(|a| a.iter().filter_map(num).collect())
                    .unwrap_or_default(),
                details: details(id),
                pair: ln.get("maxVolumeCurrency").and_then(Value::as_str).map(str::to_string),
            },
        );
    }

    let rates_v = core.get("rates");
    let rate = |k: &str| rates_v.and_then(|r| r.get(k)).and_then(num).filter(|x| *x > 0.0);
    let rates = Rates { chaos: rate("chaos"), exalted: rate("exalted") };
    let primary = core
        .get("primary")
        .and_then(Value::as_str)
        .unwrap_or("divine")
        .to_string();

    if typ == "Currency" {
        let mut add = |id: &str, nm: &str, div: f64| {
            prices.entry(id.to_string()).or_insert_with(|| Price {
                id: id.into(),
                name: nm.into(),
                cat: typ.into(),
                div,
                chg7: None,
                vol: None,
                img: img(id),
                spark: vec![],
                details: details(id),
                pair: None,
            });
        };
        add("divine", "Divine Orb", 1.0);
        if let Some(c) = rates.chaos {
            add("chaos", "Chaos Orb", 1.0 / c);
        }
        if let Some(e) = rates.exalted {
            add("exalted", "Exalted Orb", 1.0 / e);
        }
    }
    TypePage { prices, rates, primary }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn parses_lines_and_fills_base_currencies() {
        let body = json!({
            "core": {"items": [{"id": "chaos", "name": "Chaos Orb", "image": "https://x/c.png"}],
                     "rates": {"chaos": 25.0, "exalted": 350.0}, "primary": "divine"},
            "items": [{"id": "annul", "name": "Orb of Annulment", "image": "http://insecure"}],
            "lines": [
                {"id": "annul", "primaryValue": 0.4, "volumePrimaryValue": 900.0,
                 "sparkline": {"totalChange": -3.0, "data": [1.0, 2.0, null, -3.0]}},
                {"id": "broken"}
            ]
        });
        let p = parse_page(&body, "Currency");
        let a = &p.prices["annul"];
        assert_eq!(a.name, "Orb of Annulment");
        assert_eq!(a.img, None, "non-https images are dropped");
        assert_eq!(a.spark, vec![1.0, 2.0, -3.0]);
        assert!(!p.prices.contains_key("broken"));
        assert_eq!(p.prices["divine"].div, 1.0);
        assert!((p.prices["chaos"].div - 0.04).abs() < 1e-12);
        assert_eq!(p.prices["chaos"].img.as_deref(), Some("https://x/c.png"));
        assert_eq!(p.prices["chaos"].vol, None, "derived prices have no volume, not 0");
    }
}
