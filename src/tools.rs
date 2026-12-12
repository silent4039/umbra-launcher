//! The Boost, Network and System pages, and the background work behind them.

use crate::app::{
    Umbra, divider, eyebrow, fraction, gib, heading, split_row, strong, text, truncated,
};
use crate::boost::{self, HIGH_PERFORMANCE, Outcome, PowerPlan};
use crate::network::{self, DnsPreset, Prober, REGIONS, RegionStats};
use crate::tasks::Pending;
use crate::theme::Palette;
use crate::widgets::{self, Kind, Size, display, regular, semibold};
use eframe::egui::{
    self, Align, Align2, Color32, CursorIcon, Frame, Id, Layout, Margin, Rect, RichText, Sense,
    Stroke, StrokeKind, Ui, pos2, vec2,
};
use std::time::{Duration, Instant};

const GOOD_PING: f32 = 60.0;
const OKAY_PING: f32 = 120.0;

#[derive(Default)]
pub struct Tools {
    plans: Pending<Outcome<Vec<PowerPlan>>>,
    plan_change: Pending<Outcome<String>>,
    game_mode: Pending<Outcome<bool>>,
    game_mode_change: Pending<Outcome<bool>>,
    cleanup: Pending<Outcome<u64>>,
    last_cleanup: Option<String>,
    session: Pending<Outcome<Option<String>>>,
    restore: Pending<Outcome<()>>,
    previous_plan: Option<String>,
    boosted: bool,
    prober: Prober,
    dns_current: Pending<Outcome<String>>,
    dns_bench: Pending<Vec<(String, Option<f32>)>>,
    dns_change: Pending<Outcome<String>>,
    dns_choice: DnsPreset,
    flush: Pending<Outcome<String>>,
    warp_status: Pending<Outcome<bool>>,
    warp_action: Pending<Outcome<String>>,
    tunnel_status: Pending<bool>,
    tunnel_action: Pending<Outcome<String>>,
    status_checked: Option<Instant>,
    processes_by_cpu: bool,
    ending: Option<String>,
}

impl Tools {
    /// Switches to the fastest power plan and raises the game's priority.
    pub fn start_game_boost(&mut self, pid: u32) {
        if self.session.busy()
            || self.boosted
            || self.restore.busy()
            || self.previous_plan.is_some()
        {
            return;
        }
        self.session.start(move || {
            let plans = boost::power_plans()?;
            let previous = plans
                .iter()
                .find(|plan| plan.active)
                .map(|plan| plan.guid.clone())
                .ok_or("Could not identify the active power plan.")?;
            let target = plans
                .iter()
                .find(|plan| plan.name.to_lowercase().contains("ultimate"))
                .map_or_else(|| HIGH_PERFORMANCE.to_owned(), |plan| plan.guid.clone());
            if previous != target {
                boost::set_power_plan(&target)?;
            }
            // Give the game a moment to start before raising its priority.
            std::thread::sleep(Duration::from_secs(2));
            let _ = boost::raise_priority(pid);
            Ok((previous != target).then_some(previous))
        });
    }

    pub fn restore_on_exit(&mut self) {
        let original = self
            .previous_plan
            .take()
            .or_else(|| self.session.wait()?.ok().flatten());
        if let Some(original) = original
            && !matches!(self.restore.wait(), Some(Ok(())))
            && let Err(error) = boost::set_power_plan(&original)
        {
            eprintln!("Umbra could not restore the power plan: {error}");
        }
    }
}

fn finished<T: Send + 'static>(pending: &mut Pending<T>) -> Option<T> {
    if pending.poll() { pending.take() } else { None }
}

impl Umbra {
    /// Collects finished background work and turns it into messages.
    pub(crate) fn poll_tools(&mut self, ctx: &egui::Context) {
        let mut messages = Vec::new();
        let tools = &mut self.tools;
        if let Some(result) = finished(&mut tools.plan_change) {
            messages.push(result.unwrap_or_else(|error| error));
            tools.plans = Pending::default();
        }
        if let Some(result) = finished(&mut tools.game_mode_change) {
            match result {
                Ok(on) => messages.push(format!(
                    "Game Mode turned {}.",
                    if on { "on" } else { "off" }
                )),
                Err(error) => messages.push(format!("Could not change Game Mode. {error}")),
            }
            tools.game_mode = Pending::default();
        }
        if let Some(result) = finished(&mut tools.cleanup) {
            let message = match result {
                Ok(bytes) => format!("Freed {}.", size(bytes)),
                Err(error) => error,
            };
            tools.last_cleanup = Some(message.clone());
            messages.push(message);
        }
        if let Some(result) = finished(&mut tools.session) {
            match result {
                Ok(previous) => {
                    tools.previous_plan = previous;
                    tools.boosted = true;
                    tools.plans = Pending::default();
                    messages.push("Game Boost is active.".into());
                }
                Err(error) => messages.push(format!("Game Boost could not start. {error}")),
            }
        }
        if tools.boosted && self.children.is_empty() {
            tools.boosted = false;
            if let Some(previous) = tools.previous_plan.clone() {
                tools
                    .restore
                    .start(move || boost::set_power_plan(&previous));
            }
        }
        if let Some(result) = finished(&mut tools.restore) {
            match result {
                Ok(()) => {
                    tools.previous_plan = None;
                    messages.push("Your previous power plan was restored.".into());
                }
                Err(error) => messages.push(format!(
                    "Could not restore your previous power plan. {error}"
                )),
            }
            tools.plans = Pending::default();
        }
        for pending in [
            &mut tools.dns_change,
            &mut tools.flush,
            &mut tools.warp_action,
            &mut tools.tunnel_action,
        ] {
            if let Some(result) = finished(pending) {
                messages.push(result.unwrap_or_else(|error| error));
                tools.status_checked = None;
            }
        }
        for pending in [
            &mut tools.plans as &mut dyn Pollable,
            &mut tools.game_mode,
            &mut tools.dns_current,
            &mut tools.dns_bench,
            &mut tools.warp_status,
            &mut tools.tunnel_status,
        ] {
            pending.refresh();
        }
        let busy = tools.plans.busy()
            || tools.plan_change.busy()
            || tools.game_mode.busy()
            || tools.game_mode_change.busy()
            || tools.cleanup.busy()
            || tools.session.busy()
            || tools.restore.busy()
            || tools.dns_current.busy()
            || tools.dns_bench.busy()
            || tools.dns_change.busy()
            || tools.flush.busy()
            || tools.warp_status.busy()
            || tools.warp_action.busy()
            || tools.tunnel_status.busy()
            || tools.tunnel_action.busy();
        if busy {
            ctx.request_repaint_after(Duration::from_millis(200));
        }
        for message in messages {
            self.notify(message);
        }
    }

