//! Xbox app and Microsoft Store games installed to an XboxGames folder. Each one has a
//! MicrosoftGame.config, and starts through its app id so the Store can check the licence.

use super::{Detected, Env};
use crate::library::{Launch, Platform};
use sha2::{Digest, Sha256};
use std::fs;
use std::path::{Path, PathBuf};

pub fn scan(env: &Env) -> Vec<Detected> {
    let mut games = Vec::new();
    for drive in &env.drives {
        for root in game_roots(drive) {
            let Ok(entries) = fs::read_dir(&root) else {
                continue;
            };
            let mut folders: Vec<PathBuf> = entries.flatten().map(|entry| entry.path()).collect();
            folders.sort();
            for folder in folders {
                let content = folder.join("Content");
                if let Some(game) = fs::read_to_string(content.join("MicrosoftGame.config"))
                    .ok()
                    .and_then(|text| game(&folder, &content, &text))
                {
                    games.push(game);
                }
            }
        }
    }
    games
}

/// The Xbox app writes the folder it installs to in a `.GamingRoot` file on each drive.
fn game_roots(drive: &Path) -> Vec<PathBuf> {
    let mut roots = Vec::new();
    if let Ok(bytes) = fs::read(drive.join(".GamingRoot")) {
        for folder in gaming_root(&bytes) {
            roots.push(super::join(drive, &folder));
        }
    }
    let default = drive.join("XboxGames");
    if !roots.contains(&default) {
        roots.push(default);
    }
    roots
}

/// "RGBX", a count, then that many null-terminated UTF-16 folder names.
fn gaming_root(bytes: &[u8]) -> Vec<String> {
    if bytes.len() < 8 || &bytes[..4] != b"RGBX" {
        return Vec::new();
    }
    let units: Vec<u16> = bytes[8..]
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| u16::from_le_bytes(*pair))
        .collect();
    units
        .split(|unit| *unit == 0)
        .filter(|part| !part.is_empty())
        .map(String::from_utf16_lossy)
        .collect()
}

fn game(folder: &Path, content: &Path, config: &str) -> Option<Detected> {
    let document = roxmltree::Document::parse(config).ok()?;
    let find = |name: &str| {
        document
            .descendants()
            .find(|node| node.tag_name().name() == name)
    };
    let identity = find("Identity")?;
    let name = identity.attribute("Name")?;
    let publisher = identity.attribute("Publisher")?;
    let executable = document
        .descendants()
        .filter(|node| node.tag_name().name() == "Executable")
        .find(|node| node.attribute("Id").is_some())?;
    let app_id = executable.attribute("Id")?;
    let safe = |text: &str| {
        !text.is_empty()
            && text
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'))
    };
    if !safe(name) || !safe(app_id) {
        return None;
    }
    let display = find("ShellVisuals")
        .and_then(|node| node.attribute("DefaultDisplayName"))
        .filter(|title| !title.starts_with("ms-resource:"));
    let folder_name = folder.file_name()?.to_string_lossy().into_owned();
    let title = super::clean_title(display.unwrap_or(&folder_name))?;
    let family = format!("{name}_{}", publisher_id(publisher));
    Some(Detected {
        source: format!("xbox:{family}"),
        title,
        platform: Platform::Xbox,
        executable: executable
            .attribute("Name")
            .map_or_else(|| content.to_owned(), |exe| super::join(content, exe)),
        launch: Some(Launch::Uri(format!(r"shell:AppsFolder\{family}!{app_id}"))),
        install_dir: folder.to_owned(),
    })
}

/// The 13 character publisher id Windows puts in package family names.
fn publisher_id(publisher: &str) -> String {
    const ALPHABET: &[u8] = b"0123456789abcdefghjkmnpqrstvwxyz";
    let utf16: Vec<u8> = publisher
        .encode_utf16()
        .flat_map(u16::to_le_bytes)
        .collect();
    let digest = Sha256::digest(&utf16);
    let mut first = [0_u8; 8];
    first.copy_from_slice(&digest[..8]);
    // 64 bits padded to 65, read five at a time.
    let bits = u128::from(u64::from_be_bytes(first)) << 1;
    (0..13)
        .map(|index| ALPHABET[((bits >> (60 - index * 5)) & 0x1f) as usize] as char)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::super::fixture;
    use super::super::registry::Fake;
    use super::*;

    #[test]
    fn computes_windows_publisher_ids() {
        assert_eq!(
            publisher_id(
                "CN=Microsoft Corporation, O=Microsoft Corporation, L=Redmond, S=Washington, C=US"
            ),
            "8wekyb3d8bbwe"
        );
    }

    #[test]
    fn finds_games_in_xbox_folders() {
        let root = tempfile::tempdir().unwrap();
        let drive = root.path();
        let mut marker = b"RGBX\x01\x00\x00\x00".to_vec();
        marker.extend("Games\\Xbox".encode_utf16().flat_map(u16::to_le_bytes));
        marker.extend([0, 0]);
        fs::write(drive.join(".GamingRoot"), marker).unwrap();
        fixture::file(
            drive,
            r"Games\Xbox\Forza Horizon 5\Content\MicrosoftGame.config",
            r#"<?xml version="1.0" encoding="utf-8"?>
            <Game configVersion="1">
              <Identity Name="Microsoft.624F8B84B80" Publisher="CN=Microsoft Corporation, O=Microsoft Corporation, L=Redmond, S=Washington, C=US" Version="3.0.0.0"/>
              <ExecutableList><Executable Name="ForzaHorizon5.exe" Id="Game"/></ExecutableList>
              <ShellVisuals DefaultDisplayName="Forza Horizon 5" PublisherDisplayName="Microsoft Studios"/>
            </Game>"#,
        );
        fixture::file(
            drive,
            r"XboxGames\Hidden Title\Content\MicrosoftGame.config",
            r#"<Game><Identity Name="Studio.Game" Publisher="CN=Studio"/>
              <ExecutableList><Executable Name="bin\game.exe" Id="App"/></ExecutableList>
              <ShellVisuals DefaultDisplayName="ms-resource:Title"/></Game>"#,
        );
        let registry = Fake::default();
        let env = Env {
            registry: &registry,
            program_data: None,
            program_files_x86: None,
            app_data: None,
            drives: vec![drive.to_owned()],
            folders: Vec::new(),
        };
        let games = scan(&env);
        assert_eq!(games.len(), 2);
        assert_eq!(games[0].title, "Forza Horizon 5");
        assert_eq!(
            games[0].launch,
            Some(Launch::Uri(
                r"shell:AppsFolder\Microsoft.624F8B84B80_8wekyb3d8bbwe!Game".into()
            ))
        );
        assert!(games[0].executable.ends_with("ForzaHorizon5.exe"));
        assert_eq!(games[1].title, "Hidden Title");
        assert!(games[1].executable.ends_with("game.exe"));
    }
}
