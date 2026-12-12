//! Game art: a tall cover, a wide hero banner, a logo and a square icon for every game.
//! Looks on this PC first (Steam's own cache, Epic's catalogue, Xbox package art, GOG's
//! icon, the game's own .exe icon), then asks free public sources (Steam's image CDN and
//! store search, GOG's catalogue), and keeps every picture in Umbra's data folder so each
//! one is only fetched once. Anything still missing is drawn by `placeholder`.

use crate::detect::{self, registry};
use crate::library::Game;
use base64::Engine;
use eframe::egui::{self, ColorImage, TextureHandle, TextureOptions};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::{Duration, SystemTime};

/// Bigger than any place art is shown, small enough to keep memory low.
const MAX_SIDE: u32 = 1280;
/// Images over this size are refused.
const MAX_BYTES: u64 = 12 * 1024 * 1024;
/// How long to wait before looking again for art a game did not have.
const RETRY_MISSING: Duration = Duration::from_secs(7 * 24 * 60 * 60);

/// The kinds of art a game can have.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    /// Portrait box art, about 2:3.
    Cover,
    /// A wide banner for heroes and page backdrops.
    Hero,
    /// The game's name as a transparent wordmark.
    Logo,
    /// A small square icon.
    Icon,
}

impl Kind {
    const ALL: [Self; 4] = [Self::Cover, Self::Hero, Self::Logo, Self::Icon];

    fn index(self) -> usize {
        self as usize
    }

    /// Cache file name. Covers keep the name earlier versions used.
    fn file(self, key: &str) -> String {
        match self {
            Self::Cover => format!("{key}.img"),
            Self::Hero => format!("{key}.hero.img"),
            Self::Logo => format!("{key}.logo.img"),
            Self::Icon => format!("{key}.icon.img"),
        }
    }

    /// Whether a picture's shape suits this kind.
    fn fits(self, width: usize, height: usize) -> bool {
        let aspect = width as f32 / height.max(1) as f32;
        match self {
            Self::Cover => (0.55..=0.8).contains(&aspect),
            Self::Hero => aspect >= 1.3,
            Self::Logo => width >= 32 && height >= 16,
            Self::Icon => (0.8..=1.25).contains(&aspect),
        }
    }
}

/// One loaded picture and its shape.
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

/// Everything found for one game. Missing pieces are drawn by `placeholder`.
#[derive(Default)]
pub struct GameArt {
    pub cover: Option<Cover>,
    pub hero: Option<Cover>,
    pub logo: Option<Cover>,
    pub icon: Option<Cover>,
}

impl GameArt {
    /// The best picture to blur behind a page: the banner, else the cover, else the icon.
    pub fn backdrop(&self) -> Option<&Cover> {
        self.hero
            .as_ref()
            .or(self.cover.as_ref())
            .or(self.icon.as_ref())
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
    Ready(Box<GameArt>),
}

/// Pictures found for one game, by kind.
type Found = [Option<ColorImage>; 4];
/// A game's key and its pictures.
type Loaded = (String, Found);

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

    /// All of a game's art found so far.
    pub fn art(&mut self, ctx: &egui::Context, game: &Game, download: bool) -> Option<&GameArt> {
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
                if sent {
                    State::Loading
                } else {
                    State::Ready(Box::default())
                },
            );
        }
        match self.states.get(&key) {
            Some(State::Ready(art)) => Some(art.as_ref()),
            _ => None,
        }
    }

    /// Turns finished pictures into textures.
    pub fn poll(&mut self, ctx: &egui::Context) {
        while let Ok((key, found)) = self.results.try_recv() {
            let [cover, hero, logo, icon] = found.map(|image| {
                image.map(|image| {
                    let aspect = image.size[0] as f32 / image.size[1].max(1) as f32;
                    let name = format!("art-{key}-{}x{}", image.size[0], image.size[1]);
                    let backdrop = ctx.load_texture(
                        format!("{name}-blur"),
                        blurred(&image),
                        TextureOptions::LINEAR,
                    );
                    let texture = ctx.load_texture(name, image, TextureOptions::LINEAR);
                    Cover {
                        texture,
                        backdrop,
                        aspect,
                    }
                })
            });
            self.states.insert(
                key,
                State::Ready(Box::new(GameArt {
                    cover,
                    hero,
                    logo,
                    icon,
                })),
            );
        }
        if self
            .states
            .values()
            .any(|state| matches!(state, State::Loading))
        {
            ctx.request_repaint_after(Duration::from_millis(200));
        }
    }

    /// Forgets games that are missing some art so a new scan or a settings change can
    /// look again.
    pub fn retry_missing(&mut self) {
        self.states.retain(|_, state| match state {
            State::Loading => true,
            State::Ready(art) => {
                art.cover.is_some()
                    && art.hero.is_some()
                    && art.logo.is_some()
                    && art.icon.is_some()
            }
        });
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
                let found = finder.art(&request);
                if results.send((request.key, found)).is_err() {
                    break;
                }
                ctx.request_repaint();
            }
        });
    }
}

