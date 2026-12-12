use crate::artwork::{self, Artwork};
use crate::library::{Cover, Game, Library, LocalProfile, Platform, Preferences};
use crate::monitor::Monitor;
use crate::theme::{Glass, Palette, Theme};
use crate::widgets::{self, Icon, Kind, Size, display, regular, semibold};
use eframe::egui::{
    self, Align, Align2, CentralPanel, Color32, CursorIcon, Frame, Galley, Id, Label, Layout,
    Margin, Rect, RichText, ScrollArea, Sense, Shape, SidePanel, Stroke, StrokeKind, TextEdit,
    TopBottomPanel, Ui, UiBuilder, pos2, text::LayoutJob, vec2,
};
use std::cmp::Reverse;
use std::path::PathBuf;
use std::process::Child;
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

#[path = "game_profile.rs"]
mod game_profile;
#[path = "mods_ui.rs"]
mod mods_ui;
#[path = "scan_ui.rs"]
mod scan_ui;

const BASE: Color32 = Color32::from_gray(10);
const DIALOG_WIDTH: f32 = 440.0;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Page {
    Home,
    Library,
    Mods,
    Boost,
    Network,
    System,
    Settings,
}

impl Page {
    const ALL: [Self; 7] = [
        Self::Home,
        Self::Library,
        Self::Mods,
        Self::Boost,
        Self::Network,
        Self::System,
        Self::Settings,
    ];

    fn title(self) -> &'static str {
        match self {
            Self::Home => "Home",
            Self::Library => "Library",
            Self::Mods => "Mods",
            Self::Boost => "Boost",
            Self::Network => "Network",
            Self::System => "System",
            Self::Settings => "Settings",
        }
    }

    fn icon(self) -> Icon {
        match self {
            Self::Home => Icon::Home,
            Self::Library => Icon::Library,
            Self::Mods => Icon::Mods,
            Self::Boost => Icon::Bolt,
            Self::Network => Icon::Network,
            Self::System => Icon::System,
            Self::Settings => Icon::Settings,
        }
    }
}

/// Features that are planned but not built yet. Listed quietly in the sidebar.
const COMING_SOON: [&str; 1] = ["Downloads"];

#[derive(Default)]
pub(crate) struct AddGame {
    title: String,
    platform: Platform,
    cover: Cover,
    executable: Option<PathBuf>,
    error: Option<String>,
    needs_focus: bool,
}

enum GameAction {
    Play,
    Favorite,
    Remove,
}

pub struct Umbra {
    pub(crate) artwork: Artwork,
    pub(crate) monitor: Monitor,
    pub(crate) library: Result<Library, String>,
    pub(crate) preferences: Preferences,
    pub(crate) page: Page,
    pub(crate) search: String,
    pub(crate) platform: Option<Platform>,
    pub(crate) favorites_only: bool,
    pub(crate) sort_by_title: bool,
    selected_game: Option<String>,
    background_seconds: f32,
    pub(crate) adding: Option<AddGame>,
    pub(crate) removing: Option<Game>,
    pub(crate) status: Option<(String, Instant)>,
    pub(crate) children: Vec<Child>,
    pub(crate) tools: crate::tools::Tools,
    pub(crate) vpn: crate::vpn_ui::VpnUi,
    profile_draft: LocalProfile,
    mods: mods_ui::ModsUi,
    pub(crate) scanner: scan_ui::Scanner,
}

impl Umbra {
    pub fn new(ctx: &egui::Context, directory: PathBuf) -> Self {
        configure_fonts(ctx);
        let library = Library::open(directory).map_err(|error| error.to_string());
        let mut preferences = Preferences::default();
        let mut status = None;
        if let Ok(library) = &library {
            match library.preferences() {
                Ok(saved) => preferences = saved,
                Err(error) => {
                    status = Some((
                        format!("Could not read appearance settings. {error}"),
                        Instant::now(),
                    ))
                }
            }
        }
        apply_style(ctx, &Palette::new(preferences.theme, preferences.glass));
        let data_directory = library
            .as_ref()
            .ok()
            .map(|library| library.directory().to_owned());
        let custom_directory = std::env::args_os().any(|arg| arg == "--user-data-dir");
        let mut umbra = Self {
            mods: mods_ui::ModsUi::new(ctx, data_directory, custom_directory),
            artwork: Artwork::new(ctx),
            monitor: Monitor::new(),
            library,
            profile_draft: preferences.profile.clone(),
            preferences,
            status,
            page: Page::Home,
            search: String::new(),
            platform: None,
            favorites_only: false,
            sort_by_title: false,
            selected_game: None,
            background_seconds: 0.0,
            adding: None,
            removing: None,
            children: Vec::new(),
            tools: crate::tools::Tools::default(),
            vpn: crate::vpn_ui::VpnUi::default(),
            scanner: scan_ui::Scanner::default(),
        };
        if umbra.preferences.find_games {
            umbra.start_scan(false);
        }
        umbra
    }

    fn palette(&self) -> Palette {
        Palette::new(self.preferences.theme, self.preferences.glass)
    }

    /* ---------- Shell ---------- */

    /// Advance the waves once per frame while the window is active.
    fn tick_background(&mut self, ctx: &egui::Context) {
        if !self.preferences.background_motion {
            self.background_seconds = 0.0;
            return;
        }
        let (dt, focused, minimized) = ctx.input(|input| {
            (
                input.stable_dt,
                input.viewport().focused.unwrap_or(input.focused),
                input.viewport().minimized.unwrap_or(false),
            )
        });
        if focused && !minimized {
            self.background_seconds += dt.min(0.05);
            ctx.request_repaint_after(Duration::from_millis(33));
        }
    }

