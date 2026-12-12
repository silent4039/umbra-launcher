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

- **Finds your games by itself**: installed games from Steam, Epic Games, Xbox app and Microsoft Store, GOG Galaxy, Ubisoft Connect, EA app, Battle.net, Riot Client, Rockstar Games Launcher, Amazon Games and itch.io show up in the Library on start. See below.
- Manual game entries, four cover styles, search, platform filters, sorting, and favourites.
- Home picks up your last played game with a big Play button, plus recent games, favourites and a live system glance.
- **Boost**: Game Boost switches to the fastest power plan and raises the game's CPU priority when you press Play, then puts your normal plan back when the game closes. You can also pick a power plan (including unlocking Ultimate Performance), turn Windows Game Mode on or off, close memory-heavy apps and clear old temp files.
- **Network**: live ping, jitter and loss to eight cloud regions that game servers run in, download and upload graphs, a DNS speed test with one-click switching to Cloudflare, Google or Quad9, and DNS cache flushing. Connect the free Cloudflare WARP VPN in one click (Umbra installs it with winget if needed), or bring your own WireGuard tunnel.
- **System**: processor, memory and uptime facts, live CPU, memory and network graphs, per-core load, storage space per drive and the apps using the most memory or CPU, with a button to close them. Windows essentials are never offered for closing.
- Eight colour themes and three panel transparency levels in Settings.
- Mods: search Nexus Mods and Thunderstore for a library game, install in one click, switch mods on and off, check for updates and remove them. See below.

## Finding games

Each time Umbra starts (and when you press **Find games** in the Library) it looks for installed games on a background thread and adds new ones to the Library. Uninstalled games drop out again, unless their drive is just unplugged. Games you added yourself are never touched.

| Store | Where Umbra looks | How Play starts it |
| --- | --- | --- |
| Steam | `libraryfolders.vdf` and every `appmanifest_*.acf` in each library | `steam://rungameid/<id>` |
| Epic Games | `.item` manifests in `%ProgramData%\Epic\EpicGamesLauncher\Data\Manifests` (DLC skipped) | Epic launcher link |
| Xbox / Microsoft Store | `MicrosoftGame.config` in each drive's `XboxGames` folder (or the folder in `.GamingRoot`) | `shell:AppsFolder\<package>!<app>` |
| GOG Galaxy | `HKLM\SOFTWARE\WOW6432Node\GOG.com\Games` | the game's exe |
| Ubisoft Connect | `HKLM\...\Ubisoft\Launcher\Installs` | `uplay://launch/<id>/0` |
| EA app | `__Installer\installerdata.xml` under `EA Games` folders and EA's installed-app entries | the game's exe |
| Battle.net | Blizzard's installed-app entries | `Battle.net.exe --exec="launch <code>"` |
| Riot Client | `%ProgramData%\Riot Games\Metadata\*.product_settings.yaml` | `RiotClientServices.exe --launch-product=...` |
| Rockstar | Rockstar's installed-app entries | the game's `Play*.exe` |
| Amazon Games | installed-app entries made by Amazon Game Remover | `amazon-games://play/<id>` |
| itch.io | `%APPDATA%\itch\apps` | the game's exe |

Games you downloaded yourself go in **Settings > Finding games > Game folders**: each folder inside a chosen folder is one game, and Umbra picks its main `.exe` (skipping installers, crash reporters, redistributables and anti-cheat helpers). Folders a store already owns are skipped so nothing shows twice. Removing a found game from the Library keeps it out of later scans; **Bring back** in Settings undoes that.

Store-launched games skip Game Boost's priority raise for now, because the process Umbra starts is the store, not the game.

## Modding

Open **Mods**, pick a game and tell Umbra its folder plus where its mods come from: a Nexus Mods game name (the part after `nexusmods.com/`, like `skyrimspecialedition`) and/or a Thunderstore community (like `lethal-company`).

- **Thunderstore** needs no account. Packages install with their dependencies (BepInEx included), laid out the way BepInEx mod managers do.
- **Nexus Mods** uses your own personal API key, pasted in Settings (get it from the API section of your Nexus account). Nexus Premium accounts install straight from Umbra. Free accounts press **Get**, then **Mod manager download** on the Nexus page; on Windows, click **Use Umbra** under Settings > Mods once so those links open in Umbra.
- Every mod is unpacked into Umbra's own folder first and copied into the game when switched on. Game files a mod replaces are backed up and put back when it is switched off or removed. When two mods ship the same file, the newest one wins and the older one comes back if the newer one is switched off.
- `.zip` and `.7z` archives are supported. `.rar` archives and FOMOD installer options are not yet.

Mod data lives in `%APPDATA%\Umbra\mods`. Before shipping Umbra publicly, register it with Nexus Mods to get an app slug for their SSO sign-in; personal keys are meant for personal and testing use.

Changes that need administrator rights (switching DNS, starting or stopping a WireGuard tunnel) ask Windows for permission first. Nothing changes until you turn it on. Umbra does not route your game traffic through its own servers the way ExitLag does: that needs a paid relay network, so the Network page shows you the fastest region instead and lets you add a VPN.

Downloads, playtime totals, and editable per-game profiles are planned for future stages. They are listed under Coming soon in the sidebar.

## Development

`src/app.rs` implements the interface with [egui and eframe](https://docs.rs/eframe/0.33.3/eframe/), `src/widgets.rs` holds the pill buttons, chips, switches and painted line icons, and `src/theme.rs` defines the colour themes. `src/artwork.rs` generates the grayscale artwork, `src/library.rs` manages launcher data and starts games, and `src/monitor.rs` samples hardware usage and keeps a minute of history for the graphs. `src/tools.rs` draws the Boost, Network and System pages. The Windows commands behind them live in `src/boost.rs` (power plans, Game Mode, priority, cleanup) and `src/network.rs` (region pings, DNS, WARP and WireGuard), and run on background threads through `src/tasks.rs` so the window never freezes. `src/mods/` holds modding: `nexus.rs` and `thunderstore.rs` talk to the mod sites, `deploy.rs` unpacks and arranges archives, `store.rs` switches mods on and off safely, and `worker.rs` runs all of it off the UI thread. `src/mods_ui.rs` draws the Mods page. `src/detect/` finds installed games, one file per store family, reading the registry through a small trait so every scanner is tested with fixture folders; `src/scan_ui.rs` runs the scan and draws its settings.

```powershell
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
```
