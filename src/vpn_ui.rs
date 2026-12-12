use crate::app::{Page, Umbra, divider, strong, text, truncated};
use crate::tasks::Pending;
use crate::theme::Palette;
use crate::vpn::{self, Location, MAX_LOCATIONS, Protocol};
use crate::widgets::{self, Kind, Size, regular};
use eframe::egui::{self, Align, ComboBox, Id, Layout, TextEdit, Ui};
use std::collections::{HashMap, VecDeque};
use std::time::{Duration, Instant};
use uuid::Uuid;

#[derive(Default)]
struct Draft {
    country: String,
    name: String,
    host: String,
    protocol: Protocol,
    error: Option<String>,
}

#[derive(Clone, Copy)]
enum Action {
    Connect,
    Disconnect,
    Remove,
}

#[derive(Default)]
pub struct VpnUi {
    draft: Option<Draft>,
    remove: Option<Location>,
    country: Option<String>,
    pings: HashMap<Uuid, Pending<Result<Option<u32>, String>>>,
    queued: VecDeque<Location>,
    active: Pending<Result<Vec<Uuid>, String>>,
    checked: Option<Instant>,
    initial_pings: bool,
    action: Pending<(Uuid, Action, Result<String, String>)>,
}

impl VpnUi {
    fn request_ping(&mut self, location: &Location) {
        let busy = self.pings.get(&location.id).is_some_and(Pending::busy);
        if !busy && !self.queued.iter().any(|entry| entry.id == location.id) {
            self.queued.push_back(location.clone());
        }
    }

    fn start_action(&mut self, action: Action, location: Location) {
        if matches!(action, Action::Connect) {
            self.queued.clear();
        }
        self.action.start(move || {
            let result = match action {
                Action::Connect => vpn::connect(&location),
                Action::Disconnect => vpn::disconnect(&location),
                Action::Remove => vpn::remove(&location),
            };
            (location.id, action, result)
        });
    }

    fn active_ids(&self) -> Option<&[Uuid]> {
        self.active.value()?.as_ref().ok().map(Vec::as_slice)
    }

    fn ping_text(&self, location: &Location) -> String {
        if self.queued.iter().any(|entry| entry.id == location.id)
            || self.pings.get(&location.id).is_some_and(Pending::busy)
        {
            return "Checking ping…".into();
        }
        match self.pings.get(&location.id).and_then(Pending::value) {
            Some(Ok(Some(0))) => "<1 ms".into(),
            Some(Ok(Some(ms))) => format!("{ms} ms"),
            Some(Ok(None)) => "No ping reply".into(),
            Some(Err(error)) => error.clone(),
            None => "Ping not checked".into(),
        }
    }
}

impl Umbra {
    pub(crate) fn poll_vpn(&mut self, ctx: &egui::Context) {
        let on_network = self.page == Page::Network;
        self.vpn.active.poll();
        for pending in self.vpn.pings.values_mut() {
            pending.poll();
        }
        if on_network && !self.vpn.initial_pings && self.vpn.active_ids() == Some(&[]) {
            self.vpn.initial_pings = true;
            for location in &self.preferences.vpn_locations {
                self.vpn.request_ping(location);
            }
        }
        let running = self
            .vpn
            .pings
            .values()
            .filter(|pending| pending.busy())
            .count();
        if self.vpn.active_ids() == Some(&[]) && !self.vpn.action.busy() {
            for _ in running..4 {
                let Some(location) = self.vpn.queued.pop_front() else {
                    break;
                };
                self.vpn
                    .pings
                    .entry(location.id)
                    .or_default()
                    .start(move || vpn::ping(&location));
            }
        }
        if self.vpn.action.poll()
            && let Some((id, action, result)) = self.vpn.action.take()
        {
            self.vpn.checked = None;
            self.vpn.active = Pending::default();
            if let Ok(message) = &result
                && matches!(action, Action::Remove)
            {
                let mut next = self.preferences.clone();
                next.vpn_locations.retain(|location| location.id != id);
                if self.save_preferences(ctx, next) {
                    self.vpn.pings.remove(&id);
                    self.vpn.queued.retain(|entry| entry.id != id);
                    self.notify(message.clone());
                }
            } else {
                self.notify(result.unwrap_or_else(|error| error));
            }
        }
        if on_network
            && !self.vpn.active.busy()
            && self
                .vpn
                .checked
                .is_none_or(|at| at.elapsed() >= Duration::from_secs(2))
        {
            self.vpn.checked = Some(Instant::now());
            self.vpn.active.start(vpn::active);
        }
        if self.vpn.active.busy()
            || self.vpn.action.busy()
            || self.vpn.pings.values().any(Pending::busy)
            || !self.vpn.queued.is_empty()
        {
            ctx.request_repaint_after(Duration::from_millis(160));
        }
    }