/// A file-name-safe id for a game's art.
fn cache_key(game: &Game) -> String {
    game.source
        .as_deref()
        .unwrap_or(&game.id)
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
        .take(120)
        .collect()
}

/// Where one picture might be.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Place {
    File(PathBuf),
    Url(String),
    /// The icon inside a Windows program.
    ExeIcon(PathBuf),
}

/// Places to try for each kind, best first.
#[derive(Debug, Default)]
struct Places([Vec<Place>; 4]);

impl Places {
    fn add(&mut self, kind: Kind, place: Place) {
        let list = &mut self.0[kind.index()];
        if !list.contains(&place) {
            list.push(place);
        }
    }

    fn files(&mut self, kind: Kind, paths: impl IntoIterator<Item = PathBuf>) {
        for path in paths {
            self.add(kind, Place::File(path));
        }
    }

    fn urls(&mut self, kind: Kind, urls: impl IntoIterator<Item = String>) {
        for url in urls {
            self.add(kind, Place::Url(url));
        }
    }
}

/// Runs on the art thread.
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

    fn art(&mut self, request: &Request) -> Found {
        let directory = self.directory.clone();
        let cache = |kind: Kind| {
            directory
                .as_ref()
                .map(|directory| directory.join(kind.file(&request.key)))
        };
        let mut found: Found = Kind::ALL.map(|kind| cache(kind).and_then(|path| load(&path)));
        let done = directory
            .as_ref()
            .map(|directory| directory.join(format!("{}.done", request.key)));
        let fresh = done.as_ref().is_some_and(|marker| {
            fs::metadata(marker)
                .and_then(|meta| meta.modified())
                .is_ok_and(|time| {
                    SystemTime::now()
                        .duration_since(time)
                        .is_ok_and(|age| age < RETRY_MISSING)
                })
        });
        if fresh || found.iter().all(Option::is_some) {
            return found;
        }
        let missing: Vec<Kind> = Kind::ALL
            .into_iter()
            .filter(|kind| found[kind.index()].is_none())
            .collect();
        let places = self.places(request, &missing);
        for kind in missing {
            for place in &places.0[kind.index()] {
                let Some(bytes) = self.fetch(place, request.download) else {
                    continue;
                };
                let Some(image) =
                    decode(&bytes).filter(|image| kind.fits(image.size[0], image.size[1]))
                else {
                    continue;
                };
                if let Some(path) = cache(kind) {
                    let _ = fs::write(path, &bytes);
                }
                found[kind.index()] = Some(image);
                break;
            }
        }
        if request.download
            && let Some(done) = done
        {
            let _ = fs::write(done, b"");
        }
        found
    }

    /// Works out where each missing kind of art could come from.
    fn places(&mut self, request: &Request, missing: &[Kind]) -> Places {
        let source = request.source.as_deref().unwrap_or_default();
        let (store, id) = source.split_once(':').unwrap_or(("", ""));
        let mut places = Places::default();
        let mut steam_id = None;
        match store {
            "steam" if !id.is_empty() && id.chars().all(|c| c.is_ascii_digit()) => {
                if let Some(steam) = self.steam_path() {
                    for kind in Kind::ALL {
                        places.files(kind, steam_cached(&steam, id, kind));
                    }
                }
                steam_id = Some(id.to_owned());
            }
            "epic" => {
                let title = request.title.clone();
                let items = self.epic_items();
                for kind in Kind::ALL {
                    places.urls(kind, epic_art(items, id, &title, kind));
                }
            }
            "xbox" => {
                for (kind, paths) in xbox_art(&request.executable) {
                    places.files(kind, paths);
                }
            }
            "gog" if id.chars().all(|c| c.is_ascii_digit()) => {
                places.files(Kind::Icon, gog_icon(&request.executable, id));
                if request.download {
                    for (kind, url) in self.gog_art(id) {
                        places.add(kind, Place::Url(url));
                    }
                }
            }
            _ => {}
        }
        let still_missing = missing
            .iter()
            .any(|kind| *kind != Kind::Icon && places.0[kind.index()].is_empty());
        if request.download && steam_id.is_none() && still_missing {
            steam_id = self.steam_search(&request.title);
        }
        if let Some(id) = &steam_id {
            for kind in Kind::ALL {
                places.urls(kind, steam_urls(id, kind));
            }
        }
        // Last resort: the program's own icon.
        places.add(Kind::Icon, Place::ExeIcon(request.executable.clone()));
        places
    }

    fn fetch(&mut self, place: &Place, download: bool) -> Option<Vec<u8>> {
        match place {
            Place::File(path) => fs::read(path).ok(),
            Place::ExeIcon(path) => exe_icon(path),
            Place::Url(url) if download && url.starts_with("https://") => {
                let mut response = self.agent().get(url).call().ok()?;
                response
                    .body_mut()
                    .with_config()
                    .limit(MAX_BYTES)
                    .read_to_vec()
                    .ok()
            }
            Place::Url(_) => None,
        }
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

    /// GOG's public catalogue lists box art, a background, a logo and an icon.
    fn gog_art(&mut self, id: &str) -> Vec<(Kind, String)> {
        let url = format!("https://api.gog.com/v2/games/{id}?locale=en-US");
        crate::mods::http::get_json::<serde_json::Value>(self.agent(), &url, &[], 4 * 1024 * 1024)
            .map(|reply| gog_links(&reply))
            .unwrap_or_default()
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

/// Steam keeps library art it has shown before. Newer clients use one folder per game,
/// sometimes with a hashed subfolder.
fn steam_cached(steam: &Path, app: &str, kind: Kind) -> Vec<PathBuf> {
    let cache = steam.join("appcache").join("librarycache");
    let folder = cache.join(app);
    let names: &[&str] = match kind {
        Kind::Cover => &["library_600x900_2x.jpg", "library_600x900.jpg"],
        Kind::Hero => &["library_hero.jpg", "header.jpg"],
        Kind::Logo => &["logo.png"],
        Kind::Icon => &["icon.jpg"],
    };
    let mut found = Vec::new();
    for name in names {
        found.push(cache.join(format!("{app}_{name}")));
        found.push(folder.join(name));
        if let Ok(entries) = fs::read_dir(&folder) {
            let mut subfolders: Vec<PathBuf> = entries
                .flatten()
                .map(|entry| entry.path())
                .filter(|path| path.is_dir())
                .collect();
            subfolders.sort();
            found.extend(subfolders.into_iter().map(|path| path.join(name)));
        }
    }
    found.retain(|path| path.is_file());
    found
}

fn steam_urls(app: &str, kind: Kind) -> Vec<String> {
    const NEW: &str = "https://shared.cloudflare.steamstatic.com/store_item_assets/steam/apps";
    const OLD: &str = "https://cdn.cloudflare.steamstatic.com/steam/apps";
    let names: &[&str] = match kind {
        Kind::Cover => &["library_600x900_2x.jpg", "library_600x900.jpg"],
        Kind::Hero => &["library_hero.jpg", "header.jpg"],
        Kind::Logo => &["logo.png"],
        Kind::Icon => &[],
    };
    names
        .iter()
        .flat_map(|name| [format!("{NEW}/{app}/{name}"), format!("{OLD}/{app}/{name}")])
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

/// Epic's launcher keeps its catalogue as base64 JSON, art links included.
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

fn epic_art(items: &[EpicItem], app: &str, title: &str, kind: Kind) -> Vec<String> {
    let wanted = simplify(title);
    let Some(item) = items
        .iter()
        .find(|item| item.apps.iter().any(|id| id == app))
        .or_else(|| items.iter().find(|item| simplify(&item.title) == wanted))
    else {
        return Vec::new();
    };
    let types: &[&str] = match kind {
        Kind::Cover => &["DieselGameBoxTall", "OfferImageTall", "Thumbnail"],
        Kind::Hero => &[
            "DieselGameBox",
            "OfferImageWide",
            "DieselStoreFrontWide",
            "featuredMedia",
        ],
        Kind::Logo => &["DieselGameBoxLogo", "ProductLogo"],
        Kind::Icon => &["DieselGameBoxSquare", "Thumbnail"],
    };
    types
        .iter()
        .flat_map(|wanted| {
            item.images
                .iter()
                .filter(move |(image_kind, url)| {
                    image_kind == wanted && url.starts_with("https://")
                })
                .map(|(_, url)| url.clone())
        })
        .collect()
}

/// Xbox packages ship their own art next to MicrosoftGame.config.
fn xbox_art(executable: &Path) -> Vec<(Kind, Vec<PathBuf>)> {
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
    let paths = |names: &[&str]| -> Vec<PathBuf> {
        names
            .iter()
            .filter_map(|name| visuals.attribute(*name))
            .map(|relative| detect::join(&content, relative))
            .filter(|path| path.is_file())
            .collect()
    };
    vec![
        (Kind::Hero, paths(&["SplashScreenImage"])),
        (
            Kind::Icon,
            paths(&[
                "Square480x480Logo",
                "Square150x150Logo",
                "Square44x44Logo",
                "StoreLogo",
            ]),
        ),
    ]
}

/// GOG installs keep the game's icon in the install folder.
fn gog_icon(executable: &Path, id: &str) -> Vec<PathBuf> {
    executable
        .ancestors()
        .skip(1)
        .take(3)
        .map(|folder| folder.join(format!("goggame-{id}.ico")))
        .filter(|path| path.is_file())
        .collect()
}

fn gog_links(reply: &serde_json::Value) -> Vec<(Kind, String)> {
    let links = &reply["_links"];
    [
        (Kind::Cover, "boxArtImage"),
        (Kind::Hero, "galaxyBackgroundImage"),
        (Kind::Hero, "backgroundImage"),
        (Kind::Logo, "logo"),
        (Kind::Icon, "iconSquare"),
        (Kind::Icon, "icon"),
    ]
    .iter()
    .filter_map(|(kind, name)| {
        let href = links[*name]["href"].as_str()?;
        let href = href.replace("{formatter}", "").replace("_{ext}", ".png");
        let href = if let Some(rest) = href.strip_prefix("//") {
            format!("https://{rest}")
        } else {
            href
        };
        href.starts_with("https://").then_some((*kind, href))
    })
    .collect()
}

/// The biggest icon inside a Windows program, as .ico bytes.
fn exe_icon(path: &Path) -> Option<Vec<u8>> {
    let is_exe = path
        .extension()
        .is_some_and(|extension| extension.eq_ignore_ascii_case("exe"));
    if !is_exe {
        return None;
    }
    let metadata = fs::metadata(path).ok()?;
    // Huge game binaries are read once; skip anything absurd.
    if metadata.len() > 512 * 1024 * 1024 {
        return None;
    }
    let bytes = fs::read(path).ok()?;
    let file = pelite::PeFile::from_bytes(&bytes).ok()?;
    let resources = file.resources().ok()?;
    let (_, group) = resources.icons().flatten().next()?;
    let mut ico = Vec::new();
    group.write(&mut ico).ok()?;
    let image = largest_icon(&ico)?;
    let mut png = Vec::new();
    image
        .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
        .ok()?;
    Some(png)
}

/// The biggest picture in an .ico file. Each entry is read on its own, because one odd
/// entry (such as a 16-bit PNG) makes whole-file decoders give up.
fn largest_icon(ico: &[u8]) -> Option<image::DynamicImage> {
    let count = usize::from(u16::from_le_bytes([*ico.get(4)?, *ico.get(5)?]));
    let mut best: Option<image::DynamicImage> = None;
    for index in 0..count {
        let entry = ico.get(6 + index * 16..6 + index * 16 + 16)?;
        let size = u32::from_le_bytes(entry[8..12].try_into().ok()?) as usize;
        let offset = u32::from_le_bytes(entry[12..16].try_into().ok()?) as usize;
        let Some(data) = ico.get(offset..offset.checked_add(size)?) else {
            continue;
        };
        let decoded = if data.starts_with(b"\x89PNG") {
            image::load_from_memory_with_format(data, image::ImageFormat::Png).ok()
        } else {
            // A bitmap entry: wrap it as a one-picture .ico.
            let mut single = Vec::with_capacity(22 + data.len());
            single.extend_from_slice(&[0, 0, 1, 0, 1, 0]);
            single.extend_from_slice(&entry[..12]);
            single.extend_from_slice(&22_u32.to_le_bytes());
            single.extend_from_slice(data);
            image::load_from_memory_with_format(&single, image::ImageFormat::Ico).ok()
        };
        if let Some(image) = decoded
            && best.as_ref().is_none_or(|top| image.width() > top.width())
        {
            best = Some(image);
        }
    }
    best
}

fn load(path: &Path) -> Option<ColorImage> {
    decode(&fs::read(path).ok()?)
}

fn decode(bytes: &[u8]) -> Option<ColorImage> {
    let image = image::load_from_memory(bytes).ok()?;
    let image = if image.width() > MAX_SIDE || image.height() > MAX_SIDE {
        image.thumbnail(MAX_SIDE, MAX_SIDE)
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
    fn finds_every_kind_of_steam_art_in_old_and_new_cache_layouts() {
        let root = tempfile::tempdir().unwrap();
        let cache = root.path().join("appcache/librarycache");
        fs::create_dir_all(cache.join("570/abc123")).unwrap();
        fs::write(cache.join("570/abc123/library_600x900.jpg"), b"x").unwrap();
        fs::write(cache.join("570/library_hero.jpg"), b"x").unwrap();
        fs::write(cache.join("570/abc123/logo.png"), b"x").unwrap();
        fs::write(cache.join("730_library_600x900.jpg"), b"x").unwrap();
        fs::write(cache.join("730_header.jpg"), b"x").unwrap();
        assert!(
            steam_cached(root.path(), "570", Kind::Cover)[0]
                .ends_with("abc123/library_600x900.jpg")
        );
        assert!(steam_cached(root.path(), "570", Kind::Hero)[0].ends_with("570/library_hero.jpg"));
        assert!(steam_cached(root.path(), "570", Kind::Logo)[0].ends_with("abc123/logo.png"));
        assert!(
            steam_cached(root.path(), "730", Kind::Cover)[0].ends_with("730_library_600x900.jpg")
        );
        assert!(steam_cached(root.path(), "730", Kind::Hero)[0].ends_with("730_header.jpg"));
        assert!(steam_cached(root.path(), "1", Kind::Cover).is_empty());
        assert_eq!(steam_urls("570", Kind::Logo).len(), 2);
        assert!(steam_urls("570", Kind::Hero)[0].ends_with("570/library_hero.jpg"));
    }

    #[test]
    fn reads_epic_catalogue_art_of_each_kind() {
        let json = serde_json::json!([{
            "title": "Fortnite",
            "releaseInfo": [{"appId": "Fortnite"}],
            "keyImages": [
                {"type": "DieselGameBox", "url": "https://cdn1.epicgames.com/wide.jpg"},
                {"type": "DieselGameBoxTall", "url": "https://cdn1.epicgames.com/tall.jpg"},
                {"type": "DieselGameBoxLogo", "url": "https://cdn1.epicgames.com/logo.png"}
            ]
        }, {
            "title": "Rocket League®",
            "releaseInfo": [{"appId": "Sugar"}],
            "keyImages": [{"type": "Thumbnail", "url": "http://insecure/x.jpg"}]
        }]);
        let encoded = base64::engine::general_purpose::STANDARD.encode(json.to_string());
        let items = epic_catalog(encoded.as_bytes());
        assert_eq!(
            epic_art(&items, "Fortnite", "x", Kind::Cover),
            ["https://cdn1.epicgames.com/tall.jpg"]
        );
        assert_eq!(
            epic_art(&items, "Fortnite", "x", Kind::Hero),
            ["https://cdn1.epicgames.com/wide.jpg"]
        );
        assert_eq!(
            epic_art(&items, "Fortnite", "x", Kind::Logo),
            ["https://cdn1.epicgames.com/logo.png"]
        );
        assert!(epic_art(&items, "Sugar", "Rocket League", Kind::Cover).is_empty());
        assert!(epic_catalog(b"not base64!").is_empty());
    }

    #[test]
    fn finds_xbox_banner_and_icon_from_the_executable() {
        let root = tempfile::tempdir().unwrap();
        let content = root.path().join("Game/Content");
        fs::create_dir_all(content.join("Assets")).unwrap();
        fs::write(
            content.join("MicrosoftGame.config"),
            r#"<Game><ShellVisuals Square150x150Logo="Assets\Logo150.png" Square480x480Logo="Assets\Missing.png" SplashScreenImage="Assets\Splash.png"/></Game>"#,
        )
        .unwrap();
        fs::write(content.join("Assets/Logo150.png"), png(4, 4)).unwrap();
        fs::write(content.join("Assets/Splash.png"), png(16, 9)).unwrap();
        let art = xbox_art(&content.join("bin/game.exe"));
        assert_eq!(art[0].0, Kind::Hero);
        assert!(art[0].1[0].ends_with("Splash.png"));
        assert_eq!(art[1].1.len(), 1);
        assert_eq!(load(&art[1].1[0]).unwrap().size, [4, 4]);
    }

    #[test]
    fn reads_gog_catalogue_links_and_local_icon() {
        let reply = serde_json::json!({"_links": {
            "boxArtImage": {"href": "https://images.gog-statics.com/box.jpg"},
            "galaxyBackgroundImage": {"href": "https://images.gog-statics.com/bg.jpg"},
            "logo": {"href": "//images.gog-statics.com/logo{formatter}.png"},
            "iconSquare": {"href": "http://insecure/icon.png"}
        }});
        assert_eq!(
            gog_links(&reply),
            [
                (
                    Kind::Cover,
                    "https://images.gog-statics.com/box.jpg".to_owned()
                ),
                (
                    Kind::Hero,
                    "https://images.gog-statics.com/bg.jpg".to_owned()
                ),
                (
                    Kind::Logo,
                    "https://images.gog-statics.com/logo.png".to_owned()
                ),
            ]
        );
        let root = tempfile::tempdir().unwrap();
        fs::create_dir_all(root.path().join("bin")).unwrap();
        fs::write(root.path().join("goggame-1207.ico"), b"x").unwrap();
        assert_eq!(gog_icon(&root.path().join("bin/game.exe"), "1207").len(), 1);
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
    fn checks_each_kind_has_the_right_shape() {
        assert!(Kind::Cover.fits(600, 900));
        assert!(!Kind::Cover.fits(460, 215));
        assert!(Kind::Hero.fits(1920, 620));
        assert!(!Kind::Hero.fits(600, 900));
        assert!(Kind::Icon.fits(256, 256));
        assert!(!Kind::Logo.fits(8, 8));
    }

    #[test]
    fn shrinks_big_pictures_and_reads_icons() {
        let image = decode(&png(1600, 2400)).unwrap();
        assert_eq!(image.size, [853, 1280]);
        assert!(decode(b"nope").is_none());
        let mut ico = Vec::new();
        image::DynamicImage::ImageRgba8(image::RgbaImage::new(32, 32))
            .write_to(&mut std::io::Cursor::new(&mut ico), image::ImageFormat::Ico)
            .unwrap();
        assert_eq!(decode(&ico).unwrap().size, [32, 32]);
        assert_eq!(largest_icon(&ico).unwrap().width(), 32);
        assert!(largest_icon(b"junk").is_none());
        assert_eq!(exe_icon(Path::new("/nope.exe")), None);
    }

    #[test]
    fn uses_cached_art_and_skips_lookups_after_a_recent_search() {
        let root = tempfile::tempdir().unwrap();
        let mut finder = Finder::new(Some(root.path().to_owned()));
        fs::write(root.path().join("steam_1.img"), png(2, 3)).unwrap();
        fs::write(root.path().join("steam_1.hero.img"), png(30, 10)).unwrap();
        fs::write(root.path().join("steam_1.done"), b"").unwrap();
        let request = |key: &str| Request {
            key: key.into(),
            source: Some("folder:x".into()),
            title: "Nothing".into(),
            executable: root.path().join("x.exe"),
            download: false,
        };
        let found = finder.art(&request("steam_1"));
        assert_eq!(found[0].as_ref().unwrap().size, [2, 3]);
        assert_eq!(found[1].as_ref().unwrap().size, [30, 10]);
        assert!(found[2].is_none());
        assert!(finder.art(&request("folder_x")).iter().all(Option::is_none));
    }
}
