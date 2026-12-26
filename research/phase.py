"""When is it safer to hold items than Divine? Forward returns of liquid-item baskets by league day.

    python research/phase.py [path/to/portfolio.sqlite3]

For every league day d and holding period H (7 / 14 days): an equal-weight basket of the items
that trade at least MIN_VOL Divine/day on day d, held from d to d+H, minus one round trip at the
measured cost for that liquidity. Prices are in Divine, so 0 = same as holding Divine.
"Preserve value" view: we report the median, the share of start days that lost vs Divine, and
the 10th percentile (a bad-but-plausible outcome), not just the mean.

Second part: a nightly rule with a no-trade band. Each night, hold the liquid basket only if the
league is young enough (day < D); switching costs one round trip. Compared with always holding
Divine and with always holding the basket, across leagues, for a few D (to see how sensitive it is).
"""

from __future__ import annotations

import math
import os
import sqlite3
import statistics
import sys
from collections import defaultdict

TIERS = [(10_000, 0.03), (2_000, 0.06)]  # (min daily volume in Div, measured round-trip cost)
FWD_CLIP = 1.0


def load(db, league):
    s = defaultdict(dict)
    days = set()
    for item, day, div, vol in db.execute("SELECT item_id, day, div, vol FROM daily_prices WHERE league=?", (league,)):
        s[item][day] = (div, vol)
        days.add(day)
    return s, sorted(days)[:-1]  # newest day is partial


def basket_ret(s, ds, i, j, min_vol):
    """Equal-weight return of items liquid on day ds[i], held to ds[j]."""
    rs = []
    for item, h in s.items():
        if item == "divine" or ds[i] not in h or ds[j] not in h:
            continue
        div, vol = h[ds[i]]
        if vol is None or vol < min_vol or div <= 0:
            continue
        rs.append(min(FWD_CLIP, h[ds[j]][0] / div - 1))
    return (statistics.fmean(rs), len(rs)) if len(rs) >= 5 else (None, len(rs))


def pct(x):
    return "—" if x is None else f"{x * 100:+.1f}%"


def phase_table(s, ds, min_vol, cost, H):
    buckets = [(0, 7), (7, 14), (14, 21), (21, 28), (28, 42), (42, 70), (70, 10_000)]
    print(f"\n**Hold {H} days, items ≥ {min_vol:,} Div/day, round trip {cost:.0%}**\n")
    print("| start day | median | lost vs Divine | 10th pct | mean | start days | avg items |")
    print("|---|---|---|---|---|---|---|")
    for lo, hi in buckets:
        rs, ns = [], []
        for i in range(lo, min(hi, len(ds) - H)):
            r, n = basket_ret(s, ds, i, i + H, min_vol)
            if r is not None:
                rs.append(r - cost)
                ns.append(n)
        if len(rs) < 2:
            continue
        rs.sort()
        p10 = rs[max(0, int(len(rs) * 0.1) - 0)] if len(rs) >= 10 else rs[0]
        print(f"| {lo}–{min(hi, len(ds)) - 1} | {pct(statistics.median(rs))} | {sum(r < 0 for r in rs) / len(rs):.0%} | "
              f"{pct(p10)} | {pct(statistics.fmean(rs))} | {len(rs)} | {statistics.fmean(ns):.0f} |")


def nightly(s, ds, min_vol, cost, D):
    """Value multiple (vs Divine = 1.0) of: hold basket while day < D, else Divine; rebalanced daily
    into the current liquid set at no extra cost (a simplification), one round trip per switch."""
    eq, peak, mdd, inside = 1.0, 1.0, 0.0, False
    for i in range(len(ds) - 1):
        want = i < D
        if want and not inside:
            eq *= 1 - cost / 2
        if inside and not want:
            eq *= 1 - cost / 2
        inside = want
        if inside:
            r, _ = basket_ret(s, ds, i, i + 1, min_vol)
            eq *= 1 + (r or 0.0)
        peak = max(peak, eq)
        mdd = min(mdd, eq / peak - 1)
    if inside:
        eq *= 1 - cost / 2
    return eq - 1, mdd


