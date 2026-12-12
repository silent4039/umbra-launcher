use std::io;
use std::path::Path;

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub enum Graphics {
    #[default]
    Automatic,
    PowerSaving,
    HighPerformance,
}

impl Graphics {
    pub const ALL: [Self; 3] = [Self::Automatic, Self::PowerSaving, Self::HighPerformance];

    pub fn label(self) -> &'static str {
        match self {
            Self::Automatic => "Let Windows decide",
            Self::PowerSaving => "Power saving",
            Self::HighPerformance => "High performance",
        }
    }
}

pub fn is_game_exe(path: &Path) -> bool {
    path.is_absolute()
        && path
            .extension()
            .is_some_and(|part| part.eq_ignore_ascii_case("exe"))
        && path.is_file()
}

#[cfg(any(windows, test))]
fn graphics_value(previous: &str, preference: Graphics) -> String {
    let mut output = previous
        .split(';')
        .filter(|part| !part.trim().is_empty() && !is_gpu_setting(part))
        .map(|part| format!("{part};"))
        .collect::<String>();
    match preference {
        Graphics::Automatic => {}
        Graphics::PowerSaving => output.push_str("GpuPreference=1;"),
        Graphics::HighPerformance => output.push_str("GpuPreference=2;"),
    }
    output
}

#[cfg(any(windows, test))]
fn is_gpu_setting(part: &str) -> bool {
    part.split_once('=')
        .is_some_and(|(key, _)| key.trim().eq_ignore_ascii_case("GpuPreference"))
}

#[cfg(windows)]
mod windows {
    use super::*;
    use winreg::{
        RegKey,
        enums::{HKEY_CURRENT_USER, KEY_READ, KEY_WRITE},
    };
    const KEY: &str = r"Software\Microsoft\DirectX\UserGpuPreferences";

    fn existing(key: &RegKey, path: &Path) -> io::Result<String> {
        match key.get_value(path.as_os_str()) {
            Ok(value) => Ok(value),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(String::new()),
            Err(error) => Err(error),
        }
    }

    pub fn preference(path: &Path) -> io::Result<Graphics> {
        let root = RegKey::predef(HKEY_CURRENT_USER);
        let key = match root.open_subkey(KEY) {
            Ok(key) => key,
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                return Ok(Graphics::Automatic);
            }
            Err(error) => return Err(error),
        };
        let value = existing(&key, path)?;
        let gpu = value
            .split(';')
            .find(|part| is_gpu_setting(part))
            .and_then(|part| part.split_once('='))
            .map(|(_, value)| value.trim());
        Ok(match gpu {
            Some("1") => Graphics::PowerSaving,
            Some("2") => Graphics::HighPerformance,
            _ => Graphics::Automatic,
        })
    }

    pub fn set_preference(path: &Path, preference: Graphics) -> io::Result<()> {
        if !is_game_exe(path) {
            return Err(io::Error::other("The game executable is unavailable."));
        }
        let root = RegKey::predef(HKEY_CURRENT_USER);
        let key = match root.open_subkey_with_flags(KEY, KEY_READ | KEY_WRITE) {
            Ok(key) => key,
            Err(error)
                if error.kind() == io::ErrorKind::NotFound && preference == Graphics::Automatic =>
            {
                return Ok(());
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => root.create_subkey(KEY)?.0,
            Err(error) => return Err(error),
        };
        let previous = existing(&key, path)?;
        let updated = graphics_value(&previous, preference);
        if updated == previous {
            return Ok(());
        }
        if updated.is_empty() {
            key.delete_value(path.as_os_str())
        } else {
            key.set_value(path.as_os_str(), &updated)
        }
    }
}

#[cfg(windows)]
pub use windows::{preference, set_preference};

#[cfg(not(windows))]
pub fn preference(_: &Path) -> io::Result<Graphics> {
    Err(io::Error::other("Graphics preferences require Windows."))
}

#[cfg(not(windows))]
pub fn set_preference(_: &Path, _: Graphics) -> io::Result<()> {
    Err(io::Error::other("Graphics preferences require Windows."))
}

pub const TRAINER_CATALOG: &str = "https://www.wemod.com/cheats";

pub fn trainer_search(title: &str) -> String {
    use std::fmt::Write;
    let mut url = format!("{TRAINER_CATALOG}?q=");
    for byte in title.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' => {
                url.push(char::from(byte))
            }
            _ => {
                let _ = write!(url, "%{byte:02X}");
            }
        }
    }
    url
}

pub struct CommandList {
    pub instructions: &'static str,
    pub commands: &'static [(&'static str, &'static str)],
}

pub fn single_player_commands(title: &str) -> Option<CommandList> {
    let title = title.trim().to_ascii_lowercase();
    match title.as_str() {
        "the sims 4" | "sims 4" => Some(CommandList {
            instructions: "In a household save, press Ctrl + Shift + C to open the cheat console.",
            commands: &[
                ("Add 50,000 Simoleons", "motherlode"),
                ("Add 1,000 Simoleons", "kaching"),
            ],
        }),
        "minecraft"
        | "minecraft: java edition"
        | "minecraft java edition"
        | "minecraft for windows" => Some(CommandList {
            instructions: "In a single-player world with commands enabled, paste into chat. In Creative, double-tap jump to fly.",
            commands: &[
                ("Creative mode and flight", "/gamemode creative"),
                ("Return to Survival", "/gamemode survival"),
            ],
        }),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_other_windows_graphics_options() {
        let original = "AutoHDREnable=1;GpuPreference=1;SwapEffectUpgradeEnable=1;";
        let high = graphics_value(original, Graphics::HighPerformance);
        assert_eq!(
            high,
            "AutoHDREnable=1;SwapEffectUpgradeEnable=1;GpuPreference=2;"
        );
        assert_eq!(
            graphics_value(&high, Graphics::Automatic),
            "AutoHDREnable=1;SwapEffectUpgradeEnable=1;"
        );
    }

    #[test]
    fn trainer_title_cannot_change_catalog_address_or_search_parameters() {
        assert_eq!(
            trainer_search("Tom & Jerry?"),
            format!("{TRAINER_CATALOG}?q=Tom%20%26%20Jerry%3F")
        );
        assert!(single_player_commands("The Sims 4").is_some());
        assert!(single_player_commands("Fortnite").is_none());
    }
}
