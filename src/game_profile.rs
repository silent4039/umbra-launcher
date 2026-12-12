use super::{GameAction, Page, Umbra, divider, strong, text, time_ago};
use crate::artwork;
use crate::game_tools::{self, Graphics};
use crate::library::Game;
use crate::theme::Palette;
use crate::widgets::{self, Icon, Kind, Size, display};
use eframe::egui::{
    self, Align, Frame, Label, Layout, Rect, RichText, Sense, Stroke, StrokeKind, Ui, UiBuilder,
    pos2, vec2,
};

impl Umbra {
    pub(super) fn open_game_profile(&mut self, game: &Game) {
        self.selected_game = Some(game.id.clone());
        self.page = Page::Library;
    }

    pub(super) fn game_profile(&mut self, ui: &mut Ui, p: &Palette, game: &Game) {
        if widgets::pill(
            ui,
            p,
            "Back to library",
            None,
            Kind::Ghost,
            Size::Small,
            None,
        )
        .clicked()
        {
            self.selected_game = None;
            return;
        }
        ui.add_space(12.0);
        let width = ui.available_width();
        let (hero, _) = ui.allocate_exact_size(vec2(width, 226.0), Sense::hover());
        ui.painter().rect_filled(hero, 22, p.glass_strong);
        let right = if width > 670.0 {
            let size = vec2((width * 0.35).min(370.0), 182.0);
            let cover =
                Rect::from_min_size(pos2(hero.right() - size.x - 22.0, hero.top() + 22.0), size);
            let download = self.preferences.cover_art;
            let texture = match self.covers.get(ui.ctx(), game, download) {
                Some(art) => &art.texture,
                None => self.artwork.cover(game.art),
            };
            artwork::paint_fill(ui.painter(), texture, cover, 16);
            cover.left() - 20.0
        } else {
            hero.right() - 22.0
        };
        ui.painter()
            .rect_stroke(hero, 22, Stroke::new(1.0_f32, p.line), StrokeKind::Inside);
        let mut info = ui.new_child(
            UiBuilder::new()
                .max_rect(Rect::from_min_max(
                    hero.min + vec2(24.0, 21.0),
                    pos2(right, hero.bottom() - 18.0),
                ))
                .layout(Layout::top_down(Align::Min)),
        );
        info.label(text(game.platform.label(), 13.0, p.muted));
        info.add_space(4.0);
        let title_size = if width > 840.0 { 42.0 } else { 35.0 };
        info.add(
            Label::new(
                RichText::new(&game.title)
                    .font(display(title_size))
                    .extra_letter_spacing(widgets::tracking(title_size))
                    .color(p.text),
            )
            .truncate(),
        )
        .on_hover_text(&game.title);
        info.label(text(
            game.last_played.map_or_else(
                || "Not played yet".into(),
                |time| format!("Last played {}", time_ago(time)),
            ),
            13.0,
            p.muted,
        ));
        info.add_space(12.0);
        info.horizontal_wrapped(|ui| {
            if widgets::pill(
                ui,
                p,
                "Launch game",
                Some(Icon::Play),
                Kind::Primary,
                Size::Normal,
                None,
            )
            .clicked()
            {
                self.handle_game(GameAction::Play, game);
            }
            if widgets::pill(
                ui,
                p,
                if game.favorite {
                    "Favourited"
                } else {
                    "Favourite"
                },
                Some(if game.favorite {
                    Icon::StarFilled
                } else {
                    Icon::Star
                }),
                Kind::Ghost,
                Size::Normal,
                None,
            )
            .clicked()
            {
                self.handle_game(GameAction::Favorite, game);
            }
            ui.menu_button("More", |ui| {
                if ui.button("Remove from library").clicked() {
                    ui.close();
                    self.handle_game(GameAction::Remove, game);
                }
            });
        });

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
            ui.label(strong("Optimize game", 19.0, p.text));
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
            ui.label(strong("Mods and cheats", 19.0, p.text));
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

fn profile_panel(p: &Palette) -> Frame {
    Frame::new()
        .fill(p.glass)
        .stroke(Stroke::new(1.0_f32, p.line))
        .corner_radius(18)
        .inner_margin(egui::Margin::same(18))
}
