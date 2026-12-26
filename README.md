# PoE2 Portfolio

A Windows app that shows what your Path of Exile 2 currency and items are worth, in Divine Orbs,
using live [poe.ninja](https://poe.ninja) prices. It works like a stock-portfolio app.

**[⬇ Download for Windows](https://github.com/kmai531/poe2-portfolio/releases/latest/download/PoE2-Portfolio-setup.exe)**
Run the installer. It isn't code-signed, so if Windows SmartScreen warns you, click **More info → Run anyway**.

## Features

- Total value and today's change, with a value chart (1D / 7D / All)
- Holdings with 24h changes, your allocation, and how easy each one is to sell
- "What to hold": how much to keep in liquid items vs Divine at this point of the league, based on past leagues' price history and backtested out-of-sample (`research/`)
- Price alerts that show up as Windows notifications
- Keeps tracking in the tray when the window is closed, and can start with Windows
- English / 中文

No accounts and no server: your data stays on your PC. The only thing the app downloads is
poe.ninja's public price data. It never touches the game client.

## Build from source

Needs Rust (MSVC toolchain), Node 20+ and the Visual Studio C++ Build Tools.

```powershell
npm install
npm run app:dev     # run in development
npm run app:build   # build the installer
```

Built with Tauri 2 (Rust) and Svelte 5. Charts use
[TradingView Lightweight Charts™](https://github.com/tradingview/lightweight-charts).

Fan-made and not affiliated with Grinding Gear Games or poe.ninja. [MIT License](LICENSE).
