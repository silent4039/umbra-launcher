//! Small drawing helpers and widgets for Umbra's glass look: pill buttons, chips,
//! switches and line icons painted with shapes (no font glyphs or emoji).

use crate::theme::Palette;
use eframe::egui::{
    self, Color32, CornerRadius, CursorIcon, FontFamily, FontId, Frame, Margin, Painter, Pos2,
    Rect, Response, Sense, Shape, Stroke, StrokeKind, Ui, epaint::Mesh, pos2, vec2,
};
use std::f32::consts::TAU;

pub fn semibold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("Semibold".into()))
}

pub fn display(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("Display".into()))
}

pub fn regular(size: f32) -> FontId {
    FontId::proportional(size)
}

/// A translucent panel that lets the background show through.
pub fn glass(palette: &Palette, radius: u8) -> Frame {
    Frame::new()
        .fill(palette.glass)
        .stroke(Stroke::new(1.0_f32, palette.line))
        .corner_radius(radius)
        .inner_margin(Margin::same(20))
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Icon {
    Home,
    Library,
    System,
    Settings,
    Play,
    Star,
    StarFilled,
    Trash,
    Plus,
    Search,
    Arrow,
    Check,
    Close,
    Folder,
    Mods,
    Download,
    Refresh,
    External,
    Bolt,
    Network,
}

/// Paints a line icon designed on a 24 by 24 grid into `rect`.
pub fn paint_icon(painter: &Painter, rect: Rect, icon: Icon, color: Color32) {
    let scale = rect.width() / 24.0;
    let at = |x: f32, y: f32| rect.min + vec2(x, y) * scale;
    let stroke = Stroke::new((1.55 * scale).max(1.2), color);
    let line = |points: &[(f32, f32)]| {
        painter.add(Shape::line(
            points.iter().map(|&(x, y)| at(x, y)).collect(),
            stroke,
        ));
    };
    let closed = |points: &[(f32, f32)]| {
        painter.add(Shape::closed_line(
            points.iter().map(|&(x, y)| at(x, y)).collect(),
            stroke,
        ));
    };
    let square = |x: f32, y: f32, w: f32, h: f32, r: f32| {
        painter.rect_stroke(
            Rect::from_min_size(at(x, y), vec2(w, h) * scale),
            r * scale,
            stroke,
            StrokeKind::Middle,
        );
    };
    match icon {
        Icon::Home => {
            closed(&[
                (3.0, 10.0),
                (12.0, 3.0),
                (21.0, 10.0),
                (21.0, 20.5),
                (3.0, 20.5),
            ]);
            line(&[(9.5, 20.5), (9.5, 14.0), (14.5, 14.0), (14.5, 20.5)]);
        }
        Icon::Library => {
            for (x, y) in [(3.0, 3.0), (14.0, 3.0), (3.0, 14.0), (14.0, 14.0)] {
                square(x, y, 7.0, 7.0, 1.8);
            }
        }
        Icon::System => {
            square(3.0, 4.0, 18.0, 13.0, 2.2);
            line(&[(8.0, 21.0), (16.0, 21.0)]);
            line(&[(12.0, 17.0), (12.0, 21.0)]);
            line(&[
                (6.5, 11.0),
                (9.0, 11.0),
                (11.0, 8.0),
                (13.5, 13.5),
                (15.5, 10.5),
                (17.5, 10.5),
            ]);
        }
        Icon::Settings => {
            painter.circle_stroke(at(12.0, 12.0), 3.0 * scale, stroke);
            painter.circle_stroke(at(12.0, 12.0), 7.0 * scale, stroke);
            for step in 0..8 {
                let angle = step as f32 * TAU / 8.0;
                let direction = vec2(angle.cos(), angle.sin());
                painter.line_segment(
                    [
                        at(12.0, 12.0) + direction * 7.0 * scale,
                        at(12.0, 12.0) + direction * 9.8 * scale,
                    ],
                    Stroke::new(stroke.width * 1.6, color),
                );
            }
        }
        Icon::Play => {
            painter.add(Shape::convex_polygon(
                vec![at(7.5, 4.5), at(20.0, 12.0), at(7.5, 19.5)],
                color,
                Stroke::new(1.2 * scale, color),
            ));
        }
        Icon::Star | Icon::StarFilled => {
            let center = at(12.0, 12.6);
            let points: Vec<Pos2> = (0..10)
                .map(|index| {
                    let radius = if index % 2 == 0 { 9.4 } else { 4.1 } * scale;
                    let angle = -TAU / 4.0 + index as f32 * TAU / 10.0;
                    center + vec2(angle.cos(), angle.sin()) * radius
                })
                .collect();
            if icon == Icon::StarFilled {
                let mut mesh = Mesh::default();
                mesh.colored_vertex(center, color);
                for point in &points {
                    mesh.colored_vertex(*point, color);
                }
                for index in 0..10u32 {
                    mesh.add_triangle(0, 1 + index, 1 + (index + 1) % 10);
                }
                painter.add(Shape::mesh(mesh));
            }
            painter.add(Shape::closed_line(
                points,
                Stroke::new(stroke.width * 0.9, color),
            ));
        }
        Icon::Trash => {
            line(&[(4.0, 7.0), (20.0, 7.0)]);
            line(&[(9.0, 7.0), (9.0, 4.0), (15.0, 4.0), (15.0, 7.0)]);
            line(&[(6.0, 7.0), (7.0, 20.0), (17.0, 20.0), (18.0, 7.0)]);
        }
        Icon::Plus => {
            line(&[(12.0, 5.0), (12.0, 19.0)]);
            line(&[(5.0, 12.0), (19.0, 12.0)]);
        }
        Icon::Search => {
            painter.circle_stroke(at(11.0, 11.0), 6.0 * scale, stroke);
            line(&[(15.5, 15.5), (20.0, 20.0)]);
        }
        Icon::Arrow => {
            line(&[(5.0, 12.0), (19.0, 12.0)]);
            line(&[(13.0, 6.0), (19.0, 12.0), (13.0, 18.0)]);
        }
        Icon::Check => line(&[(5.0, 12.5), (10.0, 17.0), (19.0, 7.0)]),
        Icon::Close => {
            line(&[(6.0, 6.0), (18.0, 18.0)]);
            line(&[(18.0, 6.0), (6.0, 18.0)]);
        }
        Icon::Mods => {
            // Three stacked layers: mods sitting on top of the game.
            closed(&[(12.0, 3.5), (21.0, 8.0), (12.0, 12.5), (3.0, 8.0)]);
            line(&[(3.0, 12.0), (12.0, 16.5), (21.0, 12.0)]);
            line(&[(3.0, 16.0), (12.0, 20.5), (21.0, 16.0)]);
        }
        Icon::Download => {
            line(&[(12.0, 4.0), (12.0, 15.0)]);
            line(&[(7.0, 10.5), (12.0, 15.5), (17.0, 10.5)]);
            line(&[(4.5, 15.5), (4.5, 20.0), (19.5, 20.0), (19.5, 15.5)]);
        }
        Icon::Refresh => {
            let center = at(12.0, 12.0);
            let points: Vec<Pos2> = (0..=20)
                .map(|step| {
                    let angle = -TAU * 0.2 + step as f32 / 20.0 * TAU * 0.8;
                    center + vec2(angle.cos(), angle.sin()) * 7.5 * scale
                })
                .collect();
            let end = *points.last().expect("arc has points");
            painter.add(Shape::line(points, stroke));
            painter.add(Shape::line(
                vec![
                    end + vec2(-4.0, -1.5) * scale,
                    end,
                    end + vec2(1.0, -4.5) * scale,
                ],
                stroke,
            ));
        }
        Icon::External => {
            line(&[(13.0, 4.0), (20.0, 4.0), (20.0, 11.0)]);
            line(&[(20.0, 4.0), (11.0, 13.0)]);
            line(&[
                (17.0, 14.0),
                (17.0, 20.0),
                (4.0, 20.0),
                (4.0, 7.0),
                (10.0, 7.0),
            ]);
        }
        Icon::Bolt => closed(&[
            (13.5, 2.5),
            (5.0, 13.5),
            (11.5, 13.5),
            (10.5, 21.5),
            (19.0, 10.5),
            (12.5, 10.5),
        ]),
        Icon::Network => {
            painter.circle_stroke(at(12.0, 12.0), 9.0 * scale, stroke);
            let meridian: Vec<Pos2> = (0..=24)
                .map(|step| {
                    let angle = step as f32 / 24.0 * TAU;
                    at(12.0 + 3.8 * angle.cos(), 12.0 + 9.0 * angle.sin())
                })
                .collect();
            painter.add(Shape::line(meridian, stroke));
            line(&[(3.5, 9.0), (20.5, 9.0)]);
            line(&[(3.5, 15.0), (20.5, 15.0)]);
        }
        Icon::Folder => closed(&[
            (3.0, 6.0),
            (9.5, 6.0),
            (11.5, 8.0),
            (21.0, 8.0),
            (21.0, 19.0),
            (3.0, 19.0),
        ]),
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// Filled with the theme accent.
    Primary,
    /// Translucent with a hairline border.
    Ghost,
    /// Quiet fill that turns into the accent on hover.
    Soft,
    /// For destructive confirmations.
    Danger,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Size {
    Small,
    Normal,
    Large,
}

/// A rounded pill button. `width` forces a minimum width (for full-width buttons).
pub fn pill(
    ui: &mut Ui,
    palette: &Palette,
    label: &str,
    icon: Option<Icon>,
    kind: Kind,
    size: Size,
    width: Option<f32>,
) -> Response {
    let (height, font_size, padding) = match size {
        Size::Small => (32.0, 13.0, 14.0),
        Size::Normal => (40.0, 13.5, 18.0),
        Size::Large => (48.0, 15.0, 24.0),
    };
    let base_text = match kind {
        Kind::Primary => palette.on_accent,
        Kind::Danger => Color32::from_rgb(255, 196, 196),
        Kind::Ghost | Kind::Soft => palette.text,
    };
    let galley =
        ui.painter()
            .layout_no_wrap(label.to_owned(), semibold(font_size), Color32::PLACEHOLDER);
    let icon_size = if icon.is_some() { font_size + 1.0 } else { 0.0 };
    let gap = if icon.is_some() && !label.is_empty() {
        8.0
    } else {
        0.0
    };
    let content = icon_size + gap + galley.size().x;
    let (rect, response) = ui.allocate_exact_size(
        vec2((content + padding * 2.0).max(width.unwrap_or(0.0)), height),
        Sense::click(),
    );
    let enabled = ui.is_enabled();
    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, enabled, label));
    let hover = ui.ctx().animate_bool_with_time(
        response.id,
        enabled && (response.hovered() || response.has_focus()),
        0.12,
    );
    let (fill, text_color, stroke) = match kind {
        Kind::Primary => (
            palette.accent.lerp_to_gamma(Color32::WHITE, hover * 0.18),
            palette.on_accent,
            Stroke::NONE,
        ),
        Kind::Ghost => (
            Color32::from_white_alpha(14).lerp_to_gamma(Color32::from_white_alpha(32), hover),
            palette.text,
            Stroke::new(1.0_f32, palette.line),
        ),
        Kind::Soft => (
            Color32::from_white_alpha(20).lerp_to_gamma(palette.accent, hover),
            palette.text.lerp_to_gamma(palette.on_accent, hover),
            Stroke::NONE,
        ),
        Kind::Danger => (
            Color32::from_rgba_unmultiplied(255, 90, 90, 46 + (hover * 40.0) as u8),
            base_text,
            Stroke::NONE,
        ),
    };
    let dim = |color: Color32| {
        if enabled {
            color
        } else {
            color.gamma_multiply(0.45)
        }
    };
    if ui.is_rect_visible(rect) {
        let painter = ui.painter();
        if kind == Kind::Primary && enabled {
            painter.rect_filled(rect.expand(3.0), 99, palette.accent.gamma_multiply(0.10));
        }
        painter.rect(rect, 99, dim(fill), stroke, StrokeKind::Inside);
        let mut x = rect.center().x - content / 2.0;
        if let Some(icon) = icon {
            let icon_rect = Rect::from_min_size(
                pos2(x, rect.center().y - icon_size / 2.0),
                vec2(icon_size, icon_size),
            );
            paint_icon(painter, icon_rect, icon, dim(text_color));
            x += icon_size + gap;
        }
        painter.galley(
            pos2(x, rect.center().y - galley.size().y / 2.0),
            galley,
            dim(text_color),
        );
    }
    response.on_hover_cursor(if enabled {
        CursorIcon::PointingHand
    } else {
        CursorIcon::NotAllowed
    })
}

/// A round button holding only an icon.
pub fn icon_button(
    ui: &mut Ui,
    palette: &Palette,
    icon: Icon,
    diameter: f32,
    color: Color32,
    fill: Color32,
) -> Response {
    let (rect, response) = ui.allocate_exact_size(vec2(diameter, diameter), Sense::click());
    paint_icon_button(ui, palette, rect, &response, icon, color, fill);
    response.on_hover_cursor(CursorIcon::PointingHand)
}

pub fn paint_icon_button(
    ui: &Ui,
    _palette: &Palette,
    rect: Rect,
    response: &Response,
    icon: Icon,
    color: Color32,
    fill: Color32,
) {
    let hover = ui
        .ctx()
        .animate_bool_with_time(response.id, response.hovered(), 0.12);
    let painter = ui.painter();
    // At rest the button sits back into the glass; it lifts on hover.
    painter.circle_filled(
        rect.center(),
        rect.width() / 2.0,
        fill.gamma_multiply(0.6)
            .lerp_to_gamma(Color32::from_white_alpha(40), hover * 0.7),
    );
    painter.circle_stroke(
        rect.center(),
        rect.width() / 2.0 - 0.5,
        Stroke::new(
            1.0_f32,
            Color32::from_white_alpha((10.0 + hover * 20.0) as u8),
        ),
    );
    let size = rect.width() * 0.42;
    paint_icon(
        painter,
        Rect::from_center_size(rect.center(), vec2(size, size)),
        icon,
        color.gamma_multiply(0.72 + 0.28 * hover),
    );
}

/// A filter chip: a small pill that shows whether it is on.
pub fn chip(
    ui: &mut Ui,
    palette: &Palette,
    label: &str,
    icon: Option<Icon>,
    selected: bool,
) -> Response {
    let galley =
        ui.painter()
            .layout_no_wrap(label.to_owned(), semibold(13.0), Color32::PLACEHOLDER);
    let icon_size = if icon.is_some() { 13.0 } else { 0.0 };
    let gap = if icon.is_some() { 7.0 } else { 0.0 };
    let content = icon_size + gap + galley.size().x;
    let (rect, response) = ui.allocate_exact_size(vec2(content + 30.0, 34.0), Sense::click());
    response.widget_info(|| {
        egui::WidgetInfo::selected(
            egui::WidgetType::SelectableLabel,
            ui.is_enabled(),
            selected,
            label,
        )
    });
    let hover = ui
        .ctx()
        .animate_bool_with_time(response.id, response.hovered(), 0.12);
    let (fill, color, stroke) = if selected {
        (palette.accent, palette.on_accent, Stroke::NONE)
    } else {
        (
            palette.glass,
            palette.muted.lerp_to_gamma(palette.text, hover),
            Stroke::new(
                1.0_f32,
                palette
                    .line
                    .lerp_to_gamma(Color32::from_white_alpha(60), hover),
            ),
        )
    };
    let painter = ui.painter();
    painter.rect(rect, 99, fill, stroke, StrokeKind::Inside);
    let mut x = rect.center().x - content / 2.0;
    if let Some(icon) = icon {
        let icon = if selected && icon == Icon::Star {
            Icon::StarFilled
        } else {
            icon
        };
        paint_icon(
            painter,
            Rect::from_min_size(
                pos2(x, rect.center().y - icon_size / 2.0),
                vec2(icon_size, icon_size),
            ),
            icon,
            color,
        );
        x += icon_size + gap;
    }
    painter.galley(
        pos2(x, rect.center().y - galley.size().y / 2.0),
        galley,
        color,
    );
    response.on_hover_cursor(CursorIcon::PointingHand)
}

/// A row of options where exactly one is picked. Returns true when the pick changed.
pub fn segmented<T: Copy + PartialEq>(
    ui: &mut Ui,
    palette: &Palette,
    current: &mut T,
    options: &[(T, &str)],
) -> bool {
    let galleys: Vec<_> = options
        .iter()
        .map(|(_, label)| {
            ui.painter()
                .layout_no_wrap((*label).to_owned(), semibold(13.0), Color32::PLACEHOLDER)
        })
        .collect();
    let widths: Vec<f32> = galleys
        .iter()
        .map(|galley| galley.size().x + 30.0)
        .collect();
    let (outer, _) =
        ui.allocate_exact_size(vec2(widths.iter().sum::<f32>() + 8.0, 40.0), Sense::hover());
    ui.painter().rect(
        outer,
        99,
        Color32::from_rgba_premultiplied(0, 0, 0, 70),
        Stroke::new(1.0_f32, palette.line),
        StrokeKind::Inside,
    );
    let mut changed = false;
    let mut x = outer.min.x + 4.0;
    for ((value, _), (galley, width)) in options.iter().zip(galleys.into_iter().zip(widths)) {
        let rect = Rect::from_min_size(pos2(x, outer.min.y + 4.0), vec2(width, 32.0));
        let response = ui
            .interact(rect, ui.id().with(("segment", x as i32)), Sense::click())
            .on_hover_cursor(CursorIcon::PointingHand);
        let selected = *current == *value;
        if response.clicked() && !selected {
            *current = *value;
            changed = true;
        }
        let color = if selected {
            ui.painter().rect_filled(rect, 99, palette.accent);
            palette.on_accent
        } else if response.hovered() {
            palette.text
        } else {
            palette.muted
        };
        ui.painter()
            .galley(rect.center() - galley.size() / 2.0, galley, color);
        x += width;
    }
    changed
}

/// An on/off switch. Returns the response; `on` is flipped when clicked.
pub fn switch(ui: &mut Ui, palette: &Palette, on: &mut bool) -> Response {
    let (rect, mut response) = ui.allocate_exact_size(vec2(50.0, 30.0), Sense::click());
    if response.clicked() {
        *on = !*on;
        response.mark_changed();
    }
    let t = ui.ctx().animate_bool_with_time(response.id, *on, 0.16);
    let painter = ui.painter();
    painter.rect(
        rect,
        99,
        Color32::from_white_alpha(26).lerp_to_gamma(palette.accent, t),
        Stroke::new(1.0_f32, palette.line),
        StrokeKind::Inside,
    );
    let x = egui::lerp(rect.left() + 15.0..=rect.right() - 15.0, t);
    painter.circle_filled(
        pos2(x, rect.center().y),
        10.5,
        Color32::from_gray(214).lerp_to_gamma(palette.on_accent, t),
    );
    response.on_hover_cursor(CursorIcon::PointingHand)
}

/// A thin rounded progress bar.
pub fn meter(ui: &mut Ui, palette: &Palette, fraction: f32) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 6.0), Sense::hover());
    ui.painter()
        .rect_filled(rect, 99, Color32::from_white_alpha(20));
    let mut filled = rect;
    filled.set_width(rect.width() * fraction.clamp(0.0, 1.0));
    if filled.width() > 0.5 {
        ui.painter().rect_filled(filled, 99, palette.accent);
    }
}