    /* ---------- Boost ---------- */

    pub(crate) fn boost_page(&mut self, ui: &mut Ui, p: &Palette) {
        if !self.tools.plans.started() {
            self.tools.plans.start(boost::power_plans);
        }
        if !self.tools.game_mode.started() {
            self.tools.game_mode.start(boost::game_mode);
        }
        self.monitor.want_processes();
        heading(
            ui,
            p,
            "Boost",
            "Real Windows tweaks that help games run smoother. Nothing changes until you turn it on.",
        );
        self.game_boost_card(ui, p);
        ui.add_space(16.0);
        if ui.available_width() >= 900.0 {
            ui.columns(2, |columns| {
                self.power_card(&mut columns[0], p);
                columns[0].add_space(16.0);
                self.game_mode_card(&mut columns[0], p);
                self.memory_card(&mut columns[1], p);
                columns[1].add_space(16.0);
                self.cleanup_card(&mut columns[1], p);
            });
        } else {
            self.power_card(ui, p);
            ui.add_space(16.0);
            self.memory_card(ui, p);
            ui.add_space(16.0);
            self.game_mode_card(ui, p);
            ui.add_space(16.0);
            self.cleanup_card(ui, p);
        }
    }

    fn game_boost_card(&mut self, ui: &mut Ui, p: &Palette) {
        let mut on = self.preferences.boost_games;
        let running = self.tools.boosted;
        Frame::new()
            .fill(p.glass)
            .stroke(Stroke::new(1.0_f32, if on { p.accent.gamma_multiply(0.45) } else { p.line }))
            .corner_radius(24)
            .inner_margin(Margin::symmetric(28, 24))
            .show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                ui.horizontal(|ui| {
                    let (badge, _) = ui.allocate_exact_size(vec2(52.0, 52.0), Sense::hover());
                    ui.painter().circle_filled(badge.center(), 26.0, p.accent.gamma_multiply(if on { 0.2 } else { 0.08 }));
                    widgets::paint_icon(
                        ui.painter(),
                        Rect::from_center_size(badge.center(), vec2(24.0, 24.0)),
                        widgets::Icon::Bolt,
                        if on { p.accent } else { p.muted },
                    );
                    ui.add_space(12.0);
                    ui.vertical(|ui| {
                        ui.label(eyebrow(if running { "GAME BOOST · ACTIVE" } else { "GAME BOOST" }, p));
                        ui.add_space(4.0);
                        ui.label(RichText::new("Boost every game you launch").font(display(24.0)).extra_letter_spacing(widgets::tracking(24.0)).color(p.text));
                        ui.add_space(2.0);
                        ui.label(text(
                            "When you press Play, Umbra switches to the fastest power plan and gives the game high CPU priority. Your normal plan comes back when the game closes.",
                            13.5,
                            p.muted,
                        ));
                    });
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        widgets::switch(ui, p, &mut on);
                    });
                });
            });
        if on != self.preferences.boost_games {
            let mut next = self.preferences.clone();
            next.boost_games = on;
            self.save_preferences(ui.ctx(), next);
        }
    }

    fn power_card(&mut self, ui: &mut Ui, p: &Palette) {
        let mut chosen = None;
        let mut unlock = false;
        let busy = self.tools.plan_change.busy() || self.tools.plans.busy();
        card(
            ui,
            p,
            "Power plan",
            "High performance keeps your CPU at full speed instead of saving power.",
            |ui| match self.tools.plans.value() {
                None => {
                    ui.label(text("Reading power plans…", 13.0, p.muted));
                }
                Some(Err(error)) => {
                    ui.label(text(error, 13.0, p.muted));
                }
                Some(Ok(plans)) => {
                    for plan in plans {
                        if option_row(
                            ui,
                            p,
                            &plan.name,
                            plan.active,
                            plan.active.then_some("Active"),
                        )
                        .clicked()
                            && !plan.active
                            && !busy
                        {
                            chosen = Some(plan.clone());
                        }
                    }
                    if !plans
                        .iter()
                        .any(|plan| plan.name.to_lowercase().contains("ultimate"))
                    {
                        ui.add_space(10.0);
                        unlock = ui
                            .add_enabled_ui(!busy, |ui| {
                                widgets::pill(
                                    ui,
                                    p,
                                    "Unlock Ultimate Performance",
                                    Some(widgets::Icon::Bolt),
                                    Kind::Ghost,
                                    Size::Small,
                                    None,
                                )
                            })
                            .inner
                            .on_hover_text(
                                "Adds Windows' hidden top-speed power plan and switches to it",
                            )
                            .clicked();
                    }
                }
            },
        );
        if let Some(plan) = chosen {
            self.tools.plan_change.start(move || {
                boost::set_power_plan(&plan.guid).map(|()| format!("Switched to {}.", plan.name))
            });
        } else if unlock {
            self.tools
                .plan_change
                .start(|| boost::unlock_ultimate().map(|name| format!("Switched to {name}.")));
        }
    }

    fn game_mode_card(&mut self, ui: &mut Ui, p: &Palette) {
        let current = match self.tools.game_mode.value() {
            Some(Ok(on)) => Some(*on),
            _ => None,
        };
        let error = match self.tools.game_mode.value() {
            Some(Err(error)) => Some(error.clone()),
            _ => None,
        };
        let mut next = current.unwrap_or(false);
        card(
            ui,
            p,
            "Windows Game Mode",
            "Windows puts the game first and holds back updates and notifications while you play.",
            |ui| {
                ui.horizontal(|ui| {
                    let status = match (current, &error) {
                        (Some(true), _) => "On".to_owned(),
                        (Some(false), _) => "Off".to_owned(),
                        (None, Some(error)) => error.clone(),
                        (None, None) => "Checking…".to_owned(),
                    };
                    ui.label(strong(status, 14.0, p.text));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.add_enabled_ui(
                            current.is_some() && !self.tools.game_mode_change.busy(),
                            |ui| {
                                widgets::switch(ui, p, &mut next);
                            },
                        );
                    });
                });
            },
        );
        if current.is_some_and(|on| on != next) {
            self.tools
                .game_mode_change
                .start(move || boost::set_game_mode(next).map(|()| next));
        }
    }

    fn memory_card(&mut self, ui: &mut Ui, p: &Palette) {
        let apps = self.monitor.top_processes(false, 6);
        let sample = self.monitor.sample();
        let free = gib(sample.memory_available);
        let mut end = None;
        card(
            ui,
            p,
            "Free up memory",
            &format!("{free} free right now. Close apps you don't need before you play."),
            |ui| {
                if apps.is_empty() {
                    ui.label(text("Reading running apps…", 13.0, p.muted));
                }
                for app in &apps {
                    if app_row(ui, p, &app.name, &size(app.memory), None) {
                        end = Some(app.name.clone());
                    }
                }
            },
        );
        if end.is_some() {
            self.tools.ending = end;
        }
    }

    fn cleanup_card(&mut self, ui: &mut Ui, p: &Palette) {
        let busy = self.tools.cleanup.busy();
        let mut clean = false;
        let last = self.tools.last_cleanup.clone();
        card(
            ui,
            p,
            "Clean temporary files",
            "Deletes temp files older than a day to free disk space. Files in use are skipped.",
            |ui| {
                ui.horizontal(|ui| {
                    clean = ui
                        .add_enabled_ui(!busy, |ui| {
                            widgets::pill(
                                ui,
                                p,
                                if busy { "Cleaning…" } else { "Clean now" },
                                None,
                                Kind::Primary,
                                Size::Normal,
                                None,
                            )
                        })
                        .inner
                        .clicked();
                    if let Some(last) = &last {
                        ui.add_space(8.0);
                        ui.label(text(last, 13.0, p.muted));
                    }
                });
            },
        );
        if clean {
            self.tools.cleanup.start(boost::clean_temp);
        }
    }

    /* ---------- Network ---------- */

    pub(crate) fn network_page(&mut self, ui: &mut Ui, p: &Palette) {
        self.tools.prober.keep_alive();
        ui.ctx().request_repaint_after(Duration::from_millis(500));
        let stale = self
            .tools
            .status_checked
            .is_none_or(|time| time.elapsed() > Duration::from_secs(10));
        if stale {
            self.tools.status_checked = Some(Instant::now());
            if !self.tools.warp_status.busy() {
                self.tools.warp_status = Pending::default();
                self.tools.warp_status.start(network::warp_connected);
            }
            if let Some(config) = self.preferences.vpn_config.clone() {
                self.tools.tunnel_status = Pending::default();
                self.tools
                    .tunnel_status
                    .start(move || network::tunnel_running(&config));
            }
            if !self.tools.dns_current.started() {
                self.tools.dns_current.start(network::current_dns);
            }
        }
        heading(
            ui,
            p,
            "Network",
            "Find your fastest region, test your DNS and connect a free VPN.",
        );
        let regions = self.tools.prober.regions();
        let best = best_region(&regions);
        let ping_value = best
            .and_then(|index| regions[index].latest().or(regions[index].average()))
            .map_or_else(|| "…".to_owned(), millis);
        let ping_detail = best
            .map_or("Measuring…", |index| REGIONS[index].0)
            .to_owned();
        let ping_history: Vec<f32> = best
            .map(|index| {
                regions[index]
                    .history
                    .iter()
                    .map(|value| value.unwrap_or(0.0))
                    .collect()
            })
            .unwrap_or_default();
        let download: Vec<f32> = self.monitor.download_history.iter().copied().collect();
        let upload: Vec<f32> = self.monitor.upload_history.iter().copied().collect();
        let peak = download
            .iter()
            .chain(&upload)
            .copied()
            .fold(64.0 * 1024.0, f32::max);
        let (down_rate, up_rate) = (self.monitor.download_rate, self.monitor.upload_rate);
        let ping_max = ping_history.iter().copied().fold(80.0, f32::max);
        stat_row(ui, |cells| {
            graph_card(
                &mut cells[0],
                p,
                "Best ping",
                &ping_value,
                &ping_detail,
                &ping_history,
                ping_max,
                p.accent,
            );
            graph_card(
                &mut cells[1],
                p,
                "Download",
                &rate(down_rate),
                "Across all adapters",
                &download,
                peak,
                p.accent,
            );
            graph_card(
                &mut cells[2],
                p,
                "Upload",
                &rate(up_rate),
                "Across all adapters",
                &upload,
                peak,
                p.accent.gamma_multiply(0.7),
            );
        });
        ui.add_space(16.0);
        self.regions_card(ui, p, &regions, best);
        ui.add_space(16.0);
        if ui.available_width() >= 900.0 {
            ui.columns(2, |columns| {
                self.dns_card(&mut columns[0], p);
                self.vpn_card(&mut columns[1], p);
            });
        } else {
            self.dns_card(ui, p);
            ui.add_space(16.0);
            self.vpn_card(ui, p);
        }
    }

    fn regions_card(
        &mut self,
        ui: &mut Ui,
        p: &Palette,
        regions: &[RegionStats],
        best: Option<usize>,
    ) {
        card(
            ui,
            p,
            "Game regions",
            "Live round trips to the cloud data centres most game servers run in. Pick the region with the lowest ping in your game's settings.",
            |ui| {
                let width = ui.available_width();
                let columns = [0.0, 0.34, 0.47, 0.58, 0.69, 0.78];
                let header = |ui: &mut Ui| {
                    let (row, _) = ui.allocate_exact_size(vec2(width, 24.0), Sense::hover());
                    for (label, at) in [
                        ("Region", 0.0),
                        ("Ping", columns[1]),
                        ("Average", columns[2]),
                        ("Jitter", columns[3]),
                        ("Loss", columns[4]),
                        ("Last minute", columns[5]),
                    ] {
                        ui.painter().text(
                            pos2(
                                row.left() + width * at + if at == 0.0 { 22.0 } else { 0.0 },
                                row.center().y,
                            ),
                            Align2::LEFT_CENTER,
                            label,
                            semibold(11.5),
                            p.faint,
                        );
                    }
                };
                header(ui);
                for (index, ((name, _), stats)) in REGIONS.iter().zip(regions).enumerate() {
                    let (row, _) = ui.allocate_exact_size(vec2(width, 40.0), Sense::hover());
                    let painter = ui.painter();
                    painter.hline(row.x_range(), row.top(), Stroke::new(1.0_f32, p.line));
                    let latest = stats.latest();
                    let color = match latest {
                        Some(ms) => widgets::quality_color(ms < GOOD_PING, ms < OKAY_PING),
                        None if stats.history.is_empty() => p.faint,
                        None => widgets::quality_color(false, false),
                    };
                    painter.circle_filled(pos2(row.left() + 7.0, row.center().y), 4.0, color);
                    painter.text(
                        pos2(row.left() + 22.0, row.center().y),
                        Align2::LEFT_CENTER,
                        *name,
                        regular(14.0),
                        p.text,
                    );
                    if Some(index) == best {
                        let label = painter.layout_no_wrap(
                            "Best".into(),
                            semibold(11.0),
                            Color32::PLACEHOLDER,
                        );
                        let x = row.left()
                            + 22.0
                            + painter
                                .layout_no_wrap((*name).into(), regular(14.0), p.text)
                                .size()
                                .x
                            + 10.0;
                        let tag = Rect::from_min_size(
                            pos2(x, row.center().y - 10.0),
                            label.size() + vec2(16.0, 6.0),
                        );
                        painter.rect_filled(tag, 99, p.accent.gamma_multiply(0.18));
                        painter.galley(tag.min + vec2(8.0, 3.0), label, p.accent);
                    }
                    let cell = |at: f32, value: String, color: Color32| {
                        painter.text(
                            pos2(row.left() + width * at, row.center().y),
                            Align2::LEFT_CENTER,
                            value,
                            semibold(13.5),
                            color,
                        );
                    };
                    let ms = |value: Option<f32>| value.map_or("—".to_owned(), millis);
                    cell(
                        columns[1],
                        if stats.history.is_empty() {
                            "…".into()
                        } else {
                            ms(latest)
                        },
                        if latest.is_some() { p.text } else { p.muted },
                    );
                    cell(columns[2], ms(stats.average()), p.muted);
                    cell(columns[3], ms(stats.jitter()), p.muted);
                    cell(
                        columns[4],
                        if stats.history.is_empty() {
                            "—".into()
                        } else {
                            format!("{:.0}%", stats.loss() * 100.0)
                        },
                        p.muted,
                    );
                    let spark = Rect::from_min_max(
                        pos2(row.left() + width * columns[5], row.top() + 9.0),
                        pos2(row.right(), row.bottom() - 9.0),
                    );
                    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(spark));
                    let values: Vec<f32> = stats
                        .history
                        .iter()
                        .map(|value| value.unwrap_or(0.0))
                        .collect();
                    let max = values.iter().copied().fold(OKAY_PING, f32::max);
                    widgets::sparkline(&mut child, values.into_iter(), max, spark.height(), color);
                }
            },
        );
    }

    fn dns_card(&mut self, ui: &mut Ui, p: &Palette) {
        let current = match self.tools.dns_current.value() {
            Some(Ok(server)) => server.clone(),
            Some(Err(_)) => "Unknown".to_owned(),
            None => "Checking…".to_owned(),
        };
        let bench = self.tools.dns_bench.value().cloned();
        let bench_busy = self.tools.dns_bench.busy();
        let change_busy = self.tools.dns_change.busy();
        let mut test = false;
        let mut apply = false;
        let mut flush = false;
        let mut choice = self.tools.dns_choice;
        card(
            ui,
            p,
            "DNS",
            "DNS turns names into server addresses. A faster one makes games and launchers connect sooner.",
            |ui| {
                split_row(ui, p, "Current server", &current);
                ui.add_space(10.0);
                match &bench {
                    Some(results) => {
                        let slowest = results.iter().filter_map(|(_, ms)| *ms).fold(1.0, f32::max);
                        let fastest = results.iter().filter_map(|(_, ms)| *ms).reduce(f32::min);
                        for (name, ms) in results {
                            let label = ms.map_or("No answer".to_owned(), millis);
                            split_row(ui, p, name, &label);
                            let best = ms.is_some() && *ms == fastest;
                            let (bar, _) = ui.allocate_exact_size(
                                vec2(ui.available_width(), 5.0),
                                Sense::hover(),
                            );
                            ui.painter()
                                .rect_filled(bar, 99, Color32::from_white_alpha(16));
                            if let Some(ms) = ms {
                                let mut filled = bar;
                                filled.set_width(bar.width() * (ms / slowest).clamp(0.04, 1.0));
                                ui.painter().rect_filled(
                                    filled,
                                    99,
                                    if best {
                                        p.accent
                                    } else {
                                        p.muted.gamma_multiply(0.6)
                                    },
                                );
                            }
                            ui.add_space(8.0);
                        }
                    }
                    None => {
                        ui.label(text(
                            "Test how fast each DNS service answers from your connection.",
                            13.0,
                            p.muted,
                        ));
                        ui.add_space(8.0);
                    }
                }
                ui.horizontal(|ui| {
                    test = ui
                        .add_enabled_ui(!bench_busy, |ui| {
                            widgets::pill(
                                ui,
                                p,
                                if bench_busy {
                                    "Testing…"
                                } else {
                                    "Test DNS speed"
                                },
                                None,
                                Kind::Ghost,
                                Size::Small,
                                None,
                            )
                        })
                        .inner
                        .clicked();
                    flush = widgets::pill(
                        ui,
                        p,
                        "Flush DNS cache",
                        None,
                        Kind::Ghost,
                        Size::Small,
                        None,
                    )
                    .on_hover_text(
                        "Clears saved addresses, which fixes some can't-connect problems",
                    )
                    .clicked();
                });
                ui.add_space(14.0);
                divider(ui, p);
                ui.add_space(12.0);
                ui.label(strong("Use a DNS service", 14.0, p.text));
                ui.add_space(8.0);
                let options = DnsPreset::ALL.map(|preset| (preset, preset.label()));
                widgets::segmented(ui, p, &mut choice, &options);
                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    apply = ui
                        .add_enabled_ui(!change_busy, |ui| {
                            widgets::pill(
                                ui,
                                p,
                                if change_busy { "Applying…" } else { "Apply" },
                                None,
                                Kind::Primary,
                                Size::Small,
                                None,
                            )
                        })
                        .inner
                        .clicked();
                    ui.label(text("Windows will ask for permission.", 12.0, p.faint));
                });
            },
        );
        self.tools.dns_choice = choice;
        if test {
            let current = self
                .tools
                .dns_current
                .value()
                .and_then(|value| value.clone().ok());
            self.tools
                .dns_bench
                .start(move || network::dns_benchmark(current));
        }
        if flush {
            self.tools.flush.start(network::flush_dns);
        }
        if apply {
            self.tools
                .dns_change
                .start(move || network::set_dns(choice));
            self.tools.dns_current = Pending::default();
        }
    }

    fn vpn_card(&mut self, ui: &mut Ui, p: &Palette) {
        let warp_installed = network::warp_cli().is_some();
        let warp = match self.tools.warp_status.value() {
            Some(Ok(on)) => Some(*on),
            _ => None,
        };
        let warp_busy = self.tools.warp_action.busy();
        let config = self.preferences.vpn_config.clone();
        let tunnel_on = self.tools.tunnel_status.value().copied().unwrap_or(false);
        let tunnel_busy = self.tools.tunnel_action.busy();
        let wireguard = network::wireguard_exe().is_some();
        let adapters = self.monitor.vpn_adapters();
        let mut warp_click = false;
        let mut tunnel_click = false;
        let mut choose = false;
        let mut get_wireguard = false;
        card(
            ui,
            p,
            "VPN",
            "A VPN can route around a bad path from your internet provider. It can also add ping, so compare the regions above with it on and off.",
            |ui| {
                // Cloudflare WARP
                ui.horizontal(|ui| {
                    status_dot(ui, warp.unwrap_or(false), p);
                    ui.vertical(|ui| {
                        ui.label(strong("Cloudflare WARP", 14.5, p.text));
                        let detail = if !warp_installed {
                            "Free, no account needed"
                        } else {
                            match warp {
                                Some(true) => "Connected",
                                Some(false) => "Not connected",
                                None => "Checking…",
                            }
                        };
                        ui.label(text(detail, 12.5, p.muted));
                    });
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let label = if warp_busy {
                            "Working…"
                        } else if !warp_installed {
                            "Install"
                        } else if warp == Some(true) {
                            "Disconnect"
                        } else {
                            "Connect"
                        };
                        let kind = if warp == Some(true) {
                            Kind::Ghost
                        } else {
                            Kind::Primary
                        };
                        warp_click = ui
                            .add_enabled_ui(!warp_busy, |ui| {
                                widgets::pill(ui, p, label, None, kind, Size::Small, None)
                            })
                            .inner
                            .clicked();
                    });
                });
                ui.add_space(14.0);
                divider(ui, p);
                ui.add_space(14.0);
                // WireGuard
                ui.horizontal(|ui| {
                    status_dot(ui, tunnel_on, p);
                    ui.vertical(|ui| {
                        ui.label(strong("Your own WireGuard tunnel", 14.5, p.text));
                        let detail = match (&config, wireguard) {
                            (_, false) => "Needs the free WireGuard app".to_owned(),
                            (Some(config), true) => format!(
                                "{} · {}",
                                network::tunnel_name(config),
                                if tunnel_on {
                                    "Connected"
                                } else {
                                    "Not connected"
                                }
                            ),
                            (None, true) => "Choose a .conf file from your VPN provider".to_owned(),
                        };
                        ui.label(text(detail, 12.5, p.muted));
                    });
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if !wireguard {
                            get_wireguard = widgets::pill(
                                ui,
                                p,
                                "Get WireGuard",
                                None,
                                Kind::Ghost,
                                Size::Small,
                                None,
                            )
                            .clicked();
                        } else if config.is_some() {
                            tunnel_click = ui
                                .add_enabled_ui(!tunnel_busy, |ui| {
                                    widgets::pill(
                                        ui,
                                        p,
                                        if tunnel_busy {
                                            "Working…"
                                        } else if tunnel_on {
                                            "Disconnect"
                                        } else {
                                            "Connect"
                                        },
                                        None,
                                        Kind::Ghost,
                                        Size::Small,
                                        None,
                                    )
                                })
                                .inner
                                .clicked();
                            choose = widgets::pill(
                                ui,
                                p,
                                "Change",
                                None,
                                Kind::Ghost,
                                Size::Small,
                                None,
                            )
                            .clicked();
                        } else {
                            choose = widgets::pill(
                                ui,
                                p,
                                "Choose file",
                                None,
                                Kind::Ghost,
                                Size::Small,
                                None,
                            )
                            .clicked();
                        }
                    });
                });
                if !adapters.is_empty() {
                    ui.add_space(14.0);
                    ui.label(text(
                        format!("VPN adapter active: {}", adapters.join(", ")),
                        12.5,
                        p.accent,
                    ));
                }
            },
        );
        if warp_click {
            self.tools.warp_status = Pending::default();
            if !warp_installed {
                self.tools.warp_action.start(network::install_warp);
            } else if warp == Some(true) {
                self.tools.warp_action.start(network::warp_disconnect);
            } else {
                self.tools.warp_action.start(network::warp_connect);
            }
        }
        if tunnel_click && let Some(config) = config {
            if tunnel_on {
                self.tools
                    .tunnel_action
                    .start(move || network::disconnect_vpn(&config));
            } else {
                self.tools
                    .tunnel_action
                    .start(move || network::connect_vpn(&config));
            }
        }
        if get_wireguard {
            let _ = network::open_website("https://www.wireguard.com/install/");
        }
        if choose
            && let Some(path) = rfd::FileDialog::new()
                .set_title("Choose a WireGuard config")
                .add_filter("WireGuard config", &["conf"])
                .pick_file()
        {
            let mut next = self.preferences.clone();
            next.vpn_config = Some(path);
            self.save_preferences(ui.ctx(), next);
            self.tools.status_checked = None;
        }
    }

    /* ---------- System ---------- */

    pub(crate) fn system_page(&mut self, ui: &mut Ui, p: &Palette) {
        self.monitor.want_processes();
        heading(ui, p, "System", "Everything your PC is doing, live.");
        let sample = self.monitor.sample();
        let used = sample.memory_total.saturating_sub(sample.memory_available);
        let memory = fraction(used, sample.memory_total);
        let cpu_name = sample.cpu_name.to_owned();
        let cpu_percent = sample.cpu_percent;
        let total = sample.memory_total;
        let uptime = sample.uptime;
        let machine = self.monitor.machine();
        let cpu_history: Vec<f32> = self.monitor.cpu_history.iter().copied().collect();
        let memory_history: Vec<f32> = self.monitor.memory_history.iter().copied().collect();
        let download: Vec<f32> = self.monitor.download_history.iter().copied().collect();
        let peak = download.iter().copied().fold(64.0 * 1024.0, f32::max);
        let (down_rate, up_rate) = (self.monitor.download_rate, self.monitor.upload_rate);

        widgets::glass(p, 20)
            .inner_margin(Margin::symmetric(22, 16))
            .show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = vec2(28.0, 10.0);
                    let facts = [
                        ("Processor", cpu_name.clone()),
                        (
                            "Cores",
                            format!("{} cores · {} threads", machine.cores, machine.threads),
                        ),
                        ("Memory", gib(total)),
                        ("System", machine.os.clone()),
                        ("PC name", machine.host.clone()),
                        (
                            "Uptime",
                            format!("{}h {}m", uptime / 3600, uptime / 60 % 60),
                        ),
                    ];
                    for (label, value) in facts {
                        if value.is_empty() {
                            continue;
                        }
                        // Measure first so the row wraps whole facts onto the
                        // next line instead of squeezing the last one.
                        let width = ui
                            .painter()
                            .layout_no_wrap(value.clone(), semibold(13.5), p.text)
                            .size()
                            .x
                            .max(60.0);
                        ui.allocate_ui_with_layout(
                            vec2(width, 38.0),
                            Layout::top_down(Align::Min),
                            |ui| {
                                ui.add(egui::Label::new(text(label, 11.5, p.faint)).extend());
                                ui.add(egui::Label::new(strong(value, 13.5, p.text)).extend());
                            },
                        );
                    }
                });
            });
        ui.add_space(16.0);
        stat_row(ui, |cells| {
            graph_card(
                &mut cells[0],
                p,
                "CPU",
                &format!("{cpu_percent:.0}%"),
                "Average across all cores",
                &cpu_history,
                1.0,
                p.accent,
            );
            graph_card(
                &mut cells[1],
                p,
                "Memory",
                &gib(used),
                &format!("{:.0}% of {} in use", memory * 100.0, gib(total)),
                &memory_history,
                1.0,
                p.accent,
            );
            graph_card(
                &mut cells[2],
                p,
                "Network",
                &rate(down_rate),
                &format!("Download · {} up", rate(up_rate)),
                &download,
                peak,
                p.accent,
            );
        });
        ui.add_space(16.0);
        if ui.available_width() >= 900.0 {
            ui.columns(2, |columns| {
                self.cores_card(&mut columns[0], p);
                columns[0].add_space(16.0);
                self.disks_card(&mut columns[0], p);
                self.apps_card(&mut columns[1], p);
            });
        } else {
            self.cores_card(ui, p);
            ui.add_space(16.0);
            self.apps_card(ui, p);
            ui.add_space(16.0);
            self.disks_card(ui, p);
        }
    }

    fn cores_card(&mut self, ui: &mut Ui, p: &Palette) {
        let cores = self.monitor.cores();
        card(
            ui,
            p,
            "CPU cores",
            "How busy each thread is. A game maxing one core can stutter even when the average looks low.",
            |ui| {
                let count = cores.len().max(1);
                let gap = 4.0;
                let width =
                    ((ui.available_width() - gap * (count - 1) as f32) / count as f32).max(3.0);
                let (area, _) =
                    ui.allocate_exact_size(vec2(ui.available_width(), 70.0), Sense::hover());
                for (index, usage) in cores.iter().enumerate() {
                    let x = area.left() + index as f32 * (width + gap);
                    let column =
                        Rect::from_min_size(pos2(x, area.top()), vec2(width, area.height()));
                    if column.right() > area.right() + 0.5 {
                        break;
                    }
                    ui.painter()
                        .rect_filled(column, 4, Color32::from_white_alpha(12));
                    let mut filled = column;
                    filled.set_top(column.bottom() - column.height() * usage.clamp(0.02, 1.0));
                    ui.painter().rect_filled(
                        filled,
                        4,
                        p.accent.gamma_multiply(0.35 + 0.65 * usage.clamp(0.0, 1.0)),
                    );
                    if width >= 30.0 {
                        ui.painter().text(
                            pos2(column.center().x, column.top() + 12.0),
                            Align2::CENTER_CENTER,
                            format!("{:.0}%", usage * 100.0),
                            semibold(11.0),
                            p.muted,
                        );
                    }
                }
            },
        );
    }

    fn disks_card(&mut self, ui: &mut Ui, p: &Palette) {
        let disks = self.monitor.disks();
        card(
            ui,
            p,
            "Storage",
            "Space on each drive. Games load faster with some room to spare.",
            |ui| {
                if disks.is_empty() {
                    ui.label(text("Reading drives…", 13.0, p.muted));
                }
                for disk in &disks {
                    split_row(
                        ui,
                        p,
                        &disk.label,
                        &format!("{} free of {}", size(disk.available), size(disk.total)),
                    );
                    widgets::meter(ui, p, 1.0 - fraction(disk.available, disk.total));
                    ui.add_space(10.0);
                }
            },
        );
    }

    fn apps_card(&mut self, ui: &mut Ui, p: &Palette) {
        let mut by_cpu = self.tools.processes_by_cpu;
        let apps = self.monitor.top_processes(by_cpu, 9);
        let mut end = None;
        widgets::glass(p, 20).show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label(strong("Top apps", 17.0, p.text));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    widgets::segmented(ui, p, &mut by_cpu, &[(false, "Memory"), (true, "CPU")]);
                });
            });
            ui.add_space(8.0);
            if apps.is_empty() {
                ui.label(text("Reading running apps…", 13.0, p.muted));
            }
            for app in &apps {
                let detail = format!("{:.1}% CPU", app.cpu_percent);
                if app_row(ui, p, &app.name, &size(app.memory), Some(&detail)) {
                    end = Some(app.name.clone());
                }
            }
        });
        self.tools.processes_by_cpu = by_cpu;
        if end.is_some() {
            self.tools.ending = end;
        }
    }

    /* ---------- Dialogs ---------- */

    pub(crate) fn tool_dialogs(
        &mut self,
        ctx: &egui::Context,
        _frame: &eframe::Frame,
        p: &Palette,
    ) {
        let Some(name) = self.tools.ending.take() else {
            return;
        };
        let mut confirm = false;
        let mut cancel = false;
        let modal = egui::Modal::new(Id::new("end-app-dialog"))
            .frame(
                Frame::new()
                    .fill(Color32::from_rgba_unmultiplied(20, 20, 23, 244))
                    .stroke(Stroke::new(1.0_f32, Color32::from_white_alpha(30)))
                    .corner_radius(26)
                    .inner_margin(Margin::same(26)),
            )
            .backdrop_color(Color32::from_rgba_premultiplied(0, 0, 0, 150))
            .show(ctx, |ui| {
                ui.set_width(360.0);
                ui.label(
                    RichText::new(format!("Close {name}?"))
                        .font(display(22.0))
                        .extra_letter_spacing(widgets::tracking(22.0))
                        .color(p.text),
                );
                ui.add_space(6.0);
                ui.label(text(
                    "Anything unsaved in it will be lost. You can open it again any time.",
                    13.5,
                    p.muted,
                ));
                ui.add_space(20.0);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 10.0;
                    confirm =
                        widgets::pill(ui, p, "Close app", None, Kind::Danger, Size::Normal, None)
                            .clicked();
                    cancel = widgets::pill(ui, p, "Cancel", None, Kind::Ghost, Size::Normal, None)
                        .clicked();
                });
            });
        if confirm {
            let ended = self.monitor.end_app(&name);
            self.notify(if ended > 0 {
                format!("Closed {name}.")
            } else {
                format!("Could not close {name}. It may need administrator rights.")
            });
        } else if !cancel && !modal.should_close() {
            self.tools.ending = Some(name);
        }
    }
}

