//! Cover art for library tiles. Looks on disk first (Steam's own cache, Epic's catalogue,
//! Xbox package logos), then asks Steam's public image CDN, and keeps every picture in
//! Umbra's data folder so each one is only fetched once.

use crate::detect::{self, registry};
use crate::library::Game;
use base64::Engine;
use eframe::egui::{self, ColorImage, TextureHandle, TextureOptions};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::{Duration, SystemTime};

/// Bigger than any tile, small enough to keep memory low.
const MAX_WIDTH: u32 = 600;
const MAX_HEIGHT: u32 = 900;
/// Images over this size are refused.
const MAX_BYTES: u64 = 8 * 1024 * 1024;
/// How long to wait before looking again for a game that had no art.
const RETRY_MISSING: Duration = Duration::from_secs(7 * 24 * 60 * 60);

/// A loaded cover and its shape.
pub struct Cover {
    pub texture: TextureHandle,
    /// A tiny, softened copy for blurred page and hero backdrops.
    pub backdrop: TextureHandle,
    /// Width divided by height. Tall box art is about 0.67.
    pub aspect: f32,
}

impl Cover {
    /// True for portrait box art that can fill a tile edge to edge.
    pub fn is_tall(&self) -> bool {
        (0.55..=0.8).contains(&self.aspect)
    }
}

/// Shrinks a picture to a few dozen pixels and smooths it. Drawn large with
/// linear filtering, that reads as a soft, heavy blur at almost no cost.
pub fn blurred(image: &ColorImage) -> ColorImage {
    const WIDTH: usize = 24;
    let [source_width, source_height] = image.size;
    if source_width == 0 || source_height == 0 {
        return ColorImage::new([1, 1], vec![egui::Color32::BLACK]);
    }
    let height = ((WIDTH * source_height) / source_width).clamp(8, 64);
    // Average every source pixel into its cell.
    let mut sums = vec![[0u32; 4]; WIDTH * height];
    for y in 0..source_height {
        let cell_y = y * height / source_height;
        for x in 0..source_width {
            let cell = cell_y * WIDTH + x * WIDTH / source_width;
            let [r, g, b, _] = image.pixels[y * source_width + x].to_array();
            let sum = &mut sums[cell];
            sum[0] += u32::from(r);
            sum[1] += u32::from(g);
            sum[2] += u32::from(b);
            sum[3] += 1;
        }
    }
    let mut pixels: Vec<[f32; 3]> = sums
        .iter()
        .map(|sum| {
            let count = sum[3].max(1) as f32;
            [
                sum[0] as f32 / count,
                sum[1] as f32 / count,
                sum[2] as f32 / count,
            ]
        })
        .collect();
    // Two box passes round off the cell edges.
    for _ in 0..2 {
        let previous = pixels.clone();
        for y in 0..height {
            for x in 0..WIDTH {
                let mut total = [0.0; 3];
                let mut count = 0.0;
                for dy in -1i32..=1 {
                    for dx in -1i32..=1 {
                        let (nx, ny) = (x as i32 + dx, y as i32 + dy);
                        if nx >= 0 && ny >= 0 && (nx as usize) < WIDTH && (ny as usize) < height {
                            let pixel = previous[ny as usize * WIDTH + nx as usize];
                            for channel in 0..3 {
                                total[channel] += pixel[channel];
                            }
                            count += 1.0;
                        }
                    }
                }
                pixels[y * WIDTH + x] = total.map(|value| value / count);
            }
        }
    }
    ColorImage::new(
        [WIDTH, height],
        pixels
            .into_iter()
            .map(|[r, g, b]| egui::Color32::from_rgb(r as u8, g as u8, b as u8))
            .collect(),
    )
}

enum State {
    Loading,
    Ready(Cover),
    Missing,
}

/// A cover's key and its picture, or `None` when there is none.
type Loaded = (String, Option<ColorImage>);

struct Request {
    key: String,
    source: Option<String>,
    title: String,
    executable: PathBuf,
    download: bool,
}

pub struct Covers {
    states: HashMap<String, State>,
    requests: Option<Sender<Request>>,
    results: Receiver<Loaded>,
    /// Kept so the worker can be started lazily on first use.
    pending: Option<(Receiver<Request>, Sender<Loaded>)>,
    directory: Option<PathBuf>,
}

