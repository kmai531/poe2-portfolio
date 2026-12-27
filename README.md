# PoE2 Portfolio

A Windows app that shows what your Path of Exile 2 currency and items are worth, in Divine Orbs,
using GGG's official Currency Exchange data. It works like a stock-portfolio app.

**[⬇ Download for Windows](https://github.com/kmai531/poe2-portfolio/releases/latest/download/PoE2-Portfolio-setup.exe)**
Run the installer. It isn't code-signed, so if Windows SmartScreen warns you, click **More info → Run anyway**.
From 0.3.0 on, the app updates itself: it tells you when a new version is out and installs it in one click.

## Features

- Total value and today's change, with a value chart (1D / 7D / All)
- Holdings with 24h changes, your allocation, and how easy each one is to sell
- Price changes: every traded item's price, 24h and 7d change, volume and order book, with a
  plain-language reading of each
- Holdings check: what your holdings did over the same days in past leagues (only in a league's
  first 4 weeks, where backtests found it carries over; see `research/`), and what selling would cost
- Price alerts, shown inside the app (and in the tray icon's tooltip)
- Keeps tracking in the tray when the window is closed, and can start with Windows
- English / 中文

No accounts and no server: your data stays on your PC. The app downloads GGG's public hourly
exchange digests (about 200 KB each) and checks GitHub for updates. It never touches the game client.

## Build from source

Needs Rust (MSVC toolchain), Node 20+ and the Visual Studio C++ Build Tools.

```powershell
npm install
npm run app:dev     # run in development
npm run app:build   # build the installer (needs the update signing key, see below)
```

Releases: push a tag like `v0.3.0`. The release workflow builds the installer, signs it with the
`TAURI_SIGNING_PRIVATE_KEY` repository secret, and uploads it with `latest.json`, which installed
apps read to update. Past-league data for the holdings check is rebuilt with
`python tools/build_leagues.py` when a league ends.

Built with Tauri 2 (Rust) and Svelte 5. Charts use
[TradingView Lightweight Charts™](https://github.com/tradingview/lightweight-charts).
Item icons come from [poe.ninja](https://poe.ninja).

Fan-made and not affiliated with Grinding Gear Games or poe.ninja. [MIT License](LICENSE).
