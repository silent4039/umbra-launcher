//! Passing Nexus download links from a second Umbra process to the one already open.
//! The browser starts `umbra.exe nxm://...`; that process drops the link in a folder and
//! exits, and the open window picks it up.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

fn folder(data_directory: &Path) -> PathBuf {
    data_directory.join("mods").join("inbox")
}

pub fn deliver(data_directory: &Path, link: &str) -> io::Result<()> {
    if !link.starts_with("nxm://") || link.len() > 2048 {
        return Err(io::Error::other("That is not a Nexus Mods download link."));
    }
    let folder = folder(data_directory);
    fs::create_dir_all(&folder)?;
    let name = format!("{}.nxm", uuid::Uuid::new_v4());
    // Write under a temporary name first so the reader never sees half a link.
    let temp = folder.join(format!("{name}.part"));
    fs::write(&temp, link)?;
    fs::rename(temp, folder.join(name))
}

/// Takes every waiting link, oldest first.
pub fn collect(data_directory: &Path) -> Vec<String> {
    let Ok(entries) = fs::read_dir(folder(data_directory)) else {
        return Vec::new();
    };
    let mut found: Vec<(std::time::SystemTime, PathBuf)> = entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "nxm"))
        .map(|path| {
            let time = fs::metadata(&path)
                .and_then(|meta| meta.modified())
                .unwrap_or(std::time::UNIX_EPOCH);
            (time, path)
        })
        .collect();
    found.sort();
    found
        .into_iter()
        .filter_map(|(_, path)| {
            let link = fs::read_to_string(&path).ok();
            let _ = fs::remove_file(&path);
            link.map(|link| link.trim().to_owned())
        })
        .collect()
}

/// Makes Windows open `nxm://` links (Nexus "Mod manager download") with this Umbra.
/// Only touches the current user's settings.
pub fn register_handler(data_directory: &Path, custom_directory: bool) -> io::Result<()> {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let exe = std::env::current_exe()?;
        let mut command = format!("\"{}\"", exe.display());
        if custom_directory {
            command.push_str(&format!(
                " --user-data-dir \"{}\"",
                data_directory.display()
            ));
        }
        command.push_str(" \"%1\"");
        let key = r"HKCU\Software\Classes\nxm";
        let open = format!(r"{key}\shell\open\command");
        let steps: [&[&str]; 3] = [
            &["add", key, "/ve", "/d", "URL:NXM Protocol", "/f"],
            &["add", key, "/v", "URL Protocol", "/d", "", "/f"],
            &["add", &open, "/ve", "/d", &command, "/f"],
        ];
        for args in steps {
            let status = std::process::Command::new("reg.exe")
                .args(args)
                .creation_flags(0x0800_0000) // CREATE_NO_WINDOW
                .status()?;
            if !status.success() {
                return Err(io::Error::other("Windows did not save the link setting."));
            }
        }
        Ok(())
    }
    #[cfg(not(windows))]
    {
        let _ = (data_directory, custom_directory);
        Err(io::Error::other(
            "Opening Nexus links in Umbra is set up on Windows only.",
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hands_links_over_once() {
        let directory = tempfile::tempdir().unwrap();
        deliver(
            directory.path(),
            "nxm://game/mods/1/files/2?key=a&expires=1",
        )
        .unwrap();
        assert!(deliver(directory.path(), "https://example.com").is_err());
        let links = collect(directory.path());
        assert_eq!(links, ["nxm://game/mods/1/files/2?key=a&expires=1"]);
        assert!(collect(directory.path()).is_empty());
    }
}
