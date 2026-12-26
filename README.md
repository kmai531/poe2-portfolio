# PoE2 Portfolio

A small Windows desktop app that tracks what your Path of Exile 2 currency and items are worth.
It values your holdings in Divine Orbs with live [poe.ninja](https://poe.ninja) prices and charts
your total over time, like a stock-portfolio app.

- **Portfolio:** your total value in Divine (and in Chaos and Exalted), today's market move, a
  value chart (1D / 7D / All), and every holding with its 24h change.
- **Allocation:** your mix by item and by category, how concentrated you are, and how easy each
  position is to sell compared with its daily traded volume.
- **What to buy:** ranks liquid items by their 7-day poe.ninja trend, to suggest what to swap
  Divine into. It ranks the trend only and makes no promise about future prices.
- **Alerts:** price rules, such as "Annulment below 0.35 Divine", that send a Windows
  notification.
- **Runs in the tray:** closing the window keeps it recording prices. It can start with Windows.
- **English / 中文:** switch with the button in the top-right.

## Privacy and fair play

- **No accounts, no server.** Your holdings stay in a SQLite file on your PC, at
  `%APPDATA%\app.poe2portfolio.desktop`.
- **One network call:** the only thing it requests is poe.ninja's public exchange API
  (international realm), at most once every few minutes.
- **Strictly out of game:** no session cookies, no reading game memory, no OCR and no input
  automation. You enter your holdings by hand.

## Install

Download the `*-setup.exe` from [Releases](../../releases) and run it. Windows 11 already has
WebView2; on Windows 10 the installer fetches it if needed.

The installer is not code-signed, so Windows SmartScreen may warn you. Choose **More info →
Run anyway**, or build the app yourself from source.

## Build from source

You need [Rust](https://rustup.rs) (stable, MSVC toolchain), Node 20+ and the Visual Studio C++
Build Tools.

```powershell
npm install
npm run app:dev      # run with hot reload
npm run app:build    # release exe + NSIS installer in src-tauri/target/release/bundle/nsis
```

Checks:

```powershell
npm run check                                   # svelte-check (TypeScript)
cd src-tauri; cargo test; cargo clippy --all-targets
```

## How it works

```
src-tauri/ (Rust, Tauri 2)
  ninja.rs      poe.ninja client and response parsing
  recommend.rs  "what to buy" scoring
  db.rs         SQLite schema and queries
  state.rs      in-memory state, background poller, alerts, tray tooltip
  commands.rs   IPC commands the UI calls
  legacy.rs     import from the earlier tracker.py JSON files
  lib.rs        app setup: plugins, tray, close-to-tray, single instance
src/ (Svelte 5 + TypeScript)
  lib/api.ts            typed wrappers for the Rust commands
  lib/store.svelte.ts   latest snapshot plus the editable config (debounced save)
  lib/i18n.svelte.ts    every string is written as L('中文', 'English')
  lib/components/       Portfolio, Holdings, Recommend, Settings, ValueChart
```

**The poller.** A background Rust task fetches the categories you hold every N minutes (5 by
default). Once an hour it fetches all 15 categories, which feed search and the recommendations.
After each poll it:

1. writes the poll to SQLite;
2. checks your alert rules;
3. updates the tray tooltip;
4. tells the UI to refresh.

**The database** holds these tables:

| Table | What it stores |
|---|---|
| `holdings`, `rules`, `meta` | your settings, holdings and alert rules |
| `holding_events` | every quantity change, with the market price at that moment |
| `item_prices` | each held or watched item's price at every poll |
| `portfolio_snapshots` | your total value at every poll, recorded only when every holding has a price |

A missing price stays empty and shows as a gap. It is never stored as 0.

**Importing old data.** To bring in data from the earlier single-file `tracker.py`, go to
Alerts & settings → Data. You can also run
`poe2-portfolio.exe --import "<path to its data folder>"`.

## Credits

- Prices: [poe.ninja](https://poe.ninja). Item icons are loaded from poe.ninja and not bundled.
- Charts: [TradingView Lightweight Charts™](https://github.com/tradingview/lightweight-charts),
  © TradingView, Inc., Apache-2.0.
- Built with [Tauri](https://tauri.app) and [Svelte](https://svelte.dev).

This is a fan-made tool. It is not affiliated with or endorsed by Grinding Gear Games or
poe.ninja. Path of Exile is a trademark of Grinding Gear Games.

## License

[MIT](LICENSE)
