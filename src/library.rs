use crate::theme::{Glass, Theme};
use crate::vpn::Location;
use serde::{Deserialize, Serialize};
use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{SystemTime, UNIX_EPOCH};
use tempfile::NamedTempFile;
use uuid::Uuid;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Platform {
    #[default]
    #[serde(rename = "PC")]
    Pc,
    Steam,
    #[serde(rename = "Epic Games")]
    Epic,
    Xbox,
    #[serde(rename = "GOG")]
    Gog,
    #[serde(rename = "Ubisoft Connect")]
    Ubisoft,
    #[serde(rename = "EA")]
    Ea,
    Other,
}

impl Platform {
    pub const ALL: [Self; 8] = [
        Self::Pc,
        Self::Steam,
        Self::Epic,
        Self::Xbox,
        Self::Gog,
        Self::Ubisoft,
        Self::Ea,
        Self::Other,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Pc => "PC",
            Self::Steam => "Steam",
            Self::Epic => "Epic Games",
            Self::Xbox => "Xbox",
            Self::Gog => "GOG",
            Self::Ubisoft => "Ubisoft Connect",
            Self::Ea => "EA",
            Self::Other => "Other",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Cover {
    #[default]
    Lunar,
    Echoes,
    Fracture,
    Solstice,
}

impl Cover {
    pub const ALL: [Self; 4] = [Self::Lunar, Self::Echoes, Self::Fracture, Self::Solstice];

    pub fn label(self) -> &'static str {
        match self {
            Self::Lunar => "Lunar",
            Self::Echoes => "Echoes",
            Self::Fracture => "Fracture",
            Self::Solstice => "Solstice",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Game {
    pub id: String,
    pub title: String,
    pub platform: Platform,
    pub art: Cover,
    pub executable: PathBuf,
    pub favorite: bool,
    pub added_at: u64,
    pub last_played: Option<u64>,
}

impl Game {
    pub fn spawn(&self) -> io::Result<Child> {
        validate_executable(&self.executable)?;
        let mut command = Command::new(&self.executable);
        command.current_dir(self.executable.parent().expect("validated absolute path"));
        command
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        // Leave GUI games alone while hiding the console for console-subsystem executables.
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            command.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
        }
        command.spawn()
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct LocalProfile {
    pub name: String,
    pub display_name: String,
}

impl LocalProfile {
    pub fn label(&self) -> &str {
        if !self.display_name.trim().is_empty() {
            self.display_name.trim()
        } else if !self.name.trim().is_empty() {
            self.name.trim()
        } else {
            "Set up your profile"
        }
    }

    pub fn initial(&self) -> char {
        if self.name.trim().is_empty() && self.display_name.trim().is_empty() {
            return 'U';
        }
        self.label()
            .chars()
            .next()
            .and_then(|letter| letter.to_uppercase().next())
            .unwrap_or('U')
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Preferences {
    pub background_effects: bool,
    pub theme: Theme,
    pub glass: Glass,
    /// Switch to a high performance power plan and raise game priority while playing.
    pub boost_games: bool,
    pub profile: LocalProfile,
    pub vpn_locations: Vec<Location>,
}

impl Default for Preferences {
    fn default() -> Self {
        Self {
            background_effects: true,
            theme: Theme::default(),
            glass: Glass::default(),
            boost_games: false,
            profile: LocalProfile::default(),
            vpn_locations: Vec::new(),
        }
    }
}

pub struct Library {
    directory: PathBuf,
    _lock: File,
    games: Vec<Game>,
}

impl Library {
    pub fn open(directory: PathBuf) -> io::Result<Self> {
        fs::create_dir_all(&directory)?;
        let lock = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(directory.join("library.lock"))?;
        lock.try_lock().map_err(|error| match error {
            std::fs::TryLockError::WouldBlock => {
                io::Error::other("Your library is open in another Umbra window.")
            }
            std::fs::TryLockError::Error(error) => error,
        })?;
        let games: Vec<Game> = read_json(&directory.join("library.json")).map_err(|error| {
            io::Error::other(format!(
                "Your library could not be read. The saved file was left untouched. {error}"
            ))
        })?;
        let mut ids = std::collections::HashSet::new();
        if games.iter().any(|game| {
            game.id.is_empty()
                || !ids.insert(&game.id)
                || game.title.trim().is_empty()
                || game.title.chars().count() > 100
                || !game.executable.is_absolute()
        }) {
            return Err(io::Error::other(
                "Invalid game data. The saved library was left untouched.",
            ));
        }
        Ok(Self {
            directory,
            _lock: lock,
            games,
        })
    }

    pub fn directory(&self) -> &Path {
        &self.directory
    }

    pub fn games(&self) -> &[Game] {
        &self.games
    }

    pub fn add(
        &mut self,
        title: &str,
        platform: Platform,
        art: Cover,
        executable: PathBuf,
    ) -> io::Result<()> {
        let title = title.trim();
        if title.is_empty() || title.chars().count() > 100 {
            return Err(io::Error::other("Enter a game name up to 100 characters."));
        }
        validate_executable(&executable)?;
        let key = executable_key(&executable);
        if self
            .games
            .iter()
            .any(|game| executable_key(&game.executable) == key)
        {
            return Err(io::Error::other(
                "This executable is already in your library.",
            ));
        }
        let mut updated = self.games.clone();
        updated.push(Game {
            id: Uuid::new_v4().to_string(),
            title: title.into(),
            platform,
            art,
            executable,
            favorite: false,
            added_at: timestamp(),
            last_played: None,
        });
        self.replace(updated)
    }

    pub fn toggle_favorite(&mut self, id: &str) -> io::Result<()> {
        self.update(id, |game| game.favorite = !game.favorite)
    }

    pub fn record_launch(&mut self, id: &str) -> io::Result<()> {
        self.update(id, |game| game.last_played = Some(timestamp()))
    }

    pub fn remove(&mut self, id: &str) -> io::Result<()> {
        let updated = self
            .games
            .iter()
            .filter(|game| game.id != id)
            .cloned()
            .collect();
        self.replace(updated)
    }

    pub fn preferences(&self) -> io::Result<Preferences> {
        read_json(&self.directory.join("preferences.json"))
    }

    pub fn save_preferences(&self, preferences: &Preferences) -> io::Result<()> {
        write_json(&self.directory.join("preferences.json"), preferences)
    }

    fn update(&mut self, id: &str, edit: impl FnOnce(&mut Game)) -> io::Result<()> {
        let mut updated = self.games.clone();
        let game = updated
            .iter_mut()
            .find(|game| game.id == id)
            .ok_or_else(|| io::Error::other("Game not found."))?;
        edit(game);
        self.replace(updated)
    }

    fn replace(&mut self, updated: Vec<Game>) -> io::Result<()> {
        write_json(&self.directory.join("library.json"), &updated)?;
        self.games = updated;
        Ok(())
    }
}

/// True when another Umbra window holds this library open.
pub fn is_open_elsewhere(directory: &Path) -> bool {
    OpenOptions::new()
        .read(true)
        .write(true)
        .open(directory.join("library.lock"))
        .is_ok_and(|lock| matches!(lock.try_lock(), Err(std::fs::TryLockError::WouldBlock)))
}

fn validate_executable(path: &Path) -> io::Result<()> {
    let is_exe = path
        .extension()
        .is_some_and(|extension| extension.eq_ignore_ascii_case("exe"));
    if path.is_absolute() && is_exe && path.is_file() {
        Ok(())
    } else {
        Err(io::Error::other("Choose an existing Windows .exe file."))
    }
}

fn executable_key(path: &Path) -> String {
    let path = path.canonicalize().unwrap_or_else(|_| path.to_owned());
    path.to_string_lossy().to_lowercase()
}

pub(crate) fn timestamp() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}

pub(crate) fn read_json<T: serde::de::DeserializeOwned + Default>(path: &Path) -> io::Result<T> {
    match File::open(path) {
        Ok(file) => Ok(serde_json::from_reader(io::BufReader::new(file))?),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(T::default()),
        Err(error) => Err(error),
    }
}

pub(crate) fn write_json<T: Serialize>(path: &Path, value: &T) -> io::Result<()> {
    let directory = path
        .parent()
        .expect("application data file has a directory");
    let mut temp = NamedTempFile::new_in(directory)?;
    serde_json::to_writer_pretty(&mut temp, value)?;
    temp.write_all(b"\n")?;
    temp.as_file().sync_all()?;
    temp.persist(path)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reopens_electron_library_and_persists_changes() -> io::Result<()> {
        let directory = tempfile::tempdir()?;
        let file = directory.path().join("library.json");
        let executable = directory.path().join("Old game.exe");
        let second = directory.path().join("New game.exe");
        fs::write(&executable, b"Fixture")?;
        fs::write(&second, b"Fixture")?;
        fs::write(
            &file,
            serde_json::to_vec(&serde_json::json!([{
                "id": "electron-game",
                "title": "Old game",
                "executable": executable,
                "platform": "Epic Games",
                "art": "echoes",
                "favorite": true,
                "addedAt": 1732500330000_u64,
                "lastPlayed": null
            }]))?,
        )?;

        let mut library = Library::open(directory.path().to_owned())?;
        assert_eq!(library.games()[0].art, Cover::Echoes);
        assert!(library.games()[0].favorite);
        assert!(Library::open(directory.path().to_owned()).is_err());
        assert!(
            library
                .add("Duplicate", Platform::Pc, Cover::Lunar, executable.clone())
                .is_err()
        );
        assert!(
            library
                .add(
                    "Missing file",
                    Platform::Pc,
                    Cover::Lunar,
                    directory.path().join("missing.exe")
                )
                .is_err()
        );
        library.toggle_favorite("electron-game")?;
        library.record_launch("electron-game")?;
        library.add("New game", Platform::Pc, Cover::Lunar, second)?;
        library.save_preferences(&Preferences {
            background_effects: false,
            theme: Theme::Violet,
            ..Preferences::default()
        })?;
        drop(library);

        let mut reopened = Library::open(directory.path().to_owned())?;
        assert_eq!(reopened.games().len(), 2);
        assert!(!reopened.games()[0].favorite);
        assert!(reopened.games()[0].last_played.is_some());
        assert!(!reopened.preferences()?.background_effects);
        assert_eq!(reopened.preferences()?.theme, Theme::Violet);
        assert_eq!(reopened.preferences()?.glass, Glass::Balanced);
        reopened.remove("electron-game")?;
        assert!(executable.is_file());
        assert_eq!(reopened.games().len(), 1);
        Ok(())
    }

    #[test]
    fn older_preferences_keep_their_setting() -> io::Result<()> {
        let directory = tempfile::tempdir()?;
        fs::write(
            directory.path().join("preferences.json"),
            br#"{"background_effects":false}"#,
        )?;
        let library = Library::open(directory.path().to_owned())?;
        let preferences = library.preferences()?;
        assert!(!preferences.background_effects);
        assert_eq!(preferences.theme, Theme::Mono);
        assert_eq!(preferences.profile, LocalProfile::default());
        assert!(preferences.vpn_locations.is_empty());
        Ok(())
    }

    #[test]
    fn local_profile_and_vpn_locations_persist() -> io::Result<()> {
        let directory = tempfile::tempdir()?;
        let path = directory.path().to_owned();
        let library = Library::open(path.clone())?;
        let preferences = Preferences {
            profile: LocalProfile {
                name: "Jamie".into(),
                display_name: "Moonlight".into(),
            },
            vpn_locations: vec![
                Location::new(
                    "United Kingdom",
                    "London",
                    "uk.example.com",
                    crate::vpn::Protocol::Ikev2,
                )
                .unwrap(),
                Location::new("Germany", "", "de.example.com", crate::vpn::Protocol::Sstp).unwrap(),
            ],
            ..Preferences::default()
        };
        library.save_preferences(&preferences)?;
        drop(library);
        let restored = Library::open(path)?.preferences()?;
        assert_eq!(restored, preferences);
        assert_eq!(restored.profile.label(), "Moonlight");
        assert_eq!(restored.profile.initial(), 'M');
        Ok(())
    }

    #[test]
    fn corrupt_library_is_preserved() -> io::Result<()> {
        let directory = tempfile::tempdir()?;
        let file = directory.path().join("library.json");
        let bad_json = b"[null]";
        fs::write(&file, bad_json)?;
        assert!(Library::open(directory.path().to_owned()).is_err());
        assert_eq!(fs::read(&file)?, bad_json);
        Ok(())
    }

    #[cfg(windows)]
    #[test]
    fn starts_a_windows_executable() -> io::Result<()> {
        let windows =
            PathBuf::from(std::env::var_os("SystemRoot").expect("Windows system directory"));
        let game = Game {
            id: "launch-fixture".into(),
            title: "Launch fixture".into(),
            platform: Platform::Pc,
            art: Cover::Lunar,
            executable: windows.join("System32/whoami.exe"),
            favorite: false,
            added_at: 0,
            last_played: None,
        };
        assert!(game.spawn()?.wait()?.success());
        Ok(())
    }
}