    fn sidebar(&mut self, ctx: &egui::Context, p: &Palette) {
        let narrow = ctx.content_rect().width() < 990.0;
        SidePanel::left("navigation")
            .exact_width(if narrow { 88.0 } else { 248.0 })
            .resizable(false)
            .show_separator_line(false)
            .frame(Frame::new().inner_margin(Margin {
                left: 12,
                right: 0,
                top: 12,
                bottom: 12,
            }))
            .show(ctx, |ui| {
                let top = Rect::from_min_size(ui.max_rect().min, vec2(ui.max_rect().width(), 76.0));
                widgets::drag_window(ui, top, "sidebar drag");
                widgets::glass(p, 22)
                    .inner_margin(Margin::symmetric(12, 22))
                    .show(ui, |ui| {
                        ui.set_min_height(ui.available_height());
                        ui.set_width(ui.available_width());
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 0.0;
                            ui.add_space(if narrow { 10.0 } else { 12.0 });
                            ui.image((self.artwork.mark.id(), vec2(28.0, 28.0)));
                            if !narrow {
                                ui.add_space(9.0);
                                ui.label(
                                    RichText::new("umbra")
                                        .font(display(29.0))
                                        .extra_letter_spacing(widgets::tracking(29.0))
                                        .color(p.text),
                                );
                                ui.label(
                                    RichText::new(".")
                                        .font(display(29.0))
                                        .extra_letter_spacing(widgets::tracking(29.0))
                                        .color(p.accent),
                                );
                            }
                        });
                        ui.add_space(30.0);
                        // The highlight is painted under the items once they are laid
                        // out, and glides to the active page instead of jumping.
                        let highlight = ui.painter().add(Shape::Noop);
                        let mut target = None;
                        for page in Page::ALL {
                            let response = nav_item(ui, p, page, page == self.page, narrow);
                            if page == self.page {
                                target = Some(response.rect);
                            }
                            if response.clicked() {
                                self.page = page;
                                self.selected_game = None;
                            }
                            ui.add_space(2.0);
                        }
                        if let Some(target) = target {
                            let rect = widgets::glide(ui.ctx(), Id::new("nav highlight"), target);
                            ui.painter().set(highlight, widgets::nav_highlight(rect, p));
                        }
                        if !narrow {
                            ui.add_space(26.0);
                            ui.horizontal(|ui| {
                                ui.add_space(16.0);
                                ui.label(
                                    RichText::new("COMING SOON")
                                        .font(semibold(11.0))
                                        .extra_letter_spacing(1.0)
                                        .color(p.faint),
                                );
                            });
                            for feature in COMING_SOON {
                                ui.add_space(6.0);
                                ui.horizontal(|ui| {
                                    ui.add_space(16.0);
                                    ui.label(text(feature, 13.0, p.faint));
                                });
                            }
                        }
                        ui.with_layout(Layout::bottom_up(Align::Min), |ui| {
                            if profile_badge(ui, p, &self.preferences.profile, narrow).clicked() {
                                self.page = Page::Settings;
                            }
                        });
                    });
            });
    }

    fn topbar(&mut self, ctx: &egui::Context, p: &Palette) {
        let search_id = Id::new("global-search");
        if self.adding.is_none()
            && self.removing.is_none()
            && !ctx.wants_keyboard_input()
            && ctx.input_mut(|input| input.consume_key(egui::Modifiers::NONE, egui::Key::Slash))
        {
            ctx.memory_mut(|memory| memory.request_focus(search_id));
        }
        let narrow = ctx.content_rect().width() < 990.0;
        TopBottomPanel::top("topbar")
            .exact_height(68.0)
            .show_separator_line(false)
            .frame(Frame::new().inner_margin(Margin {
                left: 22,
                right: 28,
                top: 12,
                bottom: 4,
            }))
            .show(ctx, |ui| {
                // Umbra draws its own title bar: the empty space here moves the window,
                // so the top of the app runs straight into the background.
                widgets::drag_window(ui, ui.max_rect().expand2(vec2(0.0, 12.0)), "topbar drag");
                ui.horizontal_centered(|ui| {
                    let focused = ctx.memory(|memory| memory.has_focus(search_id));
                    let width = (ui.available_width() * 0.5).clamp(220.0, 440.0);
                    Frame::new()
                        .fill(p.glass)
                        .stroke(Stroke::new(
                            1.0_f32,
                            if focused {
                                p.accent.gamma_multiply(0.6)
                            } else {
                                p.line
                            },
                        ))
                        .corner_radius(99)
                        .inner_margin(Margin::symmetric(16, 0))
                        .show(ui, |ui| {
                            ui.set_width(width - 32.0);
                            ui.set_height(44.0);
                            ui.horizontal_centered(|ui| {
                                let (icon, _) =
                                    ui.allocate_exact_size(vec2(16.0, 16.0), Sense::hover());
                                widgets::paint_icon(ui.painter(), icon, Icon::Search, p.muted);
                                ui.add_space(4.0);
                                let response = ui.add(
                                    TextEdit::singleline(&mut self.search)
                                        .id(search_id)
                                        .frame(false)
                                        .font(regular(14.0))
                                        .hint_text(text("Search your library", 14.0, p.faint))
                                        .desired_width(ui.available_width() - 28.0),
                                );
                                if response.changed() {
                                    self.page = Page::Library;
                                    self.selected_game = None;
                                }
                                let (key, _) =
                                    ui.allocate_exact_size(vec2(20.0, 20.0), Sense::hover());
                                ui.painter().rect(
                                    key,
                                    6,
                                    Color32::from_white_alpha(10),
                                    Stroke::new(1.0_f32, p.line),
                                    StrokeKind::Inside,
                                );
                                ui.painter().text(
                                    key.center(),
                                    Align2::CENTER_CENTER,
                                    "/",
                                    regular(11.0),
                                    p.faint,
                                );
                            });
                        });
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        widgets::window_controls(ui, p);
                        ui.add_space(14.0);
                        self.add_button(ui, p, if narrow { "" } else { "Add game" }, Size::Normal);
                    });
                });
            });
    }

    fn toast(&self, ctx: &egui::Context, p: &Palette) {
        let Some((message, _)) = &self.status else {
            return;
        };
        egui::Area::new(Id::new("toast"))
            .anchor(Align2::CENTER_BOTTOM, vec2(0.0, -24.0))
            .order(egui::Order::Foreground)
            .interactable(false)
            .show(ctx, |ui| {
                Frame::new()
                    .fill(p.glass_strong)
                    .stroke(Stroke::new(1.0_f32, p.line))
                    .corner_radius(99)
                    .inner_margin(Margin::symmetric(22, 12))
                    .show(ui, |ui| {
                        ui.set_max_width(520.0);
                        ui.label(text(message, 14.0, p.text));
                    });
            });
    }

    /* ---------- Home ---------- */

    fn home(&mut self, ui: &mut Ui, p: &Palette) {
        let mut recent = self.games().to_vec();
        recent.sort_by_key(|game| Reverse(game.last_played.unwrap_or(game.added_at)));
        let featured = recent.first().cloned();
        let width = ui.available_width();
        let hero_height = if featured.is_some() { 320.0 } else { 372.0 };
        let (rect, _) = ui.allocate_exact_size(vec2(width, hero_height), Sense::hover());
        let painter = ui.painter();
        if self.preferences.background_effects {
            artwork::paint_drifting(
                painter,
                &self.artwork.hero,
                rect,
                26,
                self.background_seconds,
            );
        } else {
            painter.rect_filled(rect, 26, p.glass);
        }
        painter.rect_stroke(rect, 26, Stroke::new(1.0_f32, p.line), StrokeKind::Inside);
        let show_cover = featured.is_some() && width > 900.0;
        let cover_rect = Rect::from_min_size(
            pos2(rect.max.x - 52.0 - 300.0, rect.center().y - 92.0),
            vec2(300.0, 184.0),
        );
        if let (true, Some(game)) = (show_cover, &featured) {
            for spread in [26.0, 20.0, 14.0, 8.0, 3.0] {
                painter.rect_filled(
                    cover_rect.translate(vec2(0.0, 10.0)).expand(spread),
                    (18.0 + spread) as u8,
                    Color32::from_rgba_premultiplied(0, 0, 0, 22),
                );
            }
            artwork::paint_fill(painter, self.artwork.cover(game.art), cover_rect, 18);
            painter.rect_stroke(
                cover_rect,
                18,
                Stroke::new(1.0_f32, Color32::from_white_alpha(36)),
                StrokeKind::Inside,
            );
        }
        let right = if show_cover {
            cover_rect.min.x - 32.0
        } else {
            rect.max.x - 48.0
        };
        let inner = Rect::from_min_max(rect.min + vec2(48.0, 42.0), pos2(right, rect.max.y - 36.0));
        let mut hero = ui.new_child(
            UiBuilder::new()
                .max_rect(inner)
                .layout(Layout::top_down(Align::Min)),
        );
        match featured {
            None => {
                hero.label(eyebrow("WELCOME TO UMBRA", p));
                hero.add_space(10.0);
                let size = if width > 900.0 { 56.0 } else { 46.0 };
                hero.label(
                    RichText::new("Your games.")
                        .font(display(size))
                        .extra_letter_spacing(widgets::tracking(size))
                        .color(p.text),
                );
                hero.label(
                    RichText::new("Your space.")
                        .font(display(size))
                        .extra_letter_spacing(widgets::tracking(size))
                        .color(Color32::from_gray(160)),
                );
                hero.add_space(10.0);
                hero.label(text(
                    "All your PC games in one quiet place. Add one to get started.",
                    15.0,
                    Color32::from_gray(205),
                ));
                hero.add_space(20.0);
                hero.horizontal(|ui| {
                    self.add_button(ui, p, "Add your first game", Size::Large);
                    ui.add_space(14.0);
                    for (number, label) in
                        [(1, "Add a game"), (2, "Pick its .exe"), (3, "Hit play")]
                    {
                        step(ui, p, number, label);
                    }
                });
            }
            Some(game) => {
                let played = game.last_played.is_some();
                hero.label(eyebrow(
                    if played {
                        "CONTINUE PLAYING"
                    } else {
                        "READY TO PLAY"
                    },
                    p,
                ));
                hero.add_space(12.0);
                hero.add(
                    Label::new(
                        RichText::new(&game.title)
                            .font(display(54.0))
                            .extra_letter_spacing(widgets::tracking(54.0))
                            .color(p.text),
                    )
                    .truncate(),
                );
                hero.add_space(6.0);
                let detail = match game.last_played {
                    Some(time) => format!(
                        "{}  ·  Last played {}",
                        game.platform.label(),
                        time_ago(time)
                    ),
                    None => format!("{}  ·  Added to your library", game.platform.label()),
                };
                hero.label(text(detail, 15.0, Color32::from_gray(205)));
                hero.add_space(26.0);
                hero.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 10.0;
                    if widgets::pill(
                        ui,
                        p,
                        "Open game profile",
                        Some(Icon::Arrow),
                        Kind::Primary,
                        Size::Large,
                        Some(120.0),
                    )
                    .clicked()
                    {
                        self.open_game_profile(&game);
                    }
                    if widgets::pill(ui, p, "Open library", None, Kind::Ghost, Size::Large, None)
                        .clicked()
                    {
                        self.page = Page::Library;
                        self.selected_game = None;
                    }
                });
            }
        }
        ui.add_space(28.0);

        if recent.is_empty() {
            ui.columns(2, |columns| {
                self.favourites_panel(&mut columns[0], p);
                self.system_glance(&mut columns[1], p);
            });
            return;
        }
        let shown: Vec<Game> = if recent.len() > 1 {
            recent.iter().skip(1).take(6).cloned().collect()
        } else {
            recent.clone()
        };
        let any_played = recent.iter().any(|game| game.last_played.is_some());
        if width >= 980.0 {
            let side = 330.0;
            ui.horizontal_top(|ui| {
                ui.allocate_ui_with_layout(
                    vec2(width - side - 22.0, 1.0),
                    Layout::top_down(Align::Min),
                    |ui| self.recent_section(ui, p, &shown, recent.len(), any_played),
                );
                ui.add_space(22.0);
                ui.allocate_ui_with_layout(vec2(side, 1.0), Layout::top_down(Align::Min), |ui| {
                    self.favourites_panel(ui, p);
                    ui.add_space(16.0);
                    self.system_glance(ui, p);
                });
            });
        } else {
            self.recent_section(ui, p, &shown, recent.len(), any_played);
            ui.add_space(18.0);
            ui.columns(2, |columns| {
                self.favourites_panel(&mut columns[0], p);
                self.system_glance(&mut columns[1], p);
            });
        }
    }

    fn recent_section(
        &mut self,
        ui: &mut Ui,
        p: &Palette,
        games: &[Game],
        total: usize,
        any_played: bool,
    ) {
        ui.horizontal(|ui| {
            ui.label(strong(
                if any_played {
                    "Recently played"
                } else {
                    "Your games"
                },
                19.0,
                p.text,
            ));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if widgets::text_link(ui, p, &format!("See all {total}")).clicked() {
                    self.page = Page::Library;
                    self.selected_game = None;
                }
            });
        });
        ui.add_space(12.0);
        self.game_grid(ui, p, games, false, Some(1));
    }

    fn favourites_panel(&mut self, ui: &mut Ui, p: &Palette) {
        let favourites: Vec<Game> = self
            .games()
            .iter()
            .filter(|game| game.favorite)
            .take(5)
            .cloned()
            .collect();
        let mut open = None;
        widgets::glass(p, 20).show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.label(strong("Favourites", 17.0, p.text));
            ui.add_space(8.0);
            if favourites.is_empty() {
                ui.label(text("Star a game to pin it here.", 13.0, p.muted));
            }
            for (index, game) in favourites.iter().enumerate() {
                let (row, response) =
                    ui.allocate_exact_size(vec2(ui.available_width(), 42.0), Sense::click());
                let response = response.on_hover_cursor(CursorIcon::PointingHand);
                response.widget_info(|| {
                    egui::WidgetInfo::labeled(egui::WidgetType::Button, true, &game.title)
                });
                if index > 0 {
                    ui.painter()
                        .hline(row.x_range(), row.top(), Stroke::new(1.0_f32, p.line));
                }
                let button = Rect::from_center_size(
                    pos2(row.right() - 10.0, row.center().y),
                    vec2(17.0, 17.0),
                );
                let galley = truncated(ui, &game.title, regular(14.0), p.text, row.width() - 48.0);
                ui.painter().galley(
                    pos2(row.left(), row.center().y - galley.size().y / 2.0),
                    galley,
                    p.text,
                );
                widgets::paint_icon(
                    ui.painter(),
                    button,
                    Icon::Arrow,
                    if response.hovered() || response.has_focus() {
                        p.accent
                    } else {
                        p.faint
                    },
                );
                if response.clicked() {
                    open = Some(game.clone());
                }
            }
        });
        if let Some(game) = open {
            self.open_game_profile(&game);
        }
    }

    fn system_glance(&mut self, ui: &mut Ui, p: &Palette) {
        let sample = self.monitor.sample();
        let used = sample.memory_total.saturating_sub(sample.memory_available);
        let memory = fraction(used, sample.memory_total);
        let cpu = sample.cpu_percent;
        let memory_label = format!("{} / {}", gib(used), gib(sample.memory_total));
        let mut open = false;
        widgets::glass(p, 20).show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label(strong("System", 17.0, p.text));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    open = widgets::text_link(ui, p, "Details").clicked();
                });
            });
            ui.add_space(10.0);
            split_row(ui, p, "CPU", &format!("{cpu:.0}%"));
            widgets::meter(ui, p, cpu / 100.0);
            ui.add_space(12.0);
            split_row(ui, p, "Memory", &memory_label);
            widgets::meter(ui, p, memory);
        });
        if open {
            self.page = Page::System;
        }
    }

    /* ---------- Library ---------- */

    fn library_page(&mut self, ui: &mut Ui, p: &Palette) {
        if let Some(id) = self.selected_game.as_deref() {
            if let Some(game) = self.games().iter().find(|game| game.id == id).cloned() {
                self.game_profile(ui, p, &game);
                return;
            }
            self.selected_game = None;
        }
        let query = self.search.trim().to_lowercase();
        let mut games: Vec<Game> = self
            .games()
            .iter()
            .filter(|game| {
                (query.is_empty()
                    || game.title.to_lowercase().contains(&query)
                    || game.platform.label().to_lowercase().contains(&query))
                    && self
                        .platform
                        .is_none_or(|platform| platform == game.platform)
                    && (!self.favorites_only || game.favorite)
            })
            .cloned()
            .collect();
        if self.sort_by_title {
            games.sort_by_cached_key(|game| game.title.to_lowercase());
        } else {
            games.sort_by_key(|game| Reverse(game.last_played.unwrap_or(game.added_at)));
        }
        let total = self.games().len();
        heading(
            ui,
            p,
            "Library",
            &format!(
                "{} of {} game{}",
                games.len(),
                total,
                if total == 1 { "" } else { "s" }
            ),
        );
        let owned: Vec<Platform> = Platform::ALL
            .into_iter()
            .filter(|platform| {
                *platform == Platform::Epic
                    || self.games().iter().any(|game| game.platform == *platform)
            })
            .collect();
        ui.horizontal_wrapped(|ui| {
            egui::ComboBox::from_id_salt("library-store")
                .selected_text(self.platform.map_or("All stores", Platform::label))
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut self.platform, None, "All stores");
                    for platform in owned {
                        ui.selectable_value(&mut self.platform, Some(platform), platform.label());
                    }
                });
            if widgets::chip(ui, p, "Favourites", Some(Icon::Star), self.favorites_only).clicked() {
                self.favorites_only = !self.favorites_only;
            }
            widgets::segmented(
                ui,
                p,
                &mut self.sort_by_title,
                &[(false, "Recent"), (true, "A–Z")],
            );
            self.scan_button(ui, p);
        });
        ui.add_space(18.0);
        let filtered = !query.is_empty() || self.platform.is_some() || self.favorites_only;
        self.game_grid(ui, p, &games, filtered, None);
    }

    fn game_grid(
        &mut self,
        ui: &mut Ui,
        p: &Palette,
        games: &[Game],
        filtered: bool,
        rows: Option<usize>,
    ) {
        if let Err(error) = &self.library {
            let error = error.clone();
            empty_state(ui, p, "Library unavailable", &error, None);
        } else if games.is_empty() && filtered {
            let empty_epic = self.platform == Some(Platform::Epic)
                && self.search.trim().is_empty()
                && !self.favorites_only;
            if empty_state(
                ui,
                p,
                if empty_epic {
                    "No installed Epic games found"
                } else {
                    "No matching games"
                },
                if empty_epic {
                    "Install a game in the Epic Games Launcher, then click Find games."
                } else {
                    "Try a different search or clear your filters."
                },
                if empty_epic {
                    None
                } else {
                    Some("Clear filters")
                },
            ) {
                self.search.clear();
                self.platform = None;
                self.favorites_only = false;
            }
        } else if games.is_empty() && self.scanner.busy() {
            empty_state(
                ui,
                p,
                "Looking for your games",
                "Checking Steam, Epic Games, Xbox and your other stores.",
                None,
            );
        } else if games.is_empty() {
            if empty_state(
                ui,
                p,
                "Your library is empty",
                "Umbra found no installed games. Add one yourself, or add a game folder in Settings.",
                Some("Add your first game"),
            ) {
                self.open_add_dialog();
            }
        } else {
            let gap = 16.0;
            let available = ui.available_width();
            let columns = ((available + gap) / (214.0 + gap)).floor().clamp(1.0, 6.0) as usize;
            let width = ((available - gap * (columns - 1) as f32) / columns as f32).floor();
            let limit = rows.map_or(games.len(), |rows| rows * columns);
            for row in games[..limit.min(games.len())].chunks(columns) {
                ui.horizontal_top(|ui| {
                    ui.spacing_mut().item_spacing.x = gap;
                    for game in row {
                        ui.push_id(&game.id, |ui| {
                            let clicked = ui
                                .allocate_ui_with_layout(
                                    vec2(width, 1.0),
                                    Layout::top_down(Align::Min),
                                    |ui| game_card(ui, p, &self.artwork, game, width),
                                )
                                .inner;
                            if clicked {
                                self.open_game_profile(game);
                            }
                        });
                    }
                });
                ui.add_space(gap);
            }
        }
    }

    /* ---------- Settings ---------- */

    fn settings(&mut self, ui: &mut Ui, p: &Palette) {
        heading(
            ui,
            p,
            "Settings",
            "Manage your profile and customize Umbra.",
        );
        let width = ui.available_width().min(960.0);
        self.profile_settings(ui, p, width);
        ui.add_space(16.0);
        let mut next = self.preferences.clone();
        section(ui, p, width, |ui| {
            ui.label(strong("Colour theme", 18.0, p.text));
            ui.label(text(
                "Sets the colour of buttons, highlights and the active page.",
                13.0,
                p.muted,
            ));
            ui.add_space(16.0);
            let gap = 12.0;
            let available = ui.available_width();
            let columns = ((available + gap) / (150.0 + gap)).floor().clamp(2.0, 8.0) as usize;
            let tile = (available - gap * (columns - 1) as f32) / columns as f32;
            for row in Theme::ALL.chunks(columns) {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = gap;
                    for theme in row {
                        if theme_tile(ui, p, *theme, tile, next.theme == *theme).clicked() {
                            next.theme = *theme;
                        }
                    }
                });
                ui.add_space(gap);
            }
        });
        ui.add_space(16.0);
        section(ui, p, width, |ui| {
            ui.label(strong("Appearance", 18.0, p.text));
            ui.add_space(4.0);
            setting_row(
                ui,
                p,
                "Panel transparency",
                "How much of the background shows through panels.",
                |ui| {
                    let options = Glass::ALL.map(|glass| (glass, glass.label()));
                    widgets::segmented(ui, p, &mut next.glass, &options);
                },
            );
            divider(ui, p);
            setting_row(
                ui,
                p,
                "Background effects",
                "The soft flowing waves behind everything.",
                |ui| {
                    widgets::switch(ui, p, &mut next.background_effects);
                },
            );
            if next.background_effects {
                divider(ui, p);
                setting_row(
                    ui,
                    p,
                    "Moving background",
                    "Let the waves drift slowly. Turn off to keep them still.",
                    |ui| {
                        let response = widgets::switch(ui, p, &mut next.background_motion);
                        response.widget_info(|| {
                            egui::WidgetInfo::selected(
                                egui::WidgetType::Checkbox,
                                ui.is_enabled(),
                                next.background_motion,
                                "Moving background",
                            )
                        });
                    },
                );
            }
        });
        ui.add_space(16.0);
        self.scan_settings(ui, p, width);
        ui.add_space(16.0);
        self.mods_settings(ui, p, width);
        ui.add_space(16.0);
        section(ui, p, width, |ui| {
            ui.label(strong("About", 18.0, p.text));
            ui.add_space(4.0);
            setting_row(
                ui,
                p,
                concat!("Umbra ", env!("CARGO_PKG_VERSION")),
                "Your library and settings are saved on this PC.",
                |ui| {
                    if widgets::pill(
                        ui,
                        p,
                        "Reset appearance",
                        None,
                        Kind::Ghost,
                        Size::Normal,
                        None,
                    )
                    .clicked()
                    {
                        let defaults = Preferences::default();
                        next.theme = defaults.theme;
                        next.glass = defaults.glass;
                        next.background_effects = defaults.background_effects;
                        next.background_motion = defaults.background_motion;
                    }
                },
            );
        });
        // Profile and discovery settings save independently.
        let next = Preferences {
            theme: next.theme,
            glass: next.glass,
            background_effects: next.background_effects,
            background_motion: next.background_motion,
            ..self.preferences.clone()
        };
        if next != self.preferences {
            self.save_preferences(ui.ctx(), next);
        }
    }

    fn profile_settings(&mut self, ui: &mut Ui, p: &Palette, width: f32) {
        section(ui, p, width, |ui| {
            ui.label(strong("Profile", 18.0, p.text));
            ui.label(text(
                "Your profile is saved on this PC. The display name appears in the sidebar.",
                13.0,
                p.muted,
            ));
            ui.add_space(8.0);
            for (label, hint, value) in [
                ("Name", "Your name", &mut self.profile_draft.name),
                (
                    "Display name",
                    "Your gaming name",
                    &mut self.profile_draft.display_name,
                ),
            ] {
                let label = ui.label(strong(label, 13.0, p.text));
                ui.add(
                    TextEdit::singleline(value)
                        .hint_text(hint)
                        .desired_width(310.0)
                        .char_limit(60),
                )
                .labelled_by(label.id);
                ui.add_space(6.0);
            }
            let profile = LocalProfile {
                name: self.profile_draft.name.trim().to_owned(),
                display_name: self.profile_draft.display_name.trim().to_owned(),
            };
            let changed = profile != self.preferences.profile;
            if ui
                .add_enabled_ui(changed && self.library.is_ok(), |ui| {
                    widgets::pill(
                        ui,
                        p,
                        "Save profile",
                        None,
                        Kind::Primary,
                        Size::Small,
                        None,
                    )
                })
                .inner
                .clicked()
            {
                let mut next = self.preferences.clone();
                next.profile = profile;
                if self.save_preferences(ui.ctx(), next) {
                    self.profile_draft = self.preferences.profile.clone();
                    self.notify("Profile saved.".into());
                }
            }
        });
    }

    pub(crate) fn save_preferences(&mut self, ctx: &egui::Context, next: Preferences) -> bool {
        let result = self
            .library
            .as_ref()
            .map_err(String::clone)
            .and_then(|library| {
                library
                    .save_preferences(&next)
                    .map_err(|error| error.to_string())
            });
        match result {
            Ok(()) => {
                let appearance_changed =
                    self.preferences.theme != next.theme || self.preferences.glass != next.glass;
                self.preferences = next;
                if appearance_changed {
                    apply_style(ctx, &self.palette());
                }
                true
            }
            Err(error) => {
                self.notify(format!("Could not save settings. {error}"));
                false
            }
        }
    }

    /* ---------- Dialogs ---------- */

    fn add_button(&mut self, ui: &mut Ui, p: &Palette, label: &str, size: Size) {
        let enabled = self.library.is_ok();
        let clicked = ui
            .add_enabled_ui(enabled, |ui| {
                widgets::pill(ui, p, label, Some(Icon::Plus), Kind::Primary, size, None)
            })
            .inner
            .on_hover_text("Add a game to your library")
            .clicked();
        if clicked {
            self.open_add_dialog();
        }
    }

    fn open_add_dialog(&mut self) {
        if self.library.is_ok() {
            self.adding = Some(AddGame {
                needs_focus: true,
                ..Default::default()
            });
        }
    }

    fn dialogs(&mut self, ctx: &egui::Context, frame: &eframe::Frame, p: &Palette) {
        let modal_frame = Frame::new()
            .fill(Color32::from_rgba_unmultiplied(20, 20, 23, 244))
            .stroke(Stroke::new(1.0_f32, Color32::from_white_alpha(30)))
            .corner_radius(26)
            .inner_margin(Margin::same(26));
        let backdrop = Color32::from_rgba_premultiplied(0, 0, 0, 150);
        if let Some(mut form) = self.adding.take() {
            let mut close = false;
            let mut submit = false;
            let modal = egui::Modal::new(Id::new("add-game-dialog"))
                .frame(modal_frame)
                .backdrop_color(backdrop)
                .show(ctx, |ui| {
                    ui.set_width(DIALOG_WIDTH);
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("Add a game").font(display(26.0)).extra_letter_spacing(widgets::tracking(26.0)).color(p.text));
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            close = widgets::icon_button(ui, p, Icon::Close, 36.0, p.text, Color32::from_white_alpha(16))
                                .on_hover_text("Close")
                                .clicked();
                        });
                    });
                    ui.add(Label::new(text(
                        "Name it, point Umbra at the .exe you normally start it with, and pick a cover.",
                        13.5,
                        p.muted,
                    )));
                    field_label(ui, p, "Game name");
                    let name = input_frame(p, false)
                        .show(ui, |ui| {
                            ui.add(
                                TextEdit::singleline(&mut form.title)
                                    .frame(false)
                                    .char_limit(100)
                                    .font(regular(14.5))
                                    .desired_width(f32::INFINITY)
                                    .hint_text(text("e.g. Hollow Peaks", 14.5, p.faint)),
                            )
                        })
                        .inner;
                    if form.needs_focus {
                        name.request_focus();
                        form.needs_focus = false;
                    }
                    field_label(ui, p, "Platform");
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
                        for platform in Platform::ALL {
                            if widgets::chip(ui, p, platform.label(), None, form.platform == platform).clicked() {
                                form.platform = platform;
                            }
                        }
                    });
                    field_label(ui, p, "Game executable");
                    let chosen = form
                        .executable
                        .as_deref()
                        .and_then(|path| path.file_name())
                        .map(|file| file.to_string_lossy().into_owned());
                    let mut browse = false;
                    input_frame(p, chosen.is_some())
                        .inner_margin(Margin { left: 14, right: 6, top: 6, bottom: 6 })
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                let (icon, _) = ui.allocate_exact_size(vec2(18.0, 18.0), Sense::hover());
                                widgets::paint_icon(ui.painter(), icon, Icon::Folder, p.muted);
                                ui.add_space(4.0);
                                let label = chosen.as_deref().unwrap_or("Choose an .exe file");
                                let color = if chosen.is_some() { p.text } else { p.muted };
                                let (slot, _) = ui.allocate_exact_size(
                                    vec2(ui.available_width() - 90.0, 32.0),
                                    Sense::hover(),
                                );
                                let galley = truncated(ui, label, regular(14.0), color, slot.width());
                                ui.painter().galley(
                                    pos2(slot.left(), slot.center().y - galley.size().y / 2.0),
                                    galley,
                                    color,
                                );
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    browse = widgets::pill(ui, p, "Browse", None, Kind::Ghost, Size::Small, None).clicked();
                                });
                            });
                        });
                    ui.add_space(4.0);
                    ui.label(text("The file you double-click to start the game.", 12.0, p.faint));
                    if browse
                        && let Some(path) = rfd::FileDialog::new()
                            .set_parent(frame)
                            .set_title("Add a game to Umbra")
                            .add_filter("Windows executables", &["exe"])
                            .pick_file()
                    {
                        form.executable = Some(path);
                        form.error = None;
                    }
                    field_label(ui, p, "Cover");
                    ui.horizontal(|ui| {
                        let gap = 10.0;
                        ui.spacing_mut().item_spacing.x = gap;
                        let width = (DIALOG_WIDTH - gap * 3.0) / 4.0;
                        for cover in Cover::ALL {
                            if cover_choice(ui, p, &self.artwork, cover, width, form.cover == cover).clicked() {
                                form.cover = cover;
                            }
                        }
                    });
                    if let Some(error) = &form.error {
                        ui.add_space(10.0);
                        ui.label(text(error, 13.0, Color32::from_rgb(255, 170, 170)));
                    }
                    ui.add_space(20.0);
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = 10.0;
                        submit = widgets::pill(ui, p, "Add to library", None, Kind::Primary, Size::Normal, None).clicked();
                        close |= widgets::pill(ui, p, "Cancel", None, Kind::Ghost, Size::Normal, None).clicked();
                    });
                });
            if submit {
                let result = self
                    .library
                    .as_mut()
                    .map_err(|error| error.to_owned())
                    .and_then(|library| {
                        if form.title.trim().is_empty() {
                            return Err("Give the game a name.".to_string());
                        }
                        let executable = form
                            .executable
                            .clone()
                            .ok_or_else(|| "Choose the game’s .exe file first.".to_string())?;
                        library
                            .add(&form.title, form.platform, form.cover, executable)
                            .map_err(|error| error.to_string())
                    });
                match result {
                    Ok(()) => {
                        self.page = Page::Library;
                        self.selected_game = None;
                        self.search.clear();
                        self.platform = None;
                        self.favorites_only = false;
                        self.notify(format!("Added {} to your library.", form.title.trim()));
                        close = true;
                    }
                    Err(error) => form.error = Some(error),
                }
            }
            if !close && !modal.should_close() {
                self.adding = Some(form);
            }
        }
        if let Some(game) = self.removing.take() {
            let mut confirm = false;
            let mut cancel = false;
            let modal = egui::Modal::new(Id::new("remove-game-dialog"))
                .frame(modal_frame)
                .backdrop_color(backdrop)
                .show(ctx, |ui| {
                    ui.set_width(360.0);
                    ui.label(RichText::new(format!("Remove {}?", game.title)).font(display(22.0)).extra_letter_spacing(widgets::tracking(22.0)).color(p.text));
                    ui.add_space(6.0);
                    ui.label(text(
                        if game.source.is_some() {
                            "It will be removed from your Umbra library and scans will leave it out. The game itself stays installed."
                        } else {
                            "It will be removed from your Umbra library. The game itself stays installed."
                        },
                        13.5,
                        p.muted,
                    ));
                    ui.add_space(20.0);
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = 10.0;
                        confirm = widgets::pill(ui, p, "Remove", None, Kind::Danger, Size::Normal, None).clicked();
                        cancel = widgets::pill(ui, p, "Cancel", None, Kind::Ghost, Size::Normal, None).clicked();
                    });
                });
            if confirm {
                if let Ok(library) = &mut self.library {
                    match library.remove(&game.id) {
                        Ok(()) => {
                            if let Some(source) = &game.source {
                                self.hide_found_game(ctx, source);
                            }
                            self.notify(format!("Removed {} from your library.", game.title));
                        }
                        Err(error) => self.notify(error.to_string()),
                    }
                }
            } else if !cancel && !modal.should_close() {
                self.removing = Some(game);
            }
        }
    }

    fn games(&self) -> &[Game] {
        self.library.as_ref().map_or(&[], Library::games)
    }

    pub(crate) fn notify(&mut self, message: String) {
        self.status = Some((message, Instant::now()));
    }

    fn handle_game(&mut self, action: GameAction, game: &Game) {
        let Ok(library) = &mut self.library else {
            return;
        };
        match action {
            GameAction::Favorite => {
                if let Err(error) = library.toggle_favorite(&game.id) {
                    self.notify(error.to_string());
                }
            }
            GameAction::Remove => self.removing = Some(game.clone()),
            GameAction::Play => match game.spawn() {
                Ok(child) => {
                    // A store link starts the store, not the game, so there is no game
                    // process to boost or wait on.
                    if !game.via_store() {
                        if self.preferences.boost_games || game.boost_on_launch {
                            self.tools.start_game_boost(child.id());
                        }
                        self.children.push(child);
                    }
                    match library.record_launch(&game.id) {
                        Ok(()) => self.notify(format!("Launching {}…", game.title)),
                        Err(error) => self.notify(format!(
                            "Launched {}. Could not save launch history. {error}",
                            game.title
                        )),
                    }
                }
                Err(error) => self.notify(format!("Could not launch {}. {error}", game.title)),
            },
        }
    }
}

