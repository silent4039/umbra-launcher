# Umbra

Umbra is a native Windows gaming launcher written in Rust. Translucent glass panels sit over a soft, flowing background. Pick a colour theme, how see-through the panels are, and whether the background waves show in Settings.

## Run locally

Install [Rust](https://rustup.rs/) and the Windows C++ build tools if prompted by the Rust installer. Then run this in the project folder.

```powershell
cargo run --locked
```

To build a Windows executable, run `cargo build --release --locked` and open `target\release\umbra.exe`.

Choose **Add game** (top right), enter its name and platform, and select the `.exe` you normally use to start it. The Windows app reads the existing `%APPDATA%\Umbra\library.json`, preserving games, favorites, and last played timestamps from the earlier desktop version. Appearance preferences (theme, panel transparency, background effects) are stored in a separate `preferences.json`. The earlier browser preview used browser storage and is not part of this build.

For testing with separate data, pass an absolute folder with `cargo run --locked -- --user-data-dir C:\path\to\data`.

## Current features

- Manual game entries, four cover styles, search, platform filters, sorting, and favourites.
- Home picks up your last played game with a big Play button, plus recent games, favourites and a live system glance.
- **Boost**: Game Boost switches to the fastest power plan and raises the game's CPU priority when you press Play, then puts your normal plan back when the game closes. You can also pick a power plan (including unlocking Ultimate Performance), turn Windows Game Mode on or off, close memory-heavy apps and clear old temp files.
- **Network**: live ping, jitter and loss to eight cloud regions that game servers run in, download and upload graphs, a DNS speed test with one-click switching to Cloudflare, Google or Quad9, and DNS cache flushing. Connect the free Cloudflare WARP VPN in one click (Umbra installs it with winget if needed), or bring your own WireGuard tunnel.
- **System**: processor, memory and uptime facts, live CPU, memory and network graphs, per-core load, storage space per drive and the apps using the most memory or CPU, with a button to close them. Windows essentials are never offered for closing.
- Eight colour themes and three panel transparency levels in Settings.

Changes that need administrator rights (switching DNS, starting or stopping a WireGuard tunnel) ask Windows for permission first. Nothing changes until you turn it on. Umbra does not route your game traffic through its own servers the way ExitLag does: that needs a paid relay network, so the Network page shows you the fastest region instead and lets you add a VPN.

Automatic game detection, downloads, playtime totals, and editable per-game profiles are planned for future stages. They are listed under Coming soon in the sidebar.

## Development

`src/app.rs` implements the interface with [egui and eframe](https://docs.rs/eframe/0.33.3/eframe/), `src/widgets.rs` holds the pill buttons, chips, switches and painted line icons, and `src/theme.rs` defines the colour themes. `src/artwork.rs` generates the grayscale artwork, `src/library.rs` manages launcher data and starts games, and `src/monitor.rs` samples hardware usage and keeps a minute of history for the graphs. `src/tools.rs` draws the Boost, Network and System pages. The Windows commands behind them live in `src/boost.rs` (power plans, Game Mode, priority, cleanup) and `src/network.rs` (region pings, DNS, WARP and WireGuard), and run on background threads through `src/tasks.rs` so the window never freezes.

```powershell
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
```
