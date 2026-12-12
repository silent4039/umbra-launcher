//! The Library page: tabs, search, view and sort controls, and a wall of cover tiles.
//! A child module of `app` so it can use its helpers.

use super::{GameAction, Umbra, empty_state, text, time_ago, truncated};
use crate::artwork;
use crate::library::{Game, Platform};
use crate::theme::Palette;
use crate::widgets::{self, Icon, Kind, Size, display, regular, semibold};
use eframe::egui::{
    self, Align, Align2, Color32, CursorIcon, Id, Layout, Mesh, Rect, Sense, Stroke, StrokeKind,
    TextEdit, Ui, pos2, vec2,
};
use std::cmp::Reverse;

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum Tab {
    #[default]
    Games,
    Favourites,
    Recent,
}

impl Tab {
    const ALL: [Self; 3] = [Self::Games, Self::Favourites, Self::Recent];

    fn label(self) -> &'static str {
        match self {
            Self::Games => "Games",
            Self::Favourites => "Favourites",
            Self::Recent => "Recently played",
        }
    }
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum Sort {
    #[default]
    Recent,
    Name,
    Store,
}

#[derive(Default)]
pub(crate) struct View {
    pub(crate) tab: Tab,
    pub(crate) list: bool,
    pub(crate) sort: Sort,
}

const TILE_MIN: f32 = 172.0;
const GAP: f32 = 16.0;
const RADIUS: u8 = 14;

impl Umbra {
    pub(super) fn library_page(&mut self, ui: &mut Ui, p: &Palette) {
        if let Some(id) = self.selected_game.as_deref() {
            if let Some(game) = self.games().iter().find(|game| game.id == id).cloned() {
                self.game_profile(ui, p, &game);
                return;
            }
            self.selected_game = None;
        }
        ui.add_space(4.0);
        self.library_header(ui, p);
        ui.add_space(20.0);
        let games = self.visible_games();
        if games.is_empty() {
            self.library_empty(ui, p);
            return;
        }
        let mut actions = Vec::new();
        if self.library_view.list {
            for game in &games {
                ui.push_id(&game.id, |ui| {
                    if let Some(action) = self.list_row(ui, p, game) {
                        actions.push((action, game.clone()));
                    }
                });
                ui.add_space(8.0);
            }
        } else {
            let available = ui.available_width();
            let columns = ((available + GAP) / (TILE_MIN + GAP)).floor().max(1.0) as usize;
            let width = ((available - GAP * (columns - 1) as f32) / columns as f32).floor();
            for row in games.chunks(columns) {
                ui.horizontal_top(|ui| {
                    ui.spacing_mut().item_spacing.x = GAP;
                    for game in row {
                        ui.push_id(&game.id, |ui| {
                            if let Some(action) = self.tile(ui, p, game, width) {
                                actions.push((action, game.clone()));
                            }
                        });
                    }
                });
                ui.add_space(GAP);
            }
        }
        for (action, game) in actions {
            self.apply_tile_action(action, &game);
        }
    }

    pub(super) fn apply_tile_action(&mut self, action: Action, game: &Game) {
        match action {
            Action::Open => self.open_game_profile(game),
            Action::Play => self.handle_game(GameAction::Play, game),
            Action::Favourite => self.handle_game(GameAction::Favorite, game),
            Action::Remove => self.handle_game(GameAction::Remove, game),
        }
    }

