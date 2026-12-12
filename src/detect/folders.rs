//! Loose games: folders the player picks, and the "which .exe starts this game" guess
//! used by every store that only tells us an install folder.

use super::{Detected, key, within};
use crate::library::Platform;
use std::fs;
use std::path::{Path, PathBuf};

/// How deep to look inside a game folder. Unreal games keep theirs in Binaries\Win64.
const MAX_DEPTH: usize = 4;
/// Stop after this many folders so a huge drive never stalls a scan.
const MAX_FOLDERS: usize = 400;

/// Parts of a file name that mean "not the game".
const NOT_GAMES: [&str; 45] = [
    "unins",
    "uninstall",
    "setup",
    "install",
    "redist",
    "vcredist",
    "vc_redist",
    "dxsetup",
    "dxwebsetup",
    "directx",
    "dotnet",
    "ndp4",
    "physx",
    "oalinst",
    "crash",
    "report",
    "bugsplat",
    "helper",
    "updater",
    "update",
    "patcher",
    "easyanticheat",
    "eac_",
    "battleye",
    "beservice",
    "be_service",
    "prereq",
    "touchup",
    "cleanup",
    "activation",
    "cefprocess",
    "cefsharp",
    "webhelper",
    "quicksfv",
    "notification",
    "dedicated",
    "config",
    "settings",
    "register",
    "overlay",
    "elevate",
    "7z",
    "python",
    "java",
    "dowser",
];

/// Folder names that never hold the game itself.
const SKIP_FOLDERS: [&str; 10] = [
    "_commonredist",
    "commonredist",
    "redist",
    "redistributables",
    "directx",
    "vcredist",
    "support",
    "__installer",
    "easyanticheat",
    "battleye",
];

/// Guesses the .exe that starts the game in `folder`.
pub fn best_executable(folder: &Path, title: &str) -> Option<PathBuf> {
    let wanted = simplify(title);
    let folder_name = folder
        .file_name()
        .map(|name| simplify(&name.to_string_lossy()))
        .unwrap_or_default();
    let mut best: Option<(i64, PathBuf)> = None;
    let mut queue = vec![(folder.to_owned(), 0_usize)];
    let mut visited = 0;
    while let Some((directory, depth)) = queue.pop() {
        visited += 1;
        if visited > MAX_FOLDERS {
            break;
        }
        let Ok(entries) = fs::read_dir(&directory) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let Ok(kind) = entry.file_type() else {
                continue;
            };
            let name = entry.file_name().to_string_lossy().to_lowercase();
            if kind.is_dir() {
                if depth < MAX_DEPTH && !SKIP_FOLDERS.contains(&name.as_str()) {
                    queue.push((path, depth + 1));
                }
                continue;
            }
            let Some(stem) = name.strip_suffix(".exe") else {
                continue;
            };
            if NOT_GAMES.iter().any(|word| stem.contains(word)) {
                continue;
            }
            let size = entry.metadata().map_or(0, |metadata| metadata.len());
            let stem = simplify(stem);
            let mut score = -(depth as i64) * 30;
            if !stem.is_empty() && (stem == wanted || stem == folder_name) {
                score += 100;
            } else if !stem.is_empty()
                && (wanted.contains(&stem)
                    || stem.contains(&wanted) && !wanted.is_empty()
                    || folder_name.contains(&stem))
            {
                score += 40;
            }
            if stem.contains("launcher") {
                score -= 15;
            }
            if stem.ends_with("shipping") || stem.ends_with("win64") {
                score += 10;
            }
            // Bigger files are more likely the game than small tools: up to about 40 points.
            score += (size.max(1) as f64).log2() as i64;
            if best.as_ref().is_none_or(|(top, _)| score > *top) {
                best = Some((score, path));
            }
        }
    }
    best.map(|(_, path)| path)
}