/// Lets `poll_tools` refresh status readers without caring about their type.
trait Pollable {
    fn refresh(&mut self);
}

impl<T: Send + 'static> Pollable for Pending<T> {
    fn refresh(&mut self) {
        self.poll();
    }
}

/* ---------- Pieces ---------- */

fn card(ui: &mut Ui, p: &Palette, title: &str, description: &str, content: impl FnOnce(&mut Ui)) {
    widgets::glass(p, 20).show(ui, |ui| {
        ui.set_min_width(ui.available_width());
        ui.label(strong(title, 17.0, p.text));
        ui.add_space(2.0);
        paragraph(ui, text(description, 13.0, p.muted));
        ui.add_space(14.0);
        content(ui);
    });
}

/// Wrapped text that stays ragged-right. Labels inside `ui.columns` are
/// otherwise justified, which spreads short lines out awkwardly.
fn paragraph(ui: &mut Ui, text: RichText) {
    ui.with_layout(Layout::top_down(Align::Min), |ui| {
        ui.label(text);
    });
}

fn stat_row(ui: &mut Ui, content: impl FnOnce(&mut [Ui])) {
    ui.columns(3, content);
}

#[allow(clippy::too_many_arguments)]
fn graph_card(
    ui: &mut Ui,
    p: &Palette,
    label: &str,
    value: &str,
    detail: &str,
    history: &[f32],
    max: f32,
    color: Color32,
) {
    widgets::glass(p, 20).show(ui, |ui| {
        ui.set_min_width(ui.available_width());
        ui.label(strong(label, 13.5, p.muted));
        ui.label(
            RichText::new(value)
                .font(display(32.0))
                .extra_letter_spacing(widgets::tracking(32.0))
                .color(p.text),
        );
        ui.add(egui::Label::new(text(detail, 12.0, p.faint)).truncate());
        ui.add_space(10.0);
        widgets::sparkline(ui, history.iter().copied(), max, 54.0, color);
    });
}