impl eframe::App for Umbra {
    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.tools.restore_on_exit();
    }

    fn update(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
        self.children
            .retain_mut(|child| matches!(child.try_wait(), Ok(None)));
        if !self.children.is_empty() {
            ctx.request_repaint_after(Duration::from_secs(2));
        }
        if let Some((_, start)) = &self.status {
            let remaining = Duration::from_secs(5).saturating_sub(start.elapsed());
            if remaining.is_zero() {
                self.status = None;
            } else {
                ctx.request_repaint_after(remaining);
            }
        }
        self.poll_mods(ctx);
        self.poll_scan(ctx);
        ctx.request_repaint_after(self.monitor.tick());
        self.poll_tools(ctx);
        self.poll_vpn(ctx);
        let p = self.palette();
        // The flowing background sits behind every panel; panels are translucent glass on top.
        let screen = ctx.content_rect();
        let background = ctx.layer_painter(egui::LayerId::background());
        background.rect_filled(screen, 0, BASE);
        if self.preferences.background_effects {
            self.tick_background(ctx);
            artwork::paint_flowing(
                &background,
                &self.artwork.ambient,
                screen,
                self.background_seconds,
            );
        }
        self.sidebar(ctx, &p);
        self.topbar(ctx, &p);
        CentralPanel::default().frame(Frame::new()).show(ctx, |ui| {
            ScrollArea::vertical()
                .id_salt((self.page.title(), self.selected_game.as_deref()))
                .auto_shrink([false; 2])
                .show(ui, |ui| {
                    Frame::new()
                        .inner_margin(Margin {
                            left: 22,
                            right: 28,
                            top: 14,
                            bottom: 32,
                        })
                        .show(ui, |ui| {
                            ui.set_min_width(ui.available_width());
                            match self.page {
                                Page::Home => self.home(ui, &p),
                                Page::Library => self.library_page(ui, &p),
                                Page::Mods => self.mods_page(ui, &p),
                                Page::Boost => self.boost_page(ui, &p),
                                Page::Network => self.network_page(ui, &p),
                                Page::System => self.system_page(ui, &p),
                                Page::Settings => self.settings(ui, &p),
                            }
                        });
                });
        });
        widgets::resize_edges(ctx);
        self.dialogs(ctx, frame, &p);
        self.tool_dialogs(ctx, frame, &p);
        self.vpn_dialogs(ctx, &p);
        self.toast(ctx, &p);
    }
}

