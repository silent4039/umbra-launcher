//! Finding installed games: the background scan, its results, and its settings.
//! A child module of `app` so it can use its helpers.

use super::{Umbra, divider, section, setting_row, strong, text, truncated};
use crate::detect::{self, Scan, registry};
use crate::tasks::Pending;
use crate::theme::Palette;
use crate::widgets::{self, Icon, Kind, Size, regular};
use eframe::egui::{self, Align, Color32, Layout, Sense, Ui, pos2, vec2};

#[derive(Default)]
pub(crate) struct Scanner {
    pending: Pending<Scan>,
    /// The player pressed the button, so say something even when nothing changed.
    manual: bool,
    pub(crate) summary: Option<String>,
}

impl Scanner {
    pub(crate) fn busy(&self) -> bool {
        self.pending.busy()
    }
}

impl Umbra {
    /// Starts looking for installed games in the background.
    pub(crate) fn start_scan(&mut self, manual: bool) {
        if self.library.is_err() || self.scanner.busy() {
            return;
        }
        self.scanner.manual = manual;
        let folders = self.preferences.game_folders.clone();
        self.scanner.pending.start(move || {
            let registry = registry::System;
            detect::scan(&detect::Env::system(&registry, folders))
        });
    }

    pub(crate) fn poll_scan(&mut self, ctx: &egui::Context) {
        if self.scanner.busy() {
            ctx.request_repaint_after(std::time::Duration::from_millis(250));
        }
        if !self.scanner.pending.poll() {
            return;
        }
        let Some(scan) = self.scanner.pending.take() else {
            return;
        };
        self.scanner.summary = Some(scan.summary());
        let hidden = self.preferences.hidden_games.clone();
        let Ok(library) = &mut self.library else {
            return;
        };
        let message = match library.sync_detected(&scan.games, &hidden) {
            Ok(synced) => {
                let mut parts = Vec::new();
                match synced.added.as_slice() {
                    [] => {}
                    [one] => parts.push(format!("Found {one}.")),
                    many => parts.push(format!("Found {} new games.", many.len())),
                }
                match synced.removed.as_slice() {
                    [] => {}
                    [one] => parts.push(format!("{one} is no longer installed.")),
                    many => parts.push(format!("{} games are no longer installed.", many.len())),
                }
                if parts.is_empty() && self.scanner.manual {
                    parts.push("Your library is up to date.".into());
                }
                parts.join(" ")
            }
            Err(error) => format!("Could not save the games Umbra found. {error}"),
        };
        if !message.is_empty() {
            self.notify(message);
        }
    }

    /// Remembers that the player removed a found game, so the next scan leaves it out.
    pub(crate) fn hide_found_game(&mut self, ctx: &egui::Context, source: &str) {
        if self
            .preferences
            .hidden_games
            .iter()
            .any(|hidden| hidden == source)
        {
            return;
        }
        let mut next = self.preferences.clone();
        next.hidden_games.push(source.to_owned());
        self.save_preferences(ctx, next);
    }

    pub(crate) fn scan_button(&mut self, ui: &mut Ui, p: &Palette) {
        let busy = self.scanner.busy();
        let clicked = ui
            .add_enabled_ui(!busy && self.library.is_ok(), |ui| {
                widgets::pill(
                    ui,
                    p,
                    if busy { "Scanning" } else { "Find games" },
                    Some(Icon::Refresh),
                    Kind::Ghost,
                    Size::Normal,
                    None,
                )
            })
            .inner
            .on_hover_text("Look for games from Steam, Epic, Xbox and your other stores")
            .clicked();
        if clicked {
            self.start_scan(true);
        }
    }

    pub(crate) fn scan_settings(&mut self, ui: &mut Ui, p: &Palette, width: f32) {
        let mut next = self.preferences.clone();
        let mut scan = false;
        section(ui, p, width, |ui| {
            ui.label(strong("Finding games", 18.0, p.text));
            ui.label(text(
                "Umbra picks up games from Steam, Epic Games, Xbox, GOG, Ubisoft Connect, EA, \
                 Battle.net, Riot, Rockstar, Amazon and itch.io.",
                13.0,
                p.muted,
            ));
            ui.add_space(4.0);
            setting_row(
                ui,
                p,
                "Find games automatically",
                "Look for new and removed games each time Umbra starts.",
                |ui| {
                    widgets::switch(ui, p, &mut next.find_games);
                },
            );
            divider(ui, p);
            let status = if self.scanner.busy() {
                "Looking through your stores and folders...".to_owned()
            } else {
                self.scanner
                    .summary
                    .clone()
                    .unwrap_or_else(|| "Not scanned yet.".to_owned())
            };
            setting_row(ui, p, "Installed games", &status, |ui| {
                ui.add_enabled_ui(!self.scanner.busy(), |ui| {
                    scan = widgets::pill(ui, p, "Scan now", None, Kind::Ghost, Size::Normal, None)
                        .clicked();
                });
            });
            divider(ui, p);
            let mut add_folder = false;
            setting_row(
                ui,
                p,
                "Game folders",
                "Games you downloaded yourself. Each folder inside is one game.",
                |ui| {
                    add_folder = widgets::pill(
                        ui,
                        p,
                        "Add folder",
                        Some(Icon::Folder),
                        Kind::Ghost,
                        Size::Normal,
                        None,
                    )
                    .clicked();
                },
            );
            let mut remove = None;
            for (index, folder) in next.game_folders.iter().enumerate() {
                ui.horizontal(|ui| {
                    let (icon, _) = ui.allocate_exact_size(vec2(18.0, 18.0), Sense::hover());
                    widgets::paint_icon(ui.painter(), icon, Icon::Folder, p.muted);
                    ui.add_space(6.0);
                    let label = folder.display().to_string();
                    let (slot, _) = ui.allocate_exact_size(
                        vec2(ui.available_width() - 48.0, 28.0),
                        Sense::hover(),
                    );
                    let galley = truncated(ui, &label, regular(13.5), p.text, slot.width());
                    ui.painter().galley(
                        pos2(slot.left(), slot.center().y - galley.size().y / 2.0),
                        galley,
                        p.text,
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if widgets::icon_button(
                            ui,
                            p,
                            Icon::Close,
                            28.0,
                            p.muted,
                            Color32::from_white_alpha(10),
                        )
                        .on_hover_text("Stop scanning this folder")
                        .clicked()
                        {
                            remove = Some(index);
                        }
                    });
                });
                ui.add_space(6.0);
            }
            if let Some(index) = remove {
                next.game_folders.remove(index);
                scan = true;
            }
            if add_folder
                && let Some(folder) = rfd::FileDialog::new()
                    .set_title("Choose a folder with games in it")
                    .pick_folder()
                && !next.game_folders.contains(&folder)
            {
                next.game_folders.push(folder);
                scan = true;
            }
            if !next.hidden_games.is_empty() {
                divider(ui, p);
                let count = next.hidden_games.len();
                setting_row(
                    ui,
                    p,
                    "Removed games",
                    &format!(
                        "{count} found game{} you removed stay out of your library.",
                        if count == 1 { "" } else { "s" }
                    ),
                    |ui| {
                        if widgets::pill(ui, p, "Bring back", None, Kind::Ghost, Size::Normal, None)
                            .clicked()
                        {
                            next.hidden_games.clear();
                            scan = true;
                        }
                    },
                );
            }
        });
        if next != self.preferences {
            self.save_preferences(ui.ctx(), next);
        }
        if scan {
            self.start_scan(true);
        }
    }
}