/// A selectable row with a radio dot, for picking one option from a list.
fn option_row(
    ui: &mut Ui,
    p: &Palette,
    label: &str,
    selected: bool,
    tag: Option<&str>,
) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), 42.0), Sense::click());
    let hover = ui
        .ctx()
        .animate_bool_with_time(response.id, response.hovered(), 0.12);
    let painter = ui.painter();
    painter.rect(
        rect,
        14,
        if selected {
            p.accent.gamma_multiply(0.12)
        } else {
            Color32::from_white_alpha((hover * 10.0) as u8)
        },
        Stroke::new(
            1.0_f32,
            if selected {
                p.accent.gamma_multiply(0.5)
            } else {
                Color32::TRANSPARENT
            },
        ),
        StrokeKind::Inside,
    );
    let dot = pos2(rect.left() + 20.0, rect.center().y);
    painter.circle_stroke(
        dot,
        7.0,
        Stroke::new(1.5_f32, if selected { p.accent } else { p.faint }),
    );
    if selected {
        painter.circle_filled(dot, 3.5, p.accent);
    }
    painter.text(
        pos2(rect.left() + 38.0, rect.center().y),
        Align2::LEFT_CENTER,
        label,
        regular(14.0),
        p.text,
    );
    if let Some(tag) = tag {
        painter.text(
            pos2(rect.right() - 14.0, rect.center().y),
            Align2::RIGHT_CENTER,
            tag,
            semibold(12.0),
            p.accent,
        );
    }
    response.on_hover_cursor(CursorIcon::PointingHand)
}