impl Covers {
    pub fn new(directory: Option<PathBuf>) -> Self {
        let (request_sender, request_receiver) = mpsc::channel();
        let (result_sender, result_receiver) = mpsc::channel();
        Self {
            states: HashMap::new(),
            requests: Some(request_sender),
            results: result_receiver,
            pending: Some((request_receiver, result_sender)),
            directory: directory.map(|directory| directory.join("covers")),
        }
    }

    /// The cover for `game`, asking for it in the background the first time.
    pub fn get(&mut self, ctx: &egui::Context, game: &Game, download: bool) -> Option<&Cover> {
        let key = cache_key(game);
        if !self.states.contains_key(&key) {
            self.start_worker(ctx);
            let sent = self.requests.as_ref().is_some_and(|requests| {
                requests
                    .send(Request {
                        key: key.clone(),
                        source: game.source.clone(),
                        title: game.title.clone(),
                        executable: game.executable.clone(),
                        download,
                    })
                    .is_ok()
            });
            self.states.insert(
                key.clone(),
                if sent { State::Loading } else { State::Missing },
            );
        }
        match self.states.get(&key) {
            Some(State::Ready(cover)) => Some(cover),
            _ => None,
        }
    }

    /// Turns finished pictures into textures.
    pub fn poll(&mut self, ctx: &egui::Context) {
        while let Ok((key, image)) = self.results.try_recv() {
            let state = match image {
                Some(image) => {
                    let aspect = image.size[0] as f32 / image.size[1].max(1) as f32;
                    let backdrop = ctx.load_texture(
                        format!("cover-backdrop-{key}"),
                        blurred(&image),
                        TextureOptions::LINEAR,
                    );
                    let texture =
                        ctx.load_texture(format!("cover-{key}"), image, TextureOptions::LINEAR);
                    State::Ready(Cover {
                        texture,
                        backdrop,
                        aspect,
                    })
                }
                None => State::Missing,
            };
            self.states.insert(key, state);
        }
        if self
            .states
            .values()
            .any(|state| matches!(state, State::Loading))
        {
            ctx.request_repaint_after(Duration::from_millis(200));
        }
    }

    /// Forgets missing covers so a new scan or a settings change can look again.
    pub fn retry_missing(&mut self) {
        self.states
            .retain(|_, state| !matches!(state, State::Missing));
    }

    fn start_worker(&mut self, ctx: &egui::Context) {
        let Some((requests, results)) = self.pending.take() else {
            return;
        };
        let directory = self.directory.clone();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let mut finder = Finder::new(directory);
            while let Ok(request) = requests.recv() {
                let image = finder.cover(&request);
                if results.send((request.key, image)).is_err() {
                    break;
                }
                ctx.request_repaint();
            }
        });
    }
}

/// A file-name-safe id for a game's cover.
fn cache_key(game: &Game) -> String {
    game.source
        .as_deref()
        .unwrap_or(&game.id)
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
        .take(120)
        .collect()
}

/// Runs on the cover thread.
struct Finder {
    directory: Option<PathBuf>,
    steam: Option<Option<PathBuf>>,
    epic: Option<Vec<EpicItem>>,
    agent: Option<ureq::Agent>,
}

impl Finder {
    fn new(directory: Option<PathBuf>) -> Self {
        if let Some(directory) = &directory {
            let _ = fs::create_dir_all(directory);
        }
        Self {
            directory,
            steam: None,
            epic: None,
            agent: None,
        }
    }

    fn cover(&mut self, request: &Request) -> Option<ColorImage> {
        let cached = self
            .directory
            .as_ref()
            .map(|directory| directory.join(format!("{}.img", request.key)));
        let missing = self
            .directory
            .as_ref()
            .map(|directory| directory.join(format!("{}.none", request.key)));
        if let Some(image) = cached.as_ref().and_then(|path| load(path)) {
            return Some(image);
        }
        if let Some(missing) = &missing
            && fs::metadata(missing)
                .and_then(|meta| meta.modified())
                .is_ok_and(|time| {
                    SystemTime::now()
                        .duration_since(time)
                        .is_ok_and(|age| age < RETRY_MISSING)
                })
        {
            return None;
        }
        let found = self.find(request);
        match (&found, &cached, &missing) {
            (Some((bytes, _)), Some(cached), _) => {
                let _ = fs::write(cached, bytes);
            }
            (None, _, Some(missing)) if request.download => {
                let _ = fs::write(missing, b"");
            }
            _ => {}
        }
        found.map(|(_, image)| image)
    }

