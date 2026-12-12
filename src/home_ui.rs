//! Home: a carousel of featured games over their own blurred art, then shelves of
//! covers that scroll sideways. A child module of `app` so it can use its helpers.

use super::{GameAction, Page, Umbra, eyebrow, fraction, gib, strong, text, time_ago};
use crate::artwork;
use crate::library::Game;
use crate::theme::Palette;
use crate::widgets::{self, Icon, Kind, Size, display, semibold};
use eframe::egui::{
    self, Align, Color32, CornerRadius, CursorIcon, Id, Label, Layout, Mesh, Rect, RichText,
    ScrollArea, Sense, Stroke, StrokeKind, TextureHandle, Ui, UiBuilder, pos2, vec2,
};
use std::cmp::Reverse;

/// How long each featured game stays before the carousel moves on.
const SLIDE_SECONDS: f64 = 9.0;
const HERO_RADIUS: u8 = 24;
const SHELF_TILE: f32 = 164.0;
const SHELF_GAP: f32 = 16.0;
/// A game counts as new for a week after it was added, until it is played.
const NEW_FOR_MILLIS: u64 = 7 * 24 * 60 * 60 * 1000;

impl Umbra {
    pub(super) fn home(&mut self, ui: &mut Ui, p: &Palette) {
        let games = self.games().to_vec();
        let featured = featured(&games);
        if featured.is_empty() {
            self.welcome(ui, p);
            ui.add_space(28.0);
            self.pc_strip(ui, p);
            return;
        }
        self.hero_carousel(ui, p, &featured);
        ui.add_space(34.0);

        let mut played: Vec<Game> = games
            .iter()
            .filter(|game| game.last_played.is_some())
            .cloned()
            .collect();
        played.sort_by_key(|game| Reverse(game.last_played));
        let favourites: Vec<Game> = games.iter().filter(|game| game.favorite).cloned().collect();
        let mut added = games.clone();
        added.sort_by_key(|game| Reverse(game.added_at));

        if !played.is_empty() {
            self.shelf(
                ui,
                p,
                "Continue playing",
                &played,
                Some(super::library_ui::Tab::Recent),
            );
        }
        if !favourites.is_empty() {
            self.shelf(
                ui,
                p,
                "Favourites",
                &favourites,
                Some(super::library_ui::Tab::Favourites),
            );
        }
        self.shelf(
            ui,
            p,
            if played.is_empty() {
                "Your games"
            } else {
                "Recently added"
            },
            &added,
            Some(super::library_ui::Tab::Games),
        );
        self.pc_strip(ui, p);
    }

