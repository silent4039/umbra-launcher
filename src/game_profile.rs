use super::{GameAction, Page, Umbra, divider, strong, text, time_ago};
use crate::artwork;
use crate::game_tools::{self, Graphics};
use crate::library::Game;
use crate::theme::Palette;
use crate::widgets::{self, Icon, Kind, Size, display};
use eframe::egui::{
    self, Align, Color32, Frame, Label, Layout, Rect, RichText, Sense, Stroke, StrokeKind, Ui,
    pos2, vec2,
};

impl Umbra {
    pub(super) fn open_game_profile(&mut self, game: &Game) {
        self.selected_game = Some(game.id.clone());
        self.page = Page::Library;
    }

    pub(super) fn game_profile(&mut self, ui: &mut Ui, p: &Palette, game: &Game) {
        let download = self.preferences.cover_art;
        let found = self.covers.art(ui.ctx(), game, download);
        let cover = found
            .and_then(|art| art.cover.as_ref())
            .filter(|cover| cover.is_tall())
            .map(|cover| cover.texture.clone());
        let logo = found
            .and_then(|art| art.logo.as_ref())
            .map(|logo| (logo.texture.clone(), logo.aspect));
        // The game's banner, or its art blurred, sits behind the top of the page.
        let page = ui.max_rect();
        let area = Rect::from_min_max(
            pos2(ui.clip_rect().left(), page.top() - 20.0),
            pos2(ui.clip_rect().right(), page.top() + 520.0),
        );
        if let Some(hero) = found.and_then(|art| art.hero.as_ref()) {
            paint_backdrop(ui.painter(), &hero.texture, area);
        } else if let Some(backdrop) = found.and_then(crate::covers::GameArt::backdrop) {
            paint_backdrop(ui.painter(), &backdrop.backdrop, area);
        }

        let width = ui.available_width();
        ui.add_space(18.0);
        let mut action = None;
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 28.0;
            // Box art on the left, like a shelf in a shop.
            let art_size = if width > 760.0 {
                vec2(168.0, 252.0)
            } else {
                vec2(120.0, 180.0)
            };
            let (art, _) = ui.allocate_exact_size(art_size, Sense::hover());
            ui.painter().add(
                egui::epaint::Shadow {
                    offset: [0, 16],
                    blur: 36,
                    spread: 0,
                    color: Color32::from_black_alpha(150),
                }
                .as_shape(art, egui::CornerRadius::same(14)),
            );
            match &cover {
                Some(texture) => artwork::paint_fill(ui.painter(), texture, art, 14),
                None => {
                    let found = self.covers.art(ui.ctx(), game, download);
                    crate::placeholder::paint_cover(ui.painter(), art, 14, &game.title, found);
                }
            }
            ui.painter().rect_stroke(
                art,
                14,
                Stroke::new(1.0_f32, Color32::from_white_alpha(36)),
                StrokeKind::Inside,
            );
            ui.allocate_ui_with_layout(
                vec2(ui.available_width(), art_size.y),
                Layout::top_down(Align::Min),
                |ui| {
                    ui.add_space(art_size.y * 0.18);
                    ui.label(
                        RichText::new(game.platform.label().to_uppercase())
                            .font(widgets::semibold(12.0))
                            .extra_letter_spacing(1.2)
                            .color(Color32::from_gray(200)),
                    );
                    ui.add_space(6.0);
                    let title_size = if width > 840.0 { 46.0 } else { 36.0 };
                    if let Some((logo, aspect)) = &logo {
                        let height = title_size * 1.9;
                        let size = vec2(
                            (height * aspect).min(ui.available_width().min(420.0)),
                            height,
                        );
                        let (slot, response) = ui.allocate_exact_size(size, Sense::hover());
                        crate::placeholder::paint_contained(ui.painter(), logo, *aspect, slot);
                        response.on_hover_text(&game.title);
                    } else {
                        ui.add(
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
                    ui.add_space(18.0);
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 10.0;
                        action = action.or(play_split(ui, p, game));
                        ui.add_space(4.0);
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
                            action = Some(ProfileAction::Favourite);
                        }
                        let more = widgets::icon_button(
                            ui,
                            p,
                            Icon::More,
                            48.0,
                            p.text,
                            Color32::from_white_alpha(22),
                        )
                        .on_hover_text("More");
                        egui::Popup::menu(&more).width(220.0).show(|ui| {
                            ui.set_width(220.0);
                            let mut item = |ui: &mut Ui, label: &str, chosen: ProfileAction| {
                                if ui
                                    .add(egui::Button::new(text(label, 13.5, p.text)).frame(false))
                                    .clicked()
                                {
                                    action = Some(chosen);
                                }
                            };
                            item(ui, "Open install folder", ProfileAction::Folder);
                            item(ui, "Mod this game", ProfileAction::Mods);
                            ui.separator();
                            item(ui, "Remove from library", ProfileAction::Remove);
                        });
                    });
                },
            );
        });
        ui.add_space(30.0);
        if width >= 880.0 {
            ui.columns(2, |columns| {
                activity_panel(&mut columns[0], p, game);
                details_panel(&mut columns[1], p, game);
            });
        } else {
            activity_panel(ui, p, game);
            ui.add_space(12.0);
            details_panel(ui, p, game);
        }
        match action {
            Some(ProfileAction::Play) => self.handle_game(GameAction::Play, game),
            Some(ProfileAction::PlayBoosted) => {
                if let Ok(library) = &mut self.library {
                    let _ = library.set_launch_boost(&game.id, true);
                }
                let mut boosted = game.clone();
                boosted.boost_on_launch = true;
                self.handle_game(GameAction::Play, &boosted);
            }
            Some(ProfileAction::Favourite) => self.handle_game(GameAction::Favorite, game),
            Some(ProfileAction::Remove) => self.handle_game(GameAction::Remove, game),
            Some(ProfileAction::Mods) => self.open_mods_for(&game.id),
            Some(ProfileAction::Folder) => {
                if let Err(error) = open_folder(&install_folder(game)) {
                    self.notify(format!("Could not open the folder. {error}"));
                }
            }
            None => {}
        }
        ui.add_space(16.0);
        if ui.available_width() >= 880.0 {
            ui.columns(2, |columns| {
                self.optimization_card(&mut columns[0], p, game);
                self.game_addons_card(&mut columns[1], p, game);
            });
        } else {
            self.optimization_card(ui, p, game);
            ui.add_space(12.0);
            self.game_addons_card(ui, p, game);
        }
    }

    fn optimization_card(&mut self, ui: &mut Ui, p: &Palette, game: &Game) {
        profile_panel(p).show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.label(strong("Optimize game", 18.0, p.text));
            ui.label(text(
                "Set a graphics preference for this game on PCs with more than one GPU.",
                13.0,
                p.muted,
            ));
            ui.add_space(10.0);
            let exe = &game.executable;
            if game_tools::is_game_exe(exe) {
                let binary = exe.file_name().unwrap_or_default().to_string_lossy();
                ui.add(Label::new(text(format!("Target: {binary}"), 12.0, p.muted)).truncate())
                    .on_hover_text(exe.display().to_string());
                match game_tools::preference(exe) {
                    Ok(current) => {
                        let mut next = current;
                        egui::ComboBox::from_id_salt("game-graphics-preference")
                            .selected_text(current.label())
                            .show_ui(ui, |ui| {
                                for option in Graphics::ALL {
                                    ui.selectable_value(&mut next, option, option.label());
                                }
                            });
                        if next != current {
                            match game_tools::set_preference(exe, next) {
                                Ok(()) => self.notify(format!(
                                    "Graphics preference set to {}. Restart the game to apply it.",
                                    next.label()
                                )),
                                Err(error) => self.notify(format!(
                                    "Could not change the graphics preference. {error}"
                                )),
                            }
                        }
                    }
                    Err(error) => {
                        ui.label(text(
                            format!("Graphics preference unavailable. {error}"),
                            13.0,
                            p.muted,
                        ));
                    }
                }
            } else {
                ui.label(text(
                    "This entry has no game executable for Umbra to configure.",
                    13.0,
                    p.muted,
                ));
            }
            if !game.via_store() && game_tools::is_game_exe(exe) {
                ui.add_space(10.0);
                divider(ui, p);
                ui.add_space(10.0);
                let mut boost = game.boost_on_launch;
                if self.preferences.boost_games {
                    ui.label(strong("Game Boost is on for direct launches", 13.0, p.text));
                } else if ui
                    .checkbox(&mut boost, "Game Boost when launching this game")
                    .changed()
                    && let Ok(library) = &mut self.library
                    && let Err(error) = library.set_launch_boost(&game.id, boost)
                {
                    self.notify(format!("Could not save Game Boost. {error}"));
                }
                ui.label(text(
                    "Uses Umbra’s session power plan and priority settings for this game.",
                    12.0,
                    p.muted,
                ));
            }
        });
    }

    fn game_addons_card(&mut self, ui: &mut Ui, p: &Palette, game: &Game) {
        profile_panel(p).show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.label(strong("Mods and cheats", 18.0, p.text));
            ui.label(text("Open mods for this game or check the WeMod / Wand catalog for single-player trainers.", 13.0, p.muted));
            ui.add_space(10.0);
            ui.horizontal_wrapped(|ui| {
                if widgets::pill(ui, p, "Mod this game", Some(Icon::Mods), Kind::Ghost, Size::Small, None).clicked() {
                    self.open_mods_for(&game.id);
                }
                if widgets::pill(ui, p, "Find WeMod trainers", Some(Icon::External), Kind::Ghost, Size::Small, None).clicked() {
                    ui.ctx().open_url(egui::OpenUrl::new_tab(game_tools::trainer_search(&game.title)));
                }
            });
            ui.add_space(12.0);
            divider(ui, p);
            ui.add_space(10.0);
            ui.label(strong("Built-in commands", 15.0, p.text));
            if let Some(group) = game_tools::single_player_commands(&game.title) {
                ui.label(text(group.instructions, 13.0, p.muted));
                for (label, command) in group.commands {
                    ui.add_space(5.0);
                    ui.horizontal_wrapped(|ui| {
                        ui.label(text(*label, 13.0, p.text));
                        if widgets::pill(ui, p, "Copy command", None, Kind::Ghost, Size::Small, None).on_hover_text(*command).clicked() {
                            ui.ctx().copy_text((*command).into());
                            self.notify(format!("Copied {command}."));
                        }
                    });
                }
            } else {
                ui.label(text("No built-in single-player commands are listed for this game.", 13.0, p.muted));
            }
        });
    }
}

