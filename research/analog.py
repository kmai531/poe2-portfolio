"""Does an item's path in past leagues predict its path in the next one? ("league analog")

Reads the app's database (read-only): poe.ninja daily history per league, which the v2 app
downloaded into `daily_prices`. Standard library only.

    python research/analog.py [path/to/portfolio.sqlite3] [--out results.md]

Signal: for item i at league day d, the return of i in a *source* league from day d to d+H.
Target: the return of i in a later league over the same league days. Prices are in Divine, so
a return is the excess over holding Divine. Out of sample by construction: a source league
always ended before the target one started.

Measured, per (source -> target) and horizon H:
  1. Rank IC: Spearman correlation across items, per day d, between the analog and the
     realized return. Mean, t-stat over non-overlapping days (every H days), share > 0, and
     the same split by league phase. Baselines: own past H-day return (momentum).
  2. Agreement: when two source leagues agree, is the analog better?
  3. Strategy: every H days buy the top-K items by analog, equal weight, hold H days, pay a
     round-trip cost; compared with an equal-weight basket of every liquid item and with
     holding Divine. Also the bottom-K (what the analog says to sell).

Known biases: items that vanished from poe.ninja are missing (survivorship); daily prices are
poe.ninja aggregates, not executable quotes; patches change drops and uses between leagues.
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
MIN_VOL = 500.0  # Divine traded per day, in the target league on day d
MIN_PRICE = 0.005
K = 5
HORIZONS = (3, 7, 14)
MAX_DAY = 90  # compare the first 90 days: FR lasted 94, and RoA thinned out after FR began
PHASES = ((0, 7), (7, 14), (14, 28), (28, 56), (56, 90))


def cost(vol: float) -> float:
    """Round-trip cost as a fraction, from the measured cross-pair gap (results-2026-12-26.md)."""
    if vol < 2_000:
        return 0.09
    if vol < 10_000:
        return 0.06
    if vol < 50_000:
        return 0.03
    return 0.015


CATS: dict[str, str] = {}


def load(path: str):
    db = sqlite3.connect(f"file:{path}?mode=ro", uri=True)
    CATS.update(db.execute("select item_id, cat from hist_fetch"))
    series: dict[str, dict[str, dict[int, tuple[float, float]]]] = defaultdict(lambda: defaultdict(dict))
    start: dict[str, int] = {}
    for lg, (d0,) in ((lg, db.execute("select min(day) from daily_prices where league=?", (lg,)).fetchone())
                      for (lg,) in db.execute("select distinct league from daily_prices")):
        start[lg] = d0
    for lg, item, day, div, vol in db.execute("select league, item_id, day, div, vol from daily_prices"):
        if div and div > 0:
            series[lg][item][(day - start[lg]) // DAY] = (div, vol or 0.0)
    names = dict(db.execute("select item_id, name from items"))
    return series, start, names


def ret(s: dict[int, tuple[float, float]], a: int, b: int) -> float | None:
    if a in s and b in s:
        return math.log(s[b][0] / s[a][0])
    return None


def rank(xs: list[float]) -> list[float]:
    order = sorted(range(len(xs)), key=lambda i: xs[i])
    r = [0.0] * len(xs)
    i = 0
    while i < len(order):
        j = i
        while j + 1 < len(order) and xs[order[j + 1]] == xs[order[i]]:
            j += 1
        for k in range(i, j + 1):
            r[order[k]] = (i + j) / 2
        i = j + 1
    return r


def spearman(x: list[float], y: list[float]) -> float | None:
    if len(x) < 10:
        return None
    rx, ry = rank(x), rank(y)
    mx, my = statistics.fmean(rx), statistics.fmean(ry)
    sx = math.sqrt(sum((a - mx) ** 2 for a in rx))
    sy = math.sqrt(sum((b - my) ** 2 for b in ry))
    if not sx or not sy:
        return None
    return sum((a - mx) * (b - my) for a, b in zip(rx, ry)) / (sx * sy)


def summarize(ics: dict[int, float], h: int) -> tuple:
    if not ics:
        return (None, None, None, 0)
    mean = statistics.fmean(ics.values())
    # t-stat on non-overlapping days only
    days = sorted(ics)
    nonover = [ics[d] for d in days if (d - days[0]) % h == 0]
    t = (statistics.fmean(nonover) / (statistics.stdev(nonover) / math.sqrt(len(nonover)))
         if len(nonover) > 2 and statistics.stdev(nonover) > 0 else None)
    pos = sum(v > 0 for v in ics.values()) / len(ics)
    return (mean, t, pos, len(nonover))


def fmt(v, pct=False, sign=True, d=3):
    if v is None:
        return "—"
    if pct:
        return f"{v * 100:+.1f}%" if sign else f"{v * 100:.0f}%"
    return f"{v:+.{d}f}" if sign else f"{v:.{d}f}"


def study(series, sources: list[str], target: str, h: int, last_day: int):
    """Per day d: (items, analog signal, momentum, realized, target volume)."""
    tgt = series[target]
    rows = {}
    for d in range(0, last_day - h + 1):
        xs = []
        for item, s in tgt.items():
            if d not in s or d + h not in s:
                continue
            p, vol = s[d]
            if vol < MIN_VOL or p < MIN_PRICE:
                continue
            an = []
            for src in sources:
                ss = series[src].get(item, {})
                r = ret(ss, d, d + h)
                if r is not None and ss[d][1] >= MIN_VOL:
                    an.append(r)
            if len(an) != len(sources):
                continue
            real = ret(s, d, d + h)
            mom = ret(s, d - h, d) if d >= h else None
            xs.append((item, an, mom, real, vol, CATS.get(item, "?")))
        if len(xs) >= 10:
            rows[d] = xs
    return rows


def ic_by(rows, pick) -> dict[int, float]:
    out = {}
    for d, xs in rows.items():
        pairs = [(pick(x), x[3]) for x in xs if pick(x) is not None]
        v = spearman([a for a, _ in pairs], [b for _, b in pairs]) if len(pairs) >= 10 else None
        if v is not None:
            out[d] = v
    return out


def ic_within_cat(rows) -> dict[int, float]:
    """IC of the analog after removing each category's mean, from both signal and return."""
    out = {}
    for d, xs in rows.items():
        by = defaultdict(list)
        for x in xs:
            by[x[5]].append(x)
        sig, real = [], []
        for grp in by.values():
            if len(grp) < 3:
                continue
            ms = statistics.fmean(statistics.fmean(x[1]) for x in grp)
            mr = statistics.fmean(x[3] for x in grp)
            sig += [statistics.fmean(x[1]) - ms for x in grp]
            real += [x[3] - mr for x in grp]
        v = spearman(sig, real)
        if v is not None:
            out[d] = v
    return out


