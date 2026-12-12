//! Finds games that are already installed on this PC, from every store we know about
//! and from folders the player picks.

mod epic;
mod folders;
pub mod registry;
mod steam;
mod stores;
mod vdf;
mod xbox;

use crate::library::{Launch, Platform};
use registry::Registry;
use std::path::{Path, PathBuf};

/// One installed game found by a scan.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Detected {
    /// Stable id for this install, such as `steam:570`. Used to avoid duplicates and to
    /// remember games the player removed.
    pub source: String,
    pub title: String,
    pub platform: Platform,
    /// The game's main .exe when we could find one, otherwise its install folder.
    pub executable: PathBuf,
    /// How to start it when the store has to be involved. `None` runs `executable`.
    pub launch: Option<Launch>,
    /// The folder the game is installed in, used to keep folder scans from doubling up.
    pub install_dir: PathBuf,
}

/// Where to look. Built from the real system by `Env::system`, or by hand in tests.
pub struct Env<'a> {
    pub registry: &'a dyn Registry,
    pub program_data: Option<PathBuf>,
    pub program_files_x86: Option<PathBuf>,
    pub app_data: Option<PathBuf>,
    /// Drive roots such as `C:\`.
    pub drives: Vec<PathBuf>,
    /// Folders the player asked us to scan for loose games.
    pub folders: Vec<PathBuf>,
}

impl<'a> Env<'a> {
    pub fn system(registry: &'a dyn Registry, folders: Vec<PathBuf>) -> Self {
        let var = |name: &str| std::env::var_os(name).map(PathBuf::from);
        let drives = if cfg!(windows) {
            (b'A'..=b'Z')
                .map(|letter| PathBuf::from(format!("{}:\\", letter as char)))
                .filter(|root| root.is_dir())
                .collect()
        } else {
            Vec::new()
        };
        Self {
            registry,
            program_data: var("ProgramData"),
            program_files_x86: var("ProgramFiles(x86)"),
            app_data: var("APPDATA"),
            drives,
            folders,
        }
    }
}

/// What a scan found.
#[derive(Clone, Debug, Default)]
pub struct Scan {
    pub games: Vec<Detected>,
}

impl Scan {
    /// How many games each store had, for the settings page.
    pub fn summary(&self) -> String {
        let mut counts: Vec<(Platform, usize)> = Vec::new();
        for game in &self.games {
            match counts
                .iter_mut()
                .find(|(platform, _)| *platform == game.platform)
            {
                Some((_, count)) => *count += 1,
                None => counts.push((game.platform, 1)),
            }
        }
        if counts.is_empty() {
            return "No installed games found yet.".into();
        }
        counts
            .iter()
            .map(|(platform, count)| format!("{} {count}", platform.label()))
            .collect::<Vec<_>>()
            .join("   ")
    }
}

/// Looks everywhere. Each store is read on its own, so one broken store never hides the rest.
pub fn scan(env: &Env) -> Scan {
    let mut games = Vec::new();
    games.extend(steam::scan(env));
    games.extend(epic::scan(env));
    games.extend(stores::gog(env));
    games.extend(stores::ubisoft(env));
    games.extend(stores::ea(env));
    games.extend(stores::riot(env));
    games.extend(stores::uninstall_entries(env));
    games.extend(xbox::scan(env));
    games.extend(stores::itch(env));
    let mut seen = std::collections::HashSet::new();
    games.retain(|game: &Detected| seen.insert(game.source.clone()));
    // Loose games last, skipping anything a store already owns.
    let owned: Vec<PathBuf> = games.iter().map(|game| key(&game.install_dir)).collect();
    for game in folders::scan(&env.folders, &owned) {
        if seen.insert(game.source.clone()) {
            games.push(game);
        }
    }
    games.sort_by_cached_key(|game| game.title.to_lowercase());
    Scan { games }
}

/// Where Steam is installed, for its local artwork cache.
pub fn steam_install(env: &Env) -> Option<PathBuf> {
    steam::install_path(env)
}

/// A lowercase, separator-normalised copy of a path for comparisons.
pub(crate) fn key(path: &Path) -> PathBuf {
    PathBuf::from(
        path.to_string_lossy()
            .replace('/', "\\")
            .trim_end_matches('\\')
            .to_lowercase(),
    )
}

/// True when `inner` is `outer` or sits somewhere inside it. Both must be `key`ed.
pub(crate) fn within(inner: &Path, outer: &Path) -> bool {
    let (inner, outer) = (inner.to_string_lossy(), outer.to_string_lossy());
    inner == outer || (inner.starts_with(outer.as_ref()) && inner[outer.len()..].starts_with('\\'))
}

