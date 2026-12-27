#!/usr/bin/env python3
"""Build the app's bundled item table, src-tauri/assets/items.json.

Maps GGG exchange item ids (without "Metadata/Items/") to
[app id, category, name, icon URL or null]. The app id and category are
poe.ninja's where poe.ninja lists the item, so holdings saved by earlier
versions keep working; other traded items use their exchange id and a category
guessed from the item class. Run before a release, after a game patch:

    python tools/build_items.py
"""
from __future__ import annotations

import json
import sys
import time
from pathlib import Path

sys.path.insert(0, str(Path(__file__).parent))
import collect as c  # noqa: E402

OUT = Path(__file__).resolve().parent.parent / "src-tauri" / "assets" / "items.json"
LEAGUE = "Conquerors of Wraeclast"
RECENT_HOURS = 6  # also include items that traded in these hours, poe.ninja or not

CLASS_CAT = {
    "StackableCurrency": "Currency",
    "SoulCore": "SoulCores",
    "Omen": "Ritual",
    "Support Skill Gem": "LineageSupportGems",
    "UncutSkillGemStackable": "UncutGems",
    "UncutReservationGemStackable": "UncutGems",
    "UncutSupportGemStackable": "UncutGems",
    "MapFragment": "Fragments",
    "VaultKey": "Fragments",
    "PinnacleKeyStackable": "Fragments",
    "AtlasCurrency": "Fragments",
    "Breachstone": "Fragments",
}


def main() -> int:
    f = c.Fetcher()
    names = c.refresh_names(f, {}, LEAGUE, print)
    traded: set[str] = set()
    last = int(time.time()) // c.HOUR * c.HOUR - c.HOUR
    for t in range(last - RECENT_HOURS * c.HOUR, last, c.HOUR):
        _, markets = f.hour(t)
        traded |= {c.short(p) for m in markets for p in m["market_pair"]}
    out = {}
    for k, v in sorted(names.items()):
        if not (v.get("ninja") or k in traded):
            continue
        cat = v.get("cat") or CLASS_CAT.get(v.get("cls") or "", "Other")
        out[k] = [v.get("ninja") or k, cat, v.get("name") or k.rsplit("/", 1)[-1], v.get("img")]
    for k in sorted(traded - set(out)):
        out[k] = [k, "Other", k.rsplit("/", 1)[-1], None]
    OUT.parent.mkdir(parents=True, exist_ok=True)
    # One item per line, so a rebuild after a patch gives a readable diff.
    lines = [f"{json.dumps(k)}:{json.dumps(v, ensure_ascii=False, separators=(',', ':'))}"
             for k, v in out.items()]
    OUT.write_text("{\n" + ",\n".join(lines) + "\n}\n", encoding="utf-8")
    ids = [v[0] for v in out.values()]
    ninja = sum(1 for k, v in out.items() if v[0] != k)
    print(f"{len(out)} items ({ninja} with poe.ninja ids), "
          f"{len(ids) - len(set(ids))} app ids shared by several exchange ids -> {OUT}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
