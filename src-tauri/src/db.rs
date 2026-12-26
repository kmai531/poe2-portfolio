//! SQLite storage. One file in the app data folder holds settings, holdings, alert rules,
//! a log of every holding change, per-item price history and total-value snapshots.

use std::collections::{BTreeMap, HashMap};
use std::path::Path;

use anyhow::Result;
use rusqlite::{params, Connection, OptionalExtension};

use crate::history::{DayRow, ItemRef};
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
-- Price of each held / watched item at every poll.
CREATE TABLE IF NOT EXISTS item_prices (
    item_id TEXT NOT NULL,
    t       INTEGER NOT NULL,
    div     REAL NOT NULL,
    vol     REAL,
    PRIMARY KEY (item_id, t)
) WITHOUT ROWID;
-- Total portfolio value at every poll.
CREATE TABLE IF NOT EXISTS portfolio_snapshots (
    t       INTEGER PRIMARY KEY,
    div     REAL NOT NULL,
    chaos   REAL,
    exalted REAL
);
-- Research data: every item on the market, from each hourly full fetch.
-- src = 'poll'  : a price we observed at time t.
-- src = 'spark' : a daily price reconstructed from poe.ninja's 7-day sparkline (t = UTC day
--                 start). Approximate, kept apart so it is never mistaken for an observation.
CREATE TABLE IF NOT EXISTS market_prices (
    league  TEXT NOT NULL,
    item_id TEXT NOT NULL,
    t       INTEGER NOT NULL,
    src     TEXT NOT NULL CHECK (src IN ('poll', 'spark')),
    div     REAL NOT NULL,
    vol     REAL,
    PRIMARY KEY (league, item_id, src, t)
) WITHOUT ROWID;
CREATE INDEX IF NOT EXISTS market_prices_t ON market_prices (league, t);
CREATE TABLE IF NOT EXISTS items (
    item_id TEXT PRIMARY KEY,
    name    TEXT NOT NULL,
    cat     TEXT NOT NULL,
    img     TEXT
);
-- Paper-trading log: what was recommended, at what price, so the real hit rate can be
-- measured later instead of trusting the model.
CREATE TABLE IF NOT EXISTS rec_log (
    t         INTEGER NOT NULL,
    league    TEXT NOT NULL,
    item_id   TEXT NOT NULL,
    rank      INTEGER NOT NULL,
    score     REAL NOT NULL,
    exp_net   REAL NOT NULL,
    price_div REAL NOT NULL,
    PRIMARY KEY (t, item_id)
) WITHOUT ROWID;
-- Daily history from poe.ninja's details API (see history.rs), for the current and past
-- leagues. day = UTC day start; the newest day of a running league is partial.
-- div        : price in Divine through the item's priced pair, as in poe.ninja's overview.
-- div_direct : the direct Divine-pair rate that day (differs for thinly traded items).
CREATE TABLE IF NOT EXISTS daily_prices (
    league     TEXT NOT NULL,
    item_id    TEXT NOT NULL,
    day        INTEGER NOT NULL,
    div        REAL NOT NULL,
    vol        REAL,
    vol_all    REAL,
    div_direct REAL,
    PRIMARY KEY (league, item_id, day)
) WITHOUT ROWID;
-- Divine's value in Chaos and Exalted per day.
CREATE TABLE IF NOT EXISTS daily_rates (
    league  TEXT NOT NULL,
    day     INTEGER NOT NULL,
    chaos   REAL,
    exalted REAL,
    PRIMARY KEY (league, day)
) WITHOUT ROWID;
-- Backfill progress: when each item's history was last fetched (days = rows received).
CREATE TABLE IF NOT EXISTS hist_fetch (
    league     TEXT NOT NULL,
    item_id    TEXT NOT NULL,
    cat        TEXT NOT NULL,
    fetched_at INTEGER NOT NULL,
    days       INTEGER NOT NULL,
    PRIMARY KEY (league, item_id)
) WITHOUT ROWID;
CREATE TABLE IF NOT EXISTS hist_leagues (
    league  TEXT PRIMARY KEY,
    done_at INTEGER NOT NULL
);
-- v2 advice, once per UTC day: target and actual share of the portfolio in items.
CREATE TABLE IF NOT EXISTS advice_log (
    day        INTEGER PRIMARY KEY,
    league     TEXT NOT NULL,
    league_day INTEGER,
    target     REAL NOT NULL,
    current    REAL
);
"#;

const DAY: i64 = 86_400;

