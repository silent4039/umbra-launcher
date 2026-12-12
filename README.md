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

Automatic game detection, downloads, optimization tools, playtime totals, and editable per-game profiles are planned for future stages. They are listed under Coming soon in the sidebar.

## Development

`src/app.rs` implements the interface with [egui and eframe](https://docs.rs/eframe/0.33.3/eframe/), `src/widgets.rs` holds the pill buttons, chips, switches and painted line icons, and `src/theme.rs` defines the colour themes. `src/artwork.rs` generates the grayscale artwork, `src/library.rs` manages launcher data and starts games, and `src/monitor.rs` samples hardware usage.

```powershell
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
```