    /// The first-run banner, before any game is in the library.
    fn welcome(&mut self, ui: &mut Ui, p: &Palette) {
        let width = ui.available_width();
        let (rect, _) = ui.allocate_exact_size(vec2(width, 360.0), Sense::hover());
        let painter = ui.painter();
        if self.preferences.background_effects {
            artwork::paint_drifting(
                painter,
                &self.artwork.hero,
                rect,
                HERO_RADIUS,
                self.background_seconds,
            );
        } else {
            painter.rect_filled(rect, HERO_RADIUS, p.glass);
        }
        painter.rect_stroke(
            rect,
            HERO_RADIUS,
            Stroke::new(1.0_f32, p.line),
            StrokeKind::Inside,
        );
        let mut hero = ui.new_child(
            UiBuilder::new()
                .max_rect(rect.shrink2(vec2(48.0, 52.0)))
                .layout(Layout::top_down(Align::Min)),
        );
        hero.label(eyebrow("WELCOME TO UMBRA", p));
        hero.add_space(12.0);
        let size = if width > 900.0 { 52.0 } else { 42.0 };
        for (line, color) in [
            ("Your games.", p.text),
            ("Your space.", Color32::from_gray(150)),
        ] {
            hero.label(
                RichText::new(line)
                    .font(display(size))
                    .extra_letter_spacing(widgets::tracking(size))
                    .color(color),
            );
        }
        hero.add_space(12.0);
        hero.label(text(
            "Umbra finds the games installed on this PC. Add one yourself if it is missing.",
            15.0,
            Color32::from_gray(205),
        ));
        hero.add_space(22.0);
        hero.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 10.0;
            if widgets::pill(
                ui,
                p,
                "Add a game",
                Some(Icon::Plus),
                Kind::Primary,
                Size::Large,
                None,
            )
            .clicked()
            {
                self.open_add_dialog();
            }
            let scanning = self.scanner.busy();
            if widgets::pill(
                ui,
                p,
                if scanning {
                    "Looking for games…"
                } else {
                    "Find installed games"
                },
                Some(Icon::Refresh),
                Kind::Ghost,
                Size::Large,
                None,
            )
            .clicked()
                && !scanning
            {
                self.start_scan(true);
            }
        });
    }

    /// Wide banner for a few featured games, with arrows, dots and auto-advance.
    fn hero_carousel(&mut self, ui: &mut Ui, p: &Palette, featured: &[Game]) {
        let id = Id::new("home hero");
        let now = ui.ctx().input(|input| input.time);
        let (mut index, mut since) = ui
            .ctx()
            .data(|data| data.get_temp::<(usize, f64)>(id))
            .unwrap_or((0, now));
        index %= featured.len();
        let width = ui.available_width();
        let height = if width > 1000.0 { 380.0 } else { 330.0 };
        let (rect, response) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
        let hovered = response.contains_pointer();
        // Pause while the pointer is on the banner, so a choice is never yanked away.
        if hovered {
            since = now - (now - since).min(SLIDE_SECONDS - 1.5);
        }
        if featured.len() > 1 && now - since > SLIDE_SECONDS {
            index = (index + 1) % featured.len();
            since = now;
        }
        if featured.len() > 1 {
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_secs_f64(
                    (SLIDE_SECONDS - (now - since)).max(0.05),
                ));
        }
        let fade = ((now - since) / 0.45).clamp(0.0, 1.0) as f32;
        if fade < 1.0 {
            ui.ctx().request_repaint();
        }
        let game = &featured[index];
        let download = self.preferences.cover_art;
        let art = self.covers.art(ui.ctx(), game, download);
        let cover = art
            .and_then(|art| art.cover.as_ref())
            .filter(|cover| cover.is_tall())
            .map(|cover| (cover.texture.clone(), cover.backdrop.clone(), cover.aspect));
        let hero = art
            .and_then(|art| art.hero.as_ref())
            .map(|hero| hero.texture.clone());
        let backdrop = art
            .and_then(crate::covers::GameArt::backdrop)
            .map(|found| found.backdrop.clone());
        let logo = art
            .and_then(|art| art.logo.as_ref())
            .map(|logo| (logo.texture.clone(), logo.aspect));

        let painter = ui.painter().clone();
        painter.rect_filled(rect, HERO_RADIUS, Color32::from_gray(12));
        let art_alpha = 0.35 + 0.65 * ease(fade);
        match (&hero, &backdrop) {
            // A real banner fills the whole hero.
            (Some(hero), _) => {
                tinted_fill(&painter, hero, rect, HERO_RADIUS, art_alpha);
                painter.rect_filled(rect, HERO_RADIUS, Color32::from_black_alpha(40));
            }
            (None, Some(backdrop)) => {
                tinted_fill(&painter, backdrop, rect, HERO_RADIUS, art_alpha);
                painter.rect_filled(rect, HERO_RADIUS, Color32::from_black_alpha(70));
            }
            (None, None) => {
                // No art at all: a banner in the game's own colours.
                let mut faded = painter.clone();
                faded.set_opacity(art_alpha);
                crate::placeholder::paint_base(&faded, rect, HERO_RADIUS, &game.title, None);
                if self.preferences.background_effects {
                    faded.set_opacity(art_alpha * 0.3);
                    artwork::paint_drifting(
                        &faded,
                        &self.artwork.hero,
                        rect,
                        HERO_RADIUS,
                        self.background_seconds,
                    );
                }
            }
        }
        left_shade(&painter, rect, 200);

        // The sharp art on the right, floating over its own blur.
        let show_art = width > 760.0;
        let art_right = rect.right() - 56.0;
        let mut text_right = rect.right() - 48.0;
        if show_art {
            // Leave a strip along the bottom for the dots and arrows.
            let art_height = height - 36.0 - 78.0;
            let aspect = cover
                .as_ref()
                .map_or(0.67, |(_, _, aspect)| aspect.clamp(0.6, 2.2));
            let art_width = (art_height * aspect).min(width * 0.42);
            let art = Rect::from_min_size(
                pos2(
                    art_right - art_width,
                    rect.top() + 36.0 + (1.0 - ease(fade)) * 10.0,
                ),
                vec2(art_width, art_height),
            );
            painter.add(
                egui::epaint::Shadow {
                    offset: [0, 18],
                    blur: 40,
                    spread: 0,
                    color: Color32::from_black_alpha((150.0 * fade) as u8),
                }
                .as_shape(art, CornerRadius::same(16)),
            );
            match &cover {
                Some((texture, _, _)) => tinted_fill(&painter, texture, art, 16, ease(fade)),
                None => {
                    // No box art: draw one from the game's other art and name.
                    let mut faded = painter.clone();
                    faded.set_opacity(ease(fade));
                    let art_found = self.covers.art(ui.ctx(), game, download);
                    crate::placeholder::paint_cover(&faded, art, 16, &game.title, art_found);
                }
            }
            painter.rect_stroke(
                art,
                16,
                Stroke::new(1.0_f32, Color32::from_white_alpha((40.0 * fade) as u8)),
                StrokeKind::Inside,
            );
            text_right = art.left() - 40.0;
        }
        painter.rect_stroke(
            rect,
            HERO_RADIUS,
            Stroke::new(1.0_f32, p.line),
            StrokeKind::Inside,
        );

        let inner = Rect::from_min_max(
            rect.min + vec2(48.0, 50.0),
            pos2(text_right, rect.bottom() - 40.0),
        );
        let mut info = ui.new_child(
            UiBuilder::new()
                .max_rect(inner)
                .layout(Layout::top_down(Align::Min)),
        );
        info.multiply_opacity(ease(fade));
        info.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            for (label, accent) in badges(game) {
                badge(ui, p, &label, accent);
            }
        });
        info.add_space(14.0);
        let title_size = if width > 1000.0 { 50.0 } else { 40.0 };
        if let Some((logo, aspect)) = &logo {
            // The game's own wordmark in place of the typed title.
            let height = if width > 1000.0 { 120.0 } else { 92.0 };
            let size = vec2(
                (height * aspect).min(info.available_width().min(460.0)),
                height,
            );
            let (slot, response) = info.allocate_exact_size(size, Sense::hover());
            let mut faded = info.painter().clone();
            faded.set_opacity(ease(fade));
            crate::placeholder::paint_contained(&faded, logo, *aspect, slot);
            response.on_hover_text(&game.title);
        } else {
            info.add(
                Label::new(
                    RichText::new(&game.title)
                        .font(display(title_size))
                        .extra_letter_spacing(widgets::tracking(title_size))
                        .color(Color32::WHITE),
                )
                .truncate(),
            )
            .on_hover_text(&game.title);
        }
        info.add_space(6.0);
        let detail = match game.last_played {
            Some(time) => format!(
                "Last played {}  ·  {}",
                time_ago(time),
                game.platform.label()
            ),
            None => format!(
                "Added {}  ·  {}",
                time_ago(game.added_at),
                game.platform.label()
            ),
        };
        info.label(text(detail, 15.0, Color32::from_gray(210)));
        info.add_space(26.0);
        let mut action: Option<HeroAction> = None;
        info.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 10.0;
            if widgets::pill(
                ui,
                p,
                "Play",
                Some(Icon::Play),
                Kind::Primary,
                Size::Large,
                Some(132.0),
            )
            .clicked()
            {
                action = Some(HeroAction::Play);
            }
            if widgets::pill(
                ui,
                p,
                "Details",
                Some(Icon::Info),
                Kind::Ghost,
                Size::Large,
                None,
            )
            .clicked()
            {
                action = Some(HeroAction::Open);
            }
            let star = if game.favorite {
                Icon::StarFilled
            } else {
                Icon::Star
            };
            if widgets::icon_button(
                ui,
                p,
                star,
                48.0,
                if game.favorite { p.accent } else { p.text },
                Color32::from_white_alpha(22),
            )
            .on_hover_text(if game.favorite {
                "Remove from favourites"
            } else {
                "Add to favourites"
            })
            .clicked()
            {
                action = Some(HeroAction::Favourite);
            }
        });

        // Dots and arrows along the bottom right.
        if featured.len() > 1 {
            let mut jump = None;
            let y = rect.bottom() - 34.0;
            let next = Rect::from_center_size(pos2(art_right - 18.0, y), vec2(36.0, 36.0));
            let previous = next.translate(vec2(-44.0, 0.0));
            for (button, icon, step) in [
                (previous, Icon::Back, featured.len() - 1),
                (next, Icon::Forward, 1),
            ] {
                let response = ui
                    .interact(button, id.with(("arrow", step)), Sense::click())
                    .on_hover_cursor(CursorIcon::PointingHand);
                round_glass(ui, button, &response, icon);
                if response.clicked() {
                    jump = Some((index + step) % featured.len());
                }
            }
            let dots_right = previous.left() - 18.0;
            for dot in 0..featured.len() {
                let x = dots_right - (featured.len() - 1 - dot) as f32 * 14.0;
                let active = dot == index;
                let size = if active {
                    vec2(20.0, 6.0)
                } else {
                    vec2(6.0, 6.0)
                };
                let shape =
                    Rect::from_center_size(pos2(x - if active { 7.0 } else { 0.0 }, y), size);
                let response = ui
                    .interact(shape.expand(4.0), id.with(("dot", dot)), Sense::click())
                    .on_hover_cursor(CursorIcon::PointingHand);
                ui.painter().rect_filled(
                    shape,
                    99,
                    if active {
                        Color32::WHITE
                    } else {
                        Color32::from_white_alpha(if response.hovered() { 150 } else { 80 })
                    },
                );
                if response.clicked() {
                    jump = Some(dot);
                }
            }
            if let Some(to) = jump
                && to != index
            {
                index = to;
                since = now;
            }
        }
        ui.ctx()
            .data_mut(|data| data.insert_temp(id, (index, since)));
        match action {
            Some(HeroAction::Open) => self.open_game_profile(game),
            Some(HeroAction::Play) => self.handle_game(GameAction::Play, game),
            Some(HeroAction::Favourite) => self.handle_game(GameAction::Favorite, game),
            None => {}
        }
    }

    /// A titled row of covers that scrolls sideways with arrow buttons.
    fn shelf(
        &mut self,
        ui: &mut Ui,
        p: &Palette,
        title: &str,
        games: &[Game],
        tab: Option<super::library_ui::Tab>,
    ) {
        let id = Id::new(("shelf", title));
        let count = games.len();
        let state = ui
            .ctx()
            .data(|data| data.get_temp::<ShelfScroll>(id))
            .unwrap_or_default();
        let mut target = state.target;
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(title)
                    .font(display(22.0))
                    .extra_letter_spacing(widgets::tracking(22.0))
                    .color(p.text),
            );
            ui.add_space(4.0);
            ui.label(text(count.to_string(), 14.0, p.faint));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                let scrollable = state.content > state.viewport + 1.0;
                let at_end = state.offset >= state.content - state.viewport - 1.0;
                if widgets::nav_arrow(ui, p, Icon::Forward, scrollable && !at_end, "More").clicked()
                {
                    target =
                        (state.offset + state.viewport * 0.8).min(state.content - state.viewport);
                }
                if widgets::nav_arrow(ui, p, Icon::Back, scrollable && state.offset > 1.0, "Back")
                    .clicked()
                {
                    target = (state.offset - state.viewport * 0.8).max(0.0);
                }
                if let Some(tab) = tab {
                    ui.add_space(8.0);
                    if widgets::text_link(ui, p, "See all").clicked() {
                        self.library_view.tab = tab;
                        self.page = Page::Library;
                        self.selected_game = None;
                    }
                }
            });
        });
        ui.add_space(8.0);
        // Ease towards the arrow's target; a wheel or drag takes over from it.
        let dt = ui.ctx().input(|input| input.stable_dt).min(0.05);
        let mut offset = state.offset;
        let animating = (target - offset).abs() > 0.5 && state.target != f32::MIN;
        if animating {
            offset += (target - offset) * (1.0 - (-dt * 14.0).exp());
            ui.ctx().request_repaint();
        }
        let mut scroll = ScrollArea::horizontal()
            .id_salt(id)
            .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden);
        if animating {
            scroll = scroll.horizontal_scroll_offset(offset);
        }
        let mut actions = Vec::new();
        let output = scroll.show(ui, |ui| {
            ui.add_space(4.0);
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = SHELF_GAP;
                for game in games {
                    ui.push_id(&game.id, |ui| {
                        ui.vertical(|ui| {
                            ui.add_space(6.0);
                            if let Some(action) = self.tile(ui, p, game, SHELF_TILE) {
                                actions.push((action, game.clone()));
                            }
                            ui.add_space(12.0);
                        });
                    });
                }
            });
        });
        let settled = !animating;
        ui.ctx().data_mut(|data| {
            data.insert_temp(
                id,
                ShelfScroll {
                    offset: output.state.offset.x,
                    target: if settled { f32::MIN } else { target },
                    viewport: output.inner_rect.width(),
                    content: output.content_size.x,
                },
            )
        });
        for (action, game) in actions {
            self.apply_tile_action(action, &game);
        }
        ui.add_space(26.0);
    }

    /// A quiet one-line look at the PC, linking to the System page.
    fn pc_strip(&mut self, ui: &mut Ui, p: &Palette) {
        let sample = self.monitor.sample();
        let used = sample.memory_total.saturating_sub(sample.memory_available);
        let memory = fraction(used, sample.memory_total);
        let cpu = sample.cpu_percent;
        let mut open = false;
        widgets::glass(p, 20)
            .inner_margin(egui::Margin::symmetric(22, 16))
            .show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.label(strong("Your PC", 16.0, p.text));
                    ui.add_space(26.0);
                    let room = (ui.available_width() - 120.0).max(200.0);
                    for (label, value, amount) in [
                        ("CPU", format!("{cpu:.0}%"), cpu / 100.0),
                        (
                            "Memory",
                            format!("{} / {}", gib(used), gib(sample.memory_total)),
                            memory,
                        ),
                    ] {
                        ui.allocate_ui_with_layout(
                            vec2(room / 2.0 - 20.0, 36.0),
                            Layout::top_down(Align::Min),
                            |ui| {
                                super::split_row(ui, p, label, &value);
                                widgets::meter(ui, p, amount);
                            },
                        );
                        ui.add_space(20.0);
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        open = widgets::text_link(ui, p, "Details").clicked();
                    });
                });
            });
        if open {
            self.page = Page::System;
        }
    }
}