    fn visible_games(&self) -> Vec<Game> {
        let query = self.search.trim().to_lowercase();
        let tab = self.library_view.tab;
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
                    && match tab {
                        Tab::Games => true,
                        Tab::Favourites => game.favorite,
                        Tab::Recent => game.last_played.is_some(),
                    }
            })
            .cloned()
            .collect();
        match self.library_view.sort {
            _ if tab == Tab::Recent => {
                games.sort_by_key(|game| Reverse(game.last_played));
            }
            Sort::Recent => {
                games.sort_by_key(|game| Reverse(game.last_played.unwrap_or(game.added_at)));
            }
            Sort::Name => games.sort_by_cached_key(|game| game.title.to_lowercase()),
            Sort::Store => games.sort_by_cached_key(|game| {
                (
                    game.platform.label().to_lowercase(),
                    game.title.to_lowercase(),
                )
            }),
        }
        games
    }

    fn library_header(&mut self, ui: &mut Ui, p: &Palette) {
        let narrow = ui.available_width() < 900.0;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 26.0;
            for tab in Tab::ALL {
                if tab_button(ui, p, tab.label(), self.library_view.tab == tab).clicked() {
                    self.library_view.tab = tab;
                }
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 10.0;
                self.filter_button(ui, p, narrow);
                let mut list = self.library_view.list;
                view_toggle(ui, p, &mut list);
                self.library_view.list = list;
                let (line, _) = ui.allocate_exact_size(vec2(1.0, 28.0), Sense::hover());
                ui.painter().line_segment(
                    [line.center_top(), line.center_bottom()],
                    Stroke::new(1.0_f32, p.line),
                );
                let width = if narrow { 190.0 } else { 300.0 };
                search_field(ui, p, &mut self.search, width);
            });
        });
        let shown = self.visible_games().len();
        let total = self.games().len();
        ui.add_space(10.0);
        let mut line = format!(
            "{shown} of {total} game{}",
            if total == 1 { "" } else { "s" }
        );
        if let Some(platform) = self.platform {
            line.push_str(&format!("  ·  {}", platform.label()));
        }
        if self.scanner.busy() {
            line.push_str("  ·  Looking for new games");
        }
        ui.label(text(line, 13.0, p.muted));
    }

    fn filter_button(&mut self, ui: &mut Ui, p: &Palette, narrow: bool) {
        let active = self.platform.is_some() || self.library_view.sort != Sort::Recent;
        let response = widgets::pill(
            ui,
            p,
            if narrow { "" } else { "Filter and sort" },
            Some(Icon::Filter),
            if active { Kind::Soft } else { Kind::Ghost },
            Size::Normal,
            None,
        )
        .on_hover_text("Filter by store and change the order");
        let owned: Vec<Platform> = Platform::ALL
            .into_iter()
            .filter(|platform| self.games().iter().any(|game| game.platform == *platform))
            .collect();
        let mut scan = false;
        egui::Popup::menu(&response)
            .frame(popup_frame())
            .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
            .width(300.0)
            .show(|ui| {
                ui.set_width(300.0);
                ui.add_space(4.0);
                ui.label(text("SORT BY", 11.0, p.faint));
                ui.add_space(6.0);
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
                    for (sort, label) in [
                        (Sort::Recent, "Recently played"),
                        (Sort::Name, "Name"),
                        (Sort::Store, "Store"),
                    ] {
                        if widgets::chip(ui, p, label, None, self.library_view.sort == sort)
                            .clicked()
                        {
                            self.library_view.sort = sort;
                        }
                    }
                });
                ui.add_space(14.0);
                ui.label(text("STORE", 11.0, p.faint));
                ui.add_space(6.0);
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
                    if widgets::chip(ui, p, "All stores", None, self.platform.is_none()).clicked() {
                        self.platform = None;
                    }
                    for platform in owned {
                        let selected = self.platform == Some(platform);
                        if widgets::chip(ui, p, platform.label(), None, selected).clicked() {
                            self.platform = if selected { None } else { Some(platform) };
                        }
                    }
                });
                ui.add_space(14.0);
                ui.horizontal(|ui| {
                    let busy = self.scanner.busy();
                    scan = ui
                        .add_enabled_ui(!busy, |ui| {
                            widgets::pill(
                                ui,
                                p,
                                if busy {
                                    "Looking for games"
                                } else {
                                    "Find games"
                                },
                                Some(Icon::Refresh),
                                Kind::Ghost,
                                Size::Small,
                                None,
                            )
                        })
                        .inner
                        .clicked();
                });
                ui.add_space(4.0);
            });
        if scan {
            self.start_scan(true);
        }
    }

    fn library_empty(&mut self, ui: &mut Ui, p: &Palette) {
        if let Err(error) = &self.library {
            let error = error.clone();
            empty_state(ui, p, "Library unavailable", &error, None);
        } else if !self.games().is_empty() {
            let (title, body) = match self.library_view.tab {
                Tab::Favourites if self.search.trim().is_empty() && self.platform.is_none() => (
                    "No favourites yet",
                    "Hover a game and press the star to keep it here.",
                ),
                Tab::Recent if self.search.trim().is_empty() && self.platform.is_none() => (
                    "Nothing played yet",
                    "Games you start from Umbra show up here.",
                ),
                _ => (
                    "No matching games",
                    "Try a different search or clear your filters.",
                ),
            };
            if empty_state(ui, p, title, body, Some("Clear filters")) {
                self.search.clear();
                self.platform = None;
                self.library_view.tab = Tab::Games;
            }
        } else if self.scanner.busy() {
            empty_state(
                ui,
                p,
                "Looking for your games",
                "Checking Steam, Epic Games, Xbox and your other stores.",
                None,
            );
        } else if empty_state(
            ui,
            p,
            "Your library is empty",
            "Umbra found no installed games. Add one yourself, or add a game folder in Settings.",
            Some("Add your first game"),
        ) {
            self.open_add_dialog();
        }
    }

    /// One cover tile. Hovering shows favourite, more and Play.
    pub(super) fn tile(
        &mut self,
        ui: &mut Ui,
        p: &Palette,
        game: &Game,
        width: f32,
    ) -> Option<Action> {
        let height = (width * 1.5).round();
        let (rect, response) = ui.allocate_exact_size(vec2(width, height), Sense::click());
        response.widget_info(|| {
            egui::WidgetInfo::labeled(
                egui::WidgetType::Button,
                true,
                format!("{} · {}", game.title, game.platform.label()),
            )
        });
        let menu_id = ui.id().with("menu");
        let menu_open = egui::Popup::is_id_open(ui.ctx(), menu_id);
        let hovered = ui.rect_contains_pointer(rect) || response.has_focus() || menu_open;
        let hover = ui
            .ctx()
            .animate_bool_with_time(response.id.with("hover"), hovered, 0.14);
        // Lift slightly on hover.
        let rect = rect.translate(vec2(0.0, -3.0 * hover));
        let download = self.preferences.cover_art;
        let cover = self.covers.get(ui.ctx(), game, download);
        let painter = ui.painter();
        // A soft shadow so lifted tiles float over the glass.
        if hover > 0.0 {
            painter.rect_filled(
                rect.translate(vec2(0.0, 8.0)).expand(2.0),
                RADIUS + 4,
                Color32::from_black_alpha((70.0 * hover) as u8),
            );
        }
        let mut show_title = true;
        match cover {
            Some(cover) if cover.is_tall() => {
                artwork::paint_fill(painter, &cover.texture, rect, RADIUS);
                show_title = false;
            }
            Some(cover) => {
                artwork::paint_fill(painter, self.artwork.cover(game.art), rect, RADIUS);
                painter.rect_filled(rect, RADIUS, Color32::from_black_alpha(110));
                // Wide or square art sits in the middle of the tile.
                let fit = (width - 28.0) / cover.aspect.max(0.1);
                let size = if fit > height * 0.55 {
                    vec2(height * 0.55 * cover.aspect, height * 0.55)
                } else {
                    vec2(width - 28.0, fit)
                };
                let art = Rect::from_center_size(rect.center() - vec2(0.0, height * 0.08), size);
                artwork::paint_fill(painter, &cover.texture, art, 8);
            }
            None => {
                artwork::paint_fill(painter, self.artwork.cover(game.art), rect, RADIUS);
            }
        }
        if show_title {
            shade(painter, rect, 0.45, 210);
            let galley = painter.layout(
                game.title.clone(),
                display(20.0),
                Color32::from_gray(245),
                width - 28.0,
            );
            let at = pos2(rect.left() + 14.0, rect.bottom() - 16.0 - galley.size().y);
            painter.galley(at, galley, Color32::from_gray(245));
        }
        if hover > 0.0 {
            shade(painter, rect, 0.55, (150.0 * hover) as u8);
        }
        if hover < 1.0 {
            store_badge(
                painter,
                rect.min + vec2(10.0, 10.0),
                game.platform,
                1.0 - hover,
            );
            if game.favorite {
                let star = Rect::from_center_size(
                    pos2(rect.right() - 22.0, rect.top() + 22.0),
                    vec2(16.0, 16.0),
                );
                widgets::paint_icon_weight(
                    painter,
                    star,
                    Icon::StarFilled,
                    p.accent.gamma_multiply(1.0 - hover),
                    true,
                );
            }
        }
        painter.rect_stroke(
            rect,
            RADIUS,
            Stroke::new(
                1.0_f32 + hover * 0.5,
                p.line.lerp_to_gamma(p.accent.gamma_multiply(0.85), hover),
            ),
            StrokeKind::Inside,
        );
        let mut action = response.clicked().then_some(Action::Open);
        if hover > 0.05 {
            let size = 34.0;
            let favourite_rect = Rect::from_min_size(rect.min + vec2(10.0, 10.0), vec2(size, size));
            let favourite = ui
                .interact(favourite_rect, ui.id().with("favourite"), Sense::click())
                .on_hover_text(if game.favorite {
                    "Remove from favourites"
                } else {
                    "Add to favourites"
                })
                .on_hover_cursor(CursorIcon::PointingHand);
            tile_button(
                ui,
                favourite_rect,
                &favourite,
                if game.favorite {
                    Icon::StarFilled
                } else {
                    Icon::Star
                },
                if game.favorite {
                    p.accent
                } else {
                    Color32::WHITE
                },
                hover,
            );
            if favourite.clicked() {
                action = Some(Action::Favourite);
            }
            let more_rect = Rect::from_min_size(
                pos2(rect.right() - 10.0 - size, rect.top() + 10.0),
                vec2(size, size),
            );
            let more = ui
                .interact(more_rect, ui.id().with("more"), Sense::click())
                .on_hover_text("More")
                .on_hover_cursor(CursorIcon::PointingHand);
            tile_button(ui, more_rect, &more, Icon::More, Color32::WHITE, hover);
            if let Some(chosen) = game_menu(&more, menu_id, p, game) {
                action = Some(chosen);
            }
            let play_rect = Rect::from_min_max(
                pos2(rect.left() + 12.0, rect.bottom() - 52.0),
                pos2(rect.right() - 12.0, rect.bottom() - 12.0),
            );
            let play = ui
                .interact(play_rect, ui.id().with("play"), Sense::click())
                .on_hover_cursor(CursorIcon::PointingHand);
            play_button(ui, p, play_rect, &play, hover);
            if play.clicked() {
                action = Some(Action::Play);
            }
        }
        response.on_hover_text_at_pointer(&game.title);
        action
    }

    fn list_row(&mut self, ui: &mut Ui, p: &Palette, game: &Game) -> Option<Action> {
        let width = ui.available_width();
        let (rect, response) = ui.allocate_exact_size(vec2(width, 76.0), Sense::click());
        let hovered = ui.rect_contains_pointer(rect);
        let hover = ui
            .ctx()
            .animate_bool_with_time(response.id.with("hover"), hovered, 0.12);
        let download = self.preferences.cover_art;
        let cover = self.covers.get(ui.ctx(), game, download);
        let painter = ui.painter();
        painter.rect_filled(rect, 16, p.glass.lerp_to_gamma(p.glass_strong, hover));
        painter.rect_stroke(
            rect,
            16,
            Stroke::new(
                1.0_f32,
                p.line.lerp_to_gamma(p.accent.gamma_multiply(0.6), hover),
            ),
            StrokeKind::Inside,
        );
        let thumb = Rect::from_min_size(rect.min + vec2(10.0, 8.0), vec2(40.0, 60.0));
        match cover {
            Some(cover) if cover.is_tall() => {
                artwork::paint_fill(painter, &cover.texture, thumb, 8);
            }
            _ => artwork::paint_fill(painter, self.artwork.cover(game.art), thumb, 8),
        }
        let title = truncated(ui, &game.title, semibold(15.5), p.text, width - 330.0);
        painter.galley(pos2(thumb.right() + 16.0, rect.top() + 18.0), title, p.text);
        let played = game.last_played.map_or_else(
            || "Not played yet".to_owned(),
            |time| format!("Played {}", time_ago(time)),
        );
        painter.text(
            pos2(thumb.right() + 16.0, rect.top() + 44.0),
            Align2::LEFT_TOP,
            format!("{}  ·  {played}", game.platform.label()),
            regular(12.5),
            p.muted,
        );
        let mut action = response.clicked().then_some(Action::Open);
        let play_rect = Rect::from_min_size(
            pos2(rect.right() - 120.0, rect.center().y - 19.0),
            vec2(104.0, 38.0),
        );
        let play = ui
            .interact(play_rect, ui.id().with("play"), Sense::click())
            .on_hover_cursor(CursorIcon::PointingHand);
        play_button(ui, p, play_rect, &play, 1.0);
        if play.clicked() {
            action = Some(Action::Play);
        }
        let more_rect = Rect::from_center_size(
            pos2(play_rect.left() - 28.0, rect.center().y),
            vec2(34.0, 34.0),
        );
        let more = ui
            .interact(more_rect, ui.id().with("more"), Sense::click())
            .on_hover_text("More")
            .on_hover_cursor(CursorIcon::PointingHand);
        tile_button(ui, more_rect, &more, Icon::More, p.text, 1.0);
        if let Some(chosen) = game_menu(&more, ui.id().with("menu"), p, game) {
            action = Some(chosen);
        }
        let star_rect = Rect::from_center_size(
            pos2(more_rect.left() - 26.0, rect.center().y),
            vec2(34.0, 34.0),
        );
        let star = ui
            .interact(star_rect, ui.id().with("favourite"), Sense::click())
            .on_hover_cursor(CursorIcon::PointingHand);
        tile_button(
            ui,
            star_rect,
            &star,
            if game.favorite {
                Icon::StarFilled
            } else {
                Icon::Star
            },
            if game.favorite { p.accent } else { p.text },
            1.0,
        );
        if star.clicked() {
            action = Some(Action::Favourite);
        }
        action
    }
}