/// Each subfolder of a chosen folder is one game, and so is each .exe sitting directly in it.
pub fn scan(folders: &[PathBuf], owned: &[PathBuf]) -> Vec<Detected> {
    let is_owned = |path: &Path| {
        let path = key(path);
        owned
            .iter()
            .any(|store| within(&path, store) || within(store, &path))
    };
    let mut games = Vec::new();
    for folder in folders {
        let Ok(entries) = fs::read_dir(folder) else {
            continue;
        };
        let mut entries: Vec<_> = entries.flatten().collect();
        entries.sort_by_key(|entry| entry.file_name());
        for entry in entries {
            let path = entry.path();
            if is_owned(&path) {
                continue;
            }
            let name = entry.file_name().to_string_lossy().into_owned();
            let Ok(kind) = entry.file_type() else {
                continue;
            };
            let (title, executable, install_dir) = if kind.is_dir() {
                if name.starts_with('.') || SKIP_FOLDERS.contains(&name.to_lowercase().as_str()) {
                    continue;
                }
                let title = pretty(&name);
                let Some(executable) = best_executable(&path, &title) else {
                    continue;
                };
                (title, executable, path)
            } else {
                let lower = name.to_lowercase();
                let Some(stem) = lower.strip_suffix(".exe") else {
                    continue;
                };
                if NOT_GAMES.iter().any(|word| stem.contains(word)) {
                    continue;
                }
                let title = pretty(&name[..name.len() - 4]);
                (title, path.clone(), path)
            };
            let Some(title) = super::clean_title(&title) else {
                continue;
            };
            games.push(Detected {
                source: format!("folder:{}", key(&executable).to_string_lossy()),
                title,
                platform: Platform::Pc,
                executable,
                launch: None,
                install_dir,
            });
        }
    }
    games
}

/// Letters and digits only, lowercase, for matching file names to titles.
fn simplify(text: &str) -> String {
    text.chars()
        .filter(char::is_ascii_alphanumeric)
        .map(|c| c.to_ascii_lowercase())
        .collect()
}

/// Turns a folder name like `hollow_peaks.v1` into something readable. All-lowercase
/// names get capitals so they sit well next to store titles.
pub(crate) fn pretty(name: &str) -> String {
    let spaced = name.replace(['_', '.', '-'], " ");
    if spaced.chars().any(char::is_uppercase) {
        return spaced;
    }
    spaced
        .split_whitespace()
        .map(|word| {
            let mut chars = word.chars();
            chars.next().map_or_else(String::new, |first| {
                first.to_uppercase().chain(chars).collect()
            })
        })
        .collect::<Vec<_>>()
        .join(" ")
}

#[cfg(test)]
mod tests {
    use super::super::fixture;
    use super::*;

    #[test]
    fn picks_the_game_over_tools_and_redistributables() {
        let root = tempfile::tempdir().unwrap();
        let game = root.path().join("Stellar Drift");
        fixture::exe(&game, "StellarDrift.exe", 300);
        fixture::exe(&game, "UnityCrashHandler64.exe", 5000);
        fixture::exe(&game, "unins000.exe", 5000);
        fixture::exe(&game, "_CommonRedist/vcredist_x64.exe", 90000);
        assert!(
            best_executable(&game, "Stellar Drift")
                .unwrap()
                .ends_with("StellarDrift.exe")
        );
        let unreal = root.path().join("Ashen");
        fixture::exe(&unreal, "Ashen.exe", 200);
        fixture::exe(
            &unreal,
            "Ashen/Binaries/Win64/Ashen-Win64-Shipping.exe",
            90000,
        );
        assert!(
            best_executable(&unreal, "Ashen")
                .unwrap()
                .ends_with("Ashen.exe")
        );
        assert_eq!(best_executable(&root.path().join("missing"), "x"), None);
    }

    #[test]
    fn scans_chosen_folders() {
        let root = tempfile::tempdir().unwrap();
        let folder = root.path();
        fixture::exe(folder, "neon_runner/NeonRunner.exe", 100);
        fixture::exe(folder, "Tools/setup.exe", 100);
        fixture::exe(folder, "Owned/Owned.exe", 100);
        fixture::exe(folder, "Tiny Game.exe", 100);
        fixture::file(folder, "notes.txt", "hi");
        let owned = vec![key(&folder.join("Owned"))];
        let games = scan(&[folder.to_owned()], &owned);
        let titles: Vec<&str> = games.iter().map(|game| game.title.as_str()).collect();
        assert_eq!(titles, ["Tiny Game", "Neon Runner"]);
        assert!(games.iter().all(|game| game.source.starts_with("folder:")));
    }
}