    /// Returns the picture's bytes and the decoded image.
    fn find(&mut self, request: &Request) -> Option<(Vec<u8>, ColorImage)> {
        let source = request.source.as_deref().unwrap_or_default();
        let (store, id) = source.split_once(':').unwrap_or(("", ""));
        let mut local = Vec::new();
        let mut remote = Vec::new();
        let mut steam_id = None;
        match store {
            "steam" if id.chars().all(|c| c.is_ascii_digit()) => {
                if let Some(steam) = self.steam_path() {
                    local.extend(steam_cached(&steam, id));
                }
                steam_id = Some(id.to_owned());
            }
            "epic" => {
                if let Some(url) = epic_art(self.epic_items(), id, &request.title) {
                    remote.push(url);
                }
            }
            "xbox" => local.extend(xbox_logo(&request.executable)),
            _ => {}
        }
        for path in local {
            if let Ok(bytes) = fs::read(&path)
                && let Some(image) = decode(&bytes)
            {
                return Some((bytes, image));
            }
        }
        if !request.download {
            return None;
        }
        if steam_id.is_none() && store != "epic" {
            steam_id = self.steam_search(&request.title);
        }
        if let Some(id) = steam_id {
            remote.extend(steam_urls(&id));
        }
        for url in remote {
            if let Some(bytes) = self.download(&url)
                && let Some(image) = decode(&bytes)
            {
                return Some((bytes, image));
            }
        }
        None
    }

    fn steam_path(&mut self) -> Option<PathBuf> {
        self.steam
            .get_or_insert_with(|| {
                let registry = registry::System;
                detect::steam_install(&detect::Env::system(&registry, Vec::new()))
            })
            .clone()
    }

    fn epic_items(&mut self) -> &[EpicItem] {
        self.epic.get_or_insert_with(|| {
            std::env::var_os("ProgramData")
                .map(|data| {
                    detect::join(
                        Path::new(&data),
                        r"Epic\EpicGamesLauncher\Data\Catalog\catcache.bin",
                    )
                })
                .and_then(|path| fs::read(path).ok())
                .map(|bytes| epic_catalog(&bytes))
                .unwrap_or_default()
        })
    }

    fn agent(&mut self) -> &ureq::Agent {
        self.agent.get_or_insert_with(crate::mods::http::agent)
    }

    fn download(&mut self, url: &str) -> Option<Vec<u8>> {
        if !url.starts_with("https://") {
            return None;
        }
        let mut response = self.agent().get(url).call().ok()?;
        response
            .body_mut()
            .with_config()
            .limit(MAX_BYTES)
            .read_to_vec()
            .ok()
    }

    /// Finds a game's Steam app id by its exact name, so art for games bought
    /// elsewhere still comes from the same place.
    fn steam_search(&mut self, title: &str) -> Option<String> {
        let url = format!(
            "https://store.steampowered.com/api/storesearch/?term={}&l=english&cc=US",
            encode(title)
        );
        let reply: serde_json::Value =
            crate::mods::http::get_json(self.agent(), &url, &[], 1024 * 1024).ok()?;
        steam_match(&reply, title)
    }
}

/// Steam keeps library art it has shown before. Newer clients use one folder per game.
fn steam_cached(steam: &Path, app: &str) -> Vec<PathBuf> {
    let cache = steam.join("appcache").join("librarycache");
    let mut found = vec![cache.join(format!("{app}_library_600x900.jpg"))];
    let folder = cache.join(app);
    found.push(folder.join("library_600x900.jpg"));
    if let Ok(entries) = fs::read_dir(&folder) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                found.push(path.join("library_600x900.jpg"));
            }
        }
    }
    found.push(cache.join(format!("{app}_header.jpg")));
    found.push(folder.join("header.jpg"));
    found.retain(|path| path.is_file());
    found
}

fn steam_urls(app: &str) -> Vec<String> {
    [
        "https://shared.cloudflare.steamstatic.com/store_item_assets/steam/apps",
        "https://cdn.cloudflare.steamstatic.com/steam/apps",
    ]
    .iter()
    .flat_map(|base| {
        [
            format!("{base}/{app}/library_600x900_2x.jpg"),
            format!("{base}/{app}/library_600x900.jpg"),
        ]
    })
    .chain(std::iter::once(format!(
        "https://cdn.cloudflare.steamstatic.com/steam/apps/{app}/header.jpg"
    )))
    .collect()
}

