# Does holding Divine keep value? And does the league analog hold on GGG's data?

Data: GGG's Currency Exchange archive, first 91 days of Runes of Aldur (RoA) and Forbidden Rites
(FR), 4 sampled hours a day (`tools/build_leagues.py`). Unlike the poe.ninja history used before,
it has every item that traded, including ones that vanished, so there is no survivorship bias.

## 1. Buy every item liquid that day (≥ 500 Div/day), hold, compare with holding Divine

| league | buy day | sell day | items | equal-weight mean | equal-weight median | volume-weighted | beat Divine |
|---|---|---|---|---|---|---|---|
| RoA | 7 | 30 | 274 | +46% | −22% | +10% | 42% |
| RoA | 7 | 60 | 274 | +66% | −7% | +20% | 46% |
| RoA | 14 | 60 | 275 | +90% | +37% | +45% | 63% |
| RoA | 30 | 90 | 265 | +23% | +3% | −0% | 52% |
| RoA | 60 | 90 | 190 | −8% | −20% | −11% | 26% |
| FR | 7 | 30 | 258 | +65% | +33% | +51% | 62% |
| FR | 7 | 60 | 258 | +105% | +62% | +73% | 70% |
| FR | 14 | 60 | 263 | +51% | +37% | +32% | 67% |
| FR | 30 | 90 | 225 | +128% | +77% | +34% | 75% |
| FR | 60 | 90 | 169 | +60% | +30% | +14% | 64% |

- The typical item vs Divine went opposite ways in the two leagues (RoA mostly lost, FR mostly
  gained). "Divine loses value" is **not** a rule; the earlier poe.ninja result was inflated by
  survivorship.
- Consistent in both: the volume-weighted basket (the most traded items) beat Divine from day 7
  to day 60 (+20%, +73%).
- Exalted lost heavily against Divine early in both (RoA 0.0117 → 0.0022 from day 7 to 30, FR
  0.0034 → 0.0015). Chaos rose 3–4× against Divine in the first two weeks of both, mostly before
  day 7, and was unsteady after.

## 2. League analog RoA → FR on this data (mean daily rank IC)

| H | days 0–7 | 7–14 | 14–28 | 28–56 | 56–76 |
|---|---|---|---|---|---|
| 7d | +0.57 | +0.40 | +0.24 | +0.05 | +0.00 |
| 14d | +0.67 | +0.46 | +0.33 | +0.09 | −0.00 |

Same shape as on poe.ninja's data (`analog-results-2026-12-26.md`), stronger early: useful for
the first 4 weeks, nothing after. This is what the app's holdings check uses (14-day horizon).