/// One app with its memory use and a quiet close button. Returns true when close is pressed.
fn app_row(ui: &mut Ui, p: &Palette, name: &str, memory: &str, detail: Option<&str>) -> bool {
    let (row, _) = ui.allocate_exact_size(vec2(ui.available_width(), 40.0), Sense::hover());
    let painter = ui.painter();
    painter.hline(row.x_range(), row.top(), Stroke::new(1.0_f32, p.line));
    let close = Rect::from_center_size(pos2(row.right() - 15.0, row.center().y), vec2(30.0, 30.0));
    let right = row.right() - 40.0;
    painter.text(
        pos2(right, row.center().y),
        Align2::RIGHT_CENTER,
        memory,
        semibold(13.0),
        p.text,
    );
    if let Some(detail) = detail {
        painter.text(
            pos2(right - 90.0, row.center().y),
            Align2::RIGHT_CENTER,
            detail,
            regular(12.5),
            p.muted,
        );
    }
    let name_width = row.width() - if detail.is_some() { 260.0 } else { 150.0 };
    let galley = truncated(ui, name, regular(14.0), p.text, name_width.max(60.0));
    ui.painter().galley(
        pos2(row.left(), row.center().y - galley.size().y / 2.0),
        galley,
        p.text,
    );
    let response = ui
        .interact(close, ui.id().with(("close", name)), Sense::click())
        .on_hover_text(format!("Close {name}"))
        .on_hover_cursor(CursorIcon::PointingHand);
    widgets::paint_icon_button(
        ui,
        p,
        close,
        &response,
        widgets::Icon::Close,
        p.muted,
        Color32::from_white_alpha(14),
    );
    response.clicked()
}