#[derive(Clone, Copy)]
enum ProfileAction {
    Play,
    PlayBoosted,
    Favourite,
    Remove,
    Mods,
    Folder,
}

/// A big Play pill with a little arrow beside it for other ways to start.
fn play_split(ui: &mut Ui, p: &Palette, game: &Game) -> Option<ProfileAction> {
    let mut action = None;
    ui.spacing_mut().item_spacing.x = 2.0;
    if widgets::pill(
        ui,
        p,
        "Play",
        Some(Icon::Play),
        Kind::Primary,
        Size::Large,
        Some(140.0),
    )
    .clicked()
    {
        action = Some(ProfileAction::Play);
    }
    if !game.via_store() {
        let caret = widgets::pill(
            ui,
            p,
            "",
            Some(Icon::CaretDown),
            Kind::Primary,
            Size::Large,
            Some(48.0),
        )
        .on_hover_text("More ways to play");
        egui::Popup::menu(&caret).width(230.0).show(|ui| {
            ui.set_width(230.0);
            if ui
                .add(egui::Button::new(text("Play with Game Boost", 13.5, p.text)).frame(false))
                .on_hover_text("Fastest power plan and high priority while it runs")
                .clicked()
            {
                action = Some(ProfileAction::PlayBoosted);
            }
            if ui
                .add(egui::Button::new(text("Open install folder", 13.5, p.text)).frame(false))
                .clicked()
            {
                action = Some(ProfileAction::Folder);
            }
        });
    }
    ui.spacing_mut().item_spacing.x = 10.0;
    action
}

