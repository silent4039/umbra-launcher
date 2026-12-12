//! What is installed for each game, and switching mods on and off safely.
//!
//! Layout under `<data>/mods/`:
//! - `state.json`: setups, installed mods and which mod owns each deployed file
//! - `<game id>/staging/<mod key>/`: a mod's files, arranged relative to the game folder
//! - `<game id>/backup/`: game files a mod replaced, restored when it is switched off

use super::deploy::files_under;
use super::{Source, mod_key};
use crate::library::{read_json, timestamp, write_json};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

/// Where a game's mods come from and where they go.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct GameSetup {
    /// The game folder mods are installed into. Defaults to the executable's folder.
    pub game_folder: Option<PathBuf>,
    /// Nexus Mods game domain, such as `skyrimspecialedition`.
    pub nexus_domain: String,
    /// Folder inside the game folder that Nexus mods are made for, such as `Data`.
    pub nexus_subfolder: String,
    /// Thunderstore community, such as `lethal-company`.
    pub thunderstore_community: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InstalledMod {
    pub key: String,
    pub source: Source,
    /// Nexus mod id, or the Thunderstore `Namespace-Name`.
    pub remote_id: String,
    #[serde(default)]
    pub file_id: Option<u64>,
    pub name: String,
    pub author: String,
    pub version: String,
    pub enabled: bool,
    pub installed_at: u64,
    /// Set by an update check when a newer version exists.
    #[serde(default)]
    pub latest_version: Option<String>,
    #[serde(default)]
    pub page_url: String,
}

impl InstalledMod {
    pub fn new(
        source: Source,
        remote_id: &str,
        name: &str,
        author: &str,
        version: &str,
        page_url: &str,
    ) -> Self {
        Self {
            key: mod_key(source, remote_id),
            source,
            remote_id: remote_id.into(),
            file_id: None,
            name: name.into(),
            author: author.into(),
            version: version.into(),
            enabled: true,
            installed_at: timestamp(),
            latest_version: None,
            page_url: page_url.into(),
        }
    }

