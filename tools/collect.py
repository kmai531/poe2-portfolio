#!/usr/bin/env python3
"""Market collector for research on PoE2 Portfolio's data.

Reads GGG's public Currency Exchange history (hourly digests of every traded
pair, all leagues) and turns it into per-item prices in Divine Orbs, traded
volume, and order-book depth, in a local folder (tools/data/ is git-ignored).
The app itself fetches the same digests directly (src-tauri/src/exchange.rs)
and prices them the same way; this is for backtests over long stretches of
history, and its helpers are used by build_items.py and build_leagues.py.

Standard library only. Output layout (under --data):

  state.json                    cursors: next live hour, pending backfill ranges
  names.json                    item id -> name, poe.ninja id and category
  leagues.json                  leagues seen, first/last hour
  hourly/<league>/<YYYY-MM>.csv.gz   hour,item,div,vol,supply,demand,range
  daily/<league>.csv.gz         day,item,div,vol,supply,demand
  latest.json                   current league snapshot for the app

Column meanings (one row per item per hour it traded):
  div     volume-weighted price in Divine, from its Divine/Exalted/Chaos pairs
  vol     Divine value traded this hour, across all of the item's pairs
  supply  units of the item listed against the base currencies (mid of the
          hour's lowest and highest stock)
  demand  Divine value of base currency listed to buy the item (same mid)
  range   highest/lowest traded ratio in the hour on its main pair, minus 1:
          an upper bound on the spread, not the spread itself
Missing values are left empty, never written as 0.
"""
from __future__ import annotations

import argparse
import csv
import datetime as dt
import gzip
import io
import json
import math
import re
import sys
import time
import urllib.error
import urllib.parse
import urllib.request
from collections import defaultdict
from pathlib import Path

CX = "https://web.poecdn.com/api/currency-exchange/poe2"
NAMES_URL = "https://repoe-fork.github.io/poe2/base_items.min.json"
NINJA = "https://poe.ninja/poe2/api/economy"
UA = "poe2-portfolio-data/1 (+https://github.com/kmai531/poe2-portfolio)"

PREFIX = "Metadata/Items/"
DIV = "Currency/CurrencyModValues"
EX = "Currency/CurrencyAddModToRare"
CHAOS = "Currency/CurrencyRerollRare"
PERMANENT = {"Standard", "Hardcore", "Early Access", "HC Early Access"}
PRIVATE = re.compile(r"\(PL\d+\)\s*$")
NINJA_TYPES = [
    "Currency", "Fragments", "Abyss", "UncutGems", "LineageSupportGems",
    "Essences", "SoulCores", "Idols", "Runes", "Ritual", "Expedition",
    "Delirium", "Breach", "Verisium", "Forgemarks",
]

HOUR = 3600
DAY = 86400
STEP = 1.0           # seconds between requests to GGG's CDN
NAMES_EVERY = DAY
HOURLY_COLS = ["hour", "item", "div", "vol", "supply", "demand", "range"]
DAILY_COLS = ["day", "item", "div", "vol", "supply", "demand"]


def short(meta: str) -> str:
    return meta[len(PREFIX):] if meta.startswith(PREFIX) else meta


def slug(league: str) -> str:
    return re.sub(r"[^a-z0-9]+", "-", league.lower()).strip("-")


def fmt(x: float | None) -> str:
    if x is None or not math.isfinite(x):
        return ""
    return f"{x:.6g}"


def num(s: str) -> float | None:
    return float(s) if s else None


def iso(t: int) -> str:
    return dt.datetime.fromtimestamp(t, dt.UTC).strftime("%Y-%m-%dT%H:%MZ")


# ---------------------------------------------------------------- pricing ---