enum HeroAction {
    Play,
    Open,
    Favourite,
}

#[derive(Clone, Copy)]
struct ShelfScroll {
    offset: f32,
    /// Where the arrows asked to go, or `f32::MIN` when nothing is moving.
    target: f32,
    viewport: f32,
    content: f32,
}

impl Default for ShelfScroll {
    fn default() -> Self {
        Self {
            offset: 0.0,
            target: f32::MIN,
            viewport: 0.0,
            content: 0.0,
        }
    }
}

/// Up to five games for the banner: the latest played, then favourites, then the newest.
fn featured(games: &[Game]) -> Vec<Game> {
    let mut ranked: Vec<&Game> = games.iter().collect();
    ranked.sort_by_key(|game| {
        (
            Reverse(game.last_played.is_some()),
            Reverse(game.last_played.unwrap_or(0)),
            Reverse(game.favorite),
            Reverse(game.added_at),
        )
    });
    ranked.into_iter().take(5).cloned().collect()
}

/// Little labels above the title: what's new, favourite, and the store.
fn badges(game: &Game) -> Vec<(String, bool)> {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |time| time.as_millis() as u64);
    let mut badges = Vec::new();
    if game.last_played.is_none() && now.saturating_sub(game.added_at) < NEW_FOR_MILLIS {
        badges.push(("NEW".to_owned(), true));
    } else if game.last_played.is_some() {
        badges.push(("CONTINUE PLAYING".to_owned(), true));
    }
    if game.favorite {
        badges.push(("FAVOURITE".to_owned(), false));
    }
    badges.push((game.platform.label().to_uppercase(), false));
    badges
}

