//! The smaller stores: GOG Galaxy, Ubisoft Connect, EA app, Riot Client, itch, and games
//! from Battle.net, Rockstar and Amazon that list themselves in Windows' installed apps.

use super::registry::Hive;
use super::{Detected, Env, native};
use crate::library::{Launch, Platform};
use std::fs;
use std::path::{Path, PathBuf};

const GOG: &str = r"SOFTWARE\WOW6432Node\GOG.com\Games";
const UBISOFT: &str = r"SOFTWARE\WOW6432Node\Ubisoft\Launcher\Installs";
const UNINSTALL: [(Hive, &str); 3] = [
    (
        Hive::LocalMachine,
        r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall",
    ),
    (
        Hive::LocalMachine,
        r"SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall",
    ),
    (
        Hive::CurrentUser,
        r"Software\Microsoft\Windows\CurrentVersion\Uninstall",
    ),
];

pub fn gog(env: &Env) -> Vec<Detected> {
    let mut games = Vec::new();
    for id in env.registry.subkeys(Hive::LocalMachine, GOG) {
        let key = format!(r"{GOG}\{id}");
        let value = |name: &str| env.registry.value(Hive::LocalMachine, &key, name);
        // DLC and extras point at the game they belong to.
        if value("dependsOn").is_some_and(|parent| !parent.trim().is_empty()) {
            continue;
        }
        let (Some(name), Some(path)) = (value("gameName"), value("path")) else {
            continue;
        };
        let Some(title) = super::clean_title(&name) else {
            continue;
        };
        let install_dir = native(&path);
        if !install_dir.is_dir() {
            continue;
        }
        let executable = value("exe")
            .map(|exe| native(&exe))
            .filter(|exe| exe.is_file())
            .unwrap_or_else(|| super::executable_or_folder(&install_dir, &title));
        games.push(Detected {
            source: format!("gog:{id}"),
            title,
            platform: Platform::Gog,
            executable,
            launch: None,
            install_dir,
        });
    }
    games
}

pub fn ubisoft(env: &Env) -> Vec<Detected> {
    let mut games = Vec::new();
    for id in env.registry.subkeys(Hive::LocalMachine, UBISOFT) {
        if id.is_empty() || !id.chars().all(|c| c.is_ascii_digit()) {
            continue;
        }
        let Some(path) = env.registry.value(
            Hive::LocalMachine,
            &format!(r"{UBISOFT}\{id}"),
            "InstallDir",
        ) else {
            continue;
        };
        let install_dir = native(path.trim_end_matches(['/', '\\']));
        if !install_dir.is_dir() {
            continue;
        }
        let name = env
            .registry
            .value(
                Hive::LocalMachine,
                &format!(r"{}\Uplay Install {id}", UNINSTALL[1].1),
                "DisplayName",
            )
            .or_else(|| folder_name(&install_dir));
        let Some(title) = name.as_deref().and_then(super::clean_title) else {
            continue;
        };
        games.push(Detected {
            source: format!("ubisoft:{id}"),
            executable: super::executable_or_folder(&install_dir, &title),
            title,
            platform: Platform::Ubisoft,
            launch: Some(Launch::Uri(format!("uplay://launch/{id}/0"))),
            install_dir,
        });
    }
    games
}

/// EA app games carry an `__Installer\installerdata.xml` that names the game and its exe.
pub fn ea(env: &Env) -> Vec<Detected> {
    let mut folders: Vec<PathBuf> = Vec::new();
    for drive in &env.drives {
        for library in [r"Program Files\EA Games", "EA Games"] {
            if let Ok(entries) = fs::read_dir(super::join(drive, library)) {
                folders.extend(entries.flatten().map(|entry| entry.path()));
            }
        }
    }
    for entry in uninstall(env) {
        if entry.publisher.contains("Electronic Arts")
            && let Some(location) = entry.location
        {
            folders.push(location);
        }
    }
    let mut seen = std::collections::HashSet::new();
    let mut games = Vec::new();
    for folder in folders {
        if !seen.insert(super::key(&folder)) {
            continue;
        }
        let Ok(xml) = fs::read_to_string(super::join(&folder, r"__Installer\installerdata.xml"))
        else {
            continue;
        };
        if let Some(game) = ea_game(&folder, &xml) {
            games.push(game);
        }
    }
    games
}

