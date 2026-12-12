use crate::artwork::{self, Artwork};
use crate::library::{Cover, Game, Library, Platform, Preferences};
use crate::monitor::Monitor;
use eframe::egui::{
    self, Align, Button, CentralPanel, Color32, ComboBox, FontId, Frame, Id, Label, Layout, Margin,
    RichText, ScrollArea, SidePanel, Stroke, TextEdit, TopBottomPanel, Ui, UiBuilder, vec2,
};
use std::cmp::Reverse;
use std::path::PathBuf;
use std::process::Child;

const WHITE: Color32 = Color32::from_gray(246);
const MUTED: Color32 = Color32::from_gray(165);
const LINE: Color32 = Color32::from_gray(47);
const BASE: Color32 = Color32::from_gray(11);
const CARD: Color32 = Color32::from_gray(22);

#[derive(Clone, Copy, PartialEq, Eq)]
enum Page {
    Home,
    Library,
    Downloads,
    Performance,
    Ram,
    Monitor,
    Profiles,
    Settings,
}

impl Page {
    const ALL: [Self; 8] = [
        Self::Home,
        Self::Library,
        Self::Downloads,
        Self::Performance,
        Self::Ram,
        Self::Monitor,
        Self::Profiles,
        Self::Settings,
    ];

    fn title(self) -> &'static str {
        match self {
            Self::Home => "Home",
            Self::Library => "My Library",
            Self::Downloads => "Downloads",
            Self::Performance => "Performance",
            Self::Ram => "RAM Manager",
            Self::Monitor => "System Monitor",
            Self::Profiles => "Game Profiles",
            Self::Settings => "Settings",
        }
    }

    fn glyph(self) -> &'static str {
        match self {
            Self::Home => "⌂",
            Self::Library => "▦",
            Self::Downloads => "↓",
            Self::Performance => "◇",
            Self::Ram => "▤",
            Self::Monitor => "▣",
            Self::Profiles => "◉",
            Self::Settings => "⚙",
        }
    }
}

#[derive(Default)]
struct AddGame {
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
    artwork: Artwork,
    monitor: Monitor,
    library: Result<Library, String>,
    preferences: Preferences,
    page: Page,
    search: String,
    platform: Option<Platform>,
    favorites_only: bool,
    sort_by_title: bool,
    adding: Option<AddGame>,
    removing: Option<Game>,
    status: Option<(String, std::time::Instant)>,
    children: Vec<Child>,
}

impl Umbra {
    pub fn new(ctx: &egui::Context, directory: PathBuf) -> Self {
        configure_fonts(ctx);
        let mut visuals = egui::Visuals::dark();
        visuals.panel_fill = BASE;
        visuals.window_fill = CARD;
        visuals.extreme_bg_color = Color32::from_gray(18);
        visuals.override_text_color = Some(WHITE);
        visuals.selection.bg_fill = Color32::from_gray(44);
        visuals.selection.stroke = Stroke::new(1.0_f32, Color32::from_gray(100));
        visuals.widgets.inactive.weak_bg_fill = Color32::from_gray(25);
        visuals.widgets.hovered.weak_bg_fill = Color32::from_gray(44);
        visuals.widgets.active.weak_bg_fill = Color32::from_gray(53);
        ctx.set_visuals(visuals);
        ctx.style_mut(|style| {
            style
                .text_styles
                .insert(egui::TextStyle::Body, FontId::proportional(14.0));
            style.spacing.interact_size.y = 32.0;
            style.spacing.button_padding = vec2(12.0, 7.0);
        });
        let library = Library::open(directory).map_err(|error| error.to_string());
        let mut preferences = Preferences::default();
        let mut status = None;
        if let Ok(library) = &library {
            match library.preferences() {
                Ok(saved) => preferences = saved,
                Err(error) => {
                    status = Some((
                        format!("Could not read appearance settings. {error}"),
                        std::time::Instant::now(),
                    ))
                }
            }
        }
        Self {
            artwork: Artwork::new(ctx),
            monitor: Monitor::new(),
            library,
            preferences,
            status,
            page: Page::Home,
            search: String::new(),
            platform: None,
            favorites_only: false,
            sort_by_title: false,
            adding: None,
            removing: None,
            children: Vec::new(),
        }
    }