    pub(crate) fn vpn_card(&mut self, ui: &mut Ui, p: &Palette) {
        let mut locations = self.preferences.vpn_locations.clone();
        locations.sort_by_cached_key(|location| {
            (
                location.country.to_lowercase(),
                location.name.to_lowercase(),
                location.host.clone(),
            )
        });
        let mut countries: Vec<_> = locations
            .iter()
            .map(|location| location.country.clone())
            .collect();
        countries.dedup_by(|a, b| a.eq_ignore_ascii_case(b));
        if self.vpn.country.as_ref().is_some_and(|choice| {
            !countries
                .iter()
                .any(|country| country.eq_ignore_ascii_case(choice))
        }) {
            self.vpn.country = None;
        }
        let active = self.vpn.active_ids().map(<[Uuid]>::to_vec);
        let check_allowed = active.as_deref() == Some(&[]) && !self.vpn.action.busy();
        let mut check_all = false;
        let mut add = false;
        let mut action = None;
        let mut check = None;
        widgets::glass(p, 20).inner_margin(egui::Margin::same(20)).show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.horizontal_wrapped(|ui| {
                ui.label(strong("VPN locations", 21.0, p.text));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    add = ui.add_enabled_ui(self.library.is_ok() && locations.len() < MAX_LOCATIONS, |ui| {
                        widgets::pill(ui, p, "Add VPN server", Some(widgets::Icon::Plus), Kind::Primary, Size::Small, None)
                    }).inner.clicked();
                });
            });
            ui.label(text("Use Windows VPN with your own IKEv2 or SSTP servers. Enter credentials in the Windows connection dialog.", 13.0, p.muted));
            if locations.is_empty() {
                ui.add_space(12.0);
                ui.label(strong("No servers added", 15.0, p.text));
                ui.label(text("Add a country and the server address from your VPN provider or your own gateway.", 13.0, p.muted));
                return;
            }
            ui.add_space(12.0);
            ui.horizontal_wrapped(|ui| {
                ComboBox::from_id_salt("vpn-country").selected_text(self.vpn.country.as_deref().unwrap_or("All countries")).show_ui(ui, |ui| {
                    ui.selectable_value(&mut self.vpn.country, None, "All countries");
                    for country in &countries {
                        ui.selectable_value(&mut self.vpn.country, Some(country.to_owned()), country);
                    }
                });
                check_all = ui.add_enabled_ui(check_allowed, |ui| widgets::pill(ui, p, "Check pings", None, Kind::Ghost, Size::Small, None)).inner.clicked();
            });
            if let Some(Err(error)) = self.vpn.active.value() {
                ui.label(text(error, 13.0, p.muted));
            } else if active.as_ref().is_some_and(|ids| !ids.is_empty()) {
                ui.label(text("Disconnect the active VPN to switch countries or measure ping again.", 12.5, p.muted));
            } else {
                ui.label(text("Ping measures the VPN server before connecting. Some servers block ping.", 12.5, p.muted));
            }
            let matches_country = |location: &Location| self.vpn.country.as_ref().is_none_or(|country| location.country.eq_ignore_ascii_case(country));
            // Keep the active connection visible even when another country is selected.
            for location in locations.iter().filter(|location| matches_country(location) || active.as_ref().is_some_and(|ids| ids.contains(&location.id))) {
                let connected = active.as_ref().is_some_and(|ids| ids.contains(&location.id));
                ui.add_space(6.0);
                divider(ui, p);
                ui.add_space(6.0);
                ui.push_id(location.id, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        ui.allocate_ui_with_layout(egui::vec2((ui.available_width() * 0.40).max(170.0), 32.0), Layout::top_down(Align::Min), |ui| {
                            let title = location.title();
                            ui.add(egui::Label::new(strong(&title, 15.0, p.text)).truncate()).on_hover_text(title);
                            ui.add(egui::Label::new(text(format!("{} · {}", location.host, location.protocol.label()), 12.0, p.muted)).truncate()).on_hover_text(&location.host);
                        });
                        ui.label(text(self.vpn.ping_text(location), 13.0, p.muted));
                        if connected {
                            ui.label(strong("Connected", 12.5, p.accent));
                        }
                        if ui.add_enabled_ui(check_allowed || (connected && !self.vpn.action.busy()), |ui| {
                            widgets::pill(ui, p, if connected { "Disconnect" } else { "Connect" }, None, if connected { Kind::Ghost } else { Kind::Primary }, Size::Small, None)
                        }).inner.clicked() {
                            action = Some((if connected { Action::Disconnect } else { Action::Connect }, location.clone()));
                        }
                        if ui.add_enabled_ui(check_allowed, |ui| {
                            widgets::pill(ui, p, "Ping", None, Kind::Ghost, Size::Small, None)
                        }).inner.clicked() {
                            check = Some(location.clone());
                        }
                        if ui.add_enabled_ui(!connected && !self.vpn.action.busy() && active.is_some(), |ui| {
                            widgets::pill(ui, p, "Remove", None, Kind::Ghost, Size::Small, None)
                        }).inner.clicked() {
                            action = Some((Action::Remove, location.clone()));
                        }
                    });
                });
            }
        });
        if add {
            self.vpn.draft = Some(Draft::default());
        }
        if check_all {
            let country = self.vpn.country.clone();
            for location in locations.iter().filter(|location| {
                country
                    .as_ref()
                    .is_none_or(|name| location.country.eq_ignore_ascii_case(name))
            }) {
                self.vpn.request_ping(location);
            }
        }
        if let Some(location) = check {
            self.vpn.request_ping(&location);
        }
        if let Some((action, location)) = action {
            if matches!(action, Action::Remove) {
                self.vpn.remove = Some(location);
            } else {
                self.vpn.start_action(action, location);
            }
        }
    }

    pub(crate) fn vpn_dialogs(&mut self, ctx: &egui::Context, p: &Palette) {
        if let Some(mut draft) = self.vpn.draft.take() {
            let response = egui::Modal::new(Id::new("add-vpn-location")).show(ctx, |ui| {
                ui.set_width(400.0);
                ui.label(strong("Add VPN server", 22.0, p.text));
                ui.label(text(
                    "Use the server address and protocol listed by your provider.",
                    13.0,
                    p.muted,
                ));
                for (label, hint, value, limit) in [
                    ("Country", "United Kingdom", &mut draft.country, 50),
                    ("Location label (optional)", "London", &mut draft.name, 50),
                    (
                        "Server hostname or IP",
                        "vpn.example.com",
                        &mut draft.host,
                        255,
                    ),
                ] {
                    ui.add_space(6.0);
                    let label = ui.label(text(label, 13.0, p.text));
                    ui.add(
                        TextEdit::singleline(value)
                            .font(regular(14.0))
                            .hint_text(hint)
                            .desired_width(375.0)
                            .char_limit(limit),
                    )
                    .labelled_by(label.id);
                }
                ui.add_space(6.0);
                ui.label(text("VPN protocol", 13.0, p.text));
                ComboBox::from_id_salt("vpn-protocol")
                    .selected_text(draft.protocol.label())
                    .show_ui(ui, |ui| {
                        for protocol in [Protocol::Ikev2, Protocol::Sstp] {
                            ui.selectable_value(&mut draft.protocol, protocol, protocol.label());
                        }
                    });
                if let Some(error) = &draft.error {
                    ui.label(text(error, 13.0, p.text));
                }
                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    let submit = widgets::pill(
                        ui,
                        p,
                        "Save server",
                        None,
                        Kind::Primary,
                        Size::Normal,
                        None,
                    )
                    .clicked();
                    let cancel =
                        widgets::pill(ui, p, "Cancel", None, Kind::Ghost, Size::Normal, None)
                            .clicked();
                    (submit, cancel)
                })
                .inner
            });
            let (submit, cancel) = response.inner;
            if submit {
                let result =
                    Location::new(&draft.country, &draft.name, &draft.host, draft.protocol)
                        .and_then(|location| {
                            let known = &self.preferences.vpn_locations;
                            if known.len() >= MAX_LOCATIONS {
                                return Err(format!(
                                    "You can save up to {MAX_LOCATIONS} VPN servers."
                                ));
                            }
                            if known.iter().any(|old| {
                                old.host == location.host && old.protocol == location.protocol
                            }) {
                                return Err("This server and protocol are already saved.".into());
                            }
                            Ok(location)
                        });
                match result {
                    Ok(location) => {
                        let mut next = self.preferences.clone();
                        next.vpn_locations.push(location.clone());
                        if self.save_preferences(ctx, next) {
                            self.vpn.country = Some(location.country.clone());
                            if self.vpn.active_ids() == Some(&[]) {
                                self.vpn.request_ping(&location);
                            }
                            self.notify(format!("Added {}.", location.title()));
                            return;
                        }
                        draft.error = Some("Could not save this VPN location.".into());
                    }
                    Err(error) => draft.error = Some(error),
                }
            }
            if !cancel && !response.should_close() {
                self.vpn.draft = Some(draft);
            }
        }
        if let Some(location) = self.vpn.remove.take() {
            let response = egui::Modal::new(Id::new("remove-vpn-location")).show(ctx, |ui| {
                ui.label(strong("Remove VPN server?", 20.0, p.text));
                ui.label(truncated(
                    ui,
                    &location.title(),
                    regular(14.0),
                    p.muted,
                    380.0,
                ));
                ui.label(text(
                    "This also removes its Windows VPN profile and saved credentials.",
                    13.0,
                    p.muted,
                ));
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    let remove = widgets::pill(
                        ui,
                        p,
                        "Remove server",
                        None,
                        Kind::Danger,
                        Size::Small,
                        None,
                    )
                    .clicked();
                    let cancel =
                        widgets::pill(ui, p, "Cancel", None, Kind::Ghost, Size::Small, None)
                            .clicked();
                    (remove, cancel)
                })
                .inner
            });
            let (remove, cancel) = response.inner;
            if remove {
                self.vpn.start_action(Action::Remove, location);
            } else if !cancel && !response.should_close() {
                self.vpn.remove = Some(location);
            }
        }
    }
}