fn ea_game(folder: &Path, xml: &str) -> Option<Detected> {
    let document = roxmltree::Document::parse(xml).ok()?;
    let titles: Vec<_> = document
        .descendants()
        .filter(|node| node.tag_name().name() == "gameTitle")
        .collect();
    let name = titles
        .iter()
        .find(|node| node.attribute("locale") == Some("en_US"))
        .or(titles.first())
        .and_then(|node| node.text())
        .map(str::to_owned)
        .or_else(|| folder_name(folder))?;
    let title = super::clean_title(&name)?;
    // Paths look like "[HKEY_LOCAL_MACHINE\SOFTWARE\...\Install Dir]bin\Game.exe".
    let executable = document
        .descendants()
        .filter(|node| node.tag_name().name() == "filePath")
        .filter_map(|node| node.text())
        .map(|path| path.rsplit(']').next().unwrap_or(path).trim())
        .map(|relative| super::join(folder, relative))
        .find(|path| path.is_file())
        .unwrap_or_else(|| super::executable_or_folder(folder, &title));
    Some(Detected {
        source: format!(
            "ea:{}",
            super::key(Path::new(&folder_name(folder)?)).display()
        ),
        title,
        platform: Platform::Ea,
        executable,
        launch: None,
        install_dir: folder.to_owned(),
    })
}

/// Riot keeps a settings file per installed product, and one client that starts them all.
pub fn riot(env: &Env) -> Vec<Detected> {
    let Some(program_data) = &env.program_data else {
        return Vec::new();
    };
    let riot = program_data.join("Riot Games");
    let client = fs::read_to_string(riot.join("RiotClientInstalls.json"))
        .ok()
        .and_then(|text| serde_json::from_str::<serde_json::Value>(&text).ok())
        .and_then(|json| {
            ["rc_default", "rc_live"]
                .iter()
                .find_map(|key| json.get(key)?.as_str().map(native))
        })
        .filter(|path| path.is_file());
    let Some(client) = client else {
        return Vec::new();
    };
    let Ok(entries) = fs::read_dir(riot.join("Metadata")) else {
        return Vec::new();
    };
    let mut products: Vec<String> = entries
        .flatten()
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .collect();
    products.sort();
    let mut games = Vec::new();
    for folder in products {
        let Some((product, patchline)) = folder.split_once('.') else {
            continue;
        };
        let safe = |text: &str| {
            !text.is_empty()
                && text
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
        };
        if product == "riot_client" || !safe(product) || !safe(patchline) {
            continue;
        }
        let settings = riot
            .join("Metadata")
            .join(&folder)
            .join(format!("{folder}.product_settings.yaml"));
        let Some(install_dir) = fs::read_to_string(settings)
            .ok()
            .and_then(|text| yaml_value(&text, "product_install_full_path"))
            .map(|path| native(&path))
            .filter(|path| path.is_dir())
        else {
            continue;
        };
        let title = match product {
            "valorant" => "VALORANT".to_owned(),
            "league_of_legends" => "League of Legends".to_owned(),
            "bacon" => "Legends of Runeterra".to_owned(),
            "lion" => "2XKO".to_owned(),
            other => other
                .split('_')
                .map(|word| {
                    let mut chars = word.chars();
                    chars.next().map_or_else(String::new, |first| {
                        first.to_uppercase().chain(chars).collect()
                    })
                })
                .collect::<Vec<_>>()
                .join(" "),
        };
        games.push(Detected {
            source: format!("riot:{product}.{patchline}"),
            executable: super::executable_or_folder(&install_dir, &title),
            title,
            platform: Platform::Riot,
            launch: Some(Launch::Program {
                program: client.clone(),
                args: vec![
                    format!("--launch-product={product}"),
                    format!("--launch-patchline={patchline}"),
                ],
            }),
            install_dir,
        });
    }
    games
}

