# League analog: does an item's path in past leagues predict the next league?

Signal: the item's return over the same league days in an earlier league. Rank IC is
the Spearman correlation across liquid items (≥ 500 Div/day) between that and the
realized return, per day; t-stat on non-overlapping days. Returns are vs Divine.

## Runes of Aldur → Forbidden Rites

League days 0–90.

| H | analog IC | t | >0 | within category | beyond momentum | momentum IC | t | items/day | independent days |
|---|---|---|---|---|---|---|---|---|---|
| 3d | +0.095 | +2.0 | 66% | +0.096 (t +1.8) | +0.091 (t +2.2) | -0.069 | -1.4 | 58 | 29 |
| 7d | +0.146 | +3.0 | 69% | +0.189 (t +3.2) | +0.099 (t +1.0) | +0.012 | +1.1 | 59 | 12 |
| 14d | +0.156 | +1.6 | 72% | +0.198 (t +2.0) | +0.050 (t +0.8) | +0.051 | -0.2 | 61 | 6 |

Analog quintiles, Q1 = lowest analog: mean net return per period after round-trip cost, (in brackets: minus the all-item mean after the same cost):

| H | Q1 | Q2 | Q3 | Q4 | Q5 | periods |
|---|---|---|---|---|---|---|
| 3d | -5.3% (-3.5%) | -2.5% (-0.6%) | -1.2% (+0.7%) | -0.9% (+0.9%) | +0.1% (+2.0%) | 29 |
| 7d | -5.7% (-6.3%) | -0.6% (-1.2%) | +3.1% (+2.5%) | +0.1% (-0.5%) | +5.9% (+5.3%) | 11 |
| 14d | -6.9% (-8.0%) | -3.9% (-5.0%) | +7.2% (+6.1%) | +4.1% (+3.0%) | +4.7% (+3.7%) | 5 |

By league phase (analog IC):

| H | league days | IC | >0 | days |
|---|---|---|---|---|
| 3d | 0–7 | +0.110 | 75% | 4 |
| 3d | 7–14 | +0.338 | 100% | 7 |
| 3d | 14–28 | +0.117 | 57% | 14 |
| 3d | 28–56 | +0.037 | 61% | 28 |
| 3d | 56–90 | +0.082 | 66% | 32 |
| 7d | 0–7 | +0.438 | 100% | 4 |
| 7d | 7–14 | +0.512 | 100% | 7 |
| 7d | 14–28 | +0.211 | 93% | 14 |
| 7d | 28–56 | +0.030 | 61% | 28 |
| 7d | 56–90 | +0.096 | 54% | 28 |
| 14d | 0–7 | +0.551 | 100% | 4 |
| 14d | 7–14 | +0.519 | 100% | 7 |
| 14d | 14–28 | +0.328 | 100% | 14 |
| 14d | 28–56 | +0.040 | 68% | 28 |
| 14d | 56–90 | -0.001 | 43% | 21 |

Strategy: every H days buy the top 5 by analog (after round-trip cost from the measured gap: 9% under 2k Div/day, 6% under 10k, 3% under 50k, 1.5% above), vs the bottom 5 and every liquid item (no cost):

| H | basket | periods | mean | median | hit | compounded |
|---|---|---|---|---|---|---|
| 3d | top 5, after cost | 29 | +0.2% | -4.4% | 34% | -28.6% |
| 3d | bottom 5 | 29 | +2.4% | +1.3% | 52% | +79.5% |
| 3d | all liquid | 29 | +5.0% | +3.7% | 62% | +281.2% |
| 7d | top 5, after cost | 11 | +5.3% | -2.5% | 45% | +30.7% |
| 7d | bottom 5 | 11 | +2.1% | +0.7% | 55% | +20.2% |
| 7d | all liquid | 11 | +7.4% | +2.7% | 73% | +106.4% |
| 14d | top 5, after cost | 5 | +7.1% | -3.0% | 40% | +26.3% |
| 14d | bottom 5 | 5 | +4.0% | +1.3% | 100% | +21.3% |
| 14d | all liquid | 5 | +7.8% | +8.3% | 80% | +44.0% |

## Runes of Aldur → Conquerors of Wraeclast

League days 0–15.