fn badge(ui: &mut Ui, p: &Palette, label: &str, accent: bool) {
    let color = if accent {
        p.on_accent
    } else {
        Color32::from_gray(235)
    };
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_owned(), semibold(11.0), color);
    let (rect, _) = ui.allocate_exact_size(galley.size() + vec2(18.0, 10.0), Sense::hover());
    ui.painter().rect_filled(
        rect,
        6,
        if accent {
            p.accent
        } else {
            Color32::from_white_alpha(26)
        },
    );
    ui.painter()
        .galley(rect.min + vec2(9.0, 5.0), galley, color);
}

/// A round, dark-glass button over artwork.
fn round_glass(ui: &Ui, rect: Rect, response: &egui::Response, icon: Icon) {
    let hover = ui
        .ctx()
        .animate_bool_with_time(response.id, response.hovered(), 0.12);
    let painter = ui.painter();
    painter.circle_filled(
        rect.center(),
        rect.width() / 2.0,
        Color32::from_black_alpha((110.0 + hover * 70.0) as u8),
    );
    painter.circle_stroke(
        rect.center(),
        rect.width() / 2.0 - 0.5,
        Stroke::new(
            1.0_f32,
            Color32::from_white_alpha((34.0 + hover * 40.0) as u8),
        ),
    );
    widgets::paint_icon(
        painter,
        Rect::from_center_size(rect.center(), vec2(16.0, 16.0)),
        icon,
        Color32::from_gray(225).lerp_to_gamma(Color32::WHITE, hover),
    );
}