#[derive(Clone, Copy)]
pub(super) enum Action {
    Open,
    Play,
    Favourite,
    Remove,
}

fn game_menu(button: &egui::Response, id: Id, p: &Palette, game: &Game) -> Option<Action> {
    let mut action = None;
    egui::Popup::menu(button).id(id).width(200.0).show(|ui| {
        ui.set_width(200.0);
        let mut item = |ui: &mut Ui, label: &str, chosen: Action| {
            if ui
                .add(egui::Button::new(text(label, 13.5, p.text)).frame(false))
                .clicked()
            {
                action = Some(chosen);
            }
        };
        item(ui, "Play", Action::Play);
        item(ui, "Game details", Action::Open);
        item(
            ui,
            if game.favorite {
                "Remove from favourites"
            } else {
                "Add to favourites"
            },
            Action::Favourite,
        );
        ui.separator();
        item(ui, "Remove from library", Action::Remove);
    });
    action
}

/// A text tab with an accent bar under the selected one.
fn tab_button(ui: &mut Ui, p: &Palette, label: &str, selected: bool) -> egui::Response {
    let galley =
        ui.painter()
            .layout_no_wrap(label.to_owned(), semibold(15.0), Color32::PLACEHOLDER);
    let (rect, response) = ui.allocate_exact_size(vec2(galley.size().x, 40.0), Sense::click());
    response.widget_info(|| {
        egui::WidgetInfo::selected(egui::WidgetType::SelectableLabel, true, selected, label)
    });
    let color = if selected {
        p.text
    } else if response.hovered() {
        p.text.gamma_multiply(0.85)
    } else {
        p.muted
    };
    ui.painter().galley(
        pos2(rect.left(), rect.center().y - galley.size().y / 2.0 - 2.0),
        galley,
        color,
    );
    let bar = ui.ctx().animate_bool_with_time(response.id, selected, 0.15);
    if bar > 0.0 {
        let width = rect.width() * bar;
        ui.painter().rect_filled(
            Rect::from_center_size(pos2(rect.center().x, rect.bottom() - 2.0), vec2(width, 3.0)),
            2,
            p.accent,
        );
    }
    response.on_hover_cursor(CursorIcon::PointingHand)
}

