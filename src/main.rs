#![cfg_attr(
    all(not(debug_assertions), target_os = "windows"),
    windows_subsystem = "windows"
)]

mod app;
mod artwork;
mod boost;
mod library;
mod monitor;
mod network;
mod tasks;
mod theme;
mod tools;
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
    let directory = data_directory()?;
    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_inner_size([1480.0, 850.0])
            .with_min_inner_size([850.0, 640.0])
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

fn data_directory() -> std::io::Result<PathBuf> {
    let mut args = std::env::args_os().skip(1);
    match args.next() {
        Some(flag) if flag == "--user-data-dir" => args
            .next()
            .map(PathBuf::from)
            .filter(|path| path.is_absolute())
            .ok_or_else(|| std::io::Error::other("--user-data-dir requires an absolute path.")),
        Some(_) => Err(std::io::Error::other(
            "Expected --user-data-dir followed by an absolute path.",
        )),
        None => std::env::var_os("APPDATA")
            .or_else(|| std::env::var_os("XDG_DATA_HOME"))
            .map(PathBuf::from)
            .or_else(|| {
                std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".local/share"))
            })
            .map(|path| path.join("Umbra"))
            .ok_or_else(|| {
                std::io::Error::other("Could not find your application data directory.")
            }),
    }
}
