"""Tests for collect.py. Run: python -m unittest discover backend"""
import argparse
import json
import tempfile
import unittest
from pathlib import Path

import collect as c

P = "Metadata/Items/"
DIV, EX, CHAOS = P + c.DIV, P + c.EX, P + c.CHAOS
X = P + "Currency/SomeOrb"


def mk(league, a, b, va, vb, sa=(0, 0), sb=(0, 0), ra=None, rb=None):
    return {"league": league, "market_pair": [a, b],
            "volume_traded": {a: va, b: vb},
            "lowest_stock": {a: sa[0], b: sb[0]}, "highest_stock": {a: sa[1], b: sb[1]},
            "lowest_ratio": {a: (ra or (1, 1))[0], b: (rb or (1, 1))[0]},
            "highest_ratio": {a: (ra or (1, 1))[1], b: (rb or (1, 1))[1]}}


def hour_markets(league="L", x_chaos=50):
    """25 chaos and 380 exalted per Divine; SomeOrb at 0.2 div (via chaos and ex)."""
    return [
        mk(league, CHAOS, DIV, 2500, 100),
        mk(league, DIV, EX, 100, 38000),
        mk(league, X, CHAOS, 10, x_chaos, sa=(40, 60), sb=(100, 300), ra=(1, 1), rb=(4, 6)),
        mk(league, X, EX, 5, 380),
        mk(league, P + "Currency/Unsold", DIV, 0, 0, sa=(5, 5)),
        mk("Standard", X, DIV, 1, 9),
        mk("Friends League (PL12345)", X, DIV, 1, 9),
    ]


class Pricing(unittest.TestCase):
    def test_prices_through_each_base_with_that_hours_rates(self):
        rows = c.league_hour(c.split_hour(hour_markets())["L"])
        self.assertAlmostEqual(rows[c.CHAOS]["div"], 1 / 25)
        self.assertAlmostEqual(rows[c.EX]["div"], 1 / 380)
        x = rows["Currency/SomeOrb"]
        self.assertAlmostEqual(x["div"], 0.2)
        self.assertAlmostEqual(x["vol"], 15 * 0.2)          # 10 + 5 units traded
        # supply: chaos pair mid 50 + ex pair 0; demand: chaos mid 200 = 8 div
        self.assertAlmostEqual(x["supply"], 50)
        self.assertAlmostEqual(x["demand"], 200 / 25)
        self.assertAlmostEqual(x["range"], 6 / 4 - 1)

    def test_untraded_items_and_permanent_leagues_are_left_out(self):
        by = c.split_hour(hour_markets())
        self.assertEqual(set(by), {"L"})                    # no Standard, no private league
        self.assertNotIn("Currency/Unsold", c.league_hour(by["L"]))

    def test_divine_has_no_depth_figures(self):
        d = c.league_hour(c.split_hour(hour_markets())["L"])[c.DIV]
        self.assertEqual(d["div"], 1.0)
        self.assertIsNone(d["supply"])
        self.assertEqual(c.fmt(d["supply"]), "")


class FakeCDN:
    """Hourly digests from `start` until `stop`; then the stream end."""

    def __init__(self, stop, price=lambda t: 50):
        self.stop, self.price, self.calls = stop, price, []

    def hour(self, t):
        self.calls.append(t)
        if t >= self.stop:
            return t, []
        return t + c.HOUR, hour_markets(x_chaos=self.price(t))

    def json(self, url):
        raise AssertionError("no network in tests")


def args(data, **kw):
    a = dict(data=str(data), live_from="2026-12-10", backfill=None,
             max_hours=1000, budget=60, no_names=True)
    a.update(kw)
    return argparse.Namespace(**a)