/// Muted text followed by an arrow that turns accent on hover.
pub fn text_link(ui: &mut Ui, palette: &Palette, label: &str) -> Response {
    let galley =
        ui.painter()
            .layout_no_wrap(label.to_owned(), semibold(13.0), Color32::PLACEHOLDER);
    let (rect, response) =
        ui.allocate_exact_size(vec2(galley.size().x + 20.0, 24.0), Sense::click());
    response.widget_info(|| {
        egui::WidgetInfo::labeled(egui::WidgetType::Button, ui.is_enabled(), label)
    });
    let color = if response.hovered() {
        palette.accent
    } else {
        palette.muted
    };
    let painter = ui.painter();
    painter.galley(
        pos2(rect.min.x, rect.center().y - galley.size().y / 2.0),
        galley,
        color,
    );
    paint_icon(
        painter,
        Rect::from_min_size(
            pos2(rect.max.x - 14.0, rect.center().y - 7.0),
            vec2(14.0, 14.0),
        ),
        Icon::Arrow,
        color,
    );
    response.on_hover_cursor(CursorIcon::PointingHand)
}

/// A small translucent tag drawn on top of artwork.
pub fn tag(painter: &Painter, at: Pos2, label: &str) {
    let galley = painter.layout_no_wrap(label.to_owned(), semibold(11.0), Color32::from_gray(232));
    let rect = Rect::from_min_size(at, galley.size() + vec2(18.0, 8.0));
    painter.rect_filled(rect, 99, Color32::from_rgba_premultiplied(0, 0, 0, 130));
    painter.galley(rect.min + vec2(9.0, 4.0), galley, Color32::from_gray(232));
}