def main():
    sys.stdout.reconfigure(encoding="utf-8")
    path = sys.argv[1] if len(sys.argv) > 1 else os.path.join(os.environ.get("APPDATA", ""), "app.poe2portfolio.desktop", "portfolio.sqlite3")
    db = sqlite3.connect(f"file:{path}?mode=ro", uri=True)
    leagues = [r[0] for r in db.execute("SELECT league FROM daily_prices GROUP BY league ORDER BY MIN(day)")]
    data = {lg: load(db, lg) for lg in leagues}
    print("# Liquid items vs Divine by league phase")
    for lg in leagues:
        s, ds = data[lg]
        print(f"\n## {lg} ({len(ds)} full days)")
        for min_vol, cost in TIERS:
            for H in (7, 14):
                if len(ds) > H + 2:
                    phase_table(s, ds, min_vol, cost, H)
    print("\n# Nightly rule: hold the liquid basket while league day < D, otherwise Divine\n")
    print("Items ≥ 10,000 Div/day, 3% round trip. Result vs always holding Divine (0%).\n")
    Ds = [0, 7, 14, 21, 28, 42, 10_000]
    print("| league | " + " | ".join("always" if D == 10_000 else ("never" if D == 0 else f"D={D}") for D in Ds) + " |")
    print("|---|" + "---|" * len(Ds))
    for lg in leagues:
        s, ds = data[lg]
        cells = []
        for D in Ds:
            tot, mdd = nightly(s, ds, 10_000, 0.03, D)
            cells.append(f"{pct(tot)} (dd {mdd * 100:.0f}%)")
        print(f"| {lg} | " + " | ".join(cells) + " |")


def curve(s, ds, H, min_vol=10_000, cost=0.03):
    """Net H-day basket return for each league day (None where it can't be computed)."""
    out = []
    for i in range(len(ds)):
        if i + H >= len(ds):
            out.append(None)
            continue
        r, _ = basket_ret(s, ds, i, i + H, min_vol)
        out.append(None if r is None else r - cost)
    return out


def exposure(curves, d, window=3):
    """The v2 rule (mirrors src-tauri/src/regime.rs): share of past leagues whose 14-day liquid
    basket beat Divine after costs around this league day (median over d±window)."""
    votes = []
    for c in curves:
        vals = [c[i] for i in range(max(0, d - window), d + window + 1) if i < len(c) and c[i] is not None]
        if len(vals) >= 3:
            votes.append(statistics.median(vals) > 0)
    return (sum(votes) / len(votes)) if votes else 0.0


def leave_one_out(data, past):
    print("\n# Leave-one-league-out: follow the rule built only from the *other* leagues\n")
    print("Nightly; exposure from the rule; 1.5% per side on exposure changes; items ≥ 10,000 Div/day.\n")
    print("| league | follow rule | max drawdown | always basket | max drawdown | days in items |")
    print("|---|---|---|---|---|---|")
    curves = {lg: curve(*data[lg], 14) for lg in past}
    for lg in past:
        s, ds = data[lg]
        others = [curves[o] for o in past if o != lg]
        res = {}
        for name in ("follow", "always"):
            eq, peak, mdd, e_prev, inside_days = 1.0, 1.0, 0.0, 0.0, 0
            for i in range(len(ds) - 1):
                e = exposure(others, i) if name == "follow" else 1.0
                eq *= 1 - 0.015 * abs(e - e_prev)
                e_prev = e
                r, _ = basket_ret(s, ds, i, i + 1, 10_000)
                eq *= 1 + e * (r or 0.0)
                inside_days += e > 0
                peak = max(peak, eq)
                mdd = min(mdd, eq / peak - 1)
            eq *= 1 - 0.015 * e_prev
            res[name] = (eq - 1, mdd, inside_days)
        f, a = res["follow"], res["always"]
        print(f"| {lg} | {pct(f[0])} | {f[1] * 100:.0f}% | {pct(a[0])} | {a[1] * 100:.0f}% | {f[2]} of {len(ds) - 1} |")
    # What the rule says now, for each league day, from all past leagues.
    print("\nExposure by league day from all past leagues: " + ", ".join(
        f"d{d}={exposure(list(curves.values()), d):.1f}" for d in range(0, 70, 7)))


if __name__ == "__main__":
    main()
    _db = sqlite3.connect(f"file:{os.path.join(os.environ.get('APPDATA', ''), 'app.poe2portfolio.desktop', 'portfolio.sqlite3')}?mode=ro", uri=True)
    _leagues = [r[0] for r in _db.execute("SELECT league FROM hist_leagues")]
    leave_one_out({lg: load(_db, lg) for lg in _leagues}, _leagues)
