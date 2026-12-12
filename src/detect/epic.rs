//! Epic Games Launcher: one JSON .item manifest per install under ProgramData.

use super::{Detected, Env, native};
use crate::library::{Launch, Platform};
use serde::Deserialize;
use std::{collections::HashSet, fs, path::Path};

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Manifest {
    display_name: String,
    install_location: String,
    #[serde(default)]
    launch_executable: String,
    app_name: String,
    #[serde(default)]
    catalog_namespace: String,
    #[serde(default)]
    catalog_item_id: String,
    #[serde(default)]
    main_game_app_name: String,
    #[serde(default)]
    app_categories: Vec<String>,
    #[serde(default, rename = "bIsIncompleteInstall")]
    incomplete: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct InstallIndex {
    installation_list: Vec<IndexedGame>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct IndexedGame {
    app_name: String,
    install_location: String,
    #[serde(default)]
    namespace_id: String,
    #[serde(default)]
    item_id: String,
    #[serde(default)]
    display_name: String,
}

pub fn scan(env: &Env) -> Vec<Detected> {
    let Some(program_data) = &env.program_data else {
        return Vec::new();
    };
    let manifests = super::join(program_data, r"Epic\EpicGamesLauncher\Data\Manifests");
    let mut paths: Vec<_> = fs::read_dir(manifests)
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| {
            path.extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("item"))
        })
        .collect();
    paths.sort();
    let mut seen = HashSet::new();
    let mut games: Vec<_> = paths
        .iter()
        .filter_map(|path| fs::read_to_string(path).ok())
        .filter_map(|text| {
            serde_json::from_str::<Manifest>(text.trim_start_matches('\u{feff}')).ok()
        })
        .filter_map(|manifest| {
            // A known DLC or unfinished install must not be reintroduced by the fallback index.
            seen.insert(manifest.app_name.to_ascii_lowercase());
            game(manifest)
        })
        .collect();
    let index = super::join(
        program_data,
        r"Epic\UnrealEngineLauncher\LauncherInstalled.dat",
    );
    if let Some(index) = fs::read_to_string(index).ok().and_then(|text| {
        serde_json::from_str::<InstallIndex>(text.trim_start_matches('\u{feff}')).ok()
    }) {
        games.extend(
            index
                .installation_list
                .into_iter()
                .filter(|entry| seen.insert(entry.app_name.to_ascii_lowercase()))
                .filter_map(indexed_game),
        );
    }
    games
}

fn game(manifest: Manifest) -> Option<Detected> {
    let is_dlc =
        !manifest.main_game_app_name.is_empty() && manifest.main_game_app_name != manifest.app_name;
    let is_game = manifest.app_categories.is_empty()
        || manifest
            .app_categories
            .iter()
            .any(|category| category.eq_ignore_ascii_case("games"));
    if manifest.incomplete || is_dlc || !is_game || manifest.install_location.is_empty() {
        return None;
    }
    let title = super::clean_title(&manifest.display_name)?;
    let install_dir = native(&manifest.install_location);
    if !install_dir.is_absolute() || !install_dir.is_dir() {
        return None;
    }
    let executable = if manifest.launch_executable.is_empty() {
        super::executable_or_folder(&install_dir, &title)
    } else {
        let relative = native(&manifest.launch_executable);
        if relative.components().all(|part| {
            matches!(
                part,
                std::path::Component::Normal(_) | std::path::Component::CurDir
            )
        }) {
            let path = super::join(&install_dir, &manifest.launch_executable);
            if path.is_file() {
                path
            } else {
                super::executable_or_folder(&install_dir, &title)
            }
        } else {
            super::executable_or_folder(&install_dir, &title)
        }
    };
    make_game(
        title,
        install_dir,
        executable,
        &manifest.app_name,
        &manifest.catalog_namespace,
        &manifest.catalog_item_id,
    )
}

fn indexed_game(entry: IndexedGame) -> Option<Detected> {
    let app = entry.app_name.to_ascii_lowercase();
    if app.starts_with("ue_")
        || app.starts_with("unrealengine")
        || app.starts_with("epicgameslauncher")
    {
        return None;
    }
    let install_dir = native(&entry.install_location);
    if !install_dir.is_absolute() || !install_dir.is_dir() {
        return None;
    }
    let title = super::clean_title(&entry.display_name).or_else(|| folder_title(&install_dir))?;
    let executable = super::executable_or_folder(&install_dir, &title);
    make_game(
        title,
        install_dir,
        executable,
        &entry.app_name,
        &entry.namespace_id,
        &entry.item_id,
    )
}

fn folder_title(path: &Path) -> Option<String> {
    let name = path.file_name()?.to_string_lossy().replace(['_', '-'], " ");
    super::clean_title(&name)
}

