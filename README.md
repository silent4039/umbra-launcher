# Umbra

Umbra is a native Windows gaming launcher written in Rust. Translucent glass panels sit over a soft background whose waves slowly drift, and Umbra draws its own title bar so the window reads as one surface. Pick a colour theme, how see-through the panels are, and whether the background waves show and move in Settings.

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
- Manual game entries, four cover styles, search, store filters, sorting, and favourites. Click a cover to open the game profile.
- **Home**: a banner that cycles through your latest and favourite games over their own blurred art, then shelves of covers for Continue playing, Favourites and Recently added that scroll sideways. Back and forward buttons (or Alt+Left/Right and the mouse side buttons) retrace where you have been.
- **Boost**: Game Boost switches to the fastest power plan and raises the game's CPU priority when you press Play, then puts your normal plan back when the game closes. You can also pick a power plan (including unlocking Ultimate Performance), turn Windows Game Mode on or off, close memory-heavy apps and clear old temp files.
- **Network**: live ping, jitter and loss to eight cloud regions, download and upload graphs, a DNS speed test, and Windows VPN connections to servers you add.
- **System**: processor, memory and uptime facts, live CPU, memory and network graphs, per-core load, storage space per drive and the apps using the most memory or CPU, with a button to close them. Windows essentials are never offered for closing.
- A local profile with a name and sidebar display name, eight colour themes, three panel transparency levels, and background waves that can drift or stay still, in Settings. The animation pauses when Umbra is not the focused window.
- Mods: search Nexus Mods and Thunderstore for a library game, install in one click, switch mods on and off, check for updates and remove them. See below.

## Finding games

Each time Umbra starts (and when you press **Find games** in the Library) it looks for installed games on a background thread and adds new ones to the Library. Uninstalled games drop out again, unless their drive is just unplugged. Games you added yourself are never touched.

| Store | Where Umbra looks | How Play starts it |
| --- | --- | --- |
| Steam | `libraryfolders.vdf` and every `appmanifest_*.acf` in each library | `steam://rungameid/<id>` |
| Epic Games | `.item` manifests and the local `LauncherInstalled.dat` index under `%ProgramData%\Epic` (known DLC and incomplete installs skipped) | Epic launcher link |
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

## Game profiles

Open a game from its Library card or the Home banner. The page sits over the game's blurred art, with a Play button (its arrow offers Play with Game Boost and opening the install folder), favourite, and a **More** menu to mod or remove the game. **Activity** shows total play time for games Umbra starts directly, when you last played and when it was added; **Details** shows the store, how it starts, its program and folder. **Optimize game** sets Windows' graphics preference for the detected game executable. Direct launches can also opt into Umbra's Game Boost per game.

**Mod this game** opens the Mods page for the current title. **Find WeMod trainers** searches the [WeMod / Wand catalog](https://www.wemod.com/cheats) for the title. Trainer availability depends on the store and game version. For supported built-in cheats, the profile can copy commands for use in the game's single-player console or chat.

### Library

The Library is a wall of cover tiles with **Games**, **Favourites** and **Recently played** tabs, its own search, a grid or list view, and **Filter and sort** (sort by recently played, name or store, filter by store, run Find games). Hover a tile to favourite it, open its menu, or press Play.

Every game gets four kinds of art: a tall **cover** for tiles, a wide **banner** for the Home hero and the game page, a **logo** that replaces the title text, and a square **icon** for the list view. Umbra looks on this PC first: Steam's `appcache\librarycache`, the key art in Epic's catalogue cache, the splash screen and logos inside Xbox packages, GOG's `goggame-*.ico`. Then it asks free sources: Steam's image CDN (by app id, or by exact name match through Steam's store search for games from other stores) and GOG's public game API. As a last resort it pulls the icon out of the game's `.exe`. Pictures are kept in `%APPDATA%\Umbra\covers`, and missing art is retried after a week. Anything still missing is drawn by Umbra in colours picked from the game's name, using whatever real art it did find (banner, logo or icon) so no tile is ever blank. Turn downloads off under **Settings > Finding games > Download cover art**.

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

Game downloads and playtime totals are planned for future stages.

## Development

`src/app.rs` implements the interface with [egui and eframe](https://docs.rs/eframe/0.33.3/eframe/), and `src/widgets.rs` holds the buttons, switches, icons and the custom window controls. The library and game launch configuration live in `src/library.rs`, while `src/detect/` and `src/scan_ui.rs` find installed games in the background. `src/boost.rs` handles Windows performance commands, `src/network.rs` handles region pings and DNS, and `src/vpn.rs` connects to the [Windows VPN client](https://learn.microsoft.com/en-us/windows/win32/api/rasdlg/nf-rasdlg-rasdialdlgw) and measures VPN server latency. `src/mods/` handles mod searches, downloads, unpacking and deployment.

Text uses the bundled [Inter](https://rsms.me/inter/) typeface and icons come from [Phosphor](https://phosphoricons.com/), both trimmed to the characters Umbra uses and kept in `assets/fonts` with their licences (SIL Open Font License and MIT). To add an icon, add its code point to `Icon::glyph` in `src/widgets.rs` and re-run `pyftsubset` on the full Phosphor fonts with the new code point included.

```powershell
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
```
