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
- **Network**: live ping, jitter and loss to eight cloud regions, download and upload graphs, a DNS speed test, and Windows VPN connections to servers you add.
- **System**: processor, memory and uptime facts, live CPU, memory and network graphs, per-core load, storage space per drive and the apps using the most memory or CPU, with a button to close them. Windows essentials are never offered for closing.
- A local profile with a name and sidebar display name, eight colour themes, and three panel transparency levels in Settings.
- Mods: search Nexus Mods and Thunderstore for a library game, install in one click, switch mods on and off, check for updates and remove them. See below.

## Modding

Open **Mods**, pick a game and tell Umbra its folder plus where its mods come from: a Nexus Mods game name (the part after `nexusmods.com/`, like `skyrimspecialedition`) and/or a Thunderstore community (like `lethal-company`).

- **Thunderstore** needs no account. Packages install with their dependencies (BepInEx included), laid out the way BepInEx mod managers do.
- **Nexus Mods** uses your own personal API key, pasted in Settings (get it from the API section of your Nexus account). Nexus Premium accounts install straight from Umbra. Free accounts press **Get**, then **Mod manager download** on the Nexus page; on Windows, click **Use Umbra** under Settings > Mods once so those links open in Umbra.
- Every mod is unpacked into Umbra's own folder first and copied into the game when switched on. Game files a mod replaces are backed up and put back when it is switched off or removed. When two mods ship the same file, the newest one wins and the older one comes back if the newer one is switched off.
- `.zip` and `.7z` archives are supported. `.rar` archives and FOMOD installer options are not yet.

Mod data lives in `%APPDATA%\Umbra\mods`. Before shipping Umbra publicly, register it with Nexus Mods to get an app slug for their SSO sign-in; personal keys are meant for personal and testing use.

## VPN locations

Open **Network → Add VPN server** and enter the country, hostname or IP, and protocol for a compatible server you already have access to. Umbra uses the Windows VPN client with **IKEv2** or **SSTP** and username/password EAP authentication. Use the server address and VPN credentials your provider gives you. Umbra creates a per-user Windows connection when you first connect, and Windows handles the credential prompt and storage. No VPN app or driver download is needed.

Filter your saved locations by country. Use **Check pings** to measure the servers while disconnected, then connect to the location you want. Some servers block ping and may still connect. The cloud-region readings farther down the page are separate from the VPN server measurements. Disconnect before switching locations. Switching DNS still asks Windows for administrator permission.

Your Umbra profile in **Settings** is local to this PC. Account sign-in and subscription management are planned.

Automatic game detection, downloads, playtime totals, and editable per-game profiles are planned for future stages. They are listed under Coming soon in the sidebar.

## Development

`src/app.rs` implements the interface with [egui and eframe](https://docs.rs/eframe/0.33.3/eframe/), `src/widgets.rs` holds the pill buttons, chips, switches and painted line icons, and `src/theme.rs` defines the colour themes. `src/artwork.rs` generates the grayscale artwork, `src/library.rs` manages launcher data and starts games, and `src/monitor.rs` samples hardware usage. `src/tools.rs` draws Boost, Network and System. `src/boost.rs` handles Windows performance commands, `src/network.rs` handles region pings and DNS, and `src/vpn.rs` connects to the [Windows VPN client](https://learn.microsoft.com/en-us/windows/win32/api/rasdlg/nf-rasdlg-rasdialdlgw) and measures VPN server latency. `src/mods/` handles mod searches, downloads, unpacking and deployment.

```powershell
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
```