fn make_game(
    title: String,
    install_dir: std::path::PathBuf,
    executable: std::path::PathBuf,
    app_name: &str,
    namespace: &str,
    item_id: &str,
) -> Option<Detected> {
    if app_name.is_empty() || !is_safe(app_name) {
        return None;
    }
    let id = [namespace, item_id, app_name];
    let launch = if id.iter().all(|part| !part.is_empty() && is_safe(part)) {
        format!(
            "com.epicgames.launcher://apps/{}%3A{}%3A{}?action=launch&silent=true",
            id[0], id[1], id[2]
        )
    } else {
        format!(
            "com.epicgames.launcher://apps/{}?action=launch&silent=true",
            app_name
        )
    };
    Some(Detected {
        source: format!("epic:{app_name}"),
        title,
        platform: Platform::Epic,
        executable,
        launch: Some(Launch::Uri(launch)),
        install_dir,
    })
}

/// Epic ids are letters, digits and a few marks. Anything else stays out of the launch link.
fn is_safe(part: &str) -> bool {
    part.chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
}

#[cfg(test)]
mod tests {
    use super::super::fixture;
    use super::super::registry::Fake;
    use super::*;

    #[test]
    fn falls_back_to_the_install_index_and_skips_engines_and_uninstalled_entries() {
        let root = tempfile::tempdir().unwrap();
        let data = root.path();
        let installed = data.join("Example Adventure");
        let engine = data.join("UE_5.6");
        let gone = data.join("Removed Game");
        fixture::exe(&installed, "ExampleAdventure.exe", 10);
        fs::create_dir_all(&engine).unwrap();
        let entries = serde_json::json!({
            "InstallationList": [
                {"AppName": "Adventure", "InstallLocation": installed, "NamespaceId": "games", "ItemId": "adventure-item"},
                {"AppName": "UE_5.6", "InstallLocation": engine},
                {"AppName": "Removed", "InstallLocation": gone}
            ]
        });
        fixture::file(
            data,
            r"Epic\UnrealEngineLauncher\LauncherInstalled.dat",
            &format!("\u{feff}{entries}"),
        );
        let registry = Fake::default();
        let env = Env {
            registry: &registry,
            program_data: Some(data.to_owned()),
            program_files_x86: None,
            app_data: None,
            drives: Vec::new(),
            folders: Vec::new(),
        };
        let games = scan(&env);
        assert_eq!(games.len(), 1);
        assert_eq!(games[0].title, "Example Adventure");
        assert_eq!(games[0].platform, Platform::Epic);
        assert_eq!(games[0].source, "epic:Adventure");
        assert!(games[0].executable.ends_with("ExampleAdventure.exe"));
    }

    #[test]
    fn reads_manifests_and_skips_addons() {
        let root = tempfile::tempdir().unwrap();
        let data = root.path();
        let fortnite = data.join("Fortnite");
        fixture::exe(
            &fortnite,
            "FortniteGame/Binaries/Win64/FortniteLauncher.exe",
            10,
        );
        let item = |name: &str, app: &str, main: &str, categories: &str, extra: &str| {
            fixture::file(
                data,
                &format!(r"Epic\EpicGamesLauncher\Data\Manifests\{app}.item"),
                &format!(
                    r#"{{"DisplayName":"{name}","InstallLocation":"{}","LaunchExecutable":"FortniteGame/Binaries/Win64/FortniteLauncher.exe",
                    "AppName":"{app}","CatalogNamespace":"fn","CatalogItemId":"4fe75bbc5a674f4f9b356b5c90567da5",
                    "MainGameAppName":"{main}","AppCategories":[{categories}]{extra}}}"#,
                    fixture::windows(&fortnite).replace('\\', "\\\\")
                ),
            )
        };
        item(
            "Fortnite",
            "Fortnite",
            "Fortnite",
            r#""public","games","applications""#,
            "",
        );
        item("Some Pack", "SomePack", "Fortnite", r#""addons""#, "");
        item(
            "Half Done",
            "HalfDone",
            "HalfDone",
            r#""games""#,
            r#","bIsIncompleteInstall":true"#,
        );
        let index = serde_json::json!({
            "InstallationList": [
                {"AppName": "Fortnite", "InstallLocation": fortnite},
                {"AppName": "SomePack", "InstallLocation": fortnite},
                {"AppName": "HalfDone", "InstallLocation": fortnite}
            ]
        });
        fixture::file(
            data,
            r"Epic\UnrealEngineLauncher\LauncherInstalled.dat",
            &index.to_string(),
        );
        let registry = Fake::default();
        let env = Env {
            registry: &registry,
            program_data: Some(data.to_owned()),
            program_files_x86: None,
            app_data: None,
            drives: Vec::new(),
            folders: Vec::new(),
        };
        let games = scan(&env);
        assert_eq!(games.len(), 1);
        assert_eq!(games[0].source, "epic:Fortnite");
        assert!(games[0].executable.ends_with("FortniteLauncher.exe"));
        assert_eq!(
            games[0].launch,
            Some(Launch::Uri(
                "com.epicgames.launcher://apps/fn%3A4fe75bbc5a674f4f9b356b5c90567da5%3AFortnite?action=launch&silent=true".into()
            ))
        );
    }
}
