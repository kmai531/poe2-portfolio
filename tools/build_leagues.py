#!/usr/bin/env python3
"""Build past-league daily prices from GGG's exchange archive, for the holdings check.

For each league: find the hour it first appears in the archive (its start), then price the
first DAYS days, sampling SAMPLES hours a day. Every item that traded is kept, including items
that vanished later, so there is no survivorship bias.

Writes
  tools/data/leagues/<league>.json   research copy: {start, days: {day: {item: [div, vol]}}}
  src-tauri/assets/leagues.json      bundled in the app: league starts, and per item and league
                                     the daily price and volume for days 0..DAYS-1

    python tools/build_leagues.py "Runes of Aldur" "Forbidden Rites" --current "Conquerors of Wraeclast"

Run when a league ends (add it to the list) and ship the result in an update. Standard library.
"""
from __future__ import annotations

import argparse
import json
import math
import sys
import time
from pathlib import Path

sys.path.insert(0, str(Path(__file__).parent))
import collect as c  # noqa: E402

ROOT = Path(__file__).resolve().parent.parent
RESEARCH = ROOT / "tools" / "data" / "leagues"
OUT = ROOT / "src-tauri" / "assets" / "leagues.json"
ITEMS = ROOT / "src-tauri" / "assets" / "items.json"
DAYS = 91
SAMPLES = (3, 9, 15, 21)  # hours after the start of each league day
# Archive starts here (the first digest GGG serves).
ARCHIVE_START = 1733443200  # 2024-12-06


def leagues_in(f: c.Fetcher, t: int) -> set[str]:
    _, markets = f.hour(t)
    return set(c.split_hour(markets))


def find_start(f: c.Fetcher, league: str, guess: int) -> int:
    """First hour the league appears in the archive. `guess` must be a time it exists."""
    if league not in leagues_in(f, guess):
        raise SystemExit(f"{league} is not in the archive at {c.iso(guess)}")
    lo, hi = max(ARCHIVE_START, guess - 30 * c.DAY), guess  # lo: before it existed
    if league in leagues_in(f, lo):
        raise SystemExit(f"{league} already exists 30 days before the guess; give a closer guess")
    while hi - lo > c.HOUR:
        mid = (lo + hi) // 2 // c.HOUR * c.HOUR
        if mid in (lo, hi):
            break
        if league in leagues_in(f, mid):
            hi = mid
        else:
            lo = mid
    return hi


def build(f: c.Fetcher, league: str, start: int, log) -> dict[int, dict[str, list[float]]]:
    path = RESEARCH / f"{c.slug(league)}.json"
    if path.exists():
        cached = json.loads(path.read_text(encoding="utf-8"))
        if cached.get("start") == start and len(cached.get("days", {})) >= DAYS:
            return {int(d): v for d, v in cached["days"].items()}
    days: dict[int, dict[str, list[float]]] = {}
    now = time.time()
    for d in range(DAYS):
        hours = [start + d * c.DAY + h * c.HOUR for h in SAMPLES]
        if hours[-1] > now - 2 * c.HOUR:
            break
        acc: dict[str, list[float]] = {}  # item -> [Divine value, units]
        for t in hours:
            _, markets = f.hour(t)
            rows = c.league_hour(c.split_hour(markets).get(league, []))
            for item, r in rows.items():
                if r["div"] and r["vol"]:
                    a = acc.setdefault(item, [0.0, 0.0])
                    a[0] += r["vol"]
                    a[1] += r["vol"] / r["div"]
        # Daily price: volume-weighted over the sampled hours; daily volume: scaled to 24 hours.
        days[d] = {item: [v / u, v * 24 / len(SAMPLES)] for item, (v, u) in acc.items() if u > 0}
        log(f"{league} day {d}: {len(days[d])} items")
    RESEARCH.mkdir(parents=True, exist_ok=True)
    path.write_text(json.dumps({"league": league, "start": start, "days": days}), encoding="utf-8")
    return days


def sig(x: float, n: int = 4) -> float:
    if x == 0 or not math.isfinite(x):
        return 0.0
    return round(x, -int(math.floor(math.log10(abs(x)))) + n - 1)


def main() -> None:
    ap = argparse.ArgumentParser()
    ap.add_argument("past", nargs="+", help="ended leagues, oldest first")
    ap.add_argument("--current", help="the running league (only its start is stored)")
    ap.add_argument("--guess", action="append", default=[],
                    help="LEAGUE=YYYY-MM-DD, a day the league existed (default: from poe.ninja history days)")
    a = ap.parse_args()
    log = lambda m: print(m, file=sys.stderr, flush=True)  # noqa: E731
    guesses = {
        "Runes of Aldur": 1780012800 + 7 * c.DAY,
        "Forbidden Rites": 1788480000 + 7 * c.DAY,
        "Conquerors of Wraeclast": 1797033600 + 7 * c.DAY,
    }
    for g in a.guess:
        name, day = g.split("=")
        guesses[name] = int(time.mktime(time.strptime(day, "%Y-%m-%d")))
    f = c.Fetcher()
    out = {"note": "Built by tools/build_leagues.py from GGG's Currency Exchange archive.",
           "days": DAYS, "leagues": [], "items": {}}
    table = json.loads(ITEMS.read_text(encoding="utf-8"))
    for league in a.past + ([a.current] if a.current else []):
        start = find_start(f, league, guesses[league])
        log(f"{league} starts {c.iso(start)}")
        out["leagues"].append({"name": league, "start": start, "past": league in a.past})
        if league not in a.past:
            continue
        days = build(f, league, start, log)
        for d, rows in days.items():
            for item, (div, vol) in rows.items():
                app_id = table.get(item, [item])[0]
                per = out["items"].setdefault(app_id, {}).setdefault(league, [[None] * DAYS, [None] * DAYS])
                # Two exchange ids can share an app id: keep the one that traded more that day.
                if per[1][d] is None or vol > per[1][d]:
                    per[0][d], per[1][d] = sig(div), round(vol)
    # Drop items that never traded meaningfully (under 100 Div on every day) to keep the file small.
    out["items"] = {k: v for k, v in out["items"].items()
                    if any(x is not None and x >= 100 for lg in v.values() for x in lg[1])}
    OUT.write_text(json.dumps(out, separators=(",", ":")), encoding="utf-8")
    log(f"wrote {OUT} ({OUT.stat().st_size / 1e3:.0f} KB, {len(out['items'])} items)")


if __name__ == "__main__":
    main()