/// When and how much the game was played.
fn activity_panel(ui: &mut Ui, p: &Palette, game: &Game) {
    profile_panel(p).show(ui, |ui| {
        ui.set_min_width(ui.available_width());
        ui.label(strong("Activity", 18.0, p.text));
        ui.add_space(10.0);
        let played = match game.play_seconds {
            0 if game.via_store() => "Tracked by the store".to_owned(),
            0 => "None yet".to_owned(),
            seconds => play_time(seconds),
        };
        let rows = [
            (Icon::Controller, "Total play time", played),
            (
                Icon::Clock,
                "Last played",
                game.last_played
                    .map_or_else(|| "Never".to_owned(), time_ago),
            ),
            (Icon::Calendar, "Added to Umbra", time_ago(game.added_at)),
        ];
        for (index, (icon, label, value)) in rows.into_iter().enumerate() {
            if index > 0 {
                divider(ui, p);
            }
            activity_row(ui, p, icon, label, &value);
        }
    });
}

fn activity_row(ui: &mut Ui, p: &Palette, icon: Icon, label: &str, value: &str) {
    ui.horizontal(|ui| {
        let (badge, _) = ui.allocate_exact_size(vec2(40.0, 40.0), Sense::hover());
        ui.painter()
            .circle_filled(badge.center(), 20.0, Color32::from_white_alpha(14));
        widgets::paint_icon(
            ui.painter(),
            Rect::from_center_size(badge.center(), vec2(19.0, 19.0)),
            icon,
            p.text,
        );
        ui.add_space(6.0);
        ui.vertical(|ui| {
            ui.add_space(1.0);
            ui.label(strong(label, 14.0, p.text));
            ui.label(text(value, 13.0, p.muted));
        });
    });
}

