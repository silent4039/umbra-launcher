//! The Mods page and the mod settings. A child module of `app` so it can use its helpers.

use super::{
    Page, Umbra, divider, empty_state, field_label, heading, input_frame, section, setting_row,
    strong, text, truncated,
};
use crate::mods::nexus::{self, Account, NxmLink};
use crate::mods::store::{GameMods, GameSetup, InstalledMod, ModStore};
use crate::mods::worker::{Event, Job, Worker};
use crate::mods::{RemoteMod, Source, http, inbox, thunderstore};
use crate::theme::Palette;
use crate::widgets::{self, Icon, Kind, Size, regular};
use eframe::egui::{self, Align, Color32, Layout, Margin, Rect, Sense, TextEdit, Ui, pos2, vec2};
use std::path::PathBuf;
use std::time::{Duration, Instant};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Tab {
    Installed,
    Browse,
}

pub(super) struct ModsUi {
    worker: Result<Worker, String>,
    data_directory: Option<PathBuf>,
    custom_data_directory: bool,
    game: Option<String>,
    tab: Tab,
    source: Source,
    query: String,
    results: Vec<RemoteMod>,
    /// The game, source and query the results are for.
    results_for: Option<(String, Source, String)>,
    searching: bool,
    search_error: Option<String>,
    progress: Option<(String, Option<f32>)>,
    busy: usize,
    account: Option<Account>,
    account_error: Option<String>,
    checking_account: bool,
    key_input: String,
    snapshot: Option<(String, GameMods)>,
    dirty: bool,
    draft: Option<GameSetup>,
    confirm_remove: Option<String>,
    checking_updates: bool,
    last_inbox: Instant,
}

impl ModsUi {
    pub(super) fn new(
        ctx: &egui::Context,
        data_directory: Option<PathBuf>,
        custom_data_directory: bool,
    ) -> Self {
        let worker = match &data_directory {
            Some(directory) => ModStore::open(directory.join("mods"))
                .map(|store| {
                    let key = store.nexus_key();
                    Worker::new(store, key, ctx)
                })
                .map_err(|error| error.to_string()),
            None => Err("Your library is unavailable, so mods are too.".into()),
        };
        let mut ui = Self {
            worker,
            data_directory,
            custom_data_directory,
            game: None,
            tab: Tab::Installed,
            source: Source::Nexus,
            query: String::new(),
            results: Vec::new(),
            results_for: None,
            searching: false,
            search_error: None,
            progress: None,
            busy: 0,
            account: None,
            account_error: None,
            checking_account: false,
            key_input: String::new(),
            snapshot: None,
            dirty: true,
            draft: None,
            confirm_remove: None,
            checking_updates: false,
            last_inbox: Instant::now() - Duration::from_secs(5),
        };
        if let Ok(worker) = &ui.worker {
            let key = worker
                .nexus_key
                .lock()
                .map(|key| key.clone())
                .unwrap_or_default();
            if !key.is_empty() {
                ui.checking_account = true;
                worker.send(Job::Validate { key });
            }
        }
        ui
    }

    fn send(&mut self, job: Job) {
        if let Ok(worker) = &self.worker {
            if matches!(
                job,
                Job::Install { .. }
                    | Job::InstallNxm { .. }
                    | Job::Update { .. }
                    | Job::SetEnabled { .. }
                    | Job::Remove { .. }
            ) {
                self.busy += 1;
            }
            worker.send(job);
        }
    }

    fn has_key(&self) -> bool {
        self.worker.as_ref().is_ok_and(|worker| {
            worker
                .nexus_key
                .lock()
                .is_ok_and(|key| !key.trim().is_empty())
        })
    }

    fn premium(&self) -> bool {
        self.account
            .as_ref()
            .is_some_and(|account| account.is_premium)
    }

    fn installed(&self) -> &[InstalledMod] {
        match (&self.snapshot, &self.game) {
            (Some((id, game)), Some(selected)) if id == selected => &game.mods,
            _ => &[],
        }
    }

    fn setup(&self) -> GameSetup {
        match (&self.snapshot, &self.game) {
            (Some((id, game)), Some(selected)) if id == selected => game.setup.clone(),
            _ => GameSetup::default(),
        }
    }
}