def ic_beyond_mom(rows) -> dict[int, float]:
    """IC of the analog's rank after regressing out the momentum rank."""
    out = {}
    for d, xs in rows.items():
        xs = [x for x in xs if x[2] is not None]
        if len(xs) < 10:
            continue
        ra, rm = rank([statistics.fmean(x[1]) for x in xs]), rank([x[2] for x in xs])
        ma, mm = statistics.fmean(ra), statistics.fmean(rm)
        vm = sum((b - mm) ** 2 for b in rm)
        beta = sum((a - ma) * (b - mm) for a, b in zip(ra, rm)) / vm if vm else 0.0
        v = spearman([a - beta * (b - mm) for a, b in zip(ra, rm)], [x[3] for x in xs])
        if v is not None:
            out[d] = v
    return out


def quintiles(rows, h: int):
    """Every h days: each analog quintile's mean return minus the all-item mean (same cost on both)."""
    ex = defaultdict(list)
    raw = defaultdict(list)
    for d in sorted(rows):
        if d % h:
            continue
        xs = sorted(rows[d], key=lambda x: statistics.fmean(x[1]))
        if len(xs) < 15:
            continue
        net = lambda x: min(math.exp(x[3]) - 1, 1.0) - cost(x[4])
        allm = statistics.fmean(net(x) for x in xs)
        n = len(xs)
        for q in range(5):
            grp = xs[q * n // 5:(q + 1) * n // 5]
            ex[q].append(statistics.fmean(net(x) for x in grp) - allm)
            raw[q].append(statistics.fmean(net(x) for x in grp))
    return ex, raw


def strategy(rows, h: int, signal):
    """Every h days: top-K and bottom-K by signal vs the basket, after costs (top-K only)."""
    top, bot, basket = [], [], []
    for d in sorted(rows):
        if d % h:
            continue
        xs = [x for x in rows[d] if signal(x) is not None]
        if len(xs) < 3 * K:
            continue
        xs.sort(key=signal)
        simple = lambda x: min(math.exp(x[3]) - 1, 1.0)
        top.append(statistics.fmean(simple(x) - cost(x[4]) for x in xs[-K:]))
        bot.append(statistics.fmean(simple(x) for x in xs[:K]))
        basket.append(statistics.fmean(simple(x) for x in xs))
    return top, bot, basket


def stats(r: list[float]) -> str:
    if not r:
        return "| — | — | — | — | — |"
    total = 1.0
    for x in r:
        total *= 1 + x
    hit = sum(x > 0 for x in r) / len(r)
    return f"| {len(r)} | {fmt(statistics.fmean(r), True)} | {fmt(statistics.median(r), True)} | {fmt(hit, True, False)} | {fmt(total - 1, True)} |"


def main() -> None:
    ap = argparse.ArgumentParser()
    ap.add_argument("db", nargs="?", default=os.path.join(os.environ.get("APPDATA", ""), "app.poe2portfolio.desktop", "portfolio.sqlite3"))
    ap.add_argument("--out")
    a = ap.parse_args()
    series, start, names = load(a.db)
    leagues = sorted(start, key=start.get)
    if len(leagues) < 2:
        sys.exit("need at least two leagues of history")
    span = {lg: max(max(s) for s in series[lg].values() if s) for lg in leagues}
    print(f"leagues (oldest first): " + ", ".join(f"{lg} ({span[lg] + 1} days, {len(series[lg])} items)" for lg in leagues), file=sys.stderr)

    out = ["# League analog: does an item's path in past leagues predict the next league?", ""]
    out += ["Signal: the item's return over the same league days in an earlier league. Rank IC is",
            "the Spearman correlation across liquid items (≥ 500 Div/day) between that and the",
            "realized return, per day; t-stat on non-overlapping days. Returns are vs Divine.", ""]
    tests = []
    for i in range(1, len(leagues)):
        tgt = leagues[i]
        for j in range(i):
            tests.append(([leagues[j]], tgt))
        if i >= 2:
            tests.append((leagues[:i], tgt))
    for srcs, tgt in tests:
        last = min(span[tgt], MAX_DAY, *(span[s] for s in srcs))
        label = " + ".join(srcs) + f" → {tgt}"
        out += [f"## {label}", "", f"League days 0–{last}.", ""]
        out += ["| H | analog IC | t | >0 | within category | beyond momentum | momentum IC | t | items/day | independent days |", "|---|---|---|---|---|---|---|---|---|---|"]
        phase_rows = []
        quint_rows = []
        strat_rows = []
        for h in HORIZONS:
            rows = study(series, srcs, tgt, h, last)
            if not rows:
                continue
            an = ic_by(rows, lambda x: statistics.fmean(x[1]))
            mo = ic_by(rows, lambda x: x[2])
            sa, sm = summarize(an, h), summarize(mo, h)
            n = statistics.fmean(len(v) for v in rows.values())
            wc, bm = summarize(ic_within_cat(rows), h), summarize(ic_beyond_mom(rows), h)
            out.append(f"| {h}d | {fmt(sa[0])} | {fmt(sa[1], d=1)} | {fmt(sa[2], True, False)} | {fmt(wc[0])} (t {fmt(wc[1], d=1)}) | {fmt(bm[0])} (t {fmt(bm[1], d=1)}) | {fmt(sm[0])} | {fmt(sm[1], d=1)} | {n:.0f} | {sa[3]} |")
            qex, qraw = quintiles(rows, h)
            if qex:
                quint_rows.append(f"| {h}d | " + " | ".join(f"{fmt(statistics.fmean(qraw[q]), True)} ({fmt(statistics.fmean(qex[q]), True)})" for q in range(5)) + f" | {len(qex[0])} |")
            for lo, hi in PHASES:
                sub = {d: v for d, v in an.items() if lo <= d < hi}
                if sub:
                    phase_rows.append(f"| {h}d | {lo}–{hi} | {fmt(statistics.fmean(sub.values()))} | {fmt(sum(v > 0 for v in sub.values()) / len(sub), True, False)} | {len(sub)} |")
            if len(srcs) == 2:
                agree = ic_by(rows, lambda x: statistics.fmean(x[1]) if (x[1][0] > 0) == (x[1][1] > 0) else None)
                dis = ic_by(rows, lambda x: statistics.fmean(x[1]) if (x[1][0] > 0) != (x[1][1] > 0) else None)
                out.append(f"|  | agree: {fmt(summarize(agree, h)[0])} | | | disagree: {fmt(summarize(dis, h)[0])} | | | | |")
            top, bot, bas = strategy(rows, h, lambda x: statistics.fmean(x[1]))
            strat_rows.append((h, top, bot, bas))
        out += ["", "Analog quintiles, Q1 = lowest analog: mean net return per period after round-trip cost, (in brackets: minus the all-item mean after the same cost):", "",
                "| H | Q1 | Q2 | Q3 | Q4 | Q5 | periods |", "|---|---|---|---|---|---|---|"] + quint_rows
        out += ["", "By league phase (analog IC):", "", "| H | league days | IC | >0 | days |", "|---|---|---|---|---|"] + phase_rows
        out += ["", f"Strategy: every H days buy the top {K} by analog (after round-trip cost from the measured gap: 9% under 2k Div/day, 6% under 10k, 3% under 50k, 1.5% above), vs the bottom {K} and every liquid item (no cost):", "",
                "| H | basket | periods | mean | median | hit | compounded |", "|---|---|---|---|---|---|---|"]
        for h, top, bot, bas in strat_rows:
            for nm, r in ((f"top {K}, after cost", top), (f"bottom {K}", bot), ("all liquid", bas)):
                out.append(f"| {h}d | {nm} " + stats(r))
        out.append("")

    # Repeatability: items whose path in the two oldest leagues looked alike.
    if len(leagues) >= 2:
        a1, a2 = leagues[0], leagues[1]
        last = min(span[a1], span[a2], MAX_DAY)
        out += [f"## Path repeatability, {a1} vs {a2}", "",
                "Per item: correlation of weekly log returns (days 0–" + str(last) + ") between the two leagues.", ""]
        cors = []
        for item in set(series[a1]) & set(series[a2]):
            x, y = [], []
            for d in range(0, last - 7 + 1, 7):
                r1, r2 = ret(series[a1][item], d, d + 7), ret(series[a2][item], d, d + 7)
                if r1 is not None and r2 is not None:
                    x.append(r1)
                    y.append(r2)
            if len(x) >= 6 and statistics.pstdev(x) and statistics.pstdev(y):
                vol = statistics.fmean(v for _, v in series[a2][item].values())
                cors.append((statistics.correlation(x, y), item, len(x), vol))
        cors.sort()
        qs = statistics.quantiles([c[0] for c in cors], n=4)
        out += [f"{len(cors)} items with ≥ 6 comparable weeks. Correlation quartiles: {qs[0]:+.2f} / {qs[1]:+.2f} / {qs[2]:+.2f}.",
                f"Share above +0.5: {sum(c[0] > 0.5 for c in cors) / len(cors) * 100:.0f}%; below 0: {sum(c[0] < 0 for c in cors) / len(cors) * 100:.0f}%.", "",
                "Most alike (mean daily volume ≥ 2,000 Div in the later league):", "", "| item | corr | weeks |", "|---|---|---|"]
        for c, item, n, vol in [c for c in reversed(cors) if c[3] >= 2000][:12]:
            out.append(f"| {names.get(item, item)} | {c:+.2f} | {n} |")
        out.append("")
    text = "\n".join(out)
    if a.out:
        with open(a.out, "w", encoding="utf-8") as f:
            f.write(text)
    sys.stdout.buffer.write(text.encode("utf-8"))


if __name__ == "__main__":
    main()
