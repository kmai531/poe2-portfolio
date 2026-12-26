"""Walk-forward backtest of the "What to swap Divine into" model on poe.ninja daily history.

Reads the app's database (read-only). The history is downloaded by the app itself
(src-tauri/src/history.rs). Standard library only.

    python research/backtest.py [path/to/portfolio.sqlite3] [--league NAME]

What it measures, per league:
  1. Rank IC: Spearman correlation, across items on each day, between a signal known at the
     close of day t and the return from t to t+H (prices are in Divine, so a return is the
     excess over holding Divine). Mean IC, a t-stat on non-overlapping days, share of days > 0.
  2. Strategy: every H days buy the top-K items by the live score that have a positive
     expected net return, equal weight, pay the model's round-trip cost, hold H days.
     Compared with holding Divine (0) and with an equal-weight basket of every liquid item.
  3. Calibration: do items the model expects to do better actually do better?
  4. League phase: how the market and momentum behave by week of the league.

Nothing here is investment advice; it is a game-economy experiment with known biases: items
that vanished from poe.ninja mid-league are missing (survivorship), daily prices are poe.ninja
aggregates (not executable quotes), and costs are a model.
"""

from __future__ import annotations

import argparse
import math
import os
import sqlite3
import statistics
import sys
from collections import defaultdict

DAY = 86_400
# Must match src-tauri/src/recommend.rs
MIN_VOL = 500.0
MIN_PRICE = 0.005
CAP = 0.15
TAU = 0.01
SIGMA_FLOOR = 0.02
HORIZON = 3.0
COST_BASE = 0.01
COST_IMPACT = 0.5
LOOKBACK = 7  # daily returns the live model sees
TOP_K = 3
FWD_CLIP = 1.0  # cap single forward returns at +100% (manipulated spikes)


def cost(vol: float) -> float:
    return COST_BASE + COST_IMPACT / math.sqrt(max(vol, 1.0))


def live_model(prices: list[float], vol: float) -> tuple[float, float, float]:
    """Port of recommend::score on the last LOOKBACK+1 daily prices → (exp_net, score, sigma)."""
    rets = [prices[i] / prices[i - 1] - 1 for i in range(1, len(prices))]
    n = len(rets)
    m = sum(max(-CAP, min(CAP, r)) for r in rets) / n
    mean = sum(rets) / n
    sd = math.sqrt(sum((r - mean) ** 2 for r in rets) / (n - 1))
    sigma = max(sd, SIGMA_FLOOR)
    mu = m * TAU * TAU / (TAU * TAU + sigma * sigma / n)
    net = mu * HORIZON - cost(vol)
    return net, net / (sigma * math.sqrt(HORIZON)), sigma


def ranks(xs: list[float]) -> list[float]:
    order = sorted(range(len(xs)), key=lambda i: xs[i])
    r = [0.0] * len(xs)
    i = 0
    while i < len(order):
        j = i
        while j + 1 < len(order) and xs[order[j + 1]] == xs[order[i]]:
            j += 1
        avg = (i + j) / 2
        for k in range(i, j + 1):
            r[order[k]] = avg
        i = j + 1
    return r


def spearman(a: list[float], b: list[float]) -> float | None:
    if len(a) < 8:
        return None
    ra, rb = ranks(a), ranks(b)
    ma, mb = statistics.fmean(ra), statistics.fmean(rb)
    cov = sum((x - ma) * (y - mb) for x, y in zip(ra, rb))
    va = math.sqrt(sum((x - ma) ** 2 for x in ra))
    vb = math.sqrt(sum((y - mb) ** 2 for y in rb))
    return cov / (va * vb) if va and vb else None


def load(db: sqlite3.Connection, league: str):
    """item → {day: (div, vol)}, sorted list of days. Drops the newest (partial) day."""
    series: dict[str, dict[int, tuple[float, float | None]]] = defaultdict(dict)
    days: set[int] = set()
    for item, day, div, vol in db.execute(
        "SELECT item_id, day, div, vol FROM daily_prices WHERE league = ?", (league,)
    ):
        series[item][day] = (div, vol)
        days.add(day)
    ds = sorted(days)[:-1]
    return series, ds


def build_rows(series, ds):
    """One row per (day, item) where the live model has its inputs: signals + forward returns."""
    out = []
    for t_i, t in enumerate(ds):
        if t_i < LOOKBACK:
            continue
        window = ds[t_i - LOOKBACK : t_i + 1]
        for item, s in series.items():
            if item == "divine" or any(d not in s for d in window):
                continue
            div, vol = s[t]
            if vol is None or vol < MIN_VOL or div < MIN_PRICE:
                continue
            px = [s[d][0] for d in window]
            net, score, sigma = live_model(px, vol)
            fwd = {}
            for h in (1, 3, 7):
                if t_i + h < len(ds) and ds[t_i + h] in s:
                    fwd[h] = min(FWD_CLIP, s[ds[t_i + h]][0] / div - 1)
            out.append({
                "t_i": t_i, "item": item, "vol": vol, "net": net, "score": score,
                "mom1": px[-1] / px[-2] - 1, "mom3": px[-1] / px[-4] - 1, "mom7": px[-1] / px[0] - 1,
                "lowvol": -sigma, "liq": math.log10(vol), "fwd": fwd,
            })
    return out