/// A top-level `key: value` line from a simple YAML file.
fn yaml_value(text: &str, key: &str) -> Option<String> {
    text.lines().find_map(|line| {
        let value = line.strip_prefix(key)?.trim_start().strip_prefix(':')?;
        let value = value.trim().trim_matches(|c| c == '"' || c == '\'');
        (!value.is_empty()).then(|| value.to_owned())
    })
}

/// itch keeps each game in its own folder under %APPDATA%\itch\apps.
pub fn itch(env: &Env) -> Vec<Detected> {
    let Some(app_data) = &env.app_data else {
        return Vec::new();
    };
    let Ok(entries) = fs::read_dir(app_data.join("itch").join("apps")) else {
        return Vec::new();
    };
    let mut folders: Vec<PathBuf> = entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.is_dir())
        .collect();
    folders.sort();
    folders
        .into_iter()
        .filter_map(|folder| {
            let title = super::clean_title(&super::folders::pretty(&folder_name(&folder)?))?;
            let executable = super::folders::best_executable(&folder, &title)?;
            Some(Detected {
                source: format!("itch:{}", super::key(&folder).display()),
                title,
                platform: Platform::Itch,
                executable,
                launch: None,
                install_dir: folder,
            })
        })
        .collect()
}

struct Installed {
    key: String,
    name: String,
    publisher: String,
    location: Option<PathBuf>,
    uninstall: String,
}

fn uninstall(env: &Env) -> Vec<Installed> {
    let mut entries = Vec::new();
    for (hive, root) in UNINSTALL {
        for key in env.registry.subkeys(hive, root) {
            let path = format!(r"{root}\{key}");
            let value = |name: &str| env.registry.value(hive, &path, name).unwrap_or_default();
            let location = value("InstallLocation");
            let location = location.trim().trim_matches('"');
            entries.push(Installed {
                name: value("DisplayName"),
                publisher: value("Publisher"),
                location: (!location.is_empty())
                    .then(|| native(location.trim_end_matches(['/', '\\'])))
                    .filter(|path| path.is_dir()),
                uninstall: value("UninstallString"),
                key,
            });
        }
    }
    entries
}

/// Battle.net, Rockstar Games Launcher and Amazon Games register their games as installed apps.
pub fn uninstall_entries(env: &Env) -> Vec<Detected> {
    let entries = uninstall(env);
    let battle_net = entries
        .iter()
        .find(|entry| entry.name == "Battle.net")
        .and_then(|entry| entry.location.clone())
        .or_else(|| {
            env.program_files_x86
                .as_ref()
                .map(|dir| dir.join("Battle.net"))
        })
        .map(|dir| dir.join("Battle.net.exe"))
        .filter(|exe| exe.is_file());
    let mut games = Vec::new();
    for entry in &entries {
        let Some(install_dir) = entry.location.clone() else {
            continue;
        };
        let Some(title) = super::clean_title(&entry.name) else {
            continue;
        };
        let game = if entry.publisher == "Blizzard Entertainment" && entry.name != "Battle.net" {
            let uid = argument(&entry.uninstall, "--uid=").unwrap_or_default();
            let launch = blizzard_code(&uid)
                .zip(battle_net.clone())
                .map(|(code, program)| Launch::Program {
                    program,
                    args: vec![format!("--exec=launch {code}")],
                });
            Detected {
                source: format!(
                    "battlenet:{}",
                    if uid.is_empty() { &entry.key } else { &uid }
                ),
                executable: super::executable_or_folder(&install_dir, &title),
                title,
                platform: Platform::BattleNet,
                launch,
                install_dir,
            }
        } else if entry.publisher == "Rockstar Games"
            && !entry.name.contains("Launcher")
            && !entry.name.contains("Social Club")
        {
            Detected {
                source: format!("rockstar:{}", entry.key.to_lowercase()),
                executable: play_exe(&install_dir)
                    .unwrap_or_else(|| super::executable_or_folder(&install_dir, &title)),
                title,
                platform: Platform::Rockstar,
                launch: None,
                install_dir,
            }
        } else if entry.uninstall.contains("Amazon Game Remover")
            && let Some(id) = argument(&entry.uninstall, "-p ")
            && id
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'))
        {
            Detected {
                source: format!("amazon:{id}"),
                executable: super::executable_or_folder(&install_dir, &title),
                title,
                platform: Platform::Amazon,
                launch: Some(Launch::Uri(format!("amazon-games://play/{id}"))),
                install_dir,
            }
        } else {
            continue;
        };
        games.push(game);
    }
    games
}

