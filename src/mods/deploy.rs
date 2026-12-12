//! Unpacking mod archives and arranging their files the way the game expects them.

use std::fs::{self, File};
use std::io::{self, BufReader, Read, Seek};
use std::path::{Component, Path, PathBuf};

/// Folder names that are already part of a game's layout, so a wrapping folder with one of
/// these names is kept rather than stripped.
const GAME_FOLDERS: [&str; 22] = [
    "data",
    "bepinex",
    "plugins",
    "r6",
    "bin",
    "archive",
    "mods",
    "red4ext",
    "engine",
    "scripts",
    "textures",
    "meshes",
    "interface",
    "sound",
    "skse",
    "f4se",
    "nativepc",
    "content",
    "paks",
    "x64",
    "binaries",
    "reshade-shaders",
];

/// Files that describe a Thunderstore package rather than belonging to the game.
const PACKAGE_METADATA: [&str; 6] = [
    "manifest.json",
    "icon.png",
    "readme.md",
    "changelog.md",
    "license",
    "license.md",
];

/// Unpacks a .zip or .7z archive into `destination`, refusing entries that would land
/// outside it.
pub fn extract(archive: &Path, destination: &Path) -> io::Result<()> {
    fs::create_dir_all(destination)?;
    let mut magic = [0u8; 6];
    let mut file = File::open(archive)?;
    let read = file.read(&mut magic)?;
    file.rewind()?;
    let magic = &magic[..read];
    if magic.starts_with(b"PK\x03\x04") || magic.starts_with(b"PK\x05\x06") {
        extract_zip(file, destination)
    } else if magic.starts_with(b"7z\xBC\xAF\x27\x1C") {
        extract_7z(file, destination)
    } else if magic.starts_with(b"Rar!") {
        Err(io::Error::other(
            "This mod is a .rar archive, which Umbra cannot open yet. Install it by hand for now.",
        ))
    } else {
        Err(io::Error::other(
            "The download is not a .zip or .7z archive Umbra can open.",
        ))
    }
}

fn extract_zip(file: File, destination: &Path) -> io::Result<()> {
    let mut archive = zip::ZipArchive::new(BufReader::new(file)).map_err(io::Error::other)?;
    for index in 0..archive.len() {
        let mut entry = archive.by_index(index).map_err(io::Error::other)?;
        let name = entry.name().map_err(io::Error::other)?;
        let Some(relative) = safe_relative(&name) else {
            return Err(io::Error::other("The archive has an unsafe file path."));
        };
        let target = destination.join(relative);
        if entry.is_dir() {
            fs::create_dir_all(&target)?;
        } else {
            if let Some(parent) = target.parent() {
                fs::create_dir_all(parent)?;
            }
            io::copy(&mut entry, &mut File::create(&target)?)?;
        }
    }
    Ok(())
}

fn extract_7z(file: File, destination: &Path) -> io::Result<()> {
    let mut unsafe_path = false;
    sevenz_rust2::decompress_with_extract_fn(
        BufReader::new(file),
        destination,
        |entry, reader, _| {
            let Some(relative) = safe_relative(entry.name()) else {
                unsafe_path = true;
                return Ok(false);
            };
            let target = destination.join(relative);
            if entry.is_directory() {
                fs::create_dir_all(&target)?;
            } else {
                if let Some(parent) = target.parent() {
                    fs::create_dir_all(parent)?;
                }
                io::copy(reader, &mut File::create(&target)?)?;
            }
            Ok(true)
        },
    )
    .map_err(io::Error::other)?;
    if unsafe_path {
        return Err(io::Error::other("The archive has an unsafe file path."));
    }
    Ok(())
}

/// Turns an archive path into a relative path with no `..`, root or drive parts.
pub fn safe_relative(name: &str) -> Option<PathBuf> {
    let normalised = name.replace('\\', "/");
    let mut out = PathBuf::new();
    for component in Path::new(&normalised).components() {
        match component {
            Component::Normal(part) if is_file_component(part.to_str()?) => out.push(part),
            Component::CurDir => {}
            _ => return None,
        }
    }
    (!out.as_os_str().is_empty()).then_some(out)
}

fn is_file_component(part: &str) -> bool {
    if part.ends_with([' ', '.'])
        || part
            .chars()
            .any(|c| c.is_control() || "<>:\"|?*".contains(c))
    {
        return false;
    }
    let base = part
        .split('.')
        .next()
        .unwrap_or(part)
        .trim_end()
        .to_ascii_uppercase();
    !matches!(
        base.as_str(),
        "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
    ) && !["COM", "LPT"].iter().any(|prefix| {
        base.strip_prefix(prefix).is_some_and(|suffix| {
            matches!(
                suffix,
                "0" | "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "¹" | "²" | "³"
            )
        })
    })
}