/* ---------- Pieces ---------- */

pub(crate) fn text(label: impl Into<String>, size: f32, color: Color32) -> RichText {
    RichText::new(label).font(regular(size)).color(color)
}

pub(crate) fn strong(label: impl Into<String>, size: f32, color: Color32) -> RichText {
    RichText::new(label).font(semibold(size)).color(color)
}

pub(crate) fn eyebrow(label: &str, p: &Palette) -> RichText {
    RichText::new(label)
        .font(semibold(12.0))
        .extra_letter_spacing(1.4)
        .color(p.accent)
}

pub(crate) fn heading(ui: &mut Ui, p: &Palette, title: &str, description: &str) {
    ui.add_space(6.0);
    ui.label(
        RichText::new(title)
            .font(display(40.0))
            .extra_letter_spacing(widgets::tracking(40.0))
            .color(p.text),
    );
    ui.add_space(2.0);
    ui.label(text(description, 14.0, p.muted));
    ui.add_space(22.0);
}

pub(crate) fn section(ui: &mut Ui, p: &Palette, width: f32, content: impl FnOnce(&mut Ui)) {
    widgets::glass(p, 22)
        .inner_margin(Margin::same(24))
        .show(ui, |ui| {
            ui.set_width(width - 48.0);
            content(ui);
        });
}