SIGNALS = ["score", "net", "mom1", "mom3", "mom7", "lowvol", "liq"]


def ic_table(rows, h):
    by_day = defaultdict(list)
    for r in rows:
        if h in r["fwd"]:
            by_day[r["t_i"]].append(r)
    res = {}
    for sig in SIGNALS:
        ics = {}
        for d, rs in by_day.items():
            ic = spearman([r[sig] for r in rs], [r["fwd"][h] for r in rs])
            if ic is not None:
                ics[d] = ic
        if not ics:
            continue
        days = sorted(ics)
        nonover = [ics[d] for d in days[::h]]
        t = None
        if len(nonover) > 2 and statistics.stdev(nonover) > 0:
            t = statistics.fmean(nonover) / (statistics.stdev(nonover) / math.sqrt(len(nonover)))
        res[sig] = (statistics.fmean(ics.values()), t, sum(v > 0 for v in ics.values()) / len(ics), len(ics))
    return res


def strategy(rows, h, n_days):
    by_day = defaultdict(list)
    for r in rows:
        if h in r["fwd"]:
            by_day[r["t_i"]].append(r)
    live, basket, rand_like = [], [], []
    picks_made = 0
    for d in range(0, n_days, h):
        rs = by_day.get(d)
        if not rs:
            continue
        basket.append(statistics.fmean(r["fwd"][h] - cost(r["vol"]) for r in rs))
        cand = sorted((r for r in rs if r["net"] > 0), key=lambda r: -r["score"])[:TOP_K]
        if cand:
            picks_made += 1
            live.append(statistics.fmean(r["fwd"][h] - cost(r["vol"]) for r in cand))
        else:
            live.append(0.0)  # nothing has an edge: stay in Divine
        # Momentum without the model: top-K by mom3, same costs.
        top = sorted(rs, key=lambda r: -r["mom3"])[:TOP_K]
        rand_like.append(statistics.fmean(r["fwd"][h] - cost(r["vol"]) for r in top))
    return {"live model": live, "top-3 by 3d momentum": rand_like, "all liquid items": basket}, picks_made


def summarize(rets):
    if not rets:
        return None
    eq, peak, mdd = 1.0, 1.0, 0.0
    for r in rets:
        eq *= 1 + r
        peak = max(peak, eq)
        mdd = min(mdd, eq / peak - 1)
    sd = statistics.stdev(rets) if len(rets) > 1 else 0.0
    return {
        "n": len(rets), "mean": statistics.fmean(rets), "median": statistics.median(rets),
        "hit": sum(r > 0 for r in rets) / len(rets), "sharpe": statistics.fmean(rets) / sd if sd else None,
        "total": eq - 1, "mdd": mdd,
    }


def pct(x, d=2):
    return "—" if x is None else f"{x * 100:+.{d}f}%"


def num(x, d=2):
    return "—" if x is None else f"{x:+.{d}f}"


