//! Epic Games Launcher: one JSON .item manifest per install under ProgramData.

use super::{Detected, Env, native};
use crate::library::{Launch, Platform};
use serde::Deserialize;
use std::fs;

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

pub fn scan(env: &Env) -> Vec<Detected> {
    let Some(program_data) = &env.program_data else {
        return Vec::new();
    };
    let manifests = super::join(program_data, r"Epic\EpicGamesLauncher\Data\Manifests");
    let Ok(entries) = fs::read_dir(manifests) else {
        return Vec::new();
    };
    let mut paths: Vec<_> = entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "item"))
        .collect();
    paths.sort();
    paths
        .iter()
        .filter_map(|path| fs::read_to_string(path).ok())
        .filter_map(|text| game(&text))
        .collect()
}

fn game(text: &str) -> Option<Detected> {
    let manifest: Manifest = serde_json::from_str(text).ok()?;
    let is_dlc =
        !manifest.main_game_app_name.is_empty() && manifest.main_game_app_name != manifest.app_name;
    let is_game = manifest.app_categories.is_empty()
        || manifest
            .app_categories
            .iter()
            .any(|category| category == "games");
    if manifest.incomplete || is_dlc || !is_game || manifest.install_location.is_empty() {
        return None;
    }
    let title = super::clean_title(&manifest.display_name)?;
    let install_dir = native(&manifest.install_location);
    if !install_dir.is_dir() {
        return None;
    }
    let executable = if manifest.launch_executable.is_empty() {
        super::executable_or_folder(&install_dir, &title)
    } else {
        super::join(&install_dir, &manifest.launch_executable)
    };
    let id = [
        &manifest.catalog_namespace,
        &manifest.catalog_item_id,
        &manifest.app_name,
    ];
    let launch = if id.iter().all(|part| !part.is_empty() && is_safe(part)) {
        format!(
            "com.epicgames.launcher://apps/{}%3A{}%3A{}?action=launch&silent=true",
            id[0], id[1], id[2]
        )
    } else if is_safe(&manifest.app_name) {
        format!(
            "com.epicgames.launcher://apps/{}?action=launch&silent=true",
            manifest.app_name
        )
    } else {
        return None;
    };
    Some(Detected {
        source: format!("epic:{}", manifest.app_name),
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