/// Where the game lives and how it starts.
fn details_panel(ui: &mut Ui, p: &Palette, game: &Game) {
    profile_panel(p).show(ui, |ui| {
        ui.set_min_width(ui.available_width());
        ui.label(strong("Details", 18.0, p.text));
        ui.add_space(10.0);
        let folder = install_folder(game);
        let rows = [
            ("Store", game.platform.label().to_owned()),
            (
                "Starts through",
                if game.via_store() {
                    format!("{} app", game.platform.label())
                } else {
                    "Umbra, directly".to_owned()
                },
            ),
            (
                "Program",
                game.executable.file_name().map_or_else(
                    || "Unknown".to_owned(),
                    |name| name.to_string_lossy().into_owned(),
                ),
            ),
            ("Folder", folder.display().to_string()),
        ];
        for (index, (label, value)) in rows.into_iter().enumerate() {
            if index > 0 {
                divider(ui, p);
            }
            ui.horizontal(|ui| {
                ui.set_min_height(30.0);
                let (label_rect, _) = ui.allocate_exact_size(vec2(120.0, 20.0), Sense::hover());
                ui.painter().text(
                    label_rect.left_center(),
                    egui::Align2::LEFT_CENTER,
                    label,
                    widgets::regular(13.5),
                    p.muted,
                );
                ui.add(Label::new(strong(value.clone(), 13.5, p.text)).truncate())
                    .on_hover_text(value);
            });
        }
    });
}

/// The folder holding the game's program.
fn install_folder(game: &Game) -> std::path::PathBuf {
    if game.executable.is_dir() {
        game.executable.clone()
    } else {
        game.executable
            .parent()
            .map_or_else(|| game.executable.clone(), std::path::Path::to_path_buf)
    }
}

fn open_folder(folder: &std::path::Path) -> std::io::Result<()> {
    if !folder.is_dir() {
        return Err(std::io::Error::other("It is not on this PC any more."));
    }
    std::process::Command::new(if cfg!(windows) {
        "explorer.exe"
    } else {
        "xdg-open"
    })
    .arg(folder)
    .spawn()
    .map(|_| ())
}

/// "3h 46m" style, the way launchers show it.
fn play_time(seconds: u64) -> String {
    let minutes = seconds / 60;
    match (minutes / 60, minutes % 60) {
        (0, 0) => "Under a minute".to_owned(),
        (0, minutes) => format!("{minutes}m"),
        (hours, minutes) => format!("{hours}h {minutes}m"),
    }
}

/// Blurred art fading out at every edge, so the page seems lit by the game.
fn paint_backdrop(painter: &egui::Painter, texture: &egui::TextureHandle, rect: Rect) {
    let uv = artwork::cover_uv(texture, rect);
    let columns = [0.0, 0.12, 0.5, 0.88, 1.0];
    let rows = [0.0, 0.18, 0.45, 1.0];
    let column_alpha = [0.0, 1.0, 1.0, 1.0, 0.0];
    let row_alpha = [0.0, 0.62, 0.45, 0.0];
    let mut mesh = egui::Mesh::with_texture(texture.id());
    for (row, &v) in rows.iter().enumerate() {
        for (column, &u) in columns.iter().enumerate() {
            let alpha = column_alpha[column] * row_alpha[row];
            mesh.vertices.push(egui::epaint::Vertex {
                pos: rect.lerp_inside(vec2(u, v)),
                uv: uv.lerp_inside(vec2(u, v)),
                color: Color32::WHITE.gamma_multiply(alpha),
            });
        }
    }
    let stride = columns.len() as u32;
    for row in 0..rows.len() as u32 - 1 {
        for column in 0..stride - 1 {
            let a = row * stride + column;
            mesh.add_triangle(a, a + 1, a + stride);
            mesh.add_triangle(a + 1, a + stride + 1, a + stride);
        }
    }
    painter.add(mesh);
}

fn profile_panel(p: &Palette) -> Frame {
    Frame::new()
        .fill(p.glass)
        .stroke(Stroke::new(1.0_f32, p.line))
        .corner_radius(18)
        .inner_margin(egui::Margin::same(18))
}

#[cfg(test)]
mod tests {
    use super::play_time;

    #[test]
    fn play_time_reads_like_a_launcher() {
        assert_eq!(play_time(20), "Under a minute");
        assert_eq!(play_time(46 * 60), "46m");
        assert_eq!(play_time(3 * 3600 + 46 * 60 + 10), "3h 46m");
    }
}