class Run(unittest.TestCase):
    T0 = c.parse_day("2026-12-10")

    def test_collects_resumes_and_is_idempotent(self):
        with tempfile.TemporaryDirectory() as d:
            root = Path(d)
            stop = self.T0 + 30 * c.HOUR
            # Price doubles after the first day, so the 24h change is +100%.
            cdn = FakeCDN(stop, price=lambda t: 50 if t < self.T0 + 6 * c.HOUR else 100)
            s = c.run(args(root, max_hours=10), fetcher=cdn, log=lambda *_: None)
            self.assertEqual(s["hours"], 10)
            s = c.run(args(root), fetcher=cdn, log=lambda *_: None)
            self.assertEqual(s["hours"], 20)
            self.assertIsNone(s["error"])
            s = c.run(args(root), fetcher=cdn, log=lambda *_: None)
            self.assertEqual(s["hours"], 0)               # caught up

            rows = c.read_csv(root / "hourly" / "l" / "2026-12.csv.gz")
            self.assertEqual(len(rows), 30 * 4)            # div, ex, chaos, SomeOrb
            self.assertEqual(len({(r["hour"], r["item"]) for r in rows}), len(rows))
            # Unmeasured is blank; a measured empty book is a real 0.
            self.assertEqual({r["supply"] for r in rows if r["item"] == c.DIV}, {""})
            self.assertEqual({r["supply"] for r in rows if r["item"] == "Currency/SomeOrb"}, {"50"})

            latest = json.loads((root / "latest.json").read_text(encoding="utf-8"))
            self.assertEqual(latest["league"], "L")
            self.assertAlmostEqual(latest["divine"]["chaos"], 25)
            orb = latest["items"]["Currency/SomeOrb"]
            self.assertEqual(orb["hours24"], 24)
            self.assertGreater(orb["price"], 0.3)
            self.assertIsNone(orb["ch7d"])                 # no data a week back

            day = c.read_csv(root / "daily" / "l.csv.gz")
            self.assertEqual({r["day"] for r in day}, {str(self.T0), str(self.T0 + c.DAY)})

    def test_backfill_runs_after_live_and_finishes(self):
        with tempfile.TemporaryDirectory() as d:
            root = Path(d)
            cdn = FakeCDN(self.T0 + 2 * c.HOUR)
            a = args(root, backfill="2026-12-01,2026-12-01T03:00")
            s = c.run(a, fetcher=cdn, log=lambda *_: None)
            self.assertEqual(s["hours"], 5)
            self.assertEqual(s["backfill_left_h"], 0)
            self.assertEqual(cdn.calls[:3], [self.T0, self.T0 + c.HOUR, self.T0 + 2 * c.HOUR])
            state = json.loads((root / "state.json").read_text(encoding="utf-8"))
            self.assertEqual(state["back"], [])

    def test_a_failed_fetch_keeps_earlier_hours(self):
        with tempfile.TemporaryDirectory() as d:
            root = Path(d)
            cdn = FakeCDN(self.T0 + 10 * c.HOUR)
            real = cdn.hour

            def flaky(t):
                if t == self.T0 + 3 * c.HOUR:
                    raise OSError("network down")
                return real(t)
            cdn.hour = flaky
            s = c.run(args(root), fetcher=cdn, log=lambda *_: None)
            self.assertEqual((s["hours"], s["next"]), (3, c.iso(self.T0 + 3 * c.HOUR)))
            self.assertIn("network down", s["error"])
            cdn.hour = real
            s = c.run(args(root), fetcher=cdn, log=lambda *_: None)
            self.assertEqual(s["hours"], 7)


class Snapshot(unittest.TestCase):
    def test_changes_compare_full_day_windows(self):
        rows = []
        for h in range(48):
            price = 1.0 if h < 24 else 1.5
            rows.append({"hour": str(h * c.HOUR), "item": "i", "div": str(price),
                         "vol": "10", "supply": "100" if h < 24 else "50",
                         "demand": "", "range": "0.1"})
        s = c.snapshot(rows, 47 * c.HOUR)["i"]
        self.assertAlmostEqual(s["ch24h"], 0.5)
        self.assertAlmostEqual(s["supply_ch24h"], -0.5)
        self.assertIsNone(s["demand"])
        self.assertEqual(s["hours24"], 24)
        self.assertAlmostEqual(s["range"], 0.1)


if __name__ == "__main__":
    unittest.main()
