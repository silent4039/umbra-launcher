#![cfg_attr(
    all(not(debug_assertions), target_os = "windows"),
    windows_subsystem = "windows"
)]

mod app;
mod artwork;
mod boost;
mod covers;
mod detect;
mod game_tools;
mod library;
mod mods;
mod monitor;
mod network;
mod paths;
mod placeholder;
mod tasks;
mod theme;
mod tools;
mod vpn;
mod vpn_ui;
mod widgets;

use std::path::PathBuf;

fn main() {
    if let Err(error) = run() {
        eprintln!("Umbra could not start: {error}");
        rfd::MessageDialog::new()
            .set_title("Umbra could not start")
            .set_description(error.to_string())
            .set_level(rfd::MessageLevel::Error)
            .show();
        std::process::exit(1);
    }
}

fn run() -> Result<(), Box<dyn std::error::Error>> {
    let (directory, link) = parse_args()?;
    if let Some(link) = link {
        // A Nexus "Mod manager download" link. Hand it to the running Umbra, or keep it
        // for this one to pick up once it opens.
        mods::inbox::deliver(&directory, &link)?;
        if library::is_open_elsewhere(&directory) {
            return Ok(());
        }
    }
    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_inner_size([1480.0, 850.0])
            .with_min_inner_size([850.0, 640.0])
            // Umbra draws its own title bar and window buttons so the top blends in.
            .with_decorations(false)
            .with_title("Umbra")
            .with_icon(artwork::window_icon()),
        ..Default::default()
    };
    eframe::run_native(
        "Umbra",
        options,
        Box::new(move |context| Ok(Box::new(app::Umbra::new(&context.egui_ctx, directory)))),
    )?;
    Ok(())
}

/// Reads `[--user-data-dir <absolute dir>] [nxm://link]`.
fn parse_args() -> std::io::Result<(PathBuf, Option<String>)> {
    let mut directory = None;
    let mut link = None;
    let mut args = std::env::args_os().skip(1);
    while let Some(arg) = args.next() {
        if arg == "--user-data-dir" {
            let path = args
                .next()
                .map(PathBuf::from)
                .filter(|path| path.is_absolute())
                .ok_or_else(|| {
                    std::io::Error::other("--user-data-dir requires an absolute path.")
                })?;
            directory = Some(path);
        } else if let Some(text) = arg.to_str().filter(|text| text.starts_with("nxm://")) {
            link = Some(text.to_owned());
        } else {
            return Err(std::io::Error::other(
                "Expected --user-data-dir followed by an absolute path.",
            ));
        }
    }
    let directory = match directory {
        Some(directory) => directory,
        None => default_data_directory()?,
    };
    Ok((directory, link))
}

fn default_data_directory() -> std::io::Result<PathBuf> {
    std::env::var_os("APPDATA")
        .or_else(|| std::env::var_os("XDG_DATA_HOME"))
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".local/share")))
        .map(|path| path.join("Umbra"))
        .ok_or_else(|| std::io::Error::other("Could not find your application data directory."))
}