impl Umbra {
    /// Handles worker events and Nexus links. Runs every frame on every page.
    pub(super) fn poll_mods(&mut self, ctx: &egui::Context) {
        let events = match &self.mods.worker {
            Ok(worker) => worker.poll(),
            Err(_) => return,
        };
        for event in events {
            match event {
                Event::Account(result) => {
                    self.mods.checking_account = false;
                    match result {
                        Ok(account) => {
                            self.mods.account_error = None;
                            self.mods.account = Some(account);
                        }
                        Err(error) => {
                            self.mods.account = None;
                            self.mods.account_error = Some(error);
                        }
                    }
                }
                Event::Results {
                    game_id,
                    source,
                    query,
                    result,
                } => {
                    if self.mods.results_for == Some((game_id, source, query)) {
                        self.mods.searching = false;
                        match result {
                            Ok(found) => {
                                self.mods.results = found;
                                self.mods.search_error = None;
                            }
                            Err(error) => {
                                self.mods.results.clear();
                                self.mods.search_error = Some(error);
                            }
                        }
                    }
                }
                Event::Progress { label, fraction } => self.mods.progress = Some((label, fraction)),
                Event::Changed => self.mods.dirty = true,
                Event::Done(message) => {
                    self.mods.busy = self.mods.busy.saturating_sub(1);
                    if self.mods.busy == 0 {
                        self.mods.progress = None;
                    }
                    if !message.is_empty() {
                        self.notify(message);
                    }
                }
                Event::Failed(message) => {
                    if self.mods.checking_updates {
                        self.mods.checking_updates = false;
                    } else {
                        self.mods.busy = self.mods.busy.saturating_sub(1);
                    }
                    if self.mods.busy == 0 {
                        self.mods.progress = None;
                    }
                    self.notify(message);
                }
                Event::UpdatesChecked(available) => {
                    self.mods.checking_updates = false;
                    self.notify(match available {
                        0 => "Every mod is up to date.".to_owned(),
                        1 => "1 mod has an update.".to_owned(),
                        n => format!("{n} mods have updates."),
                    });
                }
            }
        }
        if self.mods.busy > 0 {
            ctx.request_repaint_after(Duration::from_millis(250));
        }
        if self.mods.last_inbox.elapsed() >= Duration::from_secs(1) {
            self.mods.last_inbox = Instant::now();
            self.take_nexus_links();
        }
        ctx.request_repaint_after(Duration::from_secs(1));
        self.refresh_snapshot();
    }

    fn take_nexus_links(&mut self) {
        let Some(directory) = self.mods.data_directory.clone() else {
            return;
        };
        for link in inbox::collect(&directory) {
            let Some(link) = NxmLink::parse(&link) else {
                self.notify("Umbra can only install single mod files from Nexus links.".into());
                continue;
            };
            if !self.mods.has_key() {
                self.page = Page::Settings;
                self.notify(
                    "Connect your Nexus Mods account in Settings, then try the download again."
                        .into(),
                );
                continue;
            }
            let game = self.mods.worker.as_ref().ok().and_then(|worker| {
                worker
                    .store
                    .lock()
                    .ok()
                    .and_then(|store| store.game_for_nexus_domain(&link.domain))
            });
            match game {
                Some(game_id) => {
                    self.page = Page::Mods;
                    self.mods.game = Some(game_id.clone());
                    self.mods.tab = Tab::Installed;
                    self.mods.progress = Some(("Getting the mod from Nexus".into(), None));
                    self.mods.send(Job::InstallNxm { game_id, link });
                }
                None => {
                    self.page = Page::Mods;
                    self.notify(format!(
                        "Pick a game and set its Nexus Mods name to {}, then try the download again.",
                        link.domain
                    ));
                }
            }
        }
    }

    fn refresh_snapshot(&mut self) {
        let Some(game_id) = self.mods.game.clone() else {
            return;
        };
        let stale = self
            .mods
            .snapshot
            .as_ref()
            .is_none_or(|(id, _)| *id != game_id);
        if !(self.mods.dirty || stale) {
            return;
        }
        let Ok(worker) = &self.mods.worker else {
            return;
        };
        // The install lane may hold the store while copying files; try again next frame.
        if let Ok(store) = worker.store.try_lock() {
            let game = store.game(&game_id).cloned().unwrap_or_default();
            self.mods.snapshot = Some((game_id, game));
            self.mods.dirty = false;
        }
    }

    /* ---------- Mods page ---------- */

    pub(super) fn open_mods_for(&mut self, game_id: &str) {
        if self.mods.game.as_deref() != Some(game_id) {
            self.mods.game = Some(game_id.to_owned());
            self.mods.dirty = true;
            self.mods.draft = None;
            self.mods.results.clear();
            self.mods.results_for = None;
            self.mods.confirm_remove = None;
        }
        self.page = super::Page::Mods;
    }

