# Umbra

Umbra is a native Windows gaming launcher written in Rust. It has a black and white interface with a flowing background that can be turned off in Settings.

## Run locally

Install [Rust](https://rustup.rs/) and the Windows C++ build tools if prompted by the Rust installer. Then run this in the project folder.

```powershell
cargo run --locked
```

To build a Windows executable, run `cargo build --release --locked` and open `target\release\umbra.exe`.

Choose **Add game**, enter its name and platform, and select the `.exe` you normally use to start it. The Windows app reads the existing `%APPDATA%\Umbra\library.json`, preserving games, favorites, and last played timestamps from the earlier desktop version. Appearance preferences are stored in a separate `preferences.json`; choose your preferred setting again on the first run. The earlier browser preview used browser storage and is not part of this build.

For testing with separate data, pass an absolute folder with `cargo run --locked -- --user-data-dir C:\path\to\data`.

## Current features

- Manual game entries, four cover styles, search, platform filters, sorting, and favorites.
- Launch games from their executables and see the last launched games on Home.
- Live CPU and memory usage, available RAM, and system uptime in the desktop app.

Automatic game detection, downloads, optimization tools, playtime totals, and editable per-game profiles are planned for future stages. The Downloads and Performance pages show their current status.

## Development

`src/app.rs` implements the interface with [egui and eframe](https://docs.rs/eframe/0.33.3/eframe/). `src/artwork.rs` generates the grayscale artwork, `src/library.rs` manages launcher data and starts games, and `src/monitor.rs` samples hardware usage.

```powershell
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
```