/// The word after `flag` in a command line, without quotes.
fn argument(command: &str, flag: &str) -> Option<String> {
    let start = command.find(flag)? + flag.len();
    let value: String = command[start..]
        .trim_start_matches('"')
        .chars()
        .take_while(|c| !c.is_whitespace() && *c != '"')
        .collect();
    (!value.is_empty()).then_some(value)
}

/// Battle.net's launch codes for the install ids its games register with.
fn blizzard_code(uid: &str) -> Option<&'static str> {
    Some(match uid {
        "prometheus" => "Pro",
        "wow" => "WoW",
        "diablo3" => "D3",
        "fenris" => "Fen",
        "osi" => "OSI",
        "s1" => "S1",
        "s2" => "S2",
        "hero" => "Hero",
        "hs_beta" => "WTCG",
        "w3" => "W3",
        "odin" => "ODIN",
        "viper" => "VIPR",
        "lazarus" => "LAZR",
        "zeus" => "ZEUS",
        "fore" => "FORE",
        "auks" => "AUKS",
        _ => return None,
    })
}

/// Rockstar titles start through a small Play*.exe that checks the launcher first.
fn play_exe(folder: &Path) -> Option<PathBuf> {
    let mut found: Vec<PathBuf> = fs::read_dir(folder)
        .ok()?
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| {
            path.file_name().is_some_and(|name| {
                let name = name.to_string_lossy().to_lowercase();
                name.starts_with("play") && name.ends_with(".exe")
            })
        })
        .collect();
    found.sort();
    found.into_iter().next()
}

fn folder_name(path: &Path) -> Option<String> {
    path.file_name()
        .map(|name| name.to_string_lossy().into_owned())
}

#[cfg(test)]
mod tests {
    use super::super::fixture::{self, windows};
    use super::super::registry::Fake;
    use super::*;

