//! SQLite storage. One file in the app data folder holds settings, holdings, alert rules, a log of
//! every holding change, total-value snapshots, and the recent hours of exchange data the prices
//! are computed from.
//!
//! Databases from v0.2 also hold research tables (market_prices, daily_prices, ...). They are no
//! longer written or created, but are left in place: the scripts in research/ read them.

use std::collections::{HashMap, HashSet};
use std::path::Path;

use anyhow::Result;
use rusqlite::{params, Connection, OptionalExtension};

use crate::exchange::{Row, Stored};
use crate::model::{Config, Holding, Price, Rule};

const SCHEMA: &str = r#"
PRAGMA journal_mode = WAL;
PRAGMA foreign_keys = ON;
CREATE TABLE IF NOT EXISTS meta (
    key   TEXT PRIMARY KEY,
    value TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS holdings (
    item_id TEXT PRIMARY KEY,
    cat     TEXT NOT NULL DEFAULT '',
    qty     REAL NOT NULL CHECK (qty >= 0),
    pos     INTEGER NOT NULL DEFAULT 0
);
CREATE TABLE IF NOT EXISTS rules (
    id      INTEGER PRIMARY KEY,
    item_id TEXT NOT NULL,
    op      TEXT NOT NULL CHECK (op IN ('<', '>')),
    value   REAL NOT NULL,
    action  TEXT NOT NULL DEFAULT ''
);
-- Every quantity change, with the market price at that moment (NULL when unknown).
CREATE TABLE IF NOT EXISTS holding_events (
    id         INTEGER PRIMARY KEY,
    t          INTEGER NOT NULL,
    item_id    TEXT NOT NULL,
    qty_before REAL NOT NULL,
    qty_after  REAL NOT NULL,
    price_div  REAL
);
CREATE INDEX IF NOT EXISTS holding_events_t ON holding_events (t);
-- Price of each held / watched item at every update.
CREATE TABLE IF NOT EXISTS item_prices (
    item_id TEXT NOT NULL,
    t       INTEGER NOT NULL,
    div     REAL NOT NULL,
    vol     REAL,
    PRIMARY KEY (item_id, t)
) WITHOUT ROWID;
-- Total portfolio value at every update.
CREATE TABLE IF NOT EXISTS portfolio_snapshots (
    t       INTEGER PRIMARY KEY,
    div     REAL NOT NULL,
    chaos   REAL,
    exalted REAL
);
-- GGG exchange history, one row per item per hour it traded (exchange.rs Row). item is the
-- exchange id; hour the start of the hour. Kept for KEEP_DAYS.
CREATE TABLE IF NOT EXISTS market_hours (
    league TEXT NOT NULL,
    hour   INTEGER NOT NULL,
    item   TEXT NOT NULL,
    div    REAL NOT NULL,
    vol    REAL NOT NULL,
    supply REAL,
    demand REAL,
    range  REAL,
    PRIMARY KEY (league, hour, item)
) WITHOUT ROWID;
-- Hours already fetched for a league (items = rows stored; 0 when nothing traded).
CREATE TABLE IF NOT EXISTS market_hours_done (
    league TEXT NOT NULL,
    hour   INTEGER NOT NULL,
    items  INTEGER NOT NULL,
    PRIMARY KEY (league, hour)
) WITHOUT ROWID;
"#;

pub struct Db {
    conn: Connection,
}

impl Db {
    pub fn open(path: &Path) -> Result<Db> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let conn = Connection::open(path)?;
        conn.execute_batch(SCHEMA)?;
        // v4: prices from GGG's exchange history (market_hours); CREATE IF NOT EXISTS upgrades.
        conn.execute(
            "INSERT INTO meta (key, value) VALUES ('schema_version', '4')
             ON CONFLICT (key) DO UPDATE SET value = excluded.value",
            [],
        )?;
        Ok(Db { conn })
    }

    #[cfg(test)]
    pub fn memory() -> Db {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(SCHEMA).unwrap();
        Db { conn }
    }

    pub fn meta(&self, key: &str) -> Result<Option<String>> {
        Ok(self
            .conn
            .query_row("SELECT value FROM meta WHERE key = ?1", [key], |r| r.get(0))
            .optional()?)
    }

    pub fn set_meta(&self, key: &str, value: &str) -> Result<()> {
        self.conn.execute(
            "INSERT INTO meta (key, value) VALUES (?1, ?2)
             ON CONFLICT (key) DO UPDATE SET value = excluded.value",
            params![key, value],
        )?;
        Ok(())
    }

    /// Load the saved config, or None on a fresh database.
    pub fn load_config(&self) -> Result<Option<Config>> {
        let Some(league) = self.meta("league")? else {
            return Ok(None);
        };
        let refresh_minutes = self
            .meta("refresh_minutes")?
            .and_then(|v| v.parse().ok())
            .unwrap_or(5.0);
        let mut st = self.conn.prepare("SELECT item_id, cat, qty FROM holdings ORDER BY pos, item_id")?;
        let holdings = st
            .query_map([], |r| Ok(Holding { id: r.get(0)?, cat: r.get(1)?, qty: r.get(2)? }))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        let mut st = self.conn.prepare("SELECT item_id, op, value, action FROM rules ORDER BY id")?;
        let rules = st
            .query_map([], |r| {
                Ok(Rule { id: r.get(0)?, op: r.get(1)?, value: r.get(2)?, action: r.get(3)? })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(Some(Config { league, refresh_minutes, holdings, rules }))
    }

    /// Replace the config in one transaction and log every quantity change.
    pub fn save_config(&mut self, cfg: &Config, prices: &HashMap<String, Price>, now: i64) -> Result<()> {
        let old: HashMap<String, f64> = {
            let mut st = self.conn.prepare("SELECT item_id, qty FROM holdings")?;
            let rows = st.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, f64>(1)?)))?;
            rows.collect::<rusqlite::Result<_>>()?
        };
        let tx = self.conn.transaction()?;
        tx.execute(
            "INSERT INTO meta (key, value) VALUES ('league', ?1)
             ON CONFLICT (key) DO UPDATE SET value = excluded.value",
            [&cfg.league],
        )?;
        tx.execute(
            "INSERT INTO meta (key, value) VALUES ('refresh_minutes', ?1)
             ON CONFLICT (key) DO UPDATE SET value = excluded.value",
            [cfg.refresh_minutes.to_string()],
        )?;
        {
            let mut ev = tx.prepare(
                "INSERT INTO holding_events (t, item_id, qty_before, qty_after, price_div)
                 VALUES (?1, ?2, ?3, ?4, ?5)",
            )?;
            let price = |id: &str| prices.get(id).map(|p| p.div);
            for h in &cfg.holdings {
                let before = old.get(&h.id).copied().unwrap_or(0.0);
                if (before - h.qty).abs() > 1e-9 {
                    ev.execute(params![now, h.id, before, h.qty, price(&h.id)])?;
                }
            }
            for (id, before) in &old {
                if !cfg.holdings.iter().any(|h| &h.id == id) && *before != 0.0 {
                    ev.execute(params![now, id, before, 0.0, price(id)])?;
                }
            }
        }
        tx.execute("DELETE FROM holdings", [])?;
        {
            let mut ins = tx.prepare("INSERT INTO holdings (item_id, cat, qty, pos) VALUES (?1, ?2, ?3, ?4)")?;
            for (i, h) in cfg.holdings.iter().enumerate() {
                ins.execute(params![h.id, h.cat, h.qty, i as i64])?;
            }
        }
        tx.execute("DELETE FROM rules", [])?;
        {
            let mut ins = tx.prepare("INSERT INTO rules (item_id, op, value, action) VALUES (?1, ?2, ?3, ?4)")?;
            for r in &cfg.rules {
                ins.execute(params![r.id, r.op, r.value, r.action])?;
            }
        }
        tx.commit()?;
        Ok(())
    }

    #[cfg(test)]
    pub fn last_snapshot_t(&self) -> Result<Option<i64>> {
        Ok(self.conn.query_row("SELECT MAX(t) FROM portfolio_snapshots", [], |r| r.get(0))?)
    }

    pub fn record_poll(
        &mut self,
        t: i64,
        total: Option<f64>,
        chaos: Option<f64>,
        exalted: Option<f64>,
        items: &[(&str, f64, Option<f64>)],
    ) -> Result<()> {
        let tx = self.conn.transaction()?;
        if let Some(div) = total {
            tx.execute(
                "INSERT OR REPLACE INTO portfolio_snapshots (t, div, chaos, exalted) VALUES (?1, ?2, ?3, ?4)",
                params![t, div, chaos, exalted],
            )?;
        }
        {
            let mut ins = tx.prepare("INSERT OR REPLACE INTO item_prices (item_id, t, div, vol) VALUES (?1, ?2, ?3, ?4)")?;
            for (id, div, vol) in items {
                ins.execute(params![id, t, div, vol])?;
            }
        }
        tx.commit()?;
        Ok(())
    }

    /// Total-value history as (t, div), oldest first; at most `limit` latest points.
    pub fn history(&self, limit: i64) -> Result<Vec<(i64, f64)>> {
        let mut st = self.conn.prepare(
            "SELECT t, div FROM (SELECT t, div FROM portfolio_snapshots ORDER BY t DESC LIMIT ?1) ORDER BY t",
        )?;
        let rows = st.query_map([limit], |r| Ok((r.get(0)?, r.get(1)?)))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn item_history(&self, id: &str, since: i64) -> Result<Vec<(i64, f64)>> {
        let mut st = self
            .conn
            .prepare("SELECT t, div FROM item_prices WHERE item_id = ?1 AND t >= ?2 ORDER BY t")?;
        let rows = st.query_map(params![id, since], |r| Ok((r.get(0)?, r.get(1)?)))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Store one fetched hour of a league (replacing it if it was stored before).
    pub fn store_hour(&mut self, league: &str, hour: i64, rows: &[Row]) -> Result<()> {
        let tx = self.conn.transaction()?;
        tx.execute("DELETE FROM market_hours WHERE league = ?1 AND hour = ?2", params![league, hour])?;
        {
            let mut ins = tx.prepare(
                "INSERT INTO market_hours (league, hour, item, div, vol, supply, demand, range)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            )?;
            for r in rows {
                ins.execute(params![league, hour, r.item, r.div, r.vol, r.supply, r.demand, r.range])?;
            }
        }
        tx.execute(
            "INSERT OR REPLACE INTO market_hours_done (league, hour, items) VALUES (?1, ?2, ?3)",
            params![league, hour, rows.len() as i64],
        )?;
        tx.commit()?;
        Ok(())
    }

    pub fn done_hours(&self, league: &str, since: i64) -> Result<HashSet<i64>> {
        let mut st = self.conn.prepare("SELECT hour FROM market_hours_done WHERE league = ?1 AND hour >= ?2")?;
        let rows = st.query_map(params![league, since], |r| r.get(0))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Start of the newest hour that has trades for this league.
    pub fn newest_hour(&self, league: &str) -> Result<Option<i64>> {
        Ok(self.conn.query_row(
            "SELECT MAX(hour) FROM market_hours_done WHERE league = ?1 AND items > 0",
            [league],
            |r| r.get(0),
        )?)
    }

    /// Stored hours since `since`, sorted by item, then hour (what exchange::snapshot expects).
    pub fn market_rows(&self, league: &str, since: i64) -> Result<Vec<Stored>> {
        let mut st = self.conn.prepare(
            "SELECT item, hour, div, vol, supply, demand, range FROM market_hours
             WHERE league = ?1 AND hour >= ?2 ORDER BY item, hour",
        )?;
        let rows = st.query_map(params![league, since], |r| {
            Ok(Stored {
                item: r.get(0)?,
                hour: r.get(1)?,
                div: r.get(2)?,
                vol: r.get(3)?,
                supply: r.get(4)?,
                demand: r.get(5)?,
                range: r.get(6)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn prune_market(&self, before: i64) -> Result<()> {
        self.conn.execute("DELETE FROM market_hours WHERE hour < ?1", [before])?;
        self.conn.execute("DELETE FROM market_hours_done WHERE hour < ?1", [before])?;
        Ok(())
    }

    pub fn import_snapshots(&mut self, rows: &[(i64, f64, Option<f64>, Option<f64>)], items: &[(String, i64, f64)]) -> Result<(usize, usize)> {
        let tx = self.conn.transaction()?;
        let mut a = 0;
        let mut b = 0;
        {
            let mut ins = tx.prepare(
                "INSERT OR IGNORE INTO portfolio_snapshots (t, div, chaos, exalted) VALUES (?1, ?2, ?3, ?4)",
            )?;
            for (t, d, c, e) in rows {
                a += ins.execute(params![t, d, c, e])?;
            }
            let mut ins = tx.prepare("INSERT OR IGNORE INTO item_prices (item_id, t, div, vol) VALUES (?1, ?2, ?3, NULL)")?;
            for (id, t, d) in items {
                b += ins.execute(params![id, t, d])?;
            }
        }
        tx.commit()?;
        Ok((a, b))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::exchange::HOUR;

    fn cfg(holdings: Vec<(&str, f64)>) -> Config {
        Config {
            league: "L".into(),
            refresh_minutes: 5.0,
            holdings: holdings
                .into_iter()
                .map(|(id, qty)| Holding { id: id.into(), cat: "Currency".into(), qty })
                .collect(),
            rules: vec![],
        }
    }

    #[test]
    fn config_round_trip_and_event_log() {
        let mut db = Db::memory();
        assert!(db.load_config().unwrap().is_none());
        db.save_config(&cfg(vec![("chaos", 100.0), ("annul", 5.0)]), &HashMap::new(), 10).unwrap();
        db.save_config(&cfg(vec![("chaos", 150.0)]), &HashMap::new(), 20).unwrap();
        let got = db.load_config().unwrap().unwrap();
        assert_eq!(got.holdings.len(), 1);
        assert_eq!(got.holdings[0].qty, 150.0);
        let n: i64 = db.conn.query_row("SELECT COUNT(*) FROM holding_events", [], |r| r.get(0)).unwrap();
        assert_eq!(n, 4, "2 adds, 1 change, 1 removal");
        let p: Option<f64> = db
            .conn
            .query_row("SELECT price_div FROM holding_events LIMIT 1", [], |r| r.get(0))
            .unwrap();
        assert_eq!(p, None, "unknown price stays NULL, not 0");
    }

    #[test]
    fn history_returns_latest_points_oldest_first() {
        let mut db = Db::memory();
        for t in 1..=5 {
            db.record_poll(t, Some(t as f64), None, None, &[("chaos", 0.04, None)]).unwrap();
        }
        assert_eq!(db.history(3).unwrap(), vec![(3, 3.0), (4, 4.0), (5, 5.0)]);
        assert_eq!(db.item_history("chaos", 4).unwrap().len(), 2);
        assert_eq!(db.last_snapshot_t().unwrap(), Some(5));
    }

    fn row(item: &str, div: f64) -> Row {
        Row { item: item.into(), div, vol: 1.0, supply: None, demand: Some(2.0), range: None }
    }

    #[test]
    fn market_hours_are_idempotent_and_track_gaps() {
        let mut db = Db::memory();
        db.store_hour("L", 5 * HOUR, &[row("b", 2.0), row("a", 1.0)]).unwrap();
        db.store_hour("L", 5 * HOUR, &[row("a", 1.5)]).unwrap(); // refetch replaces
        db.store_hour("L", 6 * HOUR, &[]).unwrap(); // nothing traded: done, but not "newest"
        db.store_hour("Other", 7 * HOUR, &[row("a", 9.0)]).unwrap();
        assert_eq!(db.done_hours("L", 0).unwrap(), HashSet::from([5 * HOUR, 6 * HOUR]));
        assert_eq!(db.newest_hour("L").unwrap(), Some(5 * HOUR));
        let rows = db.market_rows("L", 0).unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!((rows[0].div, rows[0].supply, rows[0].demand), (1.5, None, Some(2.0)));
        db.prune_market(6 * HOUR).unwrap();
        assert!(db.market_rows("L", 0).unwrap().is_empty());
        assert_eq!(db.done_hours("L", 0).unwrap(), HashSet::from([6 * HOUR]));
    }
}