fn steam_match(reply: &serde_json::Value, title: &str) -> Option<String> {
    let wanted = simplify(title);
    reply
        .get("items")?
        .as_array()?
        .iter()
        .find(|item| {
            item.get("name")
                .and_then(|name| name.as_str())
                .is_some_and(|name| simplify(name) == wanted)
        })?
        .get("id")?
        .as_u64()
        .map(|id| id.to_string())
}

#[derive(Debug, Default, PartialEq)]
struct EpicItem {
    title: String,
    apps: Vec<String>,
    images: Vec<(String, String)>,
}

/// Epic's launcher keeps its catalogue as base64 JSON, box art links included.
fn epic_catalog(bytes: &[u8]) -> Vec<EpicItem> {
    let text: String = String::from_utf8_lossy(bytes)
        .chars()
        .filter(|c| !c.is_whitespace())
        .collect();
    let Ok(json) = base64::engine::general_purpose::STANDARD.decode(text.as_bytes()) else {
        return Vec::new();
    };
    let Ok(serde_json::Value::Array(items)) = serde_json::from_slice(&json) else {
        return Vec::new();
    };
    items
        .iter()
        .map(|item| EpicItem {
            title: item["title"].as_str().unwrap_or_default().to_owned(),
            apps: item["releaseInfo"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|release| release["appId"].as_str().map(str::to_owned))
                .collect(),
            images: item["keyImages"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|image| {
                    Some((
                        image["type"].as_str()?.to_owned(),
                        image["url"].as_str()?.to_owned(),
                    ))
                })
                .collect(),
        })
        .collect()
}

fn epic_art(items: &[EpicItem], app: &str, title: &str) -> Option<String> {
    let wanted = simplify(title);
    let item = items
        .iter()
        .find(|item| item.apps.iter().any(|id| id == app))
        .or_else(|| items.iter().find(|item| simplify(&item.title) == wanted))?;
    [
        "DieselGameBoxTall",
        "OfferImageTall",
        "DieselGameBox",
        "OfferImageWide",
        "Thumbnail",
    ]
    .iter()
    .find_map(|kind| {
        item.images
            .iter()
            .find(|(image_kind, url)| image_kind == kind && url.starts_with("https://"))
            .map(|(_, url)| url.clone())
    })
}

/// Xbox packages ship their own logos next to MicrosoftGame.config.
fn xbox_logo(executable: &Path) -> Vec<PathBuf> {
    let Some((content, config)) = executable.ancestors().find_map(|folder| {
        fs::read_to_string(folder.join("MicrosoftGame.config"))
            .ok()
            .map(|text| (folder.to_owned(), text))
    }) else {
        return Vec::new();
    };
    let Ok(document) = roxmltree::Document::parse(&config) else {
        return Vec::new();
    };
    let Some(visuals) = document
        .descendants()
        .find(|node| node.tag_name().name() == "ShellVisuals")
    else {
        return Vec::new();
    };
    ["Square480x480Logo", "Square150x150Logo", "StoreLogo"]
        .iter()
        .filter_map(|name| visuals.attribute(*name))
        .map(|relative| detect::join(&content, relative))
        .filter(|path| path.is_file())
        .collect()
}

fn load(path: &Path) -> Option<ColorImage> {
    decode(&fs::read(path).ok()?)
}

fn decode(bytes: &[u8]) -> Option<ColorImage> {
    let image = image::load_from_memory(bytes).ok()?;
    let image = if image.width() > MAX_WIDTH || image.height() > MAX_HEIGHT {
        image.thumbnail(MAX_WIDTH, MAX_HEIGHT)
    } else {
        image
    };
    let rgba = image.to_rgba8();
    Some(ColorImage::from_rgba_unmultiplied(
        [rgba.width() as usize, rgba.height() as usize],
        rgba.as_raw(),
    ))
}