/// Joins a path written with Windows separators onto a base, so fixtures work everywhere.
pub(crate) fn join(base: &Path, relative: &str) -> PathBuf {
    relative
        .split(['\\', '/'])
        .filter(|part| !part.is_empty() && *part != ".")
        .fold(base.to_owned(), |path, part| path.join(part))
}

/// A path read from a store's files. Converts separators on non-Windows so tests can use
/// real temporary folders.
pub(crate) fn native(path: &str) -> PathBuf {
    if cfg!(windows) {
        PathBuf::from(path)
    } else {
        PathBuf::from(path.replace('\\', "/"))
    }
}

/// Trims a store's name for display and keeps it within the library's limit.
pub(crate) fn clean_title(title: &str) -> Option<String> {
    let title: String = title
        .chars()
        .filter(|c| !matches!(c, '\u{2122}' | '\u{00ae}' | '\u{00a9}'))
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    if title.is_empty() {
        None
    } else {
        Some(title.chars().take(100).collect())
    }
}

/// The game's exe if we can find one, else its folder.
pub(crate) fn executable_or_folder(install_dir: &Path, title: &str) -> PathBuf {
    folders::best_executable(install_dir, title).unwrap_or_else(|| install_dir.to_owned())
}

#[cfg(test)]
pub(crate) mod fixture {
    use std::fs;
    use std::path::Path;

    pub fn file(base: &Path, relative: &str, contents: &str) {
        let path = super::join(base, relative);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, contents).unwrap();
    }

    pub fn exe(base: &Path, relative: &str, size: usize) {
        let path = super::join(base, relative);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, vec![0_u8; size]).unwrap();
    }

    /// A path as a store would write it on Windows.
    pub fn windows(path: &Path) -> String {
        path.to_string_lossy().replace('/', "\\")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use registry::{Fake, Hive};

    #[test]
    fn finds_store_games_and_skips_their_folders_in_loose_scans() {
        let root = tempfile::tempdir().unwrap();
        let base = root.path();
        let mut registry = Fake::default();
        // Steam library inside a folder the player also asked us to scan.
        let steam = base.join("Steam");
        fixture::file(
            &steam,
            "steamapps/libraryfolders.vdf",
            &format!(
                "\"libraryfolders\" {{ \"0\" {{ \"path\" \"{}\" }} }}",
                fixture::windows(&steam).replace('\\', "\\\\")
            ),
        );
        fixture::file(
            &steam,
            "steamapps/appmanifest_570.acf",
            r#""AppState" { "appid" "570" "name" "Dota 2" "installdir" "dota 2 beta" "StateFlags" "4" }"#,
        );
        fixture::exe(
            &steam,
            "steamapps/common/dota 2 beta/game/bin/win64/dota2.exe",
            900,
        );
        registry.set(
            Hive::CurrentUser,
            r"Software\Valve\Steam",
            "SteamPath",
            fixture::windows(&steam),
        );
        let games = base.join("Games");
        fixture::exe(&games, "Hollow Peaks/HollowPeaks.exe", 500);
        fixture::exe(&games, "Hollow Peaks/unins000.exe", 800);
        let env = Env {
            registry: &registry,
            program_data: None,
            program_files_x86: None,
            app_data: None,
            drives: Vec::new(),
            folders: vec![games.clone(), steam.join("steamapps").join("common")],
        };
        let scan = scan(&env);
        let titles: Vec<&str> = scan.games.iter().map(|game| game.title.as_str()).collect();
        assert_eq!(titles, ["Dota 2", "Hollow Peaks"]);
        assert_eq!(
            scan.games[0].launch,
            Some(Launch::Uri("steam://rungameid/570".into()))
        );
        assert!(scan.games[0].executable.ends_with("dota2.exe"));
        assert!(scan.games[1].executable.ends_with("HollowPeaks.exe"));
        assert_eq!(scan.games[1].launch, None);
        assert_eq!(scan.summary(), "Steam 1   PC 1");
    }

    #[test]
    fn compares_paths_by_folder() {
        let outer = key(Path::new(r"D:\Games\Steam"));
        assert!(within(&key(Path::new(r"d:\games\steam\common\x")), &outer));
        assert!(within(&key(Path::new(r"D:\Games\Steam\")), &outer));
        assert!(!within(&key(Path::new(r"D:\Games\SteamLibrary")), &outer));
    }

    #[test]
    fn cleans_titles() {
        assert_eq!(
            clean_title("  Tom Clancy’s  Rainbow Six\u{00ae}  Siege ").as_deref(),
            Some("Tom Clancy’s Rainbow Six Siege")
        );
        assert_eq!(clean_title("   "), None);
    }
}
