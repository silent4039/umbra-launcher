//! Steam: libraryfolders.vdf lists every library, and each appmanifest_*.acf is one install.

use super::registry::Hive;
use super::{Detected, Env, native, vdf};
use crate::library::{Launch, Platform};
use std::fs;
use std::path::{Path, PathBuf};

/// Steam tools and runtimes that show up as apps but are not games.
const NOT_GAMES: [&str; 3] = [
    "228980", // Steamworks Common Redistributables
    "1070560", "1391110",
];

pub fn scan(env: &Env) -> Vec<Detected> {
    let Some(steam) = install_path(env) else {
        return Vec::new();
    };
    let mut games = Vec::new();
    for library in libraries(&steam) {
        let steamapps = library.join("steamapps");
        let Ok(entries) = fs::read_dir(&steamapps) else {
            continue;
        };
        let mut manifests: Vec<PathBuf> = entries
            .flatten()
            .map(|entry| entry.path())
            .filter(|path| {
                path.file_name().is_some_and(|name| {
                    let name = name.to_string_lossy();
                    name.starts_with("appmanifest_") && name.ends_with(".acf")
                })
            })
            .collect();
        manifests.sort();
        for manifest in manifests {
            if let Some(game) = fs::read_to_string(&manifest)
                .ok()
                .and_then(|text| app(&steamapps, &text))
            {
                games.push(game);
            }
        }
    }
    games
}

pub(super) fn install_path(env: &Env) -> Option<PathBuf> {
    let registry = [
        (Hive::CurrentUser, r"Software\Valve\Steam", "SteamPath"),
        (
            Hive::LocalMachine,
            r"SOFTWARE\WOW6432Node\Valve\Steam",
            "InstallPath",
        ),
        (Hive::LocalMachine, r"SOFTWARE\Valve\Steam", "InstallPath"),
    ];
    registry
        .iter()
        .filter_map(|(hive, path, name)| env.registry.value(*hive, path, name))
        .map(|path| native(&path))
        .chain(env.program_files_x86.iter().map(|path| path.join("Steam")))
        .find(|path| path.join("steamapps").is_dir())
}

/// Every Steam library folder, the main install first.
fn libraries(steam: &Path) -> Vec<PathBuf> {
    let mut libraries = vec![steam.to_owned()];
    let Some(document) = fs::read_to_string(steam.join("steamapps").join("libraryfolders.vdf"))
        .ok()
        .and_then(|text| vdf::parse(&text))
    else {
        return libraries;
    };
    let Some(folders) = document.get("libraryfolders") else {
        return libraries;
    };
    for (name, value) in folders.entries() {
        if !name.chars().all(|c| c.is_ascii_digit()) {
            continue;
        }
        // Newer files hold a section with "path"; older ones hold the path directly.
        let path = match value {
            vdf::Value::Text(path) => Some(path.as_str()),
            vdf::Value::Section(_) => value.text("path"),
        };
        if let Some(path) = path.map(native)
            && !libraries
                .iter()
                .any(|known| super::key(known) == super::key(&path))
        {
            libraries.push(path);
        }
    }
    libraries
}

fn app(steamapps: &Path, manifest: &str) -> Option<Detected> {
    let document = vdf::parse(manifest)?;
    let state = document.get("AppState")?;
    let id = state.text("appid")?;
    let flags: u32 = state.text("StateFlags")?.parse().ok()?;
    // Flag 4 means fully installed. Updating games keep it.
    if flags & 4 == 0 || NOT_GAMES.contains(&id) || !id.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    let name = state.text("name")?;
    if name.starts_with("Proton ")
        || name.starts_with("Steam Linux Runtime")
        || name.starts_with("Steamworks")
    {
        return None;
    }
    let title = super::clean_title(name)?;
    let install_dir = steamapps.join("common").join(state.text("installdir")?);
    Some(Detected {
        source: format!("steam:{id}"),
        executable: super::executable_or_folder(&install_dir, &title),
        title,
        platform: Platform::Steam,
        launch: Some(Launch::Uri(format!("steam://rungameid/{id}"))),
        install_dir,
    })
}

#[cfg(test)]
mod tests {
    use super::super::fixture;
    use super::*;

    #[test]
    fn reads_old_and_new_library_files() {
        let root = tempfile::tempdir().unwrap();
        let steam = root.path().join("Steam");
        let second = root.path().join("SteamLibrary");
        let third = root.path().join("Old");
        fixture::file(
            &steam,
            "steamapps/libraryfolders.vdf",
            &format!(
                r#""LibraryFolders" {{
                    "contentstatsid" "1"
                    "0" {{ "path" "{}" }}
                    "1" {{ "path" "{}" "apps" {{ "730" "1" }} }}
                    "2" "{}"
                }}"#,
                fixture::windows(&steam).replace('\\', "\\\\"),
                fixture::windows(&second).replace('\\', "\\\\"),
                fixture::windows(&third).replace('\\', "\\\\"),
            ),
        );
        assert_eq!(libraries(&steam), [steam.clone(), second, third]);
    }

    #[test]
    fn keeps_installed_games_only() {
        let root = tempfile::tempdir().unwrap();
        let steamapps = root.path();
        let installed = app(
            steamapps,
            r#""AppState" { "appid" "730" "name" "Counter-Strike 2" "installdir" "Counter-Strike Global Offensive" "StateFlags" "1030" }"#,
        )
        .unwrap();
        assert_eq!(installed.source, "steam:730");
        assert_eq!(installed.title, "Counter-Strike 2");
        assert!(
            installed
                .executable
                .ends_with("Counter-Strike Global Offensive")
        );
        let downloading =
            r#""AppState" { "appid" "1" "name" "x" "installdir" "x" "StateFlags" "1026" }"#;
        assert!(app(steamapps, downloading).is_none());
        let redist = r#""AppState" { "appid" "228980" "name" "Steamworks Common Redistributables" "installdir" "x" "StateFlags" "4" }"#;
        assert!(app(steamapps, redist).is_none());
        let proton =
            r#""AppState" { "appid" "2" "name" "Proton 9.0" "installdir" "x" "StateFlags" "4" }"#;
        assert!(app(steamapps, proton).is_none());
    }
}