/// Paints a texture covering `rect`, faded by `alpha`.
fn tinted_fill(
    painter: &egui::Painter,
    texture: &TextureHandle,
    rect: Rect,
    radius: impl Into<CornerRadius>,
    alpha: f32,
) {
    let uv = artwork::cover_uv(texture, rect);
    painter.add(
        egui::epaint::RectShape::filled(rect, radius, Color32::WHITE.gamma_multiply(alpha))
            .with_texture(texture.id(), uv),
    );
}

/// Darkens the left side of the banner so the title reads over any art.
/// The rounded corners get a solid strip, the rest a smooth fade.
fn left_shade(painter: &egui::Painter, rect: Rect, alpha: u8) {
    let edge = f32::from(HERO_RADIUS) * 2.0;
    let dark = Color32::from_black_alpha(alpha);
    painter.rect_filled(
        Rect::from_min_max(rect.min, pos2(rect.left() + edge, rect.bottom())),
        CornerRadius {
            nw: HERO_RADIUS,
            sw: HERO_RADIUS,
            ne: 0,
            se: 0,
        },
        dark,
    );
    let mut mesh = Mesh::default();
    let start = rect.left() + edge;
    let end = rect.left() + rect.width() * 0.72;
    let steps = 6;
    for step in 0..=steps {
        let t = step as f32 / steps as f32;
        let x = start + (end - start) * t;
        // Ease the fade so it has no visible edge.
        let shade = Color32::from_black_alpha((f32::from(alpha) * (1.0 - t).powf(1.6)) as u8);
        mesh.colored_vertex(pos2(x, rect.top()), shade);
        mesh.colored_vertex(pos2(x, rect.bottom()), shade);
    }
    for step in 0..steps as u32 {
        let a = step * 2;
        mesh.add_triangle(a, a + 1, a + 2);
        mesh.add_triangle(a + 1, a + 3, a + 2);
    }
    painter.add(mesh);
}

fn ease(t: f32) -> f32 {
    1.0 - (1.0 - t).powi(3)
}