pub(crate) fn setting_row(
    ui: &mut Ui,
    p: &Palette,
    title: &str,
    description: &str,
    control: impl FnOnce(&mut Ui),
) {
    ui.add_space(12.0);
    ui.horizontal(|ui| {
        ui.vertical(|ui| {
            ui.label(strong(title, 14.5, p.text));
            ui.label(text(description, 13.0, p.muted));
        });
        ui.with_layout(Layout::right_to_left(Align::Center), control);
    });
    ui.add_space(12.0);
}

pub(crate) fn divider(ui: &mut Ui, p: &Palette) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 1.0), Sense::hover());
    ui.painter().hline(
        rect.x_range(),
        rect.center().y,
        Stroke::new(1.0_f32, p.line),
    );
}

fn field_label(ui: &mut Ui, p: &Palette, label: &str) {
    ui.add_space(16.0);
    ui.label(strong(label, 13.0, p.text));
    ui.add_space(6.0);
}

fn input_frame(p: &Palette, highlighted: bool) -> Frame {
    Frame::new()
        .fill(Color32::from_rgba_premultiplied(0, 0, 0, 80))
        .stroke(Stroke::new(
            1.0_f32,
            if highlighted {
                p.accent.gamma_multiply(0.6)
            } else {
                p.line
            },
        ))
        .corner_radius(14)
        .inner_margin(Margin::symmetric(14, 11))
}