/// Top corners rounded, bottom square: for artwork at the top of a card.
pub fn top_corners(radius: u8) -> CornerRadius {
    CornerRadius {
        nw: radius,
        ne: radius,
        sw: 0,
        se: 0,
    }
}

/// A small live graph: a soft filled area under a line, scaled to `max`.
pub fn sparkline(
    ui: &mut Ui,
    values: impl Iterator<Item = f32> + Clone,
    max: f32,
    height: f32,
    color: Color32,
) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::hover());
    let painter = ui.painter_at(rect);
    // A faint baseline across the whole width, so a graph that is still filling
    // in from the right reads as a timeline rather than a broken chart.
    painter.hline(
        rect.x_range(),
        rect.bottom() - 1.0,
        Stroke::new(1.0_f32, color.gamma_multiply(0.14)),
    );
    let count = values.clone().count();
    if count < 2 || max <= 0.0 {
        return;
    }
    let slots = crate::monitor::HISTORY.max(count) - 1;
    let step = rect.width() / slots as f32;
    let start = rect.right() - step * (count - 1) as f32;
    let points: Vec<Pos2> = values
        .enumerate()
        .map(|(index, value)| {
            pos2(
                start + step * index as f32,
                rect.bottom() - 1.0 - (value / max).clamp(0.0, 1.0) * (rect.height() - 3.0),
            )
        })
        .collect();
    let mut mesh = Mesh::default();
    let fill = color.gamma_multiply(0.16);
    let clear = color.gamma_multiply(0.0);
    for pair in points.windows(2) {
        let base = mesh.vertices.len() as u32;
        mesh.colored_vertex(pair[0], fill);
        mesh.colored_vertex(pair[1], fill);
        mesh.colored_vertex(pos2(pair[1].x, rect.bottom()), clear);
        mesh.colored_vertex(pos2(pair[0].x, rect.bottom()), clear);
        mesh.add_triangle(base, base + 1, base + 2);
        mesh.add_triangle(base, base + 2, base + 3);
    }
    painter.add(Shape::mesh(mesh));
    painter.add(Shape::line(points, Stroke::new(1.6_f32, color)));
}

/// A coloured dot for good, okay and poor readings.
pub fn quality_color(good: bool, okay: bool) -> Color32 {
    if good {
        Color32::from_rgb(110, 231, 160)
    } else if okay {
        Color32::from_rgb(244, 200, 98)
    } else {
        Color32::from_rgb(255, 110, 110)
    }
}