def report(db, league):
    series, ds = load(db, league)
    if len(ds) < LOOKBACK + 3:
        print(f"\n## {league}: only {len(ds)} full days, skipped\n")
        return
    rows = build_rows(series, ds)
    print(f"\n## {league}\n")
    print(f"{len(ds)} full days, {len(series)} items, {len(rows)} item-days with the model's inputs "
          f"(volume ≥ {MIN_VOL:.0f} Div/day).\n")

    print("### 1. Rank IC (signal at day t vs return t→t+H, vs Divine)\n")
    print("| signal | H=1 IC | t | >0 | H=3 IC | t | >0 | H=7 IC | t | >0 |")
    print("|---|---|---|---|---|---|---|---|---|---|")
    tabs = {h: ic_table(rows, h) for h in (1, 3, 7)}
    for sig in SIGNALS:
        cells = []
        for h in (1, 3, 7):
            v = tabs[h].get(sig)
            cells += ["—", "—", "—"] if v is None else [f"{v[0]:+.3f}", num(v[1], 1), f"{v[2]:.0%}"]
        print(f"| {sig} | " + " | ".join(cells) + " |")

    print(f"\n### 2. Strategy, rebalanced every 3 days, after the model's costs\n")
    strat, picks = strategy(rows, 3, len(ds))
    print("| strategy | periods | mean | median | hit | mean/sd | total | max drawdown |")
    print("|---|---|---|---|---|---|---|---|")
    for name, rets in strat.items():
        s = summarize(rets)
        if s:
            print(f"| {name} | {s['n']} | {pct(s['mean'])} | {pct(s['median'])} | {s['hit']:.0%} | "
                  f"{num(s['sharpe'])} | {pct(s['total'], 1)} | {s['mdd'] * 100:.1f}% |")
    print(f"| hold Divine | — | +0.00% | +0.00% | — | — | +0.0% | 0.0% |")
    print(f"\nThe live model found something with a positive expected edge in {picks} of "
          f"{len(strat['live model'])} periods (otherwise it holds Divine).\n")

    print("### 3. Calibration (H=3): predicted net vs realized net\n")
    pts = [(r["net"], r["fwd"][3] - cost(r["vol"])) for r in rows if 3 in r["fwd"]]
    pts.sort()
    q = 5
    print("| predicted quintile | predicted net | realized net (mean) | realized (median) | n |")
    print("|---|---|---|---|---|")
    for k in range(q):
        chunk = pts[k * len(pts) // q : (k + 1) * len(pts) // q]
        if chunk:
            print(f"| Q{k + 1} | {pct(statistics.fmean(c[0] for c in chunk))} | "
                  f"{pct(statistics.fmean(c[1] for c in chunk))} | {pct(statistics.median(c[1] for c in chunk))} | {len(chunk)} |")

    print("\n### 4. League phase\n")
    print("| league days | items' mean 3d return vs Divine | median | IC of 3d momentum (H=3) | days |")
    print("|---|---|---|---|---|")
    phases = [(0, 14), (14, 28), (28, 56), (56, 10_000)]
    for lo, hi in phases:
        rs = [r for r in rows if lo <= r["t_i"] < hi and 3 in r["fwd"]]
        if not rs:
            continue
        by_day = defaultdict(list)
        for r in rs:
            by_day[r["t_i"]].append(r)
        ics = [x for x in (spearman([r["mom3"] for r in v], [r["fwd"][3] for r in v]) for v in by_day.values()) if x is not None]
        print(f"| {lo}–{min(hi, len(ds))} | {pct(statistics.fmean(r['fwd'][3] for r in rs))} | "
              f"{pct(statistics.median(r['fwd'][3] for r in rs))} | {num(statistics.fmean(ics), 3) if ics else '—'} | {len(by_day)} |")


def spreads(db):
    print("\n## Measured cross-pair gap vs the cost model\n")
    print("Gap = |direct Divine-pair rate ÷ overview price − 1|, for items poe.ninja prices through\n"
          "another pair (Chaos/Exalted), on days where both exist. A rough proxy for what swapping\n"
          "straight from Divine costs versus the quoted price.\n")
    print("| daily volume (Div) | median gap | model round-trip cost | n |")
    print("|---|---|---|---|")
    buckets = [(500, 2000), (2000, 10_000), (10_000, 50_000), (50_000, 1e12)]
    rows = db.execute(
        "SELECT div, div_direct, vol FROM daily_prices WHERE div_direct IS NOT NULL AND vol IS NOT NULL AND vol >= ?",
        (MIN_VOL,),
    ).fetchall()
    for lo, hi in buckets:
        g = [abs(dd / d - 1) for d, dd, v in rows if lo <= v < hi and d > 0 and abs(dd / d - 1) > 1e-9]
        if g:
            mid = math.sqrt(lo * min(hi, 200_000))
            print(f"| {lo:,.0f}–{'∞' if hi > 1e11 else f'{hi:,.0f}'} | {pct(statistics.median(g))} | {pct(cost(mid))} | {len(g)} |")


def main():
    sys.stdout.reconfigure(encoding="utf-8")  # Windows consoles default to cp1252
    ap = argparse.ArgumentParser()
    default = os.path.join(os.environ.get("APPDATA", ""), "app.poe2portfolio.desktop", "portfolio.sqlite3")
    ap.add_argument("db", nargs="?", default=default)
    ap.add_argument("--league", action="append")
    a = ap.parse_args()
    db = sqlite3.connect(f"file:{a.db}?mode=ro", uri=True)
    leagues = a.league or [r[0] for r in db.execute(
        "SELECT league FROM daily_prices GROUP BY league ORDER BY MIN(day)")]
    print("# Backtest of the swap model on poe.ninja daily history")
    print(f"\nModel: τ={TAU}, σ floor={SIGMA_FLOOR}, horizon={HORIZON:.0f}d, cost={COST_BASE}+{COST_IMPACT}/√vol, "
          f"lookback={LOOKBACK} daily returns, top-{TOP_K}, forward returns capped at +{FWD_CLIP:.0%}.")
    for lg in leagues:
        report(db, lg)
    spreads(db)


if __name__ == "__main__":
    main()