def league_hour(markets: list[dict]) -> dict[str, dict]:
    """Price every item that traded in one league-hour.

    `markets` are the exchange's market objects for a single league, with item
    ids already shortened. Returns {item: {div, vol, supply, demand, range}}.
    """
    pairs: dict[tuple[str, str], dict] = {}
    for m in markets:
        a, b = m["market_pair"]
        pairs[(a, b)] = m
        pairs[(b, a)] = m

    def traded(x: str, base: str) -> tuple[float, float] | None:
        m = pairs.get((x, base))
        if not m:
            return None
        vx = m["volume_traded"].get(x, 0)
        vb = m["volume_traded"].get(base, 0)
        return (vx, vb) if vx > 0 and vb > 0 else None

    # Units of each base per Divine, from this hour's Divine pairs.
    per_div = {DIV: 1.0}
    for b in (EX, CHAOS):
        t = traded(DIV, b)
        if t:
            per_div[b] = t[1] / t[0]

    # Units of each item traded this hour, across all of its pairs.
    units_of: dict[str, float] = defaultdict(float)
    for m in markets:
        vt = m["volume_traded"]
        if len(vt) == 2 and all(v > 0 for v in vt.values()):
            for x, v in vt.items():
                units_of[x] += v

    items = {x for m in markets for x in m["market_pair"]}
    out: dict[str, dict] = {}
    for x in items:
        if x == DIV:
            price = 1.0
            quotes = []
        elif x in per_div:
            price = 1.0 / per_div[x]
            quotes = [(DIV, price, traded(x, DIV)[1])] if traded(x, DIV) else []
        else:
            quotes = []
            for b, k in per_div.items():
                t = traded(x, b)
                if t:
                    quotes.append((b, t[1] / t[0] / k, t[1] / k))
            if not quotes:
                continue
            w = sum(q[2] for q in quotes)
            price = math.exp(sum(math.log(q[1]) * q[2] for q in quotes) / w)

        units = units_of.get(x, 0.0)
        if units <= 0:
            continue

        supply = demand = None
        rng = None
        if x != DIV:
            s = d = 0.0
            seen = False
            for b, k in per_div.items():
                m = pairs.get((x, b))
                if not m or b == x:
                    continue
                seen = True
                s += (m["lowest_stock"].get(x, 0) + m["highest_stock"].get(x, 0)) / 2
                d += (m["lowest_stock"].get(b, 0) + m["highest_stock"].get(b, 0)) / 2 / k
            if seen:
                supply, demand = s, d
            main = max(quotes, key=lambda q: q[2])[0] if quotes else None
            if main:
                rng = ratio_range(pairs[(x, main)], x, main)

        out[x] = {"div": price, "vol": units * price, "supply": supply,
                  "demand": demand, "range": rng}
    return out


def ratio_range(m: dict, x: str, base: str) -> float | None:
    rates = []
    for key in ("lowest_ratio", "highest_ratio"):
        r = m.get(key) or {}
        rx, rb = r.get(x, 0), r.get(base, 0)
        if rx > 0 and rb > 0:
            rates.append(rb / rx)
    if len(rates) != 2:
        return None
    return max(rates) / min(rates) - 1


def split_hour(markets: list[dict]) -> dict[str, list[dict]]:
    by: dict[str, list[dict]] = defaultdict(list)
    for m in markets:
        if m.get("league") in PERMANENT or PRIVATE.search(m.get("league") or ""):
            continue
        pair = [short(p) for p in m["market_pair"]]
        by[m["league"]].append({
            "market_pair": pair,
            **{k: {short(a): v for a, v in (m.get(k) or {}).items()}
               for k in ("volume_traded", "lowest_stock", "highest_stock",
                         "lowest_ratio", "highest_ratio")},
        })
    return by


# ---------------------------------------------------------------- network ---

class Fetcher:
    def __init__(self, step: float = STEP):
        self.step = step
        self.last = 0.0

    def get(self, url: str, tries: int = 4) -> bytes:
        for attempt in range(tries):
            wait = self.last + self.step - time.monotonic()
            if wait > 0:
                time.sleep(wait)
            self.last = time.monotonic()
            req = urllib.request.Request(url, headers={
                "User-Agent": UA, "Accept-Encoding": "gzip"})
            try:
                with urllib.request.urlopen(req, timeout=60) as r:
                    body = r.read()
                    if r.headers.get("Content-Encoding") == "gzip":
                        body = gzip.decompress(body)
                    return body
            except urllib.error.HTTPError as e:
                if e.code not in (429, 500, 502, 503, 504) or attempt == tries - 1:
                    raise
                retry = e.headers.get("Retry-After")
                time.sleep(float(retry) if retry and retry.isdigit() else 5 * 2 ** attempt)
            except (urllib.error.URLError, TimeoutError):
                if attempt == tries - 1:
                    raise
                time.sleep(5 * 2 ** attempt)
        raise RuntimeError("unreachable")

    def hour(self, t: int) -> tuple[int, list[dict]]:
        try:
            d = json.loads(self.get(f"{CX}/{t}"))
        except urllib.error.HTTPError as e:
            # The hour still in progress answers 404 rather than the documented
            # "next_change_id == id" end of stream. Older 404s are real errors.
            if e.code == 404 and t > time.time() - 3 * HOUR:
                return t, []
            raise
        return int(d["next_change_id"]), d.get("markets") or []

    def json(self, url: str):
        return json.loads(self.get(url))