fn search_field(ui: &mut Ui, p: &Palette, search: &mut String, width: f32) {
    let id = Id::new("library-search");
    let focused = ui.ctx().memory(|memory| memory.has_focus(id));
    egui::Frame::new()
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
        .inner_margin(egui::Margin::symmetric(14, 0))
        .show(ui, |ui| {
            ui.set_width(width - 28.0);
            ui.set_height(40.0);
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                let (icon, _) = ui.allocate_exact_size(vec2(16.0, 16.0), Sense::hover());
                widgets::paint_icon(ui.painter(), icon, Icon::Search, p.muted);
                ui.add_space(2.0);
                ui.add(
                    TextEdit::singleline(search)
                        .id(id)
                        .frame(false)
                        .font(regular(14.0))
                        .hint_text(text("Search library", 14.0, p.faint))
                        .desired_width(ui.available_width()),
                );
            });
        });
}

/// Grid or list, as two icons in one pill.
fn view_toggle(ui: &mut Ui, p: &Palette, list: &mut bool) {
    let (rect, _) = ui.allocate_exact_size(vec2(84.0, 40.0), Sense::hover());
    ui.painter().rect(
        rect,
        99,
        p.glass,
        Stroke::new(1.0_f32, p.line),
        StrokeKind::Inside,
    );
    for (index, (is_list, icon, hint)) in
        [(false, Icon::Library, "Grid"), (true, Icon::List, "List")]
            .into_iter()
            .enumerate()
    {
        let half = Rect::from_min_size(
            rect.min + vec2(4.0 + index as f32 * 38.0, 4.0),
            vec2(38.0, 32.0),
        );
        let response = ui
            .interact(half, ui.id().with(("view", index)), Sense::click())
            .on_hover_text(hint)
            .on_hover_cursor(CursorIcon::PointingHand);
        let selected = *list == is_list;
        if selected {
            ui.painter()
                .rect_filled(half, 99, Color32::from_white_alpha(26));
        }
        widgets::paint_icon(
            ui.painter(),
            Rect::from_center_size(half.center(), vec2(17.0, 17.0)),
            icon,
            if selected || response.hovered() {
                p.text
            } else {
                p.muted
            },
        );
        if response.clicked() {
            *list = is_list;
        }
    }
}