    pub(super) fn mods_page(&mut self, ui: &mut Ui, p: &Palette) {
        heading(
            ui,
            p,
            "Mods",
            "Find mods on Nexus Mods and Thunderstore, then switch them on and off in one click.",
        );
        if let Err(error) = &self.mods.worker {
            let error = error.clone();
            empty_state(ui, p, "Mods unavailable", &error, None);
            return;
        }
        let games = self.games().to_vec();
        if games.is_empty() {
            if empty_state(
                ui,
                p,
                "Add a game first",
                "Mods are set up per game. Add one to your library to start modding it.",
                Some("Add a game"),
            ) {
                self.open_add_dialog();
            }
            return;
        }
        if self
            .mods
            .game
            .as_ref()
            .is_none_or(|id| !games.iter().any(|game| &game.id == id))
        {
            self.mods.game = Some(games[0].id.clone());
            self.mods.dirty = true;
            self.mods.draft = None;
        }
        let game_id = self.mods.game.clone().expect("a game is selected");
        let game = games
            .iter()
            .find(|game| game.id == game_id)
            .expect("selected game exists");

        let mut switched = false;
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
            for other in &games {
                if widgets::chip(ui, p, &other.title, None, other.id == game_id).clicked()
                    && other.id != game_id
                {
                    self.mods.game = Some(other.id.clone());
                    self.mods.dirty = true;
                    self.mods.draft = None;
                    self.mods.results.clear();
                    self.mods.results_for = None;
                    self.mods.confirm_remove = None;
                    switched = true;
                }
            }
        });
        if switched {
            // Draw the newly picked game from the next frame, once its mods are loaded.
            ui.ctx().request_repaint();
            return;
        }
        ui.add_space(16.0);

        if let Some((label, fraction)) = self.mods.progress.clone() {
            widgets::glass(p, 18)
                .inner_margin(Margin::symmetric(20, 14))
                .show(ui, |ui| {
                    ui.set_min_width(ui.available_width());
                    let percent = fraction
                        .map(|f| format!("{:.0}%", f * 100.0))
                        .unwrap_or_default();
                    super::split_row(ui, p, &label, &percent);
                    ui.add_space(4.0);
                    match fraction {
                        Some(fraction) => widgets::meter(ui, p, fraction),
                        None => {
                            let t = (ui.input(|i| i.time) * 0.8).fract() as f32;
                            widgets::meter(ui, p, 0.15 + 0.7 * t);
                        }
                    }
                });
            ui.add_space(14.0);
        }

        let setup = self.mods.setup();
        let configured = setup.game_folder.is_some()
            && (!setup.nexus_domain.is_empty() || !setup.thunderstore_community.is_empty());
        if self
            .mods
            .snapshot
            .as_ref()
            .is_some_and(|(id, _)| *id == game_id)
            && !configured
            && self.mods.draft.is_none()
        {
            self.mods.draft = Some(GameSetup {
                game_folder: setup
                    .game_folder
                    .clone()
                    .or_else(|| game.executable.parent().map(PathBuf::from)),
                ..setup.clone()
            });
        }
        if self.mods.draft.is_some() {
            self.setup_form(ui, p, &game_id, &game.title, configured);
            return;
        }
        self.setup_summary(ui, p, &setup);
        ui.add_space(18.0);

        let count = self.mods.installed().len();
        let installed_label = format!("Installed  {count}");
        ui.horizontal(|ui| {
            let mut tab = self.mods.tab;
            widgets::segmented(
                ui,
                p,
                &mut tab,
                &[
                    (Tab::Installed, installed_label.as_str()),
                    (Tab::Browse, "Find mods"),
                ],
            );
            self.mods.tab = tab;
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if self.mods.tab == Tab::Installed && count > 0 {
                    let label = if self.mods.checking_updates {
                        "Checking"
                    } else {
                        "Check for updates"
                    };
                    let clicked = ui
                        .add_enabled_ui(!self.mods.checking_updates, |ui| {
                            widgets::pill(
                                ui,
                                p,
                                label,
                                Some(Icon::Refresh),
                                Kind::Ghost,
                                Size::Normal,
                                None,
                            )
                        })
                        .inner
                        .clicked();
                    if clicked {
                        self.mods.checking_updates = true;
                        self.mods.send(Job::CheckUpdates {
                            game_id: game_id.clone(),
                        });
                    }
                }
            });
        });
        ui.add_space(14.0);
        match self.mods.tab {
            Tab::Installed => self.installed_list(ui, p, &game_id, &setup),
            Tab::Browse => self.browse(ui, p, &game_id, &setup),
        }
    }

    fn setup_summary(&mut self, ui: &mut Ui, p: &Palette, setup: &GameSetup) {
        let folder = setup
            .game_folder
            .as_ref()
            .map(|path| path.display().to_string())
            .unwrap_or_default();
        let mut sources = Vec::new();
        if !setup.nexus_domain.is_empty() {
            sources.push(if setup.nexus_subfolder.is_empty() {
                format!("Nexus Mods: {}", setup.nexus_domain)
            } else {
                format!(
                    "Nexus Mods: {}, into {}",
                    setup.nexus_domain, setup.nexus_subfolder
                )
            });
        }
        if !setup.thunderstore_community.is_empty() {
            sources.push(format!("Thunderstore: {}", setup.thunderstore_community));
        }
        let mut edit = false;
        widgets::glass(p, 18)
            .inner_margin(Margin::symmetric(20, 14))
            .show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                ui.horizontal(|ui| {
                    let (icon, _) = ui.allocate_exact_size(vec2(18.0, 18.0), Sense::hover());
                    widgets::paint_icon(ui.painter(), icon, Icon::Folder, p.muted);
                    let width = ui.available_width() - 130.0;
                    ui.vertical(|ui| {
                        ui.set_width(width);
                        let galley = truncated(ui, &folder, regular(13.5), p.text, width);
                        let (rect, _) =
                            ui.allocate_exact_size(vec2(width, galley.size().y), Sense::hover());
                        ui.painter().galley(rect.min, galley, p.text);
                        ui.label(text(sources.join("   ·   "), 12.5, p.muted));
                    });
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        edit = widgets::pill(
                            ui,
                            p,
                            "Edit setup",
                            None,
                            Kind::Ghost,
                            Size::Small,
                            None,
                        )
                        .clicked();
                    });
                });
            });
        if edit {
            self.mods.draft = Some(setup.clone());
        }
    }

    fn setup_form(
        &mut self,
        ui: &mut Ui,
        p: &Palette,
        game_id: &str,
        title: &str,
        configured: bool,
    ) {
        let mut draft = self.mods.draft.take().expect("a setup is being edited");
        let mut save = false;
        let mut cancel = false;
        let guess = thunderstore::guess_community(title);
        let width = ui.available_width().min(960.0);
        section(ui, p, width, |ui| {
            ui.label(strong(format!("Set up mods for {title}"), 18.0, p.text));
            ui.label(text(
                "Tell Umbra where the game lives and where its mods come from. Fill in one source or both.",
                13.0,
                p.muted,
            ));
            field_label(ui, p, "Game folder");
            let chosen = draft
                .game_folder
                .as_ref()
                .map(|path| path.display().to_string());
            let mut browse = false;
            input_frame(p, chosen.is_some())
                .inner_margin(Margin {
                    left: 14,
                    right: 6,
                    top: 6,
                    bottom: 6,
                })
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        let (icon, _) = ui.allocate_exact_size(vec2(18.0, 18.0), Sense::hover());
                        widgets::paint_icon(ui.painter(), icon, Icon::Folder, p.muted);
                        ui.add_space(4.0);
                        let label = chosen.as_deref().unwrap_or("Choose the game's folder");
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
                            browse = widgets::pill(
                                ui,
                                p,
                                "Browse",
                                None,
                                Kind::Ghost,
                                Size::Small,
                                None,
                            )
                            .clicked();
                        });
                    });
                });
            ui.add_space(4.0);
            ui.label(text(
                "Usually the folder with the game's .exe. Mods are copied in here.",
                12.0,
                p.faint,
            ));
            if browse {
                let mut dialog = rfd::FileDialog::new().set_title("Choose the game folder");
                if let Some(folder) = &draft.game_folder {
                    dialog = dialog.set_directory(folder);
                }
                if let Some(folder) = dialog.pick_folder() {
                    draft.game_folder = Some(folder);
                }
            }
            ui.add_space(6.0);
            ui.columns(2, |columns| {
                text_field(
                    &mut columns[0],
                    p,
                    "Nexus Mods game",
                    &mut draft.nexus_domain,
                    "e.g. skyrimspecialedition",
                    "The name in the game's Nexus link: nexusmods.com/<name>",
                );
                text_field(
                    &mut columns[1],
                    p,
                    "Thunderstore community",
                    &mut draft.thunderstore_community,
                    &format!("e.g. {guess}"),
                    "The name in thunderstore.io/c/<name>. Best for BepInEx games.",
                );
            });
            text_field(
                ui,
                p,
                "Nexus mods go into",
                &mut draft.nexus_subfolder,
                "Leave empty for the game folder",
                "Some games want mods in a subfolder, like Data for Skyrim and Fallout.",
            );
            ui.add_space(20.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 10.0;
                save = widgets::pill(ui, p, "Save setup", None, Kind::Primary, Size::Normal, None)
                    .clicked();
                if configured {
                    cancel = widgets::pill(ui, p, "Cancel", None, Kind::Ghost, Size::Normal, None)
                        .clicked();
                }
            });
        });
        if cancel {
            return;
        }
        if save {
            draft.nexus_domain = draft.nexus_domain.trim().to_lowercase();
            draft.thunderstore_community = draft.thunderstore_community.trim().to_lowercase();
            draft.nexus_subfolder = draft
                .nexus_subfolder
                .trim()
                .trim_matches(['/', '\\'])
                .to_owned();
            let problem = if draft
                .game_folder
                .as_ref()
                .is_none_or(|folder| !folder.is_dir())
            {
                Some("Choose a game folder that exists.")
            } else if draft.nexus_domain.is_empty() && draft.thunderstore_community.is_empty() {
                Some("Fill in a Nexus Mods game or a Thunderstore community.")
            } else if !draft.nexus_domain.is_empty() && !nexus::valid_domain(&draft.nexus_domain) {
                Some(
                    "The Nexus Mods game name uses only letters and numbers, like skyrimspecialedition.",
                )
            } else if !draft.thunderstore_community.is_empty()
                && !thunderstore::valid_community(&draft.thunderstore_community)
            {
                Some(
                    "The Thunderstore community uses letters, numbers and dashes, like lethal-company.",
                )
            } else if !draft.nexus_subfolder.is_empty()
                && crate::mods::deploy::safe_relative(&draft.nexus_subfolder).is_none()
            {
                Some("The mods folder must be inside the game folder.")
            } else {
                None
            };
            if let Some(problem) = problem {
                self.notify(problem.into());
                self.mods.draft = Some(draft);
                return;
            }
            let saved = match &self.mods.worker {
                Ok(worker) => match worker.store.try_lock() {
                    Ok(mut store) => store
                        .save_setup(game_id, draft.clone())
                        .map_err(|e| e.to_string()),
                    Err(_) => Err("Umbra is busy installing. Try again in a moment.".into()),
                },
                Err(error) => Err(error.clone()),
            };
            match saved {
                Ok(()) => {
                    self.mods.dirty = true;
                    self.mods.results_for = None;
                    self.mods.source = if draft.nexus_domain.is_empty() {
                        Source::Thunderstore
                    } else {
                        Source::Nexus
                    };
                    self.notify("Mod setup saved.".into());
                }
                Err(error) => {
                    self.notify(error);
                    self.mods.draft = Some(draft);
                }
            }
            return;
        }
        self.mods.draft = Some(draft);
    }

    fn installed_list(&mut self, ui: &mut Ui, p: &Palette, game_id: &str, setup: &GameSetup) {
        let mods = self.mods.installed().to_vec();
        if mods.is_empty() {
            if empty_state(
                ui,
                p,
                "No mods yet",
                "Find mods for this game and install them in one click.",
                Some("Find mods"),
            ) {
                self.mods.tab = Tab::Browse;
            }
            return;
        }
        let premium = self.mods.premium();
        widgets::glass(p, 20)
            .inner_margin(Margin::symmetric(20, 8))
            .show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                for (index, item) in mods.iter().enumerate() {
                    if index > 0 {
                        divider(ui, p);
                    }
                    ui.push_id(&item.key, |ui| {
                        let height = 64.0;
                        ui.allocate_ui_with_layout(
                            vec2(ui.available_width(), height),
                            Layout::left_to_right(Align::Center),
                            |ui| {
                                ui.set_min_height(height);
                                let actions = if item.update_available() { 330.0 } else { 220.0 };
                                let width = (ui.available_width() - actions).max(120.0);
                                ui.vertical(|ui| {
                                    ui.set_width(width);
                                    ui.add_space(10.0);
                                    let color = if item.enabled { p.text } else { p.muted };
                                    let galley = truncated(ui, &item.name, crate::widgets::semibold(15.0), color, width);
                                    let (rect, _) = ui.allocate_exact_size(vec2(width, galley.size().y), Sense::hover());
                                    ui.painter().galley(rect.min, galley, color);
                                    let mut meta = vec![item.source.label().to_owned()];
                                    if !item.version.is_empty() {
                                        meta.push(format!("v{}", item.version.trim_start_matches(['v', 'V'])));
                                    }
                                    if !item.author.is_empty() {
                                        meta.push(format!("by {}", item.author));
                                    }
                                    let galley = truncated(ui, &meta.join("  ·  "), regular(12.5), p.muted, width);
                                    let (rect, _) = ui.allocate_exact_size(vec2(width, galley.size().y), Sense::hover());
                                    ui.painter().galley(rect.min, galley, p.muted);
                                });
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    ui.spacing_mut().item_spacing.x = 10.0;
                                    if self.mods.confirm_remove.as_deref() == Some(item.key.as_str()) {
                                        if widgets::pill(ui, p, "Remove", None, Kind::Danger, Size::Small, None).clicked() {
                                            self.mods.confirm_remove = None;
                                            self.mods.send(Job::Remove {
                                                game_id: game_id.into(),
                                                key: item.key.clone(),
                                            });
                                        }
                                        if widgets::pill(ui, p, "Keep", None, Kind::Ghost, Size::Small, None).clicked() {
                                            self.mods.confirm_remove = None;
                                        }
                                        return;
                                    }
                                    if widgets::icon_button(ui, p, Icon::Trash, 36.0, p.muted, Color32::from_white_alpha(16))
                                        .on_hover_text("Remove this mod")
                                        .clicked()
                                    {
                                        self.mods.confirm_remove = Some(item.key.clone());
                                    }
                                    if !item.page_url.is_empty()
                                        && widgets::icon_button(ui, p, Icon::External, 36.0, p.muted, Color32::from_white_alpha(16))
                                            .on_hover_text("Open the mod's page")
                                            .clicked()
                                    {
                                        self.open_link(&item.page_url);
                                    }
                                    let mut on = item.enabled;
                                    if widgets::switch(ui, p, &mut on)
                                        .on_hover_text(if item.enabled { "Switch off" } else { "Switch on" })
                                        .clicked()
                                    {
                                        self.mods.send(Job::SetEnabled {
                                            game_id: game_id.into(),
                                            key: item.key.clone(),
                                            enabled: on,
                                        });
                                    }
                                    if item.update_available() {
                                        let latest = item.latest_version.clone().unwrap_or_default();
                                        let label = format!("Update to {}", latest.trim_start_matches(['v', 'V']));
                                        if widgets::pill(ui, p, &label, Some(Icon::Download), Kind::Soft, Size::Small, None)
                                            .clicked()
                                        {
                                            if item.source == Source::Nexus && !premium {
                                                self.open_link(&nexus::files_page(&setup.nexus_domain, &item.remote_id));
                                                self.notify("Press Mod manager download on the newest file and Umbra will update it.".into());
                                            } else {
                                                self.mods.send(Job::Update {
                                                    game_id: game_id.into(),
                                                    key: item.key.clone(),
                                                });
                                            }
                                        }
                                    }
                                });
                            },
                        );
                    });
                }
            });
        ui.add_space(10.0);
        ui.label(text(
            "Switching a mod off takes its files out of the game folder and puts back anything it replaced.",
            12.5,
            p.faint,
        ));
    }

    fn browse(&mut self, ui: &mut Ui, p: &Palette, game_id: &str, setup: &GameSetup) {
        let mut sources = Vec::new();
        if !setup.nexus_domain.is_empty() {
            sources.push((Source::Nexus, Source::Nexus.label()));
        }
        if !setup.thunderstore_community.is_empty() {
            sources.push((Source::Thunderstore, Source::Thunderstore.label()));
        }
        if !sources
            .iter()
            .any(|(source, _)| *source == self.mods.source)
            && let Some((source, _)) = sources.first()
        {
            self.mods.source = *source;
        }
        let source = self.mods.source;
        if source == Source::Nexus && !self.mods.has_key() {
            if sources.len() > 1 {
                ui.horizontal(|ui| {
                    widgets::segmented(ui, p, &mut self.mods.source, &sources);
                });
                ui.add_space(14.0);
            }
            if empty_state(
                ui,
                p,
                "Connect Nexus Mods",
                "Paste your personal API key in Settings so Umbra can search and download for you.",
                Some("Open Settings"),
            ) {
                self.page = Page::Settings;
            }
            return;
        }
        let mut search = false;
        ui.horizontal(|ui| {
            if sources.len() > 1 && widgets::segmented(ui, p, &mut self.mods.source, &sources) {
                search = true;
            }
            let hint = match self.mods.source {
                Source::Nexus => "Search Nexus Mods",
                Source::Thunderstore => "Search Thunderstore",
            };
            let width = (ui.available_width() - 120.0).clamp(200.0, 520.0);
            let response = input_frame(p, false)
                .corner_radius(99)
                .inner_margin(Margin::symmetric(16, 9))
                .show(ui, |ui| {
                    ui.set_width(width - 32.0);
                    ui.horizontal(|ui| {
                        let (icon, _) = ui.allocate_exact_size(vec2(16.0, 16.0), Sense::hover());
                        widgets::paint_icon(ui.painter(), icon, Icon::Search, p.muted);
                        ui.add(
                            TextEdit::singleline(&mut self.mods.query)
                                .frame(false)
                                .font(regular(14.0))
                                .hint_text(text(hint, 14.0, p.faint))
                                .desired_width(f32::INFINITY),
                        )
                    })
                    .inner
                })
                .inner;
            if response.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                search = true;
            }
            if widgets::pill(ui, p, "Search", None, Kind::Primary, Size::Normal, None).clicked() {
                search = true;
            }
        });
        let source = self.mods.source;
        let wanted = (
            game_id.to_owned(),
            source,
            self.mods.query.trim().to_owned(),
        );
        let never_searched = self
            .mods
            .results_for
            .as_ref()
            .is_none_or(|(game, from, _)| game != game_id || *from != source);
        if search || never_searched {
            self.mods.searching = true;
            self.mods.search_error = None;
            self.mods.results_for = Some(wanted.clone());
            self.mods.send(Job::Search {
                game_id: wanted.0,
                source,
                query: wanted.2,
                setup: setup.clone(),
            });
        }
        ui.add_space(8.0);
        let premium = self.mods.premium();
        let note = match source {
            Source::Nexus if premium => "Nexus Premium: installs download straight away.",
            Source::Nexus => {
                "Free Nexus account: Get opens the mod's files. Press Mod manager download there and Umbra installs it."
            }
            Source::Thunderstore => "Packages install with everything they need, like BepInEx.",
        };
        ui.label(text(note, 12.5, p.faint));
        ui.add_space(12.0);
        if self.mods.searching {
            empty_state(ui, p, "Searching", "Looking for mods...", None);
            return;
        }
        if let Some(error) = self.mods.search_error.clone() {
            if empty_state(ui, p, "Search failed", &error, Some("Try again")) {
                self.mods.results_for = None;
            }
            return;
        }
        if self.mods.results.is_empty() {
            empty_state(ui, p, "No mods found", "Try a different search.", None);
            return;
        }
        let results = self.mods.results.clone();
        let installed: Vec<(String, bool)> = self
            .mods
            .installed()
            .iter()
            .map(|item| (item.key.clone(), item.update_available()))
            .collect();
        widgets::glass(p, 20)
            .inner_margin(Margin::symmetric(20, 8))
            .show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                for (index, item) in results.iter().enumerate() {
                    if index > 0 {
                        divider(ui, p);
                    }
                    ui.push_id(&item.id, |ui| {
                        self.result_row(ui, p, game_id, setup, item, &installed, premium);
                    });
                }
            });
    }

    #[allow(clippy::too_many_arguments)]
    fn result_row(
        &mut self,
        ui: &mut Ui,
        p: &Palette,
        game_id: &str,
        setup: &GameSetup,
        item: &RemoteMod,
        installed: &[(String, bool)],
        premium: bool,
    ) {
        let height = 78.0;
        ui.allocate_ui_with_layout(
            vec2(ui.available_width(), height),
            Layout::left_to_right(Align::Center),
            |ui| {
                ui.set_min_height(height);
                let width = (ui.available_width() - 170.0).max(120.0);
                ui.vertical(|ui| {
                    ui.set_width(width);
                    ui.add_space(8.0);
                    let title = truncated(ui, &item.name, crate::widgets::semibold(15.0), p.text, width);
                    let (rect, _) = ui.allocate_exact_size(vec2(width, title.size().y), Sense::hover());
                    ui.painter().galley(rect.min, title, p.text);
                    if !item.summary.is_empty() {
                        let summary = truncated(ui, &item.summary, regular(13.0), p.muted, width);
                        let (rect, _) = ui.allocate_exact_size(vec2(width, summary.size().y), Sense::hover());
                        ui.painter().galley(rect.min, summary, p.muted);
                    }
                    let mut meta = Vec::new();
                    if !item.author.is_empty() {
                        meta.push(format!("by {}", item.author));
                    }
                    if !item.version.is_empty() {
                        meta.push(format!("v{}", item.version.trim_start_matches(['v', 'V'])));
                    }
                    meta.push(format!("{} downloads", compact(item.downloads)));
                    if item.endorsements > 0 {
                        meta.push(match item.source {
                            Source::Nexus => format!("{} endorsements", compact(item.endorsements)),
                            Source::Thunderstore => format!("{} likes", compact(item.endorsements)),
                        });
                    }
                    let meta = truncated(ui, &meta.join("  ·  "), regular(12.0), p.faint, width);
                    let (rect, _) = ui.allocate_exact_size(vec2(width, meta.size().y), Sense::hover());
                    ui.painter().galley(rect.min, meta, p.faint);
                });
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let state = installed.iter().find(|(key, _)| *key == item.key());
                    let nexus_free = item.source == Source::Nexus && !premium;
                    match state {
                        Some((_, false)) => {
                            let (rect, _) = ui.allocate_exact_size(vec2(108.0, 32.0), Sense::hover());
                            paint_installed(ui, p, rect);
                        }
                        _ => {
                            let (label, icon) = match (state.is_some(), nexus_free) {
                                (true, true) => ("Get update", Icon::External),
                                (true, false) => ("Update", Icon::Download),
                                (false, true) => ("Get", Icon::External),
                                (false, false) => ("Install", Icon::Download),
                            };
                            let busy = self.mods.busy > 0 && !nexus_free;
                            let clicked = ui
                                .add_enabled_ui(!busy, |ui| {
                                    widgets::pill(ui, p, label, Some(icon), Kind::Soft, Size::Normal, Some(120.0))
                                })
                                .inner
                                .on_hover_text(if nexus_free {
                                    "Opens the files on Nexus Mods. Press Mod manager download there."
                                } else {
                                    "Download and switch it on"
                                })
                                .clicked();
                            if clicked {
                                if nexus_free {
                                    self.open_link(&nexus::files_page(&setup.nexus_domain, &item.id));
                                } else {
                                    self.mods.progress = Some((format!("Getting {}", item.name), None));
                                    self.mods.send(Job::Install {
                                        game_id: game_id.into(),
                                        item: item.clone(),
                                    });
                                }
                            }
                        }
                    }
                });
            },
        );
    }

    fn open_link(&mut self, url: &str) {
        if let Err(error) = http::open_in_browser(url) {
            self.notify(format!("Could not open your browser. {error}"));
        }
    }

    /* ---------- Settings ---------- */

    pub(super) fn mods_settings(&mut self, ui: &mut Ui, p: &Palette, width: f32) {
        section(ui, p, width, |ui| {
            ui.label(strong("Mods", 18.0, p.text));
            ui.add_space(4.0);
            let status = if self.mods.checking_account {
                "Checking your key...".to_owned()
            } else if let Some(account) = &self.mods.account {
                format!(
                    "Connected as {}{}.",
                    account.name,
                    if account.is_premium { " (Premium)" } else { "" }
                )
            } else if let Some(error) = &self.mods.account_error {
                error.clone()
            } else {
                "Paste your personal API key from your Nexus Mods account.".to_owned()
            };
            let mut connect = false;
            let mut get_key = false;
            let mut forget = false;
            setting_row(ui, p, "Nexus Mods account", &status, |ui| {
                ui.spacing_mut().item_spacing.x = 10.0;
                if self.mods.account.is_some() {
                    forget =
                        widgets::pill(ui, p, "Disconnect", None, Kind::Ghost, Size::Normal, None)
                            .clicked();
                    return;
                }
                connect = ui
                    .add_enabled_ui(!self.mods.checking_account, |ui| {
                        widgets::pill(ui, p, "Connect", None, Kind::Primary, Size::Normal, None)
                    })
                    .inner
                    .clicked();
                let response = input_frame(p, false)
                    .corner_radius(99)
                    .inner_margin(Margin::symmetric(14, 9))
                    .show(ui, |ui| {
                        ui.add(
                            TextEdit::singleline(&mut self.mods.key_input)
                                .password(true)
                                .frame(false)
                                .font(regular(13.5))
                                .hint_text(text("API key", 13.5, p.faint))
                                .desired_width(200.0),
                        )
                    })
                    .inner;
                if response.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                    connect = true;
                }
                get_key = widgets::text_link(ui, p, "Get your key").clicked();
            });
            if get_key {
                self.open_link(nexus::API_KEY_PAGE);
            }
            if connect && !self.mods.key_input.trim().is_empty() {
                self.set_nexus_key(self.mods.key_input.trim().to_owned());
            }
            if forget {
                self.set_nexus_key(String::new());
            }
            divider(ui, p);
            let mut register = false;
            setting_row(
                ui,
                p,
                "Nexus download links",
                "Lets Mod manager download buttons on Nexus Mods install straight into Umbra.",
                |ui| {
                    register = ui
                        .add_enabled_ui(cfg!(windows), |ui| {
                            widgets::pill(ui, p, "Use Umbra", None, Kind::Ghost, Size::Normal, None)
                        })
                        .inner
                        .on_disabled_hover_text("Available on Windows")
                        .clicked();
                },
            );
            if register && let Some(directory) = self.mods.data_directory.clone() {
                match inbox::register_handler(&directory, self.mods.custom_data_directory) {
                    Ok(()) => self.notify("Nexus download links now open in Umbra.".into()),
                    Err(error) => self.notify(error.to_string()),
                }
            }
        });
    }

    fn set_nexus_key(&mut self, key: String) {
        let Ok(worker) = &self.mods.worker else {
            return;
        };
        let saved = worker
            .store
            .lock()
            .map_err(|_| "Mods are unavailable.".to_owned())
            .and_then(|store| store.save_nexus_key(&key).map_err(|e| e.to_string()));
        if let Err(error) = saved {
            self.notify(format!("Could not save your key. {error}"));
            return;
        }
        if let Ok(mut current) = worker.nexus_key.lock() {
            current.clone_from(&key);
        }
        self.mods.key_input.clear();
        self.mods.account = None;
        self.mods.account_error = None;
        self.mods.results_for = None;
        if !key.is_empty() {
            self.mods.checking_account = true;
            worker.send(Job::Validate { key });
        }
    }
}