    pub fn update_available(&self) -> bool {
        self.latest_version
            .as_deref()
            .is_some_and(|latest| super::is_newer(&self.version, latest))
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct GameMods {
    pub setup: GameSetup,
    pub mods: Vec<InstalledMod>,
    /// Deployed file (lowercase, `/` separated) to the mods providing it, last one on top.
    owners: BTreeMap<String, Vec<String>>,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct Account {
    nexus_key: String,
}

pub struct ModStore {
    root: PathBuf,
    games: BTreeMap<String, GameMods>,
}

fn owner_key(relative: &Path) -> String {
    relative.to_string_lossy().replace('\\', "/").to_lowercase()
}

impl ModStore {
    pub fn open(root: PathBuf) -> io::Result<Self> {
        fs::create_dir_all(&root)?;
        let games = read_json(&root.join("state.json")).map_err(|error| {
            io::Error::other(format!("Your mod list could not be read. {error}"))
        })?;
        Ok(Self { root, games })
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn game(&self, game_id: &str) -> Option<&GameMods> {
        self.games.get(game_id)
    }

    pub fn setup(&self, game_id: &str) -> GameSetup {
        self.games
            .get(game_id)
            .map(|game| game.setup.clone())
            .unwrap_or_default()
    }

    pub fn mods(&self, game_id: &str) -> &[InstalledMod] {
        self.games.get(game_id).map_or(&[], |game| &game.mods)
    }

    pub fn installed(&self, game_id: &str, key: &str) -> Option<&InstalledMod> {
        self.mods(game_id).iter().find(|item| item.key == key)
    }

    /// The game whose setup uses this Nexus game domain.
    pub fn game_for_nexus_domain(&self, domain: &str) -> Option<String> {
        self.games
            .iter()
            .find(|(_, game)| game.setup.nexus_domain.eq_ignore_ascii_case(domain))
            .map(|(id, _)| id.clone())
    }

    pub fn save_setup(&mut self, game_id: &str, setup: GameSetup) -> io::Result<()> {
        let game = self.games.entry(game_id.into()).or_default();
        if game.setup.game_folder != setup.game_folder && game.mods.iter().any(|m| m.enabled) {
            return Err(io::Error::other(
                "Switch off this game's mods before changing its folder.",
            ));
        }
        game.setup = setup;
        self.save()
    }

    pub fn set_latest(
        &mut self,
        game_id: &str,
        key: &str,
        latest: Option<String>,
    ) -> io::Result<()> {
        if let Some(item) = self
            .games
            .get_mut(game_id)
            .and_then(|game| game.mods.iter_mut().find(|item| item.key == key))
        {
            item.latest_version = latest;
        }
        self.save()
    }

    fn save(&self) -> io::Result<()> {
        write_json(&self.root.join("state.json"), &self.games)
    }

    fn game_dir(&self, game_id: &str) -> PathBuf {
        self.root.join(sanitise(game_id))
    }

    fn staging(&self, game_id: &str, key: &str) -> PathBuf {
        self.game_dir(game_id).join("staging").join(sanitise(key))
    }

    fn target_folder(&self, game_id: &str) -> io::Result<PathBuf> {
        let folder = self
            .games
            .get(game_id)
            .and_then(|game| game.setup.game_folder.clone())
            .ok_or_else(|| io::Error::other("Choose the game folder first."))?;
        if folder.is_dir() {
            Ok(folder)
        } else {
            Err(io::Error::other("The game folder could not be found."))
        }
    }

    /// Adds (or replaces) a mod from files already arranged in `staged`, then switches it on
    /// if `record.enabled` is set. Replacing keeps the old mod's on or off state.
    pub fn install(
        &mut self,
        game_id: &str,
        mut record: InstalledMod,
        staged: &Path,
    ) -> io::Result<()> {
        self.target_folder(game_id)?;
        let mut enable = record.enabled;
        if let Some(previous) = self.installed(game_id, &record.key).cloned() {
            enable = previous.enabled;
            self.remove(game_id, &previous.key)?;
        }
        let staging = self.staging(game_id, &record.key);
        if staging.exists() {
            fs::remove_dir_all(&staging)?;
        }
        fs::create_dir_all(staging.parent().expect("staging has a parent"))?;
        move_dir(staged, &staging)?;
        record.enabled = false;
        record.latest_version = None;
        let key = record.key.clone();
        self.games
            .entry(game_id.into())
            .or_default()
            .mods
            .push(record);
        self.save()?;
        if enable {
            self.set_enabled(game_id, &key, true)?;
        }
        Ok(())
    }

    pub fn set_enabled(&mut self, game_id: &str, key: &str, enabled: bool) -> io::Result<()> {
        let current = self
            .installed(game_id, key)
            .ok_or_else(|| io::Error::other("That mod is not installed."))?
            .enabled;
        if current == enabled {
            return Ok(());
        }
        let folder = self.target_folder(game_id)?;
        let staging = self.staging(game_id, key);
        let backup = self.game_dir(game_id).join("backup");
        let files = files_under(&staging)?;
        let (result, new_state) = if enabled {
            match self.deploy(game_id, key, &folder, &staging, &backup, &files) {
                Ok(()) => (Ok(()), true),
                Err(error) => match self.retract(game_id, key, &folder, &backup, &files) {
                    Ok(()) => (Err(error), false),
                    Err(rollback) => (
                        Err(io::Error::other(format!(
                            "{error} Some mod files could not be restored: {rollback}. Close the game and switch the mod off to retry."
                        ))),
                        true,
                    ),
                },
            }
        } else {
            let result = self.retract(game_id, key, &folder, &backup, &files);
            let still_enabled = result.is_err();
            (result, still_enabled)
        };
        if let Some(item) = self
            .games
            .get_mut(game_id)
            .and_then(|game| game.mods.iter_mut().find(|item| item.key == key))
        {
            item.enabled = new_state;
        }
        let saved = self.save();
        result.and(saved)
    }

    fn deploy(
        &mut self,
        game_id: &str,
        key: &str,
        folder: &Path,
        staging: &Path,
        backup: &Path,
        files: &[PathBuf],
    ) -> io::Result<()> {
        for relative in files {
            let owner = owner_key(relative);
            let target = game_target(folder, relative)?;
            let owners = &mut self.games.entry(game_id.into()).or_default().owners;
            let stack = owners.entry(owner).or_default();
            if stack.is_empty() && target.exists() {
                let saved = backup.join(relative);
                if !saved.exists() {
                    fs::create_dir_all(saved.parent().expect("backup path has a parent"))?;
                    move_file(&target, &saved)?;
                }
            }
            stack.retain(|other| other != key);
            stack.push(key.into());
            if let Some(parent) = target.parent() {
                fs::create_dir_all(parent)?;
            }
            replace_file(&staging.join(relative), &target)?;
        }
        Ok(())
    }

    fn retract(
        &mut self,
        game_id: &str,
        key: &str,
        folder: &Path,
        backup: &Path,
        files: &[PathBuf],
    ) -> io::Result<()> {
        let mut first_error = None;
        for relative in files {
            let owner = owner_key(relative);
            let Some(stack) = self.games[game_id].owners.get(&owner) else {
                continue;
            };
            let was_top = stack.last().is_some_and(|top| top == key);
            let next = stack.iter().rev().find(|previous| previous.as_str() != key);
            let step = if was_top {
                game_target(folder, relative).and_then(|target| match next {
                    Some(next) => {
                        replace_file(&self.staging(game_id, next).join(relative), &target)
                    }
                    None => {
                        let saved = backup.join(relative);
                        if saved.exists() {
                            replace_file(&saved, &target)?;
                            fs::remove_file(saved)
                        } else {
                            match fs::remove_file(&target) {
                                Err(error) if error.kind() != io::ErrorKind::NotFound => {
                                    return Err(error);
                                }
                                _ => {}
                            }
                            prune_empty(folder, target.parent());
                            Ok(())
                        }
                    }
                })
            } else {
                Ok(())
            };
            if let Err(error) = step {
                first_error.get_or_insert(error);
                continue;
            }
            // Keep ownership on failure, so a retry still knows what to restore.
            let owners = &mut self.games.entry(game_id.into()).or_default().owners;
            if let Some(stack) = owners.get_mut(&owner) {
                stack.retain(|other| other != key);
                if stack.is_empty() {
                    owners.remove(&owner);
                }
            }
        }
        first_error.map_or(Ok(()), Err)
    }

    /// Switches a mod off, then deletes its files from Umbra.
    pub fn remove(&mut self, game_id: &str, key: &str) -> io::Result<()> {
        self.set_enabled(game_id, key, false)?;
        let staging = self.staging(game_id, key);
        if staging.exists() {
            fs::remove_dir_all(&staging)?;
        }
        if let Some(game) = self.games.get_mut(game_id) {
            game.mods.retain(|item| item.key != key);
        }
        self.save()
    }

    /// The saved Nexus Mods API key, or an empty string.
    pub fn nexus_key(&self) -> String {
        read_json::<Account>(&self.root.join("account.json"))
            .map(|account| account.nexus_key)
            .unwrap_or_default()
    }

    pub fn save_nexus_key(&self, key: &str) -> io::Result<()> {
        write_json(
            &self.root.join("account.json"),
            &Account {
                nexus_key: key.trim().into(),
            },
        )
    }

    /// A fresh scratch folder for downloads and unpacking.
    pub fn scratch(&self) -> io::Result<tempfile::TempDir> {
        let directory = self.root.join("scratch");
        fs::create_dir_all(&directory)?;
        tempfile::tempdir_in(directory)
    }
}

/// Keeps ids usable as folder names.
fn sanitise(value: &str) -> String {
    let value: String = value
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' || c == '.' {
                c
            } else {
                '_'
            }
        })
        .collect();
    // Windows trims trailing dots when resolving ordinary file paths.
    let value = value.trim_end_matches('.');
    if value.is_empty() {
        "_".into()
    } else {
        value.into()
    }
}

fn game_target(folder: &Path, relative: &Path) -> io::Result<PathBuf> {
    let mut path = folder.to_owned();
    for part in relative.components() {
        path.push(part);
        match fs::symlink_metadata(&path) {
            Ok(metadata) if crate::paths::is_redirect(&metadata) => {
                return Err(io::Error::other(
                    "Mod files cannot replace or traverse links in the game folder.",
                ));
            }
            Ok(_) => {}
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => return Err(error),
        }
    }
    Ok(path)
}

fn replace_file(from: &Path, to: &Path) -> io::Result<()> {
    let mut temp = tempfile::NamedTempFile::new_in(to.parent().expect("game file has a parent"))?;
    io::copy(&mut fs::File::open(from)?, &mut temp)?;
    temp.persist(to)?;
    Ok(())
}

fn move_file(from: &Path, to: &Path) -> io::Result<()> {
    if fs::rename(from, to).is_err() {
        fs::copy(from, to)?;
        fs::remove_file(from)?;
    }
    Ok(())
}

fn move_dir(from: &Path, to: &Path) -> io::Result<()> {
    if fs::rename(from, to).is_ok() {
        return Ok(());
    }
    for relative in files_under(from)? {
        let target = to.join(&relative);
        fs::create_dir_all(target.parent().expect("file has a parent"))?;
        move_file(&from.join(&relative), &target)?;
    }
    fs::remove_dir_all(from)
}

/// Removes now-empty folders a mod created, walking up but never past the game folder.
fn prune_empty(folder: &Path, mut directory: Option<&Path>) {
    while let Some(current) = directory {
        if current == folder || !current.starts_with(folder) || fs::remove_dir(current).is_err() {
            break;
        }
        directory = current.parent();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Fixture {
        _directory: tempfile::TempDir,
        game: PathBuf,
        scratch: PathBuf,
        store: ModStore,
    }

    fn fixture() -> Fixture {
        let directory = tempfile::tempdir().unwrap();
        let game = directory.path().join("Game");
        fs::create_dir_all(game.join("Data")).unwrap();
        fs::write(game.join("Data/original.txt"), "original").unwrap();
        let scratch = directory.path().join("scratch");
        let mut store = ModStore::open(directory.path().join("mods")).unwrap();
        store
            .save_setup(
                "game-1",
                GameSetup {
                    game_folder: Some(game.clone()),
                    ..GameSetup::default()
                },
            )
            .unwrap();
        Fixture {
            _directory: directory,
            game,
            scratch,
            store,
        }
    }

    fn stage(scratch: &Path, name: &str, files: &[(&str, &str)]) -> PathBuf {
        let staged = scratch.join(name);
        for (path, contents) in files {
            let path = staged.join(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, contents).unwrap();
        }
        staged
    }

    fn record(id: &str) -> InstalledMod {
        InstalledMod::new(Source::Nexus, id, id, "Someone", "1.0", "")
    }

    fn read(path: &Path) -> String {
        fs::read_to_string(path).unwrap()
    }

    #[test]
    fn switches_mods_on_and_off_and_restores_game_files() {
        let mut f = fixture();
        let staged = stage(
            &f.scratch,
            "a",
            &[("Data/original.txt", "mod a"), ("Data/new/a.txt", "a")],
        );
        f.store.install("game-1", record("1"), &staged).unwrap();
        assert_eq!(read(&f.game.join("Data/original.txt")), "mod a");
        assert_eq!(read(&f.game.join("Data/new/a.txt")), "a");

        f.store.set_enabled("game-1", "nexus-1", false).unwrap();
        assert_eq!(read(&f.game.join("Data/original.txt")), "original");
        assert!(!f.game.join("Data/new").exists());

        f.store.set_enabled("game-1", "nexus-1", true).unwrap();
        f.store.remove("game-1", "nexus-1").unwrap();
        assert_eq!(read(&f.game.join("Data/original.txt")), "original");
        assert!(f.store.mods("game-1").is_empty());
        assert!(
            files_under(&f.store.root().join("game-1/backup"))
                .unwrap()
                .is_empty()
        );
    }

    #[test]
    fn failed_restore_can_be_retried() {
        let mut f = fixture();
        let staged = stage(&f.scratch, "a", &[("Data/original.txt", "mod a")]);
        f.store.install("game-1", record("1"), &staged).unwrap();
        let target = f.game.join("Data/original.txt");
        fs::remove_file(&target).unwrap();
        fs::create_dir(&target).unwrap();

        assert!(f.store.remove("game-1", "nexus-1").is_err());
        assert!(f.store.mods("game-1")[0].enabled);
        fs::remove_dir(&target).unwrap();
        f.store.remove("game-1", "nexus-1").unwrap();
        assert_eq!(read(&target), "original");
        assert!(f.store.mods("game-1").is_empty());
    }

    #[test]
    fn overlapping_mods_hand_files_back_in_order() {
        let mut f = fixture();
        let a = stage(&f.scratch, "a", &[("Data/shared.txt", "a")]);
        let b = stage(&f.scratch, "b", &[("Data/shared.txt", "b")]);
        f.store.install("game-1", record("1"), &a).unwrap();
        f.store.install("game-1", record("2"), &b).unwrap();
        assert_eq!(read(&f.game.join("Data/shared.txt")), "b");
        f.store.set_enabled("game-1", "nexus-2", false).unwrap();
        assert_eq!(read(&f.game.join("Data/shared.txt")), "a");
        f.store.set_enabled("game-1", "nexus-2", true).unwrap();
        f.store.set_enabled("game-1", "nexus-1", false).unwrap();
        assert_eq!(read(&f.game.join("Data/shared.txt")), "b");
        f.store.set_enabled("game-1", "nexus-2", false).unwrap();
        assert!(!f.game.join("Data/shared.txt").exists());
    }

    #[test]
    fn updating_replaces_files_and_keeps_the_switch() {
        let mut f = fixture();
        let old = stage(
            &f.scratch,
            "old",
            &[("Data/a.txt", "v1"), ("Data/gone.txt", "x")],
        );
        f.store.install("game-1", record("1"), &old).unwrap();
        f.store.set_enabled("game-1", "nexus-1", false).unwrap();
        let new = stage(&f.scratch, "new", &[("Data/a.txt", "v2")]);
        let mut updated = record("1");
        updated.version = "2.0".into();
        f.store.install("game-1", updated, &new).unwrap();
        assert!(!f.game.join("Data/a.txt").exists());
        f.store.set_enabled("game-1", "nexus-1", true).unwrap();
        assert_eq!(read(&f.game.join("Data/a.txt")), "v2");
        assert!(!f.game.join("Data/gone.txt").exists());
        assert_eq!(f.store.mods("game-1")[0].version, "2.0");
    }

    #[test]
    fn state_survives_reopening() {
        let mut f = fixture();
        let staged = stage(&f.scratch, "a", &[("Data/a.txt", "a")]);
        f.store.install("game-1", record("1"), &staged).unwrap();
        let reopened = ModStore::open(f.store.root().to_owned()).unwrap();
        assert_eq!(reopened.mods("game-1").len(), 1);
        assert!(reopened.mods("game-1")[0].enabled);
        assert!(
            f.store.save_setup("game-1", GameSetup::default()).is_err(),
            "the folder cannot change while mods are on"
        );
    }
}