/// Every file under `root`, as paths relative to it, sorted.
pub fn files_under(root: &Path) -> io::Result<Vec<PathBuf>> {
    let mut found = Vec::new();
    let mut pending = vec![PathBuf::new()];
    while let Some(relative) = pending.pop() {
        for entry in fs::read_dir(root.join(&relative))? {
            let entry = entry?;
            let path = relative.join(entry.file_name());
            let kind = entry.file_type()?;
            if kind.is_dir() {
                pending.push(path);
            } else if kind.is_file() {
                found.push(path);
            }
        }
    }
    found.sort();
    Ok(found)
}

fn first_component(path: &Path) -> String {
    path.components()
        .next()
        .map(|part| part.as_os_str().to_string_lossy().to_lowercase())
        .unwrap_or_default()
}

fn strip_first(path: &Path) -> PathBuf {
    path.components().skip(1).collect()
}

/// Moves every file from `from` to its mapped place under `to`. Files mapped to `None`
/// are left behind.
fn rearrange(from: &Path, to: &Path, map: impl Fn(&Path) -> Option<PathBuf>) -> io::Result<usize> {
    let mut moved = 0;
    for relative in files_under(from)? {
        let Some(target) = map(&relative) else {
            continue;
        };
        let target = to.join(target);
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::rename(from.join(&relative), target)?;
        moved += 1;
    }
    Ok(moved)
}

/// Lays out a Nexus Mods archive. Wrapping folders like `Cool Mod v1.2/` are removed, and
/// files go under `subfolder` (for example `Data` for Bethesda games).
pub fn layout_nexus(extracted: &Path, staged: &Path, subfolder: &str) -> io::Result<usize> {
    let mut files: Vec<PathBuf> = files_under(extracted)?
        .into_iter()
        .filter(|path| first_component(path) != "fomod")
        .collect();
    let mut stripped = 0;
    while let Some(first) = files.first().map(|path| first_component(path)) {
        let single_folder = files
            .iter()
            .all(|path| path.components().count() > 1 && first_component(path) == first);
        let subfolder_name = Path::new(subfolder)
            .file_name()
            .map(|name| name.to_string_lossy().to_lowercase());
        let is_subfolder = subfolder_name.as_deref() == Some(first.as_str());
        if !single_folder || (GAME_FOLDERS.contains(&first.as_str()) && !is_subfolder) {
            break;
        }
        files = files.iter().map(|path| strip_first(path)).collect();
        stripped += 1;
        if is_subfolder {
            break;
        }
    }
    let base = safe_relative(subfolder).unwrap_or_default();
    let moved = rearrange(extracted, staged, |path| {
        if first_component(path) == "fomod" {
            return None;
        }
        let inner: PathBuf = path.components().skip(stripped).collect();
        (!inner.as_os_str().is_empty()).then(|| base.join(inner))
    })?;
    if moved == 0 {
        return Err(io::Error::other("The mod archive has no files to install."));
    }
    Ok(moved)
}