fn text_field(ui: &mut Ui, p: &Palette, label: &str, value: &mut String, hint: &str, help: &str) {
    field_label(ui, p, label);
    input_frame(p, false).show(ui, |ui| {
        ui.add(
            TextEdit::singleline(value)
                .frame(false)
                .char_limit(120)
                .font(regular(14.0))
                .hint_text(text(hint, 14.0, p.faint))
                .desired_width(f32::INFINITY),
        );
    });
    ui.add_space(4.0);
    ui.label(text(help, 12.0, p.faint));
}

fn paint_installed(ui: &Ui, p: &Palette, rect: Rect) {
    let painter = ui.painter();
    painter.rect_filled(rect, 99, p.accent.gamma_multiply(0.14));
    let icon = Rect::from_center_size(pos2(rect.min.x + 22.0, rect.center().y), vec2(14.0, 14.0));
    widgets::paint_icon(painter, icon, Icon::Check, p.accent);
    painter.text(
        pos2(rect.min.x + 36.0, rect.center().y),
        egui::Align2::LEFT_CENTER,
        "Installed",
        crate::widgets::semibold(13.0),
        p.accent,
    );
}

/// 1234 -> "1.2K", 2500000 -> "2.5M".
fn compact(value: u64) -> String {
    match value {
        0..=999 => value.to_string(),
        1_000..=999_999 => format!("{:.1}K", value as f64 / 1e3).replace(".0K", "K"),
        _ => format!("{:.1}M", value as f64 / 1e6).replace(".0M", "M"),
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn shortens_numbers() {
        assert_eq!(super::compact(999), "999");
        assert_eq!(super::compact(1_200), "1.2K");
        assert_eq!(super::compact(3_000), "3K");
        assert_eq!(super::compact(2_500_000), "2.5M");
    }
}