fn status_dot(ui: &mut Ui, on: bool, p: &Palette) {
    let (rect, _) = ui.allocate_exact_size(vec2(14.0, 34.0), Sense::hover());
    let color = if on {
        widgets::quality_color(true, true)
    } else {
        p.faint
    };
    if on {
        ui.painter()
            .circle_filled(rect.center(), 7.0, color.gamma_multiply(0.2));
    }
    ui.painter().circle_filled(rect.center(), 4.0, color);
}

fn best_region(regions: &[RegionStats]) -> Option<usize> {
    regions
        .iter()
        .enumerate()
        .filter_map(|(index, stats)| stats.average().map(|average| (index, average)))
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(index, _)| index)
}

fn rate(bytes_per_second: f64) -> String {
    let bits = bytes_per_second * 8.0;
    if bits >= 1_000_000.0 {
        format!("{:.1} Mbps", bits / 1_000_000.0)
    } else {
        format!("{:.0} kbps", bits / 1000.0)
    }
}

/// Formats a round trip, showing "<1 ms" rather than a misleading zero.
fn millis(ms: f32) -> String {
    if ms < 1.0 {
        "<1 ms".to_owned()
    } else {
        format!("{ms:.0} ms")
    }
}

fn size(bytes: u64) -> String {
    if bytes >= 1024_u64.pow(4) {
        format!("{:.2} TB", bytes as f64 / 1024.0_f64.powi(4))
    } else if bytes >= 1024 * 1024 * 1024 {
        format!("{:.1} GB", bytes as f64 / 1024.0_f64.powi(3))
    } else {
        format!("{:.0} MB", bytes as f64 / 1024.0_f64.powi(2))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::VecDeque;

    #[test]
    fn rates_read_like_an_internet_plan() {
        assert_eq!(rate(1_250_000.0), "10.0 Mbps");
        assert_eq!(rate(1_000.0), "8 kbps");
    }

    #[test]
    fn best_region_has_the_lowest_average() {
        let stats = |values: &[Option<f32>]| RegionStats {
            history: VecDeque::from(values.to_vec()),
        };
        let regions = vec![
            stats(&[Some(90.0)]),
            stats(&[None]),
            stats(&[Some(20.0), Some(30.0)]),
        ];
        assert_eq!(best_region(&regions), Some(2));
    }
}