| H | analog IC | t | >0 | within category | beyond momentum | momentum IC | t | items/day | independent days |
|---|---|---|---|---|---|---|---|---|---|
| 3d | +0.371 | +5.8 | 100% | +0.293 (t +1.8) | +0.289 (t +5.3) | +0.313 | +3.3 | 41 | 4 |
| 7d | +0.553 | — | 100% | +0.409 (t —) | +0.580 (t —) | +0.420 | — | 32 | 1 |

Analog quintiles, Q1 = lowest analog: mean net return per period after round-trip cost, (in brackets: minus the all-item mean after the same cost):

| H | Q1 | Q2 | Q3 | Q4 | Q5 | periods |
|---|---|---|---|---|---|---|
| 3d | -14.8% (-19.6%) | -5.0% (-9.7%) | +7.6% (+2.8%) | +18.3% (+13.6%) | +16.0% (+11.2%) | 4 |
| 7d | -18.7% (-30.8%) | -16.4% (-28.6%) | +28.4% (+16.2%) | +12.6% (+0.4%) | +53.3% (+41.1%) | 1 |

By league phase (analog IC):

| H | league days | IC | >0 | days |
|---|---|---|---|---|
| 3d | 0–7 | +0.365 | 100% | 4 |
| 3d | 7–14 | +0.375 | 100% | 6 |
| 7d | 0–7 | +0.522 | 100% | 4 |
| 7d | 7–14 | +0.616 | 100% | 2 |

Strategy: every H days buy the top 5 by analog (after round-trip cost from the measured gap: 9% under 2k Div/day, 6% under 10k, 3% under 50k, 1.5% above), vs the bottom 5 and every liquid item (no cost):

| H | basket | periods | mean | median | hit | compounded |
|---|---|---|---|---|---|---|
| 3d | top 5, after cost | 4 | +21.6% | +18.8% | 75% | +105.3% |
| 3d | bottom 5 | 4 | -9.8% | -12.5% | 25% | -43.2% |
| 3d | all liquid | 4 | +11.3% | +9.6% | 100% | +51.8% |
| 7d | top 5, after cost | 1 | +39.9% | +39.9% | 100% | +39.9% |
| 7d | bottom 5 | 1 | -15.8% | -15.8% | 0% | -15.8% |
| 7d | all liquid | 1 | +18.6% | +18.6% | 100% | +18.6% |

## Forbidden Rites → Conquerors of Wraeclast

League days 0–15.

| H | analog IC | t | >0 | within category | beyond momentum | momentum IC | t | items/day | independent days |
|---|---|---|---|---|---|---|---|---|---|
| 3d | +0.245 | +3.2 | 80% | +0.194 (t +2.0) | +0.201 (t +2.3) | +0.251 | +2.4 | 51 | 4 |
| 7d | +0.456 | — | 100% | +0.373 (t —) | +0.370 (t —) | +0.396 | — | 43 | 1 |

Analog quintiles, Q1 = lowest analog: mean net return per period after round-trip cost, (in brackets: minus the all-item mean after the same cost):

| H | Q1 | Q2 | Q3 | Q4 | Q5 | periods |
|---|---|---|---|---|---|---|
| 3d | -5.6% (-17.3%) | +7.0% (-4.7%) | +9.4% (-2.3%) | +21.3% (+9.6%) | +24.0% (+12.3%) | 4 |
| 7d | -0.3% (-18.7%) | +6.8% (-11.5%) | +25.8% (+7.5%) | +15.2% (-3.1%) | +44.3% (+25.9%) | 1 |

By league phase (analog IC):

| H | league days | IC | >0 | days |
|---|---|---|---|---|
| 3d | 0–7 | +0.332 | 100% | 4 |
| 3d | 7–14 | +0.187 | 67% | 6 |
| 7d | 0–7 | +0.490 | 100% | 4 |
| 7d | 7–14 | +0.389 | 100% | 2 |

Strategy: every H days buy the top 5 by analog (after round-trip cost from the measured gap: 9% under 2k Div/day, 6% under 10k, 3% under 50k, 1.5% above), vs the bottom 5 and every liquid item (no cost):