    fn env<'a>(registry: &'a Fake, base: &Path) -> Env<'a> {
        Env {
            registry,
            program_data: Some(base.join("ProgramData")),
            program_files_x86: Some(base.join("x86")),
            app_data: Some(base.join("AppData")),
            drives: vec![base.join("C")],
            folders: Vec::new(),
        }
    }

    #[test]
    fn reads_gog_and_ubisoft_from_the_registry() {
        let root = tempfile::tempdir().unwrap();
        let base = root.path();
        let mut registry = Fake::default();
        let witcher = base.join("GOG Games/The Witcher 3");
        fixture::exe(&witcher, "bin/x64/witcher3.exe", 100);
        let key = format!(r"{GOG}\1207664643");
        registry.set(
            Hive::LocalMachine,
            &key,
            "gameName",
            "The Witcher 3: Wild Hunt",
        );
        registry.set(Hive::LocalMachine, &key, "path", windows(&witcher));
        registry.set(
            Hive::LocalMachine,
            &key,
            "exe",
            windows(&witcher.join("bin/x64/witcher3.exe")),
        );
        let dlc = format!(r"{GOG}\1");
        registry.set(Hive::LocalMachine, &dlc, "gameName", "Soundtrack");
        registry.set(Hive::LocalMachine, &dlc, "path", windows(&witcher));
        registry.set(Hive::LocalMachine, &dlc, "dependsOn", "1207664643");
        let siege = base.join("Ubisoft/Rainbow Six Siege");
        fixture::exe(&siege, "RainbowSix.exe", 100);
        registry.set(
            Hive::LocalMachine,
            &format!(r"{UBISOFT}\635"),
            "InstallDir",
            format!("{}/", siege.display()),
        );
        registry.set(
            Hive::LocalMachine,
            &format!(r"{}\Uplay Install 635", UNINSTALL[1].1),
            "DisplayName",
            "Tom Clancy's Rainbow Six Siege",
        );
        let env = env(&registry, base);
        let gog = gog(&env);
        assert_eq!(gog.len(), 1);
        assert_eq!(gog[0].title, "The Witcher 3: Wild Hunt");
        assert!(gog[0].executable.ends_with("witcher3.exe"));
        let ubisoft = ubisoft(&env);
        assert_eq!(ubisoft[0].title, "Tom Clancy's Rainbow Six Siege");
        assert_eq!(
            ubisoft[0].launch,
            Some(Launch::Uri("uplay://launch/635/0".into()))
        );
    }

    #[test]
    fn reads_ea_installer_data() {
        let root = tempfile::tempdir().unwrap();
        let base = root.path();
        let game = base.join(r"C/Program Files/EA Games/Apex");
        fixture::exe(&game, "r5apex.exe", 100);
        fixture::file(
            &game,
            r"__Installer\installerdata.xml",
            r#"<DiPManifest><gameTitles><gameTitle locale="de_DE">Apex DE</gameTitle><gameTitle locale="en_US">Apex Legends</gameTitle></gameTitles>
            <runtime><launcher><filePath>[HKEY_LOCAL_MACHINE\SOFTWARE\Respawn\Apex\Install Dir]r5apex.exe</filePath></launcher></runtime></DiPManifest>"#,
        );
        let registry = Fake::default();
        let games = ea(&env(&registry, base));
        assert_eq!(games.len(), 1);
        assert_eq!(games[0].title, "Apex Legends");
        assert!(games[0].executable.ends_with("r5apex.exe"));
        assert_eq!(games[0].source, "ea:apex");
    }

    #[test]
    fn launches_riot_games_through_the_client() {
        let root = tempfile::tempdir().unwrap();
        let base = root.path();
        let data = base.join("ProgramData/Riot Games");
        let client = base.join("Riot Games/Riot Client/RiotClientServices.exe");
        let valorant = base.join("Riot Games/VALORANT");
        fixture::exe(&client, "", 10);
        fixture::exe(&valorant, "live/VALORANT.exe", 10);
        fixture::file(
            &data,
            "RiotClientInstalls.json",
            &format!(
                r#"{{"rc_default":"{}"}}"#,
                windows(&client).replace('\\', "\\\\")
            ),
        );
        fixture::file(
            &data,
            "Metadata/valorant.live/valorant.live.product_settings.yaml",
            &format!(
                "product_install_full_path: \"{}\"\nproduct_install_root: \"x\"\n",
                windows(&valorant).replace('\\', "/")
            ),
        );
        fixture::file(
            &data,
            "Metadata/riot_client/riot_client.product_settings.yaml",
            "x: y",
        );
        let registry = Fake::default();
        let games = riot(&env(&registry, base));
        assert_eq!(games.len(), 1);
        assert_eq!(games[0].title, "VALORANT");
        assert_eq!(
            games[0].launch,
            Some(Launch::Program {
                program: client,
                args: vec![
                    "--launch-product=valorant".into(),
                    "--launch-patchline=live".into()
                ],
            })
        );
    }

    #[test]
    fn reads_battle_net_rockstar_and_amazon_installs() {
        let root = tempfile::tempdir().unwrap();
        let base = root.path();
        let mut registry = Fake::default();
        let bnet = base.join("x86/Battle.net");
        fixture::exe(&bnet, "Battle.net.exe", 10);
        let overwatch = base.join("Overwatch");
        fixture::exe(&overwatch, "_retail_/Overwatch.exe", 100);
        let gta = base.join("Grand Theft Auto V");
        fixture::exe(&gta, "GTA5.exe", 1000);
        fixture::exe(&gta, "PlayGTAV.exe", 10);
        let amazon = base.join("Amazon Games/Library/Quake");
        fixture::exe(&amazon, "Quake.exe", 10);
        let root_key = UNINSTALL[1].1;
        let add = |registry: &mut Fake, key: &str, values: &[(&str, String)]| {
            for (name, value) in values {
                registry.set(
                    Hive::LocalMachine,
                    &format!(r"{root_key}\{key}"),
                    name,
                    value.clone(),
                );
            }
        };
        add(
            &mut registry,
            "Overwatch",
            &[
                ("DisplayName", "Overwatch".into()),
                ("Publisher", "Blizzard Entertainment".into()),
                ("InstallLocation", windows(&overwatch)),
                (
                    "UninstallString",
                    r#""C:\ProgramData\Battle.net\Agent\Blizzard Uninstaller.exe" --lang=enUS --uid=prometheus --displayname="Overwatch""#.into(),
                ),
            ],
        );
        add(
            &mut registry,
            "{5EFC6C07-6B87-43FC-9524-F9E967241741}",
            &[
                ("DisplayName", "Grand Theft Auto V".into()),
                ("Publisher", "Rockstar Games".into()),
                ("InstallLocation", format!("\"{}\"", windows(&gta))),
            ],
        );
        add(
            &mut registry,
            "AmazonGames/Quake",
            &[
                ("DisplayName", "Quake".into()),
                ("Publisher", "id Software".into()),
                ("InstallLocation", windows(&amazon)),
                (
                    "UninstallString",
                    r#""C:\Users\x\AppData\Local\Amazon Games\App\Amazon Game Remover.exe" -m Game -p amzn1.adg.product.1234"#.into(),
                ),
            ],
        );
        add(
            &mut registry,
            "Notepad++",
            &[
                ("DisplayName", "Notepad++".into()),
                ("InstallLocation", windows(base)),
            ],
        );
        let games = uninstall_entries(&env(&registry, base));
        let sources: Vec<&str> = games.iter().map(|game| game.source.as_str()).collect();
        assert_eq!(
            sources,
            [
                "amazon:amzn1.adg.product.1234",
                "battlenet:prometheus",
                "rockstar:{5efc6c07-6b87-43fc-9524-f9e967241741}"
            ]
        );
        assert_eq!(
            games[0].launch,
            Some(Launch::Uri(
                "amazon-games://play/amzn1.adg.product.1234".into()
            ))
        );
        assert_eq!(
            games[1].launch,
            Some(Launch::Program {
                program: bnet.join("Battle.net.exe"),
                args: vec!["--exec=launch Pro".into()],
            })
        );
        assert!(games[1].executable.ends_with("Overwatch.exe"));
        assert!(games[2].executable.ends_with("PlayGTAV.exe"));
    }

    #[test]
    fn finds_itch_apps() {
        let root = tempfile::tempdir().unwrap();
        let base = root.path();
        fixture::exe(
            &base.join("AppData/itch/apps/celeste-classic"),
            "Celeste.exe",
            10,
        );
        let registry = Fake::default();
        let games = itch(&env(&registry, base));
        assert_eq!(games[0].title, "Celeste Classic");
        assert_eq!(games[0].platform, Platform::Itch);
    }
}