pub(crate) fn empty_state(
    ui: &mut Ui,
    p: &Palette,
    title: &str,
    description: &str,
    action: Option<&str>,
) -> bool {
    let mut clicked = false;
    widgets::glass(p, 20)
        .inner_margin(Margin::symmetric(24, 22))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.label(strong(title, 16.0, p.text));
                    ui.label(text(description, 13.0, p.muted));
                });
                if let Some(label) = action {
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        clicked =
                            widgets::pill(ui, p, label, None, Kind::Primary, Size::Normal, None)
                                .clicked();
                    });
                }
            });
        });
    clicked
}

fn profile_badge(ui: &mut Ui, p: &Palette, profile: &LocalProfile, narrow: bool) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), 56.0), Sense::click());
    let name = profile.label();
    response.widget_info(|| {
        egui::WidgetInfo::labeled(
            egui::WidgetType::Button,
            true,
            format!("{name}, profile settings"),
        )
    });
    let painter = ui.painter();
    let hovered = response.hovered() || response.has_focus();
    painter.rect(
        rect,
        13,
        Color32::from_white_alpha(if hovered { 24 } else { 10 }),
        Stroke::new(1.0_f32, p.line),
        StrokeKind::Inside,
    );
    let avatar = if narrow {
        rect.center()
    } else {
        pos2(rect.left() + 27.0, rect.center().y)
    };
    painter.circle_filled(avatar, 16.0, p.accent);
    painter.text(
        avatar,
        Align2::CENTER_CENTER,
        profile.initial(),
        semibold(14.0),
        p.on_accent,
    );
    if !narrow {
        let space = (rect.width() - 61.0).max(20.0);
        let label = truncated(ui, name, semibold(13.5), p.text, space);
        painter.galley(
            pos2(rect.left() + 51.0, rect.center().y - 16.0),
            label,
            p.text,
        );
        painter.text(
            pos2(rect.left() + 51.0, rect.center().y + 9.0),
            Align2::LEFT_CENTER,
            "Local profile",
            regular(11.5),
            p.muted,
        );
    }
    response
        .on_hover_text("Profile settings")
        .on_hover_cursor(CursorIcon::PointingHand)
}

