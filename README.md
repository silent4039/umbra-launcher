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
- Live CPU and memory usage, available RAM, and system uptime on the System page.
- Eight colour themes and three panel transparency levels in Settings.
- Mods: search Nexus Mods and Thunderstore for a library game, install in one click, switch mods on and off, check for updates and remove them. See below.

## Modding

Open **Mods**, pick a game and tell Umbra its folder plus where its mods come from: a Nexus Mods game name (the part after `nexusmods.com/`, like `skyrimspecialedition`) and/or a Thunderstore community (like `lethal-company`).

- **Thunderstore** needs no account. Packages install with their dependencies (BepInEx included), laid out the way BepInEx mod managers do.
- **Nexus Mods** uses your own personal API key, pasted in Settings (get it from the API section of your Nexus account). Nexus Premium accounts install straight from Umbra. Free accounts press **Get**, then **Mod manager download** on the Nexus page; on Windows, click **Use Umbra** under Settings > Mods once so those links open in Umbra.
- Every mod is unpacked into Umbra's own folder first and copied into the game when switched on. Game files a mod replaces are backed up and put back when it is switched off or removed. When two mods ship the same file, the newest one wins and the older one comes back if the newer one is switched off.
- `.zip` and `.7z` archives are supported. `.rar` archives and FOMOD installer options are not yet.

Mod data lives in `%APPDATA%\Umbra\mods`. Before shipping Umbra publicly, register it with Nexus Mods to get an app slug for their SSO sign-in; personal keys are meant for personal and testing use.

Automatic game detection, downloads, optimization tools, playtime totals, and editable per-game profiles are planned for future stages. They are listed under Coming soon in the sidebar.

## Development

`src/app.rs` implements the interface with [egui and eframe](https://docs.rs/eframe/0.33.3/eframe/), `src/widgets.rs` holds the pill buttons, chips, switches and painted line icons, and `src/theme.rs` defines the colour themes. `src/artwork.rs` generates the grayscale artwork, `src/library.rs` manages launcher data and starts games, and `src/monitor.rs` samples hardware usage. `src/mods/` holds modding: `nexus.rs` and `thunderstore.rs` talk to the mod sites, `deploy.rs` unpacks and arranges archives, `store.rs` switches mods on and off safely, and `worker.rs` runs all of it off the UI thread. `src/mods_ui.rs` draws the Mods page.

```powershell
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
```
