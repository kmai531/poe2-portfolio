//! Names, categories and icons of exchange items, bundled at build time (assets/items.json, made
//! by tools/build_items.py). Exchange ids map to the app's own ids, which are poe.ninja's where it
//! lists the item, so holdings saved by earlier versions keep working.

use std::collections::HashMap;
use std::sync::OnceLock;

static ITEMS_JSON: &str = include_str!("../assets/items.json");

#[derive(Debug, Clone, PartialEq)]
pub struct Item {
    pub id: String,
    pub cat: String,
    pub name: String,
    pub img: Option<String>,
}

fn table() -> &'static HashMap<String, Item> {
    static T: OnceLock<HashMap<String, Item>> = OnceLock::new();
    T.get_or_init(|| {
        let raw: HashMap<String, (String, String, String, Option<String>)> =
            serde_json::from_str(ITEMS_JSON).expect("assets/items.json is valid");
        raw.into_iter()
            .map(|(k, (id, cat, name, img))| {
                let img = img.filter(|u| u.starts_with("https://"));
                (k, Item { id, cat, name, img })
            })
            .collect()
    })
}

/// The app's view of an exchange item. Items newer than the bundled table keep their exchange id
/// and get a readable name from it until the next release updates the table.
pub fn lookup(exchange_id: &str) -> Item {
    table().get(exchange_id).cloned().unwrap_or_else(|| Item {
        id: exchange_id.to_string(),
        cat: "Other".into(),
        name: readable(exchange_id.rsplit('/').next().unwrap_or(exchange_id)),
        img: None,
    })
}

/// "CurrencyRerollRare" -> "Currency Reroll Rare".
fn readable(s: &str) -> String {
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && c.is_uppercase() {
            out.push(' ');
        }
        out.push(c);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::exchange::{CHAOS, DIV, EX};

    #[test]
    fn base_currencies_keep_their_old_ids() {
        assert_eq!(lookup(DIV).id, "divine");
        assert_eq!(lookup(CHAOS).id, "chaos");
        assert_eq!(lookup(EX).id, "exalted");
        assert_eq!(lookup(CHAOS).name, "Chaos Orb");
        assert_eq!(lookup(CHAOS).cat, "Currency");
    }

    #[test]
    fn unknown_items_get_a_readable_name() {
        let it = lookup("Currency/CurrencyBrandNewThing");
        assert_eq!((it.id.as_str(), it.cat.as_str()), ("Currency/CurrencyBrandNewThing", "Other"));
        assert_eq!(it.name, "Currency Brand New Thing");
        assert_eq!(it.img, None);
    }
}