fn nav_item(ui: &mut Ui, p: &Palette, page: Page, selected: bool, narrow: bool) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), 44.0), Sense::click());
    response.widget_info(|| {
        egui::WidgetInfo::selected(
            egui::WidgetType::SelectableLabel,
            ui.is_enabled(),
            selected,
            page.title(),
        )
    });
    let hover = ui.ctx().animate_bool_with_time(
        response.id,
        response.hovered() || response.has_focus(),
        0.12,
    );
    let press = ui.ctx().animate_bool_with_time(
        response.id.with("press"),
        response.is_pointer_button_down_on(),
        0.08,
    );
    let painter = ui.painter();
    if !selected {
        painter.rect_filled(
            rect.shrink(press * 1.5),
            99,
            Color32::from_white_alpha((hover * 10.0 + press * 6.0) as u8),
        );
    }
    let color = if selected {
        p.accent
    } else {
        p.faint.lerp_to_gamma(p.text, hover)
    };
    // Icons lean in a touch on hover, which makes the list feel responsive.
    let nudge = if selected { 0.0 } else { hover * 2.0 };
    let icon = if narrow {
        Rect::from_center_size(rect.center(), vec2(20.0, 20.0))
    } else {
        Rect::from_min_size(
            pos2(rect.min.x + 16.0 + nudge, rect.center().y - 10.0),
            vec2(20.0, 20.0),
        )
    };
    widgets::paint_icon_weight(painter, icon, page.icon(), color, selected);
    if !narrow {
        painter.text(
            pos2(rect.min.x + 48.0 + nudge, rect.center().y),
            Align2::LEFT_CENTER,
            page.title(),
            if selected {
                semibold(14.0)
            } else {
                regular(14.0)
            },
            if selected {
                p.text
            } else {
                p.muted.lerp_to_gamma(p.text, hover)
            },
        );
    }
    let response = response.on_hover_cursor(CursorIcon::PointingHand);
    if narrow {
        response.on_hover_text(page.title())
    } else {
        response
    }
}

fn step(ui: &mut Ui, p: &Palette, number: u8, label: &str) {
    let galley =
        ui.painter()
            .layout_no_wrap(label.to_owned(), regular(13.0), Color32::from_gray(210));
    let (rect, _) = ui.allocate_exact_size(vec2(galley.size().x + 46.0, 34.0), Sense::hover());
    let painter = ui.painter();
    painter.rect(
        rect,
        99,
        Color32::from_white_alpha(12),
        Stroke::new(1.0_f32, p.line),
        StrokeKind::Inside,
    );
    let circle = pos2(rect.min.x + 17.0, rect.center().y);
    painter.circle_filled(circle, 11.0, p.accent.gamma_multiply(0.2));
    painter.text(
        circle,
        Align2::CENTER_CENTER,
        number.to_string(),
        semibold(12.0),
        p.accent,
    );
    painter.galley(
        pos2(rect.min.x + 36.0, rect.center().y - galley.size().y / 2.0),
        galley,
        Color32::from_gray(210),
    );
}

pub(crate) fn split_row(ui: &mut Ui, p: &Palette, left: &str, right: &str) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 22.0), Sense::hover());
    let right = ui
        .painter()
        .layout_no_wrap(right.to_owned(), semibold(13.0), p.text);
    let room = (rect.width() - right.size().x - 16.0).max(40.0);
    let left = truncated(ui, left, regular(13.0), p.muted, room);
    let painter = ui.painter();
    painter.galley(
        pos2(rect.left(), rect.center().y - left.size().y / 2.0),
        left,
        p.muted,
    );
    painter.galley(
        pos2(
            rect.right() - right.size().x,
            rect.center().y - right.size().y / 2.0,
        ),
        right,
        p.text,
    );
}

fn game_card(ui: &mut Ui, p: &Palette, art: &Artwork, game: &Game, width: f32) -> bool {
    let cover_height = (width * 0.58).round();
    let (rect, response) = ui.allocate_exact_size(vec2(width, cover_height + 68.0), Sense::click());
    response.widget_info(|| {
        egui::WidgetInfo::labeled(
            egui::WidgetType::Button,
            true,
            format!("{} · {} game profile", game.title, game.platform.label()),
        )
    });
    let active = response.hovered() || response.has_focus();
    let painter = ui.painter();
    painter.rect_filled(rect, 19, if active { p.glass_strong } else { p.glass });
    let cover = Rect::from_min_size(rect.min + vec2(1.0, 1.0), vec2(width - 2.0, cover_height));
    artwork::paint_fill(
        painter,
        art.cover(game.art),
        cover,
        widgets::top_corners(18),
    );
    widgets::tag(painter, cover.min + vec2(12.0, 12.0), game.platform.label());
    if game.favorite {
        widgets::paint_icon(
            painter,
            Rect::from_min_size(
                pos2(cover.max.x - 32.0, cover.min.y + 14.0),
                vec2(16.0, 16.0),
            ),
            Icon::StarFilled,
            p.accent,
        );
    }
    let title = truncated(ui, &game.title, semibold(16.0), p.text, width - 51.0);
    painter.galley(
        pos2(rect.left() + 14.0, cover.bottom() + 12.0),
        title,
        p.text,
    );
    let meta = match game.last_played {
        Some(time) => format!("Played {}", time_ago(time)),
        None => "Not played yet".into(),
    };
    painter.text(
        pos2(rect.left() + 14.0, cover.bottom() + 40.0),
        Align2::LEFT_TOP,
        meta,
        regular(12.0),
        p.muted,
    );
    widgets::paint_icon(
        painter,
        Rect::from_min_size(
            pos2(rect.right() - 31.0, cover.bottom() + 22.0),
            vec2(17.0, 17.0),
        ),
        Icon::Arrow,
        if active { p.accent } else { p.faint },
    );
    painter.rect_stroke(
        rect,
        19,
        Stroke::new(
            1.0_f32,
            if active {
                p.accent.gamma_multiply(0.65)
            } else {
                p.line
            },
        ),
        StrokeKind::Inside,
    );
    response
        .on_hover_cursor(CursorIcon::PointingHand)
        .on_hover_text(&game.title)
        .clicked()
}