/// A rounded dark button on top of cover art.
fn tile_button(
    ui: &Ui,
    rect: Rect,
    response: &egui::Response,
    icon: Icon,
    color: Color32,
    fade: f32,
) {
    let hovered = response.hovered();
    let painter = ui.painter();
    painter.rect_filled(
        rect,
        10,
        Color32::from_black_alpha(((if hovered { 200.0 } else { 140.0 }) * fade) as u8),
    );
    painter.rect_stroke(
        rect,
        10,
        Stroke::new(1.0_f32, Color32::from_white_alpha((28.0 * fade) as u8)),
        StrokeKind::Inside,
    );
    widgets::paint_icon_weight(
        painter,
        Rect::from_center_size(rect.center(), vec2(17.0, 17.0)),
        icon,
        color.gamma_multiply(fade),
        matches!(icon, Icon::StarFilled),
    );
}

fn play_button(ui: &Ui, p: &Palette, rect: Rect, response: &egui::Response, fade: f32) {
    let painter = ui.painter();
    let fill = if response.hovered() {
        p.accent.lerp_to_gamma(Color32::WHITE, 0.12)
    } else {
        p.accent
    };
    painter.rect_filled(rect, 99, fill.gamma_multiply(fade));
    let galley = painter.layout_no_wrap("Play".to_owned(), semibold(14.0), p.on_accent);
    let total = 14.0 + 7.0 + galley.size().x;
    let start = rect.center().x - total / 2.0;
    widgets::paint_icon_weight(
        painter,
        Rect::from_center_size(pos2(start + 7.0, rect.center().y), vec2(14.0, 14.0)),
        Icon::Play,
        p.on_accent.gamma_multiply(fade),
        true,
    );
    painter.galley(
        pos2(start + 21.0, rect.center().y - galley.size().y / 2.0),
        galley,
        p.on_accent.gamma_multiply(fade),
    );
}