/// (item, UTC day, price in Divine, daily volume) from `daily_prices`.
pub type DailyRow = (String, i64, f64, Option<f64>);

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
        // v2 added market_prices, items and rec_log; v3 the daily history tables
        // (CREATE IF NOT EXISTS above handles upgrades).
        conn.execute(
            "INSERT INTO meta (key, value) VALUES ('schema_version', '3')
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

    /// Store one full-market fetch: observed prices, item metadata, and daily prices rebuilt
    /// from each item's 7-day sparkline (the newest estimate for a day replaces older ones).
    pub fn record_market(&mut self, league: &str, t: i64, prices: &HashMap<String, Price>) -> Result<usize> {
        let tx = self.conn.transaction()?;
        let today = t - t.rem_euclid(DAY);
        let mut n = 0;
        {
            let mut obs = tx.prepare(
                "INSERT OR REPLACE INTO market_prices (league, item_id, t, src, div, vol) VALUES (?1, ?2, ?3, 'poll', ?4, ?5)",
            )?;
            let mut spark = tx.prepare(
                "INSERT OR REPLACE INTO market_prices (league, item_id, t, src, div, vol) VALUES (?1, ?2, ?3, 'spark', ?4, NULL)",
            )?;
            let mut meta = tx.prepare(
                "INSERT INTO items (item_id, name, cat, img) VALUES (?1, ?2, ?3, ?4)
                 ON CONFLICT (item_id) DO UPDATE SET name = excluded.name, cat = excluded.cat, img = excluded.img",
            )?;
            for p in prices.values() {
                n += obs.execute(params![league, p.id, t, p.div, p.vol])?;
                meta.execute(params![p.id, p.name, p.cat, p.img])?;
                for (day, price) in spark_days(p, today) {
                    spark.execute(params![league, p.id, day, price])?;
                }
            }
        }
        tx.commit()?;
        Ok(n)
    }

    pub fn last_market_t(&self, league: &str) -> Result<Option<i64>> {
        Ok(self.conn.query_row(
            "SELECT MAX(t) FROM market_prices WHERE league = ?1 AND src = 'poll'",
            [league],
            |r| r.get(0),
        )?)
    }

    pub fn log_recs(&mut self, league: &str, t: i64, recs: &[crate::recommend::Rec]) -> Result<()> {
        let tx = self.conn.transaction()?;
        {
            let mut ins = tx.prepare(
                "INSERT OR REPLACE INTO rec_log (t, league, item_id, rank, score, exp_net, price_div)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            )?;
            for (k, r) in recs.iter().enumerate() {
                ins.execute(params![t, league, r.id, k as i64 + 1, r.score, r.exp_net, r.div])?;
            }
        }
        tx.commit()?;
        Ok(())
    }

    pub fn store_rates(&mut self, league: &str, rates: &BTreeMap<i64, crate::history::DayRates>) -> Result<()> {
        let tx = self.conn.transaction()?;
        {
            let mut ins = tx.prepare(
                "INSERT OR REPLACE INTO daily_rates (league, day, chaos, exalted) VALUES (?1, ?2, ?3, ?4)",
            )?;
            for (day, r) in rates {
                ins.execute(params![league, day, r.chaos, r.exalted])?;
            }
        }
        tx.commit()?;
        Ok(())
    }

    /// Store one item's daily history and mark it fetched (also when poe.ninja had none).
    pub fn store_history(&mut self, league: &str, it: &ItemRef, rows: &[DayRow], t: i64) -> Result<()> {
        let tx = self.conn.transaction()?;
        {
            let mut ins = tx.prepare(
                "INSERT OR REPLACE INTO daily_prices (league, item_id, day, div, vol, vol_all, div_direct)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            )?;
            for r in rows {
                ins.execute(params![league, it.id, r.day, r.div, r.vol, r.vol_all, r.div_direct])?;
            }
            tx.execute(
                "INSERT INTO items (item_id, name, cat, img) VALUES (?1, ?2, ?3, ?4)
                 ON CONFLICT (item_id) DO NOTHING",
                params![it.id, it.name, it.typ, it.img],
            )?;
            tx.execute(
                "INSERT OR REPLACE INTO hist_fetch (league, item_id, cat, fetched_at, days) VALUES (?1, ?2, ?3, ?4, ?5)",
                params![league, it.id, it.typ, t, rows.len() as i64],
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    /// item id → when its history was last fetched, for one league.
    pub fn hist_fetched(&self, league: &str) -> Result<HashMap<String, i64>> {
        let mut st = self.conn.prepare("SELECT item_id, fetched_at FROM hist_fetch WHERE league = ?1")?;
        let rows = st.query_map([league], |r| Ok((r.get(0)?, r.get(1)?)))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn league_done(&self, league: &str) -> Result<bool> {
        Ok(self
            .conn
            .query_row("SELECT 1 FROM hist_leagues WHERE league = ?1", [league], |_| Ok(()))
            .optional()?
            .is_some())
    }

    pub fn set_league_done(&self, league: &str) -> Result<()> {
        self.conn.execute(
            "INSERT OR REPLACE INTO hist_leagues (league, done_at) VALUES (?1, strftime('%s','now'))",
            [league],
        )?;
        Ok(())
    }

    /// (item, day, price, volume) rows of one league's daily history.
    pub fn daily_rows(&self, league: &str) -> Result<Vec<DailyRow>> {
        let mut st = self.conn.prepare("SELECT item_id, day, div, vol FROM daily_prices WHERE league = ?1")?;
        let rows = st.query_map([league], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Leagues that have Divine rates stored (one row per day, so this is cheap).
    pub fn daily_leagues(&self) -> Result<Vec<String>> {
        let mut st = self.conn.prepare("SELECT league FROM daily_rates GROUP BY league ORDER BY MIN(day)")?;
        let rows = st.query_map([], |r| r.get(0))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn daily_first_day(&self, league: &str) -> Result<Option<i64>> {
        Ok(self.conn.query_row("SELECT MIN(day) FROM daily_rates WHERE league = ?1", [league], |r| r.get(0))?)
    }

    /// Once per UTC day: what the advice said, so it can be checked against what happened.
    pub fn log_advice(&self, day: i64, league: &str, league_day: Option<i64>, target: f64, current: Option<f64>) -> Result<()> {
        self.conn.execute(
            "INSERT OR IGNORE INTO advice_log (day, league, league_day, target, current) VALUES (?1, ?2, ?3, ?4, ?5)",
            params![day, league, league_day, target, current],
        )?;
        Ok(())
    }

    /// (league, items with at least one day of history), most items first.
    pub fn hist_summary(&self) -> Result<Vec<(String, i64)>> {
        let mut st = self.conn.prepare(
            "SELECT league, COUNT(*) FROM hist_fetch WHERE days > 0 GROUP BY league ORDER BY COUNT(*) DESC",
        )?;
        let rows = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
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

/// Daily prices for the 6 complete days before `today`, rebuilt from the sparkline.
/// sparkline[i] is the % change vs 7 days ago and its last point is the current price, so
/// price(day i) = current / (1 + s_last/100) × (1 + s_i/100), with i = 6 meaning today.
fn spark_days(p: &Price, today: i64) -> Vec<(i64, f64)> {
    let s = &p.spark;
    if s.len() != 7 {
        return vec![];
    }
    let base = 1.0 + s[6] / 100.0;
    if base <= 0.0 {
        return vec![];
    }
    let p0 = p.div / base;
    (0..6)
        .filter_map(|i| {
            let v = p0 * (1.0 + s[i] / 100.0);
            (v.is_finite() && v > 0.0).then_some((today - (6 - i as i64) * DAY, v))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn history_backfill_is_resumable_and_idempotent() {
        let mut db = Db::memory();
        let it = ItemRef { id: "a".into(), typ: "Currency".into(), details: "a-orb".into(), pair: None, name: "A".into(), img: None };
        let rows = vec![
            DayRow { day: DAY, div: 0.5, vol: Some(10.0), vol_all: Some(12.0), div_direct: None },
            DayRow { day: 2 * DAY, div: 0.6, vol: None, vol_all: None, div_direct: Some(0.7) },
        ];
        db.store_history("L", &it, &rows, 100).unwrap();
        db.store_history("L", &it, &rows, 200).unwrap();
        let n: i64 = db.conn.query_row("SELECT COUNT(*) FROM daily_prices", [], |r| r.get(0)).unwrap();
        assert_eq!(n, 2);
        assert_eq!(db.hist_fetched("L").unwrap().get("a"), Some(&200));
        // An item poe.ninja has no page for is still marked fetched, with 0 days.
        let none = ItemRef { id: "b".into(), ..it.clone() };
        db.store_history("L", &none, &[], 300).unwrap();
        assert_eq!(db.hist_fetched("L").unwrap().len(), 2);
        assert_eq!(db.hist_summary().unwrap(), vec![("L".to_string(), 1)]);
        assert!(!db.league_done("L").unwrap());
        db.set_league_done("L").unwrap();
        assert!(db.league_done("L").unwrap());
    }

    #[test]
    fn market_record_keeps_observed_and_rebuilt_prices_apart() {
        let mut db = Db::memory();
        let p = Price {
            id: "x".into(),
            name: "X".into(),
            cat: "Currency".into(),
            div: 2.2,
            chg7: Some(10.0),
            vol: Some(900.0),
            img: None,
            spark: vec![0.0, 1.0, 2.0, 3.0, 5.0, 8.0, 10.0],
            details: None,
            pair: None,
        };
        let t = 10 * DAY + 3600;
        db.record_market("L", t, &HashMap::from([("x".to_string(), p)])).unwrap();
        let polls: i64 = db.conn.query_row("SELECT COUNT(*) FROM market_prices WHERE src='poll'", [], |r| r.get(0)).unwrap();
        let sparks: i64 = db.conn.query_row("SELECT COUNT(*) FROM market_prices WHERE src='spark'", [], |r| r.get(0)).unwrap();
        assert_eq!((polls, sparks), (1, 6));
        // 7 days ago the price was 2.2 / 1.10 = 2.0; day index 5 (yesterday) was 2.0 × 1.08.
        let y: f64 = db
            .conn
            .query_row("SELECT div FROM market_prices WHERE src='spark' AND t = ?1", [9 * DAY], |r| r.get(0))
            .unwrap();
        assert!((y - 2.16).abs() < 1e-9);
        assert_eq!(db.last_market_t("L").unwrap(), Some(t));
    }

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
}