fn theme_tile(
    ui: &mut Ui,
    p: &Palette,
    theme: Theme,
    width: f32,
    selected: bool,
) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(vec2(width, 118.0), Sense::click());
    let hover = ui
        .ctx()
        .animate_bool_with_time(response.id, response.hovered(), 0.12);
    let accent = theme.accent();
    let painter = ui.painter();
    if selected {
        painter.rect_stroke(
            rect.expand(3.0),
            21,
            Stroke::new(4.0_f32, accent.gamma_multiply(0.22)),
            StrokeKind::Outside,
        );
    }
    painter.rect(
        rect,
        18,
        Color32::from_white_alpha(8 + (hover * 10.0) as u8),
        if selected {
            Stroke::new(1.5_f32, accent)
        } else {
            Stroke::new(1.0_f32, p.line)
        },
        StrokeKind::Inside,
    );
    let preview = Rect::from_min_size(rect.min + vec2(12.0, 12.0), vec2(width - 24.0, 62.0));
    painter.rect_filled(preview, 12, Color32::from_gray(16));
    let clipped = painter.with_clip_rect(preview);
    for step in 0..10 {
        let radius = 38.0 - step as f32 * 3.0;
        clipped.circle_filled(
            preview.right_bottom() - vec2(18.0, 12.0),
            radius,
            accent.gamma_multiply(0.045),
        );
    }
    let bar = |x: f32, y: f32, w: f32, h: f32, color: Color32| {
        painter.rect_filled(
            Rect::from_min_size(preview.min + vec2(x, y), vec2(w, h)),
            99,
            color,
        );
    };
    bar(12.0, 12.0, preview.width() * 0.42, 8.0, accent);
    bar(
        12.0,
        28.0,
        preview.width() * 0.62,
        7.0,
        Color32::from_white_alpha(30),
    );
    bar(
        12.0,
        42.0,
        preview.width() * 0.32,
        7.0,
        Color32::from_white_alpha(30),
    );
    painter.text(
        pos2(rect.min.x + 14.0, rect.max.y - 21.0),
        Align2::LEFT_CENTER,
        theme.label(),
        semibold(13.5),
        p.text,
    );
    if selected {
        let center = pos2(rect.max.x - 24.0, rect.max.y - 21.0);
        painter.circle_filled(center, 10.0, accent);
        widgets::paint_icon(
            painter,
            Rect::from_center_size(center, vec2(13.0, 13.0)),
            Icon::Check,
            theme.on_accent(),
        );
    }
    response.on_hover_cursor(CursorIcon::PointingHand)
}

fn cover_choice(
    ui: &mut Ui,
    p: &Palette,
    art: &Artwork,
    cover: Cover,
    width: f32,
    selected: bool,
) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(vec2(width, width * 0.72 + 24.0), Sense::click());
    let image = Rect::from_min_size(rect.min, vec2(width, width * 0.72));
    let painter = ui.painter();
    artwork::paint_fill(painter, art.cover(cover), image, 12);
    let stroke = if selected {
        Stroke::new(2.0_f32, p.accent)
    } else if response.hovered() {
        Stroke::new(1.0_f32, Color32::from_white_alpha(80))
    } else {
        Stroke::new(1.0_f32, Color32::from_white_alpha(28))
    };
    painter.rect_stroke(image, 12, stroke, StrokeKind::Inside);
    painter.text(
        pos2(rect.center().x, rect.max.y - 9.0),
        Align2::CENTER_CENTER,
        cover.label(),
        if selected {
            semibold(12.5)
        } else {
            regular(12.5)
        },
        if selected { p.text } else { p.muted },
    );
    response.on_hover_cursor(CursorIcon::PointingHand)
}

/// Lays out one line of text, cutting it with an ellipsis to fit `width`.
pub(crate) fn truncated(
    ui: &Ui,
    label: &str,
    font: egui::FontId,
    color: Color32,
    width: f32,
) -> Arc<Galley> {
    let mut job = LayoutJob::simple_singleline(label.to_owned(), font, color);
    job.wrap.max_width = width;
    job.wrap.max_rows = 1;
    job.wrap.break_anywhere = true;
    ui.painter().layout_job(job)
}

fn time_ago(millis: u64) -> String {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(millis, |duration| duration.as_millis() as u64);
    let minutes = now.saturating_sub(millis) / 60_000;
    match minutes {
        0 => "just now".to_owned(),
        1..=59 => format!("{minutes}m ago"),
        60..=1439 => format!("{}h ago", minutes / 60),
        _ => format!("{}d ago", minutes / 1440),
    }
}

pub(crate) fn fraction(part: u64, total: u64) -> f32 {
    if total > 0 {
        part as f32 / total as f32
    } else {
        0.0
    }
}

pub(crate) fn gib(bytes: u64) -> String {
    format!("{:.1} GB", bytes as f64 / 1024.0_f64.powi(3))
}

fn apply_style(ctx: &egui::Context, p: &Palette) {
    let mut visuals = egui::Visuals::dark();
    visuals.panel_fill = Color32::TRANSPARENT;
    visuals.window_fill = p.glass_strong;
    visuals.extreme_bg_color = Color32::from_rgba_premultiplied(0, 0, 0, 80);
    visuals.override_text_color = Some(p.text);
    visuals.selection.bg_fill = p.accent.gamma_multiply(0.35);
    visuals.selection.stroke = Stroke::new(1.0_f32, p.accent);
    visuals.text_cursor.stroke = Stroke::new(2.0_f32, p.accent);
    visuals.hyperlink_color = p.accent;
    ctx.set_visuals(visuals);
    ctx.style_mut(|style| {
        style
            .text_styles
            .insert(egui::TextStyle::Body, regular(14.0));
        style.spacing.interact_size.y = 32.0;
        style.spacing.item_spacing = vec2(8.0, 6.0);
    });
}

/// Loads the bundled Inter text faces and Phosphor icons, so text and icons look
/// the same on every PC instead of depending on installed fonts.
fn configure_fonts(ctx: &egui::Context) {
    use egui::{FontData, FontDefinitions, FontFamily, FontTweak};
    let mut fonts = FontDefinitions::default();
    let fallback = fonts.families[&FontFamily::Proportional].clone();
    let faces: [(&str, &'static [u8]); 5] = [
        ("Inter", include_bytes!("../assets/fonts/Inter-Regular.ttf")),
        (
            "Inter SemiBold",
            include_bytes!("../assets/fonts/Inter-SemiBold.ttf"),
        ),
        (
            "Inter Display",
            include_bytes!("../assets/fonts/InterDisplay-SemiBold.ttf"),
        ),
        ("Phosphor", include_bytes!("../assets/fonts/Phosphor.ttf")),
        (
            "Phosphor Fill",
            include_bytes!("../assets/fonts/Phosphor-Fill.ttf"),
        ),
    ];
    for (name, bytes) in faces {
        let mut data = FontData::from_static(bytes);
        if name.starts_with("Phosphor") {
            // Phosphor draws on the full em square; nudge it onto the text's centre line.
            data = data.tweak(FontTweak {
                y_offset_factor: ICON_NUDGE,
                ..FontTweak::default()
            });
        }
        fonts.font_data.insert(name.to_owned(), data.into());
    }
    let family = |face: &str| -> Vec<String> {
        std::iter::once(face.to_owned())
            .chain(fallback.iter().cloned())
            .collect()
    };
    fonts
        .families
        .insert(FontFamily::Proportional, family("Inter"));
    fonts.families.insert(
        FontFamily::Name("Semibold".into()),
        family("Inter SemiBold"),
    );
    fonts
        .families
        .insert(FontFamily::Name("Display".into()), family("Inter Display"));
    fonts.families.insert(
        FontFamily::Name("Icons".into()),
        vec!["Phosphor".to_owned()],
    );
    fonts.families.insert(
        FontFamily::Name("Icons Fill".into()),
        vec!["Phosphor Fill".to_owned()],
    );
    ctx.set_fonts(fonts);
}

const ICON_NUDGE: f32 = 0.0;