/// Darkens the lower part of a tile so text and buttons read over any art.
fn shade(painter: &egui::Painter, rect: Rect, from: f32, alpha: u8) {
    let top = rect.top() + rect.height() * from;
    let bottom = rect.bottom() - f32::from(RADIUS);
    let mut mesh = Mesh::default();
    let clear = Color32::TRANSPARENT;
    let dark = Color32::from_black_alpha(alpha);
    mesh.colored_vertex(pos2(rect.left(), top), clear);
    mesh.colored_vertex(pos2(rect.right(), top), clear);
    mesh.colored_vertex(pos2(rect.right(), bottom), dark);
    mesh.colored_vertex(pos2(rect.left(), bottom), dark);
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(0, 2, 3);
    painter.add(mesh);
    painter.rect_filled(
        Rect::from_min_max(pos2(rect.left(), bottom), rect.max),
        egui::CornerRadius {
            nw: 0,
            ne: 0,
            sw: RADIUS,
            se: RADIUS,
        },
        dark,
    );
}

/// The store a game came from, as a small label in the corner.
fn store_badge(painter: &egui::Painter, at: egui::Pos2, platform: Platform, fade: f32) {
    let label = match platform {
        Platform::Pc => "PC",
        Platform::Steam => "Steam",
        Platform::Epic => "Epic",
        Platform::Xbox => "Xbox",
        Platform::Gog => "GOG",
        Platform::Ubisoft => "Ubisoft",
        Platform::Ea => "EA",
        Platform::BattleNet => "Battle.net",
        Platform::Riot => "Riot",
        Platform::Rockstar => "Rockstar",
        Platform::Amazon => "Amazon",
        Platform::Itch => "itch.io",
        Platform::Other => "Other",
    };
    let color = Color32::from_gray(235).gamma_multiply(fade);
    let galley = painter.layout_no_wrap(label.to_owned(), semibold(11.0), color);
    let rect = egui::Rect::from_min_size(at, galley.size() + vec2(16.0, 9.0));
    painter.rect_filled(rect, 99, Color32::from_black_alpha((150.0 * fade) as u8));
    painter.galley(rect.min + vec2(8.0, 4.5), galley, color);
}

/// Menus float as strong glass, like the rest of Umbra's panels.
fn popup_frame() -> egui::Frame {
    egui::Frame::new()
        .fill(Color32::from_rgba_unmultiplied(22, 22, 26, 246))
        .stroke(Stroke::new(1.0_f32, Color32::from_white_alpha(30)))
        .corner_radius(16)
        .inner_margin(egui::Margin::same(12))
        .shadow(egui::Shadow {
            offset: [0, 10],
            blur: 28,
            spread: 0,
            color: Color32::from_black_alpha(120),
        })
}