# ---------------------------------------------------------------- storage ---

def read_csv(path: Path) -> list[dict]:
    if not path.exists():
        return []
    with gzip.open(path, "rt", encoding="utf-8", newline="") as f:
        return list(csv.DictReader(f))


def write_csv(path: Path, cols: list[str], rows: list[dict]) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    buf = io.StringIO()
    w = csv.DictWriter(buf, cols, lineterminator="\n")
    w.writeheader()
    w.writerows(rows)
    tmp = path.with_suffix(".tmp")
    # mtime=0 keeps the bytes identical when the rows are, so git sees no change.
    with open(tmp, "wb") as raw, gzip.GzipFile(fileobj=raw, mode="wb", mtime=0) as gz:
        gz.write(buf.getvalue().encode("utf-8"))
    tmp.replace(path)


def write_json(path: Path, data) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    tmp = path.with_suffix(".tmp")
    tmp.write_text(json.dumps(data, ensure_ascii=False, separators=(",", ":")),
                   encoding="utf-8")
    tmp.replace(path)


def month(t: int) -> str:
    return dt.datetime.fromtimestamp(t, dt.UTC).strftime("%Y-%m")


class Store:
    def __init__(self, root: Path):
        self.root = root
        self.buf: dict[tuple[str, str], dict] = defaultdict(dict)  # (league, month) -> rows
        self.touched: dict[str, set[int]] = defaultdict(set)       # league -> UTC days

    def add(self, league: str, t: int, rows: dict[str, dict]) -> None:
        b = self.buf[(league, month(t))]
        for item, r in rows.items():
            b[(t, item)] = {"hour": t, "item": item, "div": fmt(r["div"]),
                            "vol": fmt(r["vol"]), "supply": fmt(r["supply"]),
                            "demand": fmt(r["demand"]), "range": fmt(r["range"])}
        self.touched[league].add(t // DAY * DAY)

    def hourly_path(self, league: str, mon: str) -> Path:
        return self.root / "hourly" / slug(league) / f"{mon}.csv.gz"

    def flush(self) -> None:
        for (league, mon), new in self.buf.items():
            path = self.hourly_path(league, mon)
            rows = {(int(r["hour"]), r["item"]): r for r in read_csv(path)}
            rows.update(new)
            write_csv(path, HOURLY_COLS, [rows[k] for k in sorted(rows)])
        self.buf.clear()

    def hourly(self, league: str, since: int = 0) -> list[dict]:
        d = self.root / "hourly" / slug(league)
        out = []
        for path in sorted(d.glob("*.csv.gz")) if d.exists() else []:
            start = dt.datetime.strptime(path.name[:7], "%Y-%m").replace(tzinfo=dt.UTC)
            nxt = (start.replace(day=28) + dt.timedelta(days=4)).replace(day=1)
            if nxt.timestamp() <= since:
                continue
            out += [r for r in read_csv(path) if int(r["hour"]) >= since]
        return out

    def update_daily(self, league: str) -> None:
        """Re-aggregate only the days this run added hours to."""
        days = self.touched.get(league)
        if not days:
            return
        rows = []
        for mon in sorted({month(d) for d in days}):
            rows += [r for r in read_csv(self.hourly_path(league, mon))
                     if int(r["hour"]) // DAY * DAY in days]
        path = self.root / "daily" / f"{slug(league)}.csv.gz"
        keep = [r for r in read_csv(path) if int(r["day"]) not in days]
        merged = {(int(r["day"]), r["item"]): r for r in keep + daily(rows)}
        write_csv(path, DAILY_COLS, [merged[k] for k in sorted(merged)])


# ---------------------------------------------------------------- derived ---

def daily(rows: list[dict]) -> list[dict]:
    """Daily VWAP per item: Divine traded / units traded, UTC days."""
    acc: dict[tuple[int, str], list[float]] = defaultdict(lambda: [0.0, 0.0, 0.0, 0.0, 0, 0])
    for r in rows:
        div, vol = num(r["div"]), num(r["vol"])
        if not div or not vol:
            continue
        a = acc[(int(r["hour"]) // DAY * DAY, r["item"])]
        a[0] += vol
        a[1] += vol / div
        if r["supply"]:
            a[2] += float(r["supply"])
            a[4] += 1
        if r["demand"]:
            a[3] += float(r["demand"])
            a[5] += 1
    return [{"day": d, "item": i, "div": fmt(a[0] / a[1]), "vol": fmt(a[0]),
             "supply": fmt(a[2] / a[4]) if a[4] else "",
             "demand": fmt(a[3] / a[5]) if a[5] else ""}
            for (d, i), a in sorted(acc.items())]


def vwap(rows: list[dict]) -> float | None:
    v = sum(float(r["vol"]) for r in rows)
    u = sum(float(r["vol"]) / float(r["div"]) for r in rows)
    return v / u if u > 0 else None


def mean(xs: list[float]) -> float | None:
    return sum(xs) / len(xs) if xs else None


def change(a: float | None, b: float | None) -> float | None:
    return a / b - 1 if a and b else None


def snapshot(rows: list[dict], now: int) -> dict[str, dict]:
    """Per-item figures for the app, from the last 8 days of hourly rows.

    `now` is the start of the newest stored hour. Windows end at now + 1h.
    """
    by: dict[str, list[dict]] = defaultdict(list)
    for r in rows:
        if r["div"] and r["vol"]:
            by[r["item"]].append(r)
    end = now + HOUR
    out = {}
    for item, rs in by.items():
        def win(a: int, b: int) -> list[dict]:
            return [r for r in rs if end - a * HOUR <= int(r["hour"]) < end - b * HOUR]
        d0, d1, d7 = win(24, 0), win(48, 24), win(168, 144)
        if not d0:
            continue
        p6 = vwap(win(6, 0)) or vwap(d0)
        p24 = vwap(d0)
        sup0 = mean([float(r["supply"]) for r in d0[-3:] if r["supply"]])
        sup1 = mean([float(r["supply"]) for r in d1[-3:] if r["supply"]])
        dem0 = mean([float(r["demand"]) for r in d0[-3:] if r["demand"]])
        dem1 = mean([float(r["demand"]) for r in d1[-3:] if r["demand"]])
        ranges = sorted(float(r["range"]) for r in d0 if r["range"])
        spark = [vwap(win(24 * (k + 1), 24 * k)) for k in range(6, -1, -1)]
        out[item] = {
            "price": p6,
            "ch24h": change(p24, vwap(d1)),
            "ch7d": change(p24, vwap(d7)),
            "vol24": sum(float(r["vol"]) for r in d0),
            "vol_prev24": sum(float(r["vol"]) for r in d1) if d1 else None,
            "hours24": len(d0),
            "supply": sup0, "supply_ch24h": change(sup0, sup1),
            "demand": dem0, "demand_ch24h": change(dem0, dem1),
            "range": ranges[len(ranges) // 2] if ranges else None,
            "spark": spark,
        }
    return out


def clean(x):
    if isinstance(x, float):
        return float(f"{x:.6g}") if math.isfinite(x) else None
    if isinstance(x, dict):
        return {k: clean(v) for k, v in x.items()}
    if isinstance(x, list):
        return [clean(v) for v in x]
    return x


def current_league(leagues: dict[str, dict]) -> str | None:
    live = [(v["last"], v.get("items", 0), k) for k, v in leagues.items()
            if not re.match(r"(?i)(hc|hardcore|ssf)\b", k)]
    return max(live)[2] if live else None


# ---------------------------------------------------------------- names -----

def refresh_names(f: Fetcher, names: dict, league: str | None, log) -> dict:
    out = dict(names)
    try:
        base = f.json(NAMES_URL)
        for meta, v in base.items():
            k = short(meta)
            out.setdefault(k, {})
            out[k].update({"name": v.get("name"), "cls": v.get("item_class")})
    except Exception as e:  # names are optional; keep the previous ones
        log(f"names: base items failed: {e}")
    if league:
        # Several ids can share a name (old and new versions of an item).
        by_name: dict[str, list[str]] = defaultdict(list)
        for k, v in out.items():
            if v.get("name"):
                by_name[v["name"]].append(k)
        for typ in NINJA_TYPES:
            url = f"{NINJA}/exchange/current/overview?" + urllib.parse.urlencode(
                {"league": league, "type": typ})
            try:
                d = f.json(url)
            except Exception as e:
                log(f"names: poe.ninja {typ} failed: {e}")
                continue
            for it in d.get("items") or []:
                for k in by_name.get(it.get("name"), []):
                    out[k].update({"ninja": it.get("id"), "cat": typ,
                                   "img": it.get("image")})
    return out


# ---------------------------------------------------------------- main ------

def parse_day(s: str) -> int:
    return int(dt.datetime.fromisoformat(s).replace(tzinfo=dt.UTC).timestamp()) // HOUR * HOUR


def run(args, fetcher: Fetcher | None = None, log=print) -> dict:
    root = Path(args.data)
    root.mkdir(parents=True, exist_ok=True)
    f = fetcher or Fetcher()
    state_path = root / "state.json"
    if state_path.exists():
        state = json.loads(state_path.read_text(encoding="utf-8"))
    else:
        state = {"next": parse_day(args.live_from), "back": [], "names_at": 0}
        if args.backfill:
            a, b = args.backfill.split(",")
            state["back"].append({"next": parse_day(a), "end": parse_day(b)})
        log(f"new state: live from {iso(state['next'])}, backfill {state['back']}")
    lpath = root / "leagues.json"
    leagues = json.loads(lpath.read_text(encoding="utf-8")) if lpath.exists() else {}

    store = Store(root)
    deadline = time.monotonic() + args.budget
    done = 0
    newest = None

    def ingest(t: int, markets: list[dict]) -> None:
        nonlocal newest
        for league, ms in split_hour(markets).items():
            rows = league_hour(ms)
            if not rows:
                continue
            store.add(league, t, rows)
            lg = leagues.setdefault(league, {"slug": slug(league), "first": t, "last": t})
            lg["first"] = min(lg["first"], t)
            if t >= lg["last"]:
                lg["last"], lg["items"] = t, len(rows)
        newest = t if newest is None else max(newest, t)

    def budget() -> bool:
        return done < args.max_hours and time.monotonic() < deadline

    error = None
    try:
        # Live first, so the current league is never behind the backfill.
        while budget():
            t = state["next"]
            nxt, markets = f.hour(t)
            if nxt <= t:
                break
            ingest(t, markets)
            state["next"] = nxt
            done += 1
        for r in state["back"]:
            while budget() and r["next"] < r["end"]:
                nxt, markets = f.hour(r["next"])
                if nxt <= r["next"]:
                    r["next"] = r["end"]
                    break
                ingest(r["next"], markets)
                r["next"] = nxt
                done += 1
    except Exception as e:  # keep what was fetched; the next run resumes
        error = f"{type(e).__name__}: {e}"
        log(f"fetch stopped: {error}")

    store.flush()
    state["back"] = [r for r in state["back"] if r["next"] < r["end"]]
    for league in store.touched:
        store.update_daily(league)
    write_json(lpath, leagues)

    cur = current_league(leagues)
    now_t = int(time.time())
    if not args.no_names and now_t - state.get("names_at", 0) >= NAMES_EVERY:
        npath = root / "names.json"
        names = json.loads(npath.read_text(encoding="utf-8")) if npath.exists() else {}
        names = refresh_names(f, names, cur, log)
        write_json(npath, names)
        state["names_at"] = now_t
    if cur and (cur in store.touched or not (root / "latest.json").exists()):
        npath = root / "names.json"
        names = json.loads(npath.read_text(encoding="utf-8")) if npath.exists() else {}
        last = leagues[cur]["last"]
        snap = snapshot(store.hourly(cur, since=last - 8 * DAY), last)
        dv = snap.get(EX, {}).get("price"), snap.get(CHAOS, {}).get("price")
        write_json(root / "latest.json", clean({
            "version": 1,
            "generated_at": now_t,
            "league": cur,
            "hour": last,
            "divine": {"ex": 1 / dv[0] if dv[0] else None,
                       "chaos": 1 / dv[1] if dv[1] else None},
            "items": {k: {**v, **{n: names.get(k, {}).get(n)
                                  for n in ("name", "cat", "ninja", "img")}}
                      for k, v in snap.items()},
        }))
    state_path.write_text(json.dumps(state, indent=1), encoding="utf-8")
    summary = {"hours": done, "next": iso(state["next"]),
               "backfill_left_h": sum((r["end"] - r["next"]) // HOUR for r in state["back"]),
               "current": cur, "error": error}
    log(json.dumps(summary))
    return summary


def main(argv=None) -> int:
    p = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    p.add_argument("--data", default="data")
    p.add_argument("--live-from", default="2026-12-11",
                   help="first hour to collect when there is no state yet (UTC date)")
    p.add_argument("--backfill", default="2026-05-28,2026-12-11",
                   help="FROM,TO UTC dates of past history to fill, on first run only")
    p.add_argument("--max-hours", type=int, default=250)
    p.add_argument("--budget", type=float, default=1200, help="seconds")
    p.add_argument("--no-names", action="store_true")
    args = p.parse_args(argv)
    s = run(args)
    return 1 if s["error"] and s["hours"] == 0 else 0


if __name__ == "__main__":
    sys.exit(main())