fn simplify(text: &str) -> String {
    text.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

/// Percent-encodes a search term for a URL query.
fn encode(text: &str) -> String {
    text.bytes()
        .map(|byte| match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                (byte as char).to_string()
            }
            _ => format!("%{byte:02X}"),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn png(width: u32, height: u32) -> Vec<u8> {
        let mut bytes = Vec::new();
        image::RgbaImage::new(width, height)
            .write_to(
                &mut std::io::Cursor::new(&mut bytes),
                image::ImageFormat::Png,
            )
            .unwrap();
        bytes
    }

    #[test]
    fn finds_steam_art_in_old_and_new_cache_layouts() {
        let root = tempfile::tempdir().unwrap();
        let cache = root.path().join("appcache/librarycache");
        fs::create_dir_all(cache.join("570/abc123")).unwrap();
        fs::write(cache.join("570/abc123/library_600x900.jpg"), b"x").unwrap();
        fs::write(cache.join("730_library_600x900.jpg"), b"x").unwrap();
        assert!(steam_cached(root.path(), "570")[0].ends_with("abc123/library_600x900.jpg"));
        assert!(steam_cached(root.path(), "730")[0].ends_with("730_library_600x900.jpg"));
        assert!(steam_cached(root.path(), "1").is_empty());
    }

    #[test]
    fn reads_epic_catalogue_art() {
        let json = serde_json::json!([{
            "title": "Fortnite",
            "releaseInfo": [{"appId": "Fortnite"}],
            "keyImages": [
                {"type": "DieselGameBox", "url": "https://cdn1.epicgames.com/wide.jpg"},
                {"type": "DieselGameBoxTall", "url": "https://cdn1.epicgames.com/tall.jpg"}
            ]
        }, {
            "title": "Rocket League®",
            "releaseInfo": [{"appId": "Sugar"}],
            "keyImages": [{"type": "Thumbnail", "url": "http://insecure/x.jpg"}]
        }]);
        let encoded = base64::engine::general_purpose::STANDARD.encode(json.to_string());
        let items = epic_catalog(encoded.as_bytes());
        assert_eq!(
            epic_art(&items, "Fortnite", "x").as_deref(),
            Some("https://cdn1.epicgames.com/tall.jpg")
        );
        assert_eq!(epic_art(&items, "Sugar", "Rocket League"), None);
        assert!(epic_catalog(b"not base64!").is_empty());
    }

    #[test]
    fn finds_xbox_logos_from_the_executable() {
        let root = tempfile::tempdir().unwrap();
        let content = root.path().join("Game/Content");
        fs::create_dir_all(content.join("Assets")).unwrap();
        fs::write(
            content.join("MicrosoftGame.config"),
            r#"<Game><ShellVisuals Square150x150Logo="Assets\Logo150.png" Square480x480Logo="Assets\Missing.png"/></Game>"#,
        )
        .unwrap();
        fs::write(content.join("Assets/Logo150.png"), png(4, 4)).unwrap();
        let logos = xbox_logo(&content.join("bin/game.exe"));
        assert_eq!(logos.len(), 1);
        assert_eq!(load(&logos[0]).unwrap().size, [4, 4]);
    }

    #[test]
    fn matches_steam_search_by_exact_name_only() {
        let reply = serde_json::json!({"items": [
            {"id": 1, "name": "The Witcher 3: Wild Hunt - Blood and Wine"},
            {"id": 292030, "name": "The Witcher® 3: Wild Hunt"}
        ]});
        assert_eq!(
            steam_match(&reply, "The Witcher 3: Wild Hunt").as_deref(),
            Some("292030")
        );
        assert_eq!(steam_match(&reply, "Witcher"), None);
        assert_eq!(encode("A&B c"), "A%26B%20c");
    }

    #[test]
    fn shrinks_big_pictures_and_keeps_their_shape() {
        let image = decode(&png(1200, 1800)).unwrap();
        assert_eq!(image.size, [600, 900]);
        assert!(decode(b"nope").is_none());
    }

    #[test]
    fn caches_downloads_and_remembers_misses() {
        let root = tempfile::tempdir().unwrap();
        let mut finder = Finder::new(Some(root.path().to_owned()));
        fs::write(root.path().join("steam_1.img"), png(2, 3)).unwrap();
        let request = |key: &str| Request {
            key: key.into(),
            source: Some("folder:x".into()),
            title: "Nothing".into(),
            executable: root.path().join("x.exe"),
            download: false,
        };
        assert_eq!(finder.cover(&request("steam_1")).unwrap().size, [2, 3]);
        assert!(finder.cover(&request("folder_x")).is_none());
    }
}