    fn sidebar(&mut self, ctx: &egui::Context) {
        let narrow = ctx.content_rect().width() < 990.0;
        let width = if narrow { 70.0 } else { 226.0 };
        SidePanel::left("navigation")
            .exact_width(width)
            .resizable(false)
            .frame(
                Frame::new()
                    .fill(Color32::from_gray(14))
                    .inner_margin(Margin::symmetric(16, 21))
                    .stroke(Stroke::new(1.0_f32, LINE)),
            )
            .show(ctx, |ui| {
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    ui.image((self.artwork.mark.id(), vec2(34.0, 34.0)));
                    if !narrow {
                        ui.label(display("umbra.", 36.0, WHITE));
                    }
                });
                ui.add_space(37.0);
                if !narrow {
                    ui.label(
                        RichText::new("YOUR SPACE")
                            .monospace()
                            .size(11.0)
                            .color(MUTED),
                    );
                    ui.add_space(7.0);
                }
                for page in Page::ALL {
                    let selected = page == self.page;
                    let label = if narrow {
                        page.glyph().to_owned()
                    } else {
                        format!("{}   {}", page.glyph(), page.title())
                    };
                    let button =
                        Button::new(text(label, 14.0, if selected { WHITE } else { MUTED }))
                            .corner_radius(7)
                            .frame_when_inactive(selected)
                            .selected(selected);
                    let button = if narrow {
                        button
                    } else {
                        button.right_text("")
                    };
                    let response = ui
                        .add_sized([ui.available_width(), 38.0], button)
                        .on_hover_text(page.title());
                    if response.clicked() {
                        self.page = page;
                    }
                }
                ui.with_layout(Layout::bottom_up(Align::Min), |ui| {
                    if !narrow {
                        ui.label(text("●   Local library", 12.0, MUTED));
                    }
                });
            });
    }

    fn topbar(&mut self, ctx: &egui::Context) {
        let search_id = Id::new("global-search");
        if self.adding.is_none()
            && self.removing.is_none()
            && !ctx.wants_keyboard_input()
            && ctx.input_mut(|input| input.consume_key(egui::Modifiers::NONE, egui::Key::Slash))
        {
            ctx.memory_mut(|memory| memory.request_focus(search_id));
        }
        TopBottomPanel::top("topbar")
            .exact_height(64.0)
            .frame(bar(11))
            .show(ctx, |ui| {
                ui.horizontal_centered(|ui| {
                    ui.label(text("Your space  /", 13.0, MUTED));
                    ui.label(
                        text(
                            if self.page == Page::Home {
                                "Overview"
                            } else {
                                self.page.title()
                            },
                            13.0,
                            WHITE,
                        )
                        .strong(),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui
                            .add_sized(
                                [260.0, 34.0],
                                TextEdit::singleline(&mut self.search)
                                    .id(search_id)
                                    .hint_text("Search your library   /"),
                            )
                            .on_hover_text("Search by game name or platform")
                            .changed()
                        {
                            self.page = Page::Library;
                        }
                    });
                });
            });
        TopBottomPanel::bottom("footer")
            .exact_height(40.0)
            .frame(bar(7))
            .show(ctx, |ui| {
                ui.horizontal_centered(|ui| {
                    if let Some((message, _)) = &self.status {
                        ui.add(Label::new(text(message, 13.0, WHITE)).truncate());
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.label(
                            RichText::new(concat!("UMBRA  /  ", env!("CARGO_PKG_VERSION")))
                                .monospace()
                                .size(11.0)
                                .color(MUTED),
                        );
                    });
                });
            });
    }

    fn home(&mut self, ui: &mut Ui) {
        let (rect, _) =
            ui.allocate_exact_size(vec2(ui.available_width(), 372.0), egui::Sense::hover());
        if self.preferences.background_effects {
            artwork::paint(ui.painter(), &self.artwork.hero, rect, 16);
        } else {
            ui.painter().rect_filled(rect, 16, Color32::from_gray(18));
        }
        ui.painter().rect_stroke(
            rect,
            16,
            Stroke::new(1.0_f32, Color32::from_gray(56)),
            egui::StrokeKind::Inside,
        );
        let inner = rect.shrink2(vec2(42.0, 38.0));
        let mut hero = ui.new_child(
            UiBuilder::new()
                .max_rect(inner)
                .layout(Layout::top_down(Align::Min)),
        );
        hero.label(
            RichText::new("●  WELCOME TO UMBRA")
                .monospace()
                .size(12.0)
                .color(MUTED),
        );
        hero.add_space(10.0);
        let title_size = if rect.width() > 900.0 { 65.0 } else { 53.0 };
        hero.label(display("Your games.", title_size, WHITE));
        hero.label(display("Your space.", title_size, Color32::from_gray(182)));
        hero.add_space(7.0);
        hero.label(text(
            "Bring your PC games together in one library.\nPick up wherever you left off.",
            15.0,
            Color32::from_gray(204),
        ));
        hero.add_space(17.0);
        let last_played = self
            .games()
            .iter()
            .filter(|game| game.last_played.is_some())
            .max_by_key(|game| game.last_played)
            .cloned();
        hero.horizontal(|ui| {
            if let Some(game) = last_played {
                if ui
                    .add(primary("▶  Play again"))
                    .on_hover_text(&game.title)
                    .clicked()
                {
                    self.handle_game(GameAction::Play, &game);
                }
            } else {
                self.add_button(ui);
            }
            if ui.add(secondary("Open library")).clicked() {
                self.page = Page::Library;
            }
        });
        ui.add_space(21.0);
        let mut recent = self.games().to_vec();
        recent.sort_by_key(|game| Reverse(game.last_played.unwrap_or(game.added_at)));
        recent.truncate(3);
        let wide = ui.available_width() >= 900.0;
        if wide {
            let width = ui.available_width();
            ui.horizontal_top(|ui| {
                ui.allocate_ui_with_layout(
                    vec2(width * 0.70 - 12.0, 1.0),
                    Layout::top_down(Align::Min),
                    |ui| {
                        self.recent(ui, &recent);
                    },
                );
                ui.add_space(9.0);
                ui.allocate_ui_with_layout(
                    vec2(width * 0.30 - 9.0, 1.0),
                    Layout::top_down(Align::Min),
                    |ui| self.quick_access(ui),
                );
            });
        } else {
            self.recent(ui, &recent);
            ui.add_space(15.0);
            self.quick_access(ui);
        }
    }

    fn recent(&mut self, ui: &mut Ui, recent: &[Game]) {
        ui.horizontal(|ui| {
            ui.label(
                text(
                    if recent.is_empty() {
                        "My library"
                    } else {
                        "Recent games"
                    },
                    23.0,
                    WHITE,
                )
                .strong(),
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui.add(secondary("View library  →")).clicked() {
                    self.page = Page::Library;
                }
            });
        });
        ui.add_space(8.0);
        self.game_grid(ui, recent, false, false);
    }

    fn quick_access(&mut self, ui: &mut Ui) {
        ui.label(text("Quick access", 23.0, WHITE).strong());
        ui.add_space(9.0);
        panel().show(ui, |ui| {
            if ui
                .add_sized([ui.available_width(), 33.0], secondary("System monitor  →"))
                .clicked()
            {
                self.page = Page::Monitor;
            }
            if ui
                .add_sized(
                    [ui.available_width(), 33.0],
                    secondary("Appearance settings  →"),
                )
                .clicked()
            {
                self.page = Page::Settings;
            }
        });
    }

    fn library_page(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.label(text("My Library", 47.0, WHITE).strong());
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                self.add_button(ui)
            });
        });
        ui.label(text(
            "Find and organize the games you’ve added.",
            15.0,
            MUTED,
        ));
        ui.add_space(19.0);
        ui.horizontal_wrapped(|ui| {
            ComboBox::from_id_salt("platform-filter")
                .selected_text(self.platform.map_or("All platforms", Platform::label))
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut self.platform, None, "All platforms");
                    for platform in Platform::ALL {
                        ui.selectable_value(&mut self.platform, Some(platform), platform.label());
                    }
                });
            ComboBox::from_id_salt("sort-games")
                .selected_text(if self.sort_by_title {
                    "Title A–Z"
                } else {
                    "Most recent"
                })
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut self.sort_by_title, false, "Most recent");
                    ui.selectable_value(&mut self.sort_by_title, true, "Title A–Z");
                });
            ui.toggle_value(&mut self.favorites_only, "★  Favorites");
        });
        ui.add_space(12.0);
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
        self.game_grid(
            ui,
            &games,
            !query.is_empty() || self.platform.is_some() || self.favorites_only,
            true,
        );
    }

    fn game_grid(&mut self, ui: &mut Ui, games: &[Game], filtered: bool, removable: bool) {
        if let Err(error) = &self.library {
            empty(ui, "Library unavailable", error);
        } else if games.is_empty() && filtered {
            empty(
                ui,
                "No matching games",
                "Try a different search or clear your filters.",
            );
        } else if games.is_empty() {
            panel().show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.label(text("Your library is empty", 16.0, WHITE).strong());
                        ui.label(text(
                            "Add a game to start building your collection.",
                            13.0,
                            MUTED,
                        ));
                    });
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        self.add_button(ui)
                    });
                });
            });
        } else {
            let columns = ((ui.available_width() + 12.0) / 205.0)
                .floor()
                .clamp(1.0, 5.0) as usize;
            let gap = ui.spacing().item_spacing.x;
            let width =
                ((ui.available_width() - gap * (columns - 1) as f32) / columns as f32).floor();
            for row in games.chunks(columns) {
                ui.horizontal_top(|ui| {
                    for game in row {
                        ui.push_id(&game.id, |ui| {
                            ui.allocate_ui_with_layout(
                                vec2(width, 1.0),
                                Layout::top_down(Align::Min),
                                |ui| {
                                    if let Some(action) =
                                        game_card(ui, game, &self.artwork, removable)
                                    {
                                        self.handle_game(action, game);
                                    }
                                },
                            );
                        });
                    }
                });
                ui.add_space(7.0);
            }
        }
    }

    fn system_page(&mut self, ui: &mut Ui, ram_only: bool) {
        if ram_only {
            heading(
                ui,
                Page::Ram.title(),
                "See how much physical memory is in use and available.",
            );
        } else {
            heading(
                ui,
                Page::Monitor.title(),
                "View live CPU usage, memory, and system uptime.",
            );
        }
        let (sample, refresh_in) = self.monitor.sample();
        ui.ctx().request_repaint_after(refresh_in);
        let used = sample.memory_total.saturating_sub(sample.memory_available);
        let percent = if sample.memory_total > 0 {
            used as f32 / sample.memory_total as f32
        } else {
            0.0
        };
        ui.columns(if ram_only { 2 } else { 3 }, |columns| {
            let index = usize::from(!ram_only);
            if !ram_only {
                metric(
                    &mut columns[0],
                    "CPU usage",
                    &format!("{:.0}%", sample.cpu_percent),
                    sample.cpu_name,
                    None,
                );
            }
            metric(
                &mut columns[index],
                "Memory in use",
                &gib(used),
                &format!("of {} total", gib(sample.memory_total)),
                Some(percent),
            );
            if ram_only {
                metric(
                    &mut columns[1],
                    "Available memory",
                    &gib(sample.memory_available),
                    "Physical RAM",
                    None,
                );
            } else {
                metric(
                    &mut columns[2],
                    "Uptime",
                    &format!("{}h {}m", sample.uptime / 3600, sample.uptime / 60 % 60),
                    "Since system startup",
                    None,
                );
            }
        });
    }

    fn settings(&mut self, ui: &mut Ui) {
        heading(ui, "Settings", "Customize how Umbra looks on this device.");
        panel().show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.label(text("Background effects", 18.0, WHITE).strong());
                    ui.label(text("Show the soft grayscale waves.", 13.0, MUTED));
                });
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let mut next = self.preferences;
                    if ui
                        .checkbox(&mut next.background_effects, "Show waves")
                        .changed()
                    {
                        let result =
                            self.library
                                .as_ref()
                                .map_err(String::clone)
                                .and_then(|library| {
                                    library
                                        .save_preferences(next)
                                        .map_err(|error| error.to_string())
                                });
                        match result {
                            Ok(()) => self.preferences = next,
                            Err(error) => {
                                self.notify(format!("Could not save appearance settings. {error}"))
                            }
                        }
                    }
                });
            });
        });
    }

    fn add_button(&mut self, ui: &mut Ui) {
        if ui
            .add_enabled(self.library.is_ok(), primary("+  Add game"))
            .clicked()
        {
            self.adding = Some(AddGame {
                needs_focus: true,
                ..Default::default()
            });
        }
    }

    fn dialogs(&mut self, ctx: &egui::Context, frame: &eframe::Frame) {
        if let Some(mut form) = self.adding.take() {
            let mut close = false;
            let mut submit = false;
            let modal = egui::Modal::new(Id::new("add-game-dialog")).show(ctx, |ui| {
                ui.set_min_width(360.0);
                ui.heading("Add a game");
                ui.add_space(12.0);
                ui.label("Game name");
                let name = ui.add(
                    TextEdit::singleline(&mut form.title)
                        .char_limit(100)
                        .desired_width(344.0)
                        .hint_text("Enter a title"),
                );
                if form.needs_focus {
                    name.request_focus();
                    form.needs_focus = false;
                }
                ui.add_space(6.0);
                ui.label("Platform");
                ComboBox::from_id_salt("add-platform")
                    .selected_text(form.platform.label())
                    .show_ui(ui, |ui| {
                        for platform in Platform::ALL {
                            ui.selectable_value(&mut form.platform, platform, platform.label());
                        }
                    });
                ui.add_space(6.0);
                ui.label("Game executable");
                let name = form
                    .executable
                    .as_deref()
                    .and_then(|path| path.file_name())
                    .map(|file| file.to_string_lossy());
                if ui
                    .add(secondary(
                        name.as_deref().unwrap_or("Choose a Windows .exe file…"),
                    ))
                    .clicked()
                    && let Some(path) = rfd::FileDialog::new()
                        .set_parent(frame)
                        .set_title("Add a game to Umbra")
                        .add_filter("Windows executables", &["exe"])
                        .pick_file()
                {
                    form.executable = Some(path);
                    form.error = None;
                }
                ui.add_space(6.0);
                ui.label("Cover style");
                ComboBox::from_id_salt("add-cover")
                    .selected_text(form.cover.label())
                    .show_ui(ui, |ui| {
                        for cover in Cover::ALL {
                            ui.selectable_value(&mut form.cover, cover, cover.label());
                        }
                    });
                if let Some(error) = &form.error {
                    ui.label(text(error, 13.0, WHITE));
                }
                ui.add_space(13.0);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    submit = ui.add(primary("Add to library")).clicked();
                    close = ui.add(secondary("Cancel")).clicked();
                });
            });
            if submit {
                let result =
                    self.library
                        .as_mut()
                        .map_err(|error| error.to_owned())
                        .and_then(|library| {
                            let executable = form.executable.clone().ok_or_else(|| {
                                "Choose your game’s executable first.".to_string()
                            })?;
                            library
                                .add(&form.title, form.platform, form.cover, executable)
                                .map_err(|error| error.to_string())
                        });
                match result {
                    Ok(()) => {
                        self.page = Page::Library;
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
            let modal = egui::Modal::new(Id::new("remove-game-dialog")).show(ctx, |ui| {
                ui.set_min_width(290.0);
                ui.heading("Remove game?");
                ui.label(format!("Remove {} from your Umbra library?", game.title));
                ui.add_space(12.0);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    confirm = ui.add(primary("Remove")).clicked();
                    cancel = ui.add(secondary("Cancel")).clicked();
                });
            });
            if confirm {
                if let Ok(library) = &mut self.library {
                    match library.remove(&game.id) {
                        Ok(()) => self.notify("Game removed from your library.".into()),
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

    fn notify(&mut self, message: String) {
        self.status = Some((message, std::time::Instant::now()));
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
                    self.children.push(child);
                    match library.record_launch(&game.id) {
                        Ok(()) => self.notify(format!("Launched {}.", game.title)),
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
    fn update(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
        self.children
            .retain_mut(|child| matches!(child.try_wait(), Ok(None)));
        if !self.children.is_empty() {
            ctx.request_repaint_after(std::time::Duration::from_secs(2));
        }
        if let Some((_, start)) = &self.status {
            let remaining = std::time::Duration::from_secs(5).saturating_sub(start.elapsed());
            if remaining.is_zero() {
                self.status = None;
            } else {
                ctx.request_repaint_after(remaining);
            }
        }
        self.sidebar(ctx);
        self.topbar(ctx);
        CentralPanel::default().frame(Frame::new().fill(BASE)).show(ctx, |ui| {
            if self.preferences.background_effects { artwork::paint(ui.painter(), &self.artwork.ambient, ui.max_rect(), 0); }
            ScrollArea::vertical().id_salt(self.page.title()).auto_shrink([false; 2]).show(ui, |ui| {
                Frame::new().inner_margin(Margin::symmetric(34, 25)).show(ui, |ui| {
                    ui.set_min_width(ui.available_width());
                    match self.page {
                        Page::Home => self.home(ui),
                        Page::Library => self.library_page(ui),
                        Page::Downloads => {
                            heading(ui, "Downloads", "Manage game downloads in their original launchers for now.");
                            empty(ui, "No download manager yet", "Game downloads and queues are planned for a later version.");
                        }
                        Page::Performance => {
                            heading(ui, "Performance", "Check live hardware usage while optimization tools are in development.");
                            if ui.add(secondary("Open system monitor  →")).clicked() { self.page = Page::Monitor; }
                        }
                        Page::Ram => self.system_page(ui, true),
                        Page::Monitor => self.system_page(ui, false),
                        Page::Profiles => {
                            heading(ui, "Game Profiles", "Per-game launch options and notes are planned for a later version.");
                            let games = self.games().to_vec();
                            self.game_grid(ui, &games, false, false);
                        }
                        Page::Settings => self.settings(ui),
                    }
                });
            });
        });
        self.dialogs(ctx, frame);
    }
}

fn text(label: impl Into<String>, size: f32, color: Color32) -> RichText {
    RichText::new(label).size(size).color(color)
}

fn display(label: impl Into<String>, size: f32, color: Color32) -> RichText {
    text(label, size, color).family(egui::FontFamily::Name("Display".into()))
}

fn configure_fonts(ctx: &egui::Context) {
    use egui::{FontData, FontDefinitions, FontFamily};
    let mut fonts = FontDefinitions::default();
    let mut proportional = fonts.families[&FontFamily::Proportional].clone();
    let mut display = proportional.clone();
    if let Some(windows) = std::env::var_os("SystemRoot") {
        let directory = PathBuf::from(windows).join("Fonts");
        if let Ok(data) = std::fs::read(directory.join("segoeui.ttf")) {
            fonts
                .font_data
                .insert("Segoe UI".into(), FontData::from_owned(data).into());
            proportional.insert(0, "Segoe UI".into());
        }
        if let Ok(data) = std::fs::read(directory.join("seguisym.ttf")) {
            fonts
                .font_data
                .insert("Segoe UI Symbol".into(), FontData::from_owned(data).into());
            proportional.push("Segoe UI Symbol".into());
            display.push("Segoe UI Symbol".into());
        }
        if let Ok(data) = std::fs::read(directory.join("segoeuib.ttf")) {
            fonts
                .font_data
                .insert("Segoe UI Bold".into(), FontData::from_owned(data).into());
            display.insert(0, "Segoe UI Bold".into());
        }
    }
    fonts
        .families
        .insert(FontFamily::Proportional, proportional);
    fonts
        .families
        .insert(FontFamily::Name("Display".into()), display);
    ctx.set_fonts(fonts);
}

fn primary(label: impl Into<String>) -> Button<'static> {
    Button::new(display(label, 14.0, BASE))
        .fill(WHITE)
        .corner_radius(7)
}

fn secondary(label: impl Into<String>) -> Button<'static> {
    Button::new(text(label, 14.0, WHITE)).corner_radius(7)
}

fn bar(vertical: i8) -> Frame {
    Frame::new()
        .fill(Color32::from_gray(15))
        .stroke(Stroke::new(1.0_f32, LINE))
        .inner_margin(Margin::symmetric(33, vertical))
}

fn panel() -> Frame {
    Frame::new()
        .fill(CARD)
        .stroke(Stroke::new(1.0_f32, LINE))
        .corner_radius(11)
        .inner_margin(Margin::same(15))
}

fn heading(ui: &mut Ui, title: &str, description: &str) {
    ui.label(display(title, 47.0, WHITE));
    ui.label(text(description, 15.0, MUTED));
    ui.add_space(18.0);
}

fn empty(ui: &mut Ui, title: &str, description: &str) {
    panel().show(ui, |ui| {
        ui.set_min_width(ui.available_width());
        ui.label(text(title, 17.0, WHITE).strong());
        ui.label(text(description, 14.0, MUTED));
    });
}

fn metric(ui: &mut Ui, label: &str, value: &str, detail: &str, progress: Option<f32>) {
    panel().show(ui, |ui| {
        ui.set_min_width(ui.available_width());
        ui.set_min_height(126.0);
        ui.label(text(label, 16.0, MUTED));
        ui.label(display(value, 39.0, WHITE));
        ui.label(text(detail, 13.0, MUTED));
        if let Some(progress) = progress {
            ui.add(
                egui::ProgressBar::new(progress)
                    .fill(Color32::from_gray(185))
                    .desired_height(6.0),
            );
        }
    });
}

fn gib(bytes: u64) -> String {
    format!("{:.1} GiB", bytes as f64 / 1024.0_f64.powi(3))
}

fn game_card(ui: &mut Ui, game: &Game, art: &Artwork, removable: bool) -> Option<GameAction> {
    let mut action = None;
    panel().inner_margin(Margin::same(9)).show(ui, |ui| {
        ui.set_min_width(ui.available_width());
        let (rect, _) =
            ui.allocate_exact_size(vec2(ui.available_width(), 103.0), egui::Sense::hover());
        artwork::paint(ui.painter(), art.cover(game.art), rect, 7);
        ui.add_space(4.0);
        ui.add(Label::new(text(&game.title, 16.0, WHITE).strong()).truncate())
            .on_hover_text(&game.title);
        ui.label(text(game.platform.label(), 13.0, MUTED));
        ui.add_space(4.0);
        ui.horizontal_wrapped(|ui| {
            if ui.add(primary("▶ Play")).clicked() {
                action = Some(GameAction::Play);
            }
            if ui
                .add(secondary(if game.favorite { "★" } else { "☆" }).selected(game.favorite))
                .on_hover_text("Toggle favorite")
                .clicked()
            {
                action = Some(GameAction::Favorite);
            }
            if removable && ui.add(secondary("Remove")).clicked() {
                action = Some(GameAction::Remove);
            }
        });
    });
    action
}