/// Lays out a Thunderstore package the way BepInEx mod managers do: plugins go to
/// `BepInEx/plugins/<package>/`, a BepInEx pack goes into the game folder itself.
pub fn layout_thunderstore(extracted: &Path, staged: &Path, package: &str) -> io::Result<usize> {
    let files = files_under(extracted)?;
    let is_metadata = |path: &Path| {
        path.components().count() == 1
            && PACKAGE_METADATA.contains(&path.to_string_lossy().to_lowercase().as_str())
    };
    // A BepInEx pack wraps the loader in one folder that holds BepInEx/ and winhttp.dll.
    let wrapper = files.iter().find_map(|path| {
        let mut parts = path.components();
        let top = parts.next()?.as_os_str().to_string_lossy().into_owned();
        let next = parts.next()?.as_os_str().to_string_lossy().to_lowercase();
        (path.components().count() >= 2 && (next == "bepinex" || next == "winhttp.dll"))
            .then_some(top)
    });
    let has_bepinex_root = files
        .iter()
        .any(|path| path.components().count() > 1 && first_component(path) == "bepinex");
    let moved = rearrange(extracted, staged, |path| {
        if is_metadata(path) {
            return None;
        }
        if let Some(wrapper) = &wrapper {
            let top = path.components().next()?.as_os_str().to_string_lossy();
            return (top == wrapper.as_str()).then(|| strip_first(path));
        }
        if has_bepinex_root {
            return Some(path.to_owned());
        }
        let bepinex = Path::new("BepInEx");
        match first_component(path).as_str() {
            folder @ ("plugins" | "patchers" | "monomod" | "core")
                if path.components().count() > 1 =>
            {
                Some(bepinex.join(folder).join(package).join(strip_first(path)))
            }
            "config" if path.components().count() > 1 => {
                Some(bepinex.join("config").join(strip_first(path)))
            }
            _ => Some(bepinex.join("plugins").join(package).join(path)),
        }
    })?;
    if moved == 0 {
        return Err(io::Error::other("The package has no files to install."));
    }
    Ok(moved)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn write_zip(path: &Path, entries: &[&str]) {
        let mut writer = zip::ZipWriter::new(File::create(path).unwrap());
        for name in entries {
            writer
                .start_file(*name, zip::write::SimpleFileOptions::default())
                .unwrap();
            writer.write_all(name.as_bytes()).unwrap();
        }
        writer.finish().unwrap();
    }

    fn staged_files(root: &Path) -> Vec<String> {
        files_under(root)
            .unwrap()
            .iter()
            .map(|path| path.to_string_lossy().replace('\\', "/"))
            .collect()
    }

    fn arrange(
        entries: &[&str],
        layout: impl Fn(&Path, &Path) -> io::Result<usize>,
    ) -> Vec<String> {
        let directory = tempfile::tempdir().unwrap();
        let archive = directory.path().join("mod.zip");
        write_zip(&archive, entries);
        let extracted = directory.path().join("extracted");
        let staged = directory.path().join("staged");
        extract(&archive, &extracted).unwrap();
        layout(&extracted, &staged).unwrap();
        staged_files(&staged)
    }

    #[test]
    fn rejects_unsafe_paths() {
        assert_eq!(safe_relative("a/b.txt"), Some(PathBuf::from("a/b.txt")));
        assert_eq!(safe_relative("a\\b.txt"), Some(PathBuf::from("a/b.txt")));
        assert_eq!(safe_relative("./a.txt"), Some(PathBuf::from("a.txt")));
        assert_eq!(safe_relative("../evil.dll"), None);
        assert_eq!(safe_relative("/etc/passwd"), None);
        assert_eq!(safe_relative("a/file.txt:stream"), None);
        assert_eq!(safe_relative("a/NUL.txt"), None);
        assert_eq!(safe_relative("a/filename. "), None);
        assert_eq!(safe_relative(""), None);
    }

    #[test]
    fn refuses_archives_it_cannot_read() {
        let directory = tempfile::tempdir().unwrap();
        let rar = directory.path().join("mod.rar");
        fs::write(&rar, b"Rar!\x1a\x07\x00").unwrap();
        let error = extract(&rar, &directory.path().join("out")).unwrap_err();
        assert!(error.to_string().contains(".rar"));
    }

    #[test]
    fn strips_wrapping_folders_for_nexus() {
        let files = arrange(
            &[
                "Cool Mod 1.2/Data/textures/a.dds",
                "Cool Mod 1.2/Data/a.esp",
            ],
            |from, to| layout_nexus(from, to, ""),
        );
        assert_eq!(files, ["Data/a.esp", "Data/textures/a.dds"]);
    }

    #[test]
    fn places_nexus_files_in_the_subfolder() {
        let files = arrange(
            &["Wrapper/meshes/a.nif", "Wrapper/a.esp", "fomod/info.xml"],
            |from, to| layout_nexus(from, to, "Data"),
        );
        assert_eq!(files, ["Data/a.esp", "Data/meshes/a.nif"]);
        let files = arrange(&["Data/a.esp"], |from, to| layout_nexus(from, to, "Data"));
        assert_eq!(files, ["Data/a.esp"]);
    }

    #[test]
    fn installs_thunderstore_plugins_in_their_own_folder() {
        let files = arrange(
            &[
                "manifest.json",
                "icon.png",
                "README.md",
                "Cool.dll",
                "assets/x.bundle",
            ],
            |from, to| layout_thunderstore(from, to, "Author-Cool"),
        );
        assert_eq!(
            files,
            [
                "BepInEx/plugins/Author-Cool/Cool.dll",
                "BepInEx/plugins/Author-Cool/assets/x.bundle"
            ]
        );
        let files = arrange(
            &[
                "manifest.json",
                "plugins/Cool.dll",
                "config/cool.cfg",
                "patchers/P.dll",
            ],
            |from, to| layout_thunderstore(from, to, "Author-Cool"),
        );
        assert_eq!(
            files,
            [
                "BepInEx/config/cool.cfg",
                "BepInEx/patchers/Author-Cool/P.dll",
                "BepInEx/plugins/Author-Cool/Cool.dll"
            ]
        );
    }

    #[test]
    fn unwraps_the_bepinex_pack_into_the_game_folder() {
        let files = arrange(
            &[
                "manifest.json",
                "BepInExPack/winhttp.dll",
                "BepInExPack/doorstop_config.ini",
                "BepInExPack/BepInEx/core/BepInEx.dll",
            ],
            |from, to| layout_thunderstore(from, to, "BepInEx-BepInExPack"),
        );
        assert_eq!(
            files,
            [
                "BepInEx/core/BepInEx.dll",
                "doorstop_config.ini",
                "winhttp.dll"
            ]
        );
    }
}