| H | basket | periods | mean | median | hit | compounded |
|---|---|---|---|---|---|---|
| 3d | top 5, after cost | 4 | +21.8% | +15.5% | 100% | +113.5% |
| 3d | bottom 5 | 4 | +8.2% | +4.2% | 100% | +35.6% |
| 3d | all liquid | 4 | +18.5% | +16.1% | 100% | +92.9% |
| 7d | top 5, after cost | 1 | +25.8% | +25.8% | 100% | +25.8% |
| 7d | bottom 5 | 1 | +1.1% | +1.1% | 100% | +1.1% |
| 7d | all liquid | 1 | +24.9% | +24.9% | 100% | +24.9% |

## Runes of Aldur + Forbidden Rites → Conquerors of Wraeclast

League days 0–15.

| H | analog IC | t | >0 | within category | beyond momentum | momentum IC | t | items/day | independent days |
|---|---|---|---|---|---|---|---|---|---|
| 3d | +0.372 | +3.7 | 100% | +0.330 (t +2.4) | +0.314 (t +2.5) | +0.265 | +2.4 | 36 | 4 |
|  | agree: +0.383 | | | disagree: +0.136 | | | | |
| 7d | +0.542 | — | 100% | +0.462 (t —) | +0.598 (t —) | +0.359 | — | 29 | 1 |
|  | agree: +0.432 | | | disagree: +0.324 | | | | |

Analog quintiles, Q1 = lowest analog: mean net return per period after round-trip cost, (in brackets: minus the all-item mean after the same cost):

| H | Q1 | Q2 | Q3 | Q4 | Q5 | periods |
|---|---|---|---|---|---|---|
| 3d | -5.4% (-11.2%) | +8.0% (+2.2%) | +5.3% (-0.4%) | +1.0% (-4.7%) | +18.5% (+12.7%) | 3 |
| 7d | -13.4% (-32.9%) | +7.6% (-12.0%) | +25.8% (+6.3%) | +21.7% (+2.2%) | +50.6% (+31.1%) | 1 |

By league phase (analog IC):

| H | league days | IC | >0 | days |
|---|---|---|---|---|
| 3d | 0–7 | +0.466 | 100% | 4 |
| 3d | 7–14 | +0.309 | 100% | 6 |
| 7d | 0–7 | +0.528 | 100% | 4 |
| 7d | 7–14 | +0.572 | 100% | 2 |

Strategy: every H days buy the top 5 by analog (after round-trip cost from the measured gap: 9% under 2k Div/day, 6% under 10k, 3% under 50k, 1.5% above), vs the bottom 5 and every liquid item (no cost):

| H | basket | periods | mean | median | hit | compounded |
|---|---|---|---|---|---|---|
| 3d | top 5, after cost | 3 | +26.3% | +15.3% | 100% | +97.3% |
| 3d | bottom 5 | 3 | +0.7% | -6.3% | 33% | -1.1% |
| 3d | all liquid | 3 | +11.8% | +7.3% | 100% | +39.0% |
| 7d | top 5, after cost | 1 | +40.5% | +40.5% | 100% | +40.5% |
| 7d | bottom 5 | 1 | +0.7% | +0.7% | 100% | +0.7% |
| 7d | all liquid | 1 | +25.6% | +25.6% | 100% | +25.6% |

## Path repeatability, Runes of Aldur vs Forbidden Rites

Per item: correlation of weekly log returns (days 0–90) between the two leagues.

433 items with ≥ 6 comparable weeks. Correlation quartiles: -0.14 / +0.13 / +0.37.
Share above +0.5: 16%; below 0: 34%.

Most alike (mean daily volume ≥ 2,000 Div in the later league):

| item | corr | weeks |
|---|---|---|
| Omen of Light | +0.91 | 12 |
| Seraph's Heart | +0.85 | 11 |
| Raven-Touched Shard | +0.84 | 11 |
| Hinekora's Lock | +0.83 | 12 |
| Architect's Orb | +0.76 | 11 |
| Exalted Orb | +0.76 | 12 |
| Orb of Annulment | +0.69 | 12 |
| Chaos Orb | +0.67 | 12 |
| Preserved Cranium | +0.62 | 11 |
| Her Declaration | +0.54 | 11 |
| Faded Crisis Fragment | +0.54 | 11 |
| Uhtred's Augury | +0.53 | 11 |
