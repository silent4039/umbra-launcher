//! Small drawing helpers and widgets for Umbra's glass look: pill buttons, chips,
//! switches and line icons painted with shapes (no font glyphs or emoji).

use crate::theme::Palette;
use eframe::egui::{
    self, Color32, CornerRadius, CursorIcon, FontFamily, FontId, Frame, Margin, Painter, Pos2,
    Rect, Response, Sense, Shape, Stroke, StrokeKind, Ui, epaint::Mesh, pos2, vec2,
};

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
    More,
    List,
    Filter,
    Back,
    Forward,
    CaretDown,
    Clock,
    Controller,
    Info,
    Calendar,
}

/// Paints an icon from the bundled Phosphor set into `rect`, outlined.
pub fn paint_icon(painter: &Painter, rect: Rect, icon: Icon, color: Color32) {
    paint_icon_weight(painter, rect, icon, color, false);
}

/// Paints an icon from the bundled Phosphor set, solid when `filled`.
/// Solid icons mark the active page and primary actions.
pub fn paint_icon_weight(painter: &Painter, rect: Rect, icon: Icon, color: Color32, filled: bool) {
    let family = if filled { "Icons Fill" } else { "Icons" };
    let filled_only = matches!(icon, Icon::Play | Icon::StarFilled);
    let family = if filled_only { "Icons Fill" } else { family };
    painter.text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        icon.glyph(),
        FontId::new(rect.width().round(), FontFamily::Name(family.into())),
        color,
    );
}

impl Icon {
    /// The Phosphor code point for each icon. `assets/fonts` holds a subset
    /// with only these glyphs, so add a new one there too.
    fn glyph(self) -> &'static str {
        match self {
            Icon::Home => "\u{e2c2}",
            Icon::Library => "\u{e464}",
            Icon::Mods => "\u{e596}",
            Icon::Bolt => "\u{e2de}",
            Icon::Network => "\u{e28e}",
            Icon::System => "\u{e610}",
            Icon::Settings => "\u{e272}",
            Icon::Play => "\u{e3d0}",
            Icon::Star | Icon::StarFilled => "\u{e46a}",
            Icon::Trash => "\u{e4a8}",
            Icon::Plus => "\u{e3d4}",
            Icon::Search => "\u{e30c}",
            Icon::Arrow => "\u{e06c}",
            Icon::Check => "\u{e182}",
            Icon::Close => "\u{e4f6}",
            Icon::Folder => "\u{e25a}",
            Icon::Download => "\u{e20c}",
            Icon::Refresh => "\u{e036}",
            Icon::External => "\u{e5de}",
            Icon::More => "\u{e1fe}",
            Icon::List => "\u{e2f2}",
            Icon::Filter => "\u{e268}",
            Icon::Back => "\u{e138}",
            Icon::CaretDown => "\u{e136}",
            Icon::Forward => "\u{e13a}",
            Icon::Clock => "\u{e19a}",
            Icon::Controller => "\u{e26e}",
            Icon::Info => "\u{e2ce}",
            Icon::Calendar => "\u{e10a}",
        }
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
    let (lift, press) = motion(ui, &response, enabled, hover);
    if ui.is_rect_visible(rect) {
        let painter = ui.painter();
        // Lifts a little on hover and squeezes when pressed, so it feels springy.
        let shape = rect
            .translate(vec2(0.0, -lift))
            .shrink2(vec2(press * 3.0, press * 1.5));
        if enabled && kind != Kind::Danger {
            let glow = if kind == Kind::Primary {
                palette.accent.gamma_multiply(0.1 + hover * 0.28)
            } else {
                Color32::from_black_alpha((60.0 * hover) as u8)
            };
            painter.add(
                egui::epaint::Shadow {
                    offset: [0, (2.0 + hover * 4.0) as i8],
                    blur: (8.0 + hover * 14.0) as u8,
                    spread: 0,
                    color: glow,
                }
                .as_shape(shape, CornerRadius::same(99)),
            );
        }
        painter.rect(shape, 99, dim(fill), stroke, StrokeKind::Inside);
        // A faint rim of light along the top edge reads as a real, glossy surface.
        let rim = if kind == Kind::Primary { 46.0 } else { 14.0 } * (0.7 + 0.3 * hover);
        painter.add(Shape::line(
            top_rim(shape.shrink(1.0)),
            Stroke::new(1.0_f32, Color32::from_white_alpha(rim as u8)),
        ));
        click_ripple(
            ui,
            &response,
            shape,
            if kind == Kind::Primary {
                palette.accent
            } else {
                palette.text
            },
        );
        let mut x = shape.center().x - content / 2.0;
        if let Some(icon) = icon {
            let nudge = if icon == Icon::Arrow {
                hover * 2.5
            } else {
                0.0
            };
            let icon_rect = Rect::from_min_size(
                pos2(x + nudge, shape.center().y - icon_size / 2.0),
                vec2(icon_size, icon_size),
            );
            paint_icon_weight(
                painter,
                icon_rect,
                icon,
                dim(text_color),
                kind == Kind::Primary && hover > 0.5,
            );
            x += icon_size + gap;
        }
        painter.galley(
            pos2(x, shape.center().y - galley.size().y / 2.0),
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

/// How far a control floats up on hover and how far it is pushed in, both eased.
fn motion(ui: &Ui, response: &Response, enabled: bool, hover: f32) -> (f32, f32) {
    let press = ui.ctx().animate_bool_with_time(
        response.id.with("press"),
        enabled && response.is_pointer_button_down_on(),
        0.07,
    );
    (hover * 1.5 * (1.0 - press), press)
}

/// The upper arc of a pill, used to paint its highlight rim.
fn top_rim(rect: Rect) -> Vec<Pos2> {
    let radius = rect.height() / 2.0;
    let mut points = Vec::new();
    let steps = 10;
    for step in 0..=steps {
        let angle =
            std::f32::consts::PI + step as f32 / steps as f32 * std::f32::consts::FRAC_PI_2 * 0.8;
        points.push(
            pos2(rect.left() + radius, rect.center().y) + radius * vec2(angle.cos(), angle.sin()),
        );
    }
    for step in 0..=steps {
        let angle = std::f32::consts::PI * 1.5
            + std::f32::consts::FRAC_PI_2 * 0.2
            + step as f32 / steps as f32 * std::f32::consts::FRAC_PI_2 * 0.8;
        points.push(
            pos2(rect.right() - radius, rect.center().y) + radius * vec2(angle.cos(), angle.sin()),
        );
    }
    points
}

/// A soft ring that spreads out and fades after a click.
fn click_ripple(ui: &Ui, response: &Response, rect: Rect, color: Color32) {
    let id = response.id.with("ripple");
    let now = ui.ctx().input(|input| input.time);
    if response.clicked() {
        ui.ctx().data_mut(|data| data.insert_temp(id, now));
    }
    let Some(start) = ui.ctx().data(|data| data.get_temp::<f64>(id)) else {
        return;
    };
    let progress = ((now - start) / 0.45) as f32;
    if progress >= 1.0 {
        ui.ctx().data_mut(|data| data.remove::<f64>(id));
        return;
    }
    let eased = 1.0 - (1.0 - progress).powi(3);
    ui.painter().rect_stroke(
        rect.expand(eased * 7.0),
        99,
        Stroke::new(1.5_f32, color.gamma_multiply(0.45 * (1.0 - progress))),
        StrokeKind::Outside,
    );
    ui.ctx().request_repaint();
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
    let (_, press) = motion(ui, response, true, hover);
    let painter = ui.painter();
    // At rest the button sits back into the glass; it swells on hover and dips when pressed.
    let radius = rect.width() / 2.0 * (1.0 + hover * 0.06 - press * 0.08);
    painter.circle_filled(
        rect.center(),
        radius,
        fill.gamma_multiply(0.6)
            .lerp_to_gamma(Color32::from_white_alpha(40), hover * 0.7),
    );
    painter.circle_stroke(
        rect.center(),
        radius - 0.5,
        Stroke::new(
            1.0_f32,
            Color32::from_white_alpha((10.0 + hover * 20.0) as u8),
        ),
    );
    let size = rect.width() * 0.44;
    paint_icon_weight(
        painter,
        Rect::from_center_size(rect.center(), vec2(size, size)),
        icon,
        color.gamma_multiply(0.72 + 0.28 * hover),
        false,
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

/// Eases `target` in from wherever the rect stood last frame, so highlights
/// slide between positions. Keeps repainting until it settles.
pub fn glide(ctx: &egui::Context, id: egui::Id, target: Rect) -> Rect {
    let dt = ctx.input(|input| input.stable_dt).min(0.05);
    let previous = ctx.data(|data| data.get_temp::<Rect>(id)).unwrap_or(target);
    let blend = 1.0 - (-dt * 16.0).exp();
    let lerp = |from: f32, to: f32| from + (to - from) * blend;
    let mut rect = Rect::from_min_max(
        pos2(
            lerp(previous.min.x, target.min.x),
            lerp(previous.min.y, target.min.y),
        ),
        pos2(
            lerp(previous.max.x, target.max.x),
            lerp(previous.max.y, target.max.y),
        ),
    );
    if (rect.min - target.min).length() < 0.3 && (rect.max - target.max).length() < 0.3 {
        rect = target;
    } else {
        ctx.request_repaint();
    }
    ctx.data_mut(|data| data.insert_temp(id, rect));
    rect
}

/// The active page marker: an accent-tinted pill with a soft inner edge.
pub fn nav_highlight(rect: Rect, palette: &Palette) -> Shape {
    let mut shapes = vec![
        // A wide, faint halo first, so the pill glows a little into the glass.
        Shape::rect_filled(rect.expand(3.0), 99, palette.accent.gamma_multiply(0.05)),
        Shape::rect_filled(rect, 99, palette.accent.gamma_multiply(0.15)),
        Shape::rect_stroke(
            rect,
            99,
            Stroke::new(1.0_f32, palette.accent.gamma_multiply(0.18)),
            StrokeKind::Inside,
        ),
    ];
    // A thin top rim of light, matching the buttons.
    shapes.push(Shape::line(
        top_rim(rect.shrink(1.0)),
        Stroke::new(1.0_f32, Color32::from_white_alpha(16)),
    ));
    Shape::Vec(shapes)
}

/// Lets the empty area `rect` move the window, and double-click to maximise.
/// Call it before drawing the controls on top, so they still get their clicks.
pub fn drag_window(ui: &mut Ui, rect: Rect, id: &str) {
    let response = ui.interact(rect, ui.id().with(id), Sense::click_and_drag());
    if response.double_clicked() {
        let maximized = ui
            .ctx()
            .input(|input| input.viewport().maximized.unwrap_or(false));
        ui.ctx()
            .send_viewport_cmd(egui::ViewportCommand::Maximized(!maximized));
    } else if response.drag_started_by(egui::PointerButton::Primary) {
        ui.ctx().send_viewport_cmd(egui::ViewportCommand::StartDrag);
    }
}

/// Minimise, maximise and close, drawn to match the glass instead of a system strip.
pub fn window_controls(ui: &mut Ui, palette: &Palette) {
    let maximized = ui
        .ctx()
        .input(|input| input.viewport().maximized.unwrap_or(false));
    ui.spacing_mut().item_spacing.x = 4.0;
    // Laid out right to left, so close comes first.
    if window_button(ui, palette, WindowButton::Close).clicked() {
        ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
    }
    let middle = if maximized {
        WindowButton::Restore
    } else {
        WindowButton::Maximize
    };
    if window_button(ui, palette, middle).clicked() {
        ui.ctx()
            .send_viewport_cmd(egui::ViewportCommand::Maximized(!maximized));
    }
    if window_button(ui, palette, WindowButton::Minimize).clicked() {
        ui.ctx()
            .send_viewport_cmd(egui::ViewportCommand::Minimized(true));
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum WindowButton {
    Minimize,
    Maximize,
    Restore,
    Close,
}

fn window_button(ui: &mut Ui, palette: &Palette, button: WindowButton) -> Response {
    let (rect, response) = ui.allocate_exact_size(vec2(34.0, 34.0), Sense::click());
    let label = match button {
        WindowButton::Minimize => "Minimise",
        WindowButton::Maximize => "Maximise",
        WindowButton::Restore => "Restore",
        WindowButton::Close => "Close",
    };
    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, label));
    let hover = ui
        .ctx()
        .animate_bool_with_time(response.id, response.hovered(), 0.12);
    let press = ui.ctx().animate_bool_with_time(
        response.id.with("press"),
        response.is_pointer_button_down_on(),
        0.06,
    );
    let close = button == WindowButton::Close;
    let fill = if close {
        Color32::from_rgb(232, 17, 35).gamma_multiply(hover * 0.9)
    } else {
        Color32::from_white_alpha((hover * 16.0) as u8)
    };
    let painter = ui.painter();
    painter.circle_filled(rect.center(), 15.0 - press * 1.0, fill);
    let color = if close {
        palette.muted.lerp_to_gamma(Color32::WHITE, hover)
    } else {
        palette.muted.lerp_to_gamma(palette.text, hover)
    };
    let stroke = Stroke::new(1.2_f32, color);
    let c = rect.center();
    match button {
        WindowButton::Minimize => {
            painter.line_segment([c + vec2(-5.0, 0.5), c + vec2(5.0, 0.5)], stroke);
        }
        WindowButton::Maximize => {
            painter.rect_stroke(
                Rect::from_center_size(c, vec2(9.5, 9.5)),
                2,
                stroke,
                StrokeKind::Middle,
            );
        }
        WindowButton::Restore => {
            painter.rect_stroke(
                Rect::from_center_size(c + vec2(-1.2, 1.2), vec2(8.0, 8.0)),
                2,
                stroke,
                StrokeKind::Middle,
            );
            painter.add(Shape::line(
                vec![
                    c + vec2(-2.4, -3.6),
                    c + vec2(3.6, -3.6),
                    c + vec2(3.6, 2.4),
                ],
                stroke,
            ));
        }
        WindowButton::Close => {
            painter.line_segment([c + vec2(-4.5, -4.5), c + vec2(4.5, 4.5)], stroke);
            painter.line_segment([c + vec2(4.5, -4.5), c + vec2(-4.5, 4.5)], stroke);
        }
    }
    response
        .on_hover_cursor(CursorIcon::PointingHand)
        .on_hover_text(label)
}

/// Without a system frame the window has no borders to grab, so the outer few
/// pixels resize it instead.
pub fn resize_edges(ctx: &egui::Context) {
    use egui::{ResizeDirection, ViewportCommand};
    let maximized = ctx.input(|input| input.viewport().maximized.unwrap_or(false));
    let Some(pointer) = ctx.input(|input| input.pointer.hover_pos()) else {
        return;
    };
    if maximized {
        return;
    }
    let screen = ctx.content_rect();
    let edge = 6.0;
    let corner = 14.0;
    let left = pointer.x - screen.left() < edge;
    let right = screen.right() - pointer.x < edge;
    let top = pointer.y - screen.top() < edge;
    let bottom = screen.bottom() - pointer.y < edge;
    let near_left = pointer.x - screen.left() < corner;
    let near_right = screen.right() - pointer.x < corner;
    let near_top = pointer.y - screen.top() < corner;
    let near_bottom = screen.bottom() - pointer.y < corner;
    let direction = if (top && near_left) || (left && near_top) {
        Some(ResizeDirection::NorthWest)
    } else if (top && near_right) || (right && near_top) {
        Some(ResizeDirection::NorthEast)
    } else if (bottom && near_left) || (left && near_bottom) {
        Some(ResizeDirection::SouthWest)
    } else if (bottom && near_right) || (right && near_bottom) {
        Some(ResizeDirection::SouthEast)
    } else if left {
        Some(ResizeDirection::West)
    } else if right {
        Some(ResizeDirection::East)
    } else if top {
        Some(ResizeDirection::North)
    } else if bottom {
        Some(ResizeDirection::South)
    } else {
        None
    };
    let Some(direction) = direction else {
        return;
    };
    ctx.set_cursor_icon(match direction {
        ResizeDirection::North | ResizeDirection::South => CursorIcon::ResizeVertical,
        ResizeDirection::East | ResizeDirection::West => CursorIcon::ResizeHorizontal,
        ResizeDirection::NorthWest | ResizeDirection::SouthEast => CursorIcon::ResizeNwSe,
        ResizeDirection::NorthEast | ResizeDirection::SouthWest => CursorIcon::ResizeNeSw,
    });
    if ctx.input(|input| input.pointer.primary_pressed()) {
        ctx.send_viewport_cmd(ViewportCommand::BeginResize(direction));
    }
}

/// Tighter letter spacing for large type, the way Inter Display is meant to be set.
pub fn tracking(size: f32) -> f32 {
    if size >= 20.0 { -size * 0.022 } else { 0.0 }
}

/// A small round back or forward arrow for the title bar. Dimmed when there is
/// nowhere to go.
pub fn nav_arrow(
    ui: &mut Ui,
    palette: &Palette,
    icon: Icon,
    enabled: bool,
    hint: &str,
) -> Response {
    let (rect, response) = ui.allocate_exact_size(
        vec2(32.0, 32.0),
        if enabled {
            Sense::click()
        } else {
            Sense::hover()
        },
    );
    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, enabled, hint));
    let hover = ui
        .ctx()
        .animate_bool_with_time(response.id, enabled && response.hovered(), 0.12);
    let (_, press) = motion(ui, &response, enabled, hover);
    let painter = ui.painter();
    painter.circle_filled(
        rect.center(),
        16.0 - press,
        Color32::from_white_alpha((hover * 16.0) as u8),
    );
    let color = if enabled {
        palette.muted.lerp_to_gamma(palette.text, hover)
    } else {
        palette.faint.gamma_multiply(0.6)
    };
    paint_icon_weight(
        painter,
        Rect::from_center_size(rect.center() + vec2(0.0, 0.0), vec2(17.0, 17.0)),
        icon,
        color,
        false,
    );
    let response = response.on_hover_text(hint);
    if enabled {
        response.on_hover_cursor(CursorIcon::PointingHand)
    } else {
        response
    }
}

/// A compact round action in the title bar. `primary` fills it with the accent.
pub fn action_button(
    ui: &mut Ui,
    palette: &Palette,
    icon: Icon,
    primary: bool,
    hint: &str,
) -> Response {
    let (rect, response) = ui.allocate_exact_size(vec2(36.0, 36.0), Sense::click());
    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, hint));
    let hover = ui
        .ctx()
        .animate_bool_with_time(response.id, response.hovered(), 0.12);
    let (lift, press) = motion(ui, &response, true, hover);
    let center = rect.center() - vec2(0.0, lift * 0.6);
    let radius = 18.0 - press * 1.5;
    let painter = ui.painter();
    if primary {
        painter.add(
            egui::epaint::Shadow {
                offset: [0, 2],
                blur: (8.0 + hover * 10.0) as u8,
                spread: 0,
                color: palette.accent.gamma_multiply(0.12 + hover * 0.25),
            }
            .as_shape(
                Rect::from_center_size(center, vec2(radius * 2.0, radius * 2.0)),
                CornerRadius::same(99),
            ),
        );
        painter.circle_filled(
            center,
            radius,
            palette.accent.lerp_to_gamma(Color32::WHITE, hover * 0.15),
        );
    } else {
        painter.circle_filled(
            center,
            radius,
            Color32::from_white_alpha((12.0 + hover * 14.0) as u8),
        );
        painter.circle_stroke(center, radius - 0.5, Stroke::new(1.0_f32, palette.line));
    }
    click_ripple(
        ui,
        &response,
        Rect::from_center_size(center, vec2(radius * 2.0, radius * 2.0)),
        if primary {
            palette.accent
        } else {
            palette.text
        },
    );
    let color = if primary {
        palette.on_accent
    } else {
        palette.muted.lerp_to_gamma(palette.text, hover)
    };
    paint_icon_weight(
        ui.painter(),
        Rect::from_center_size(center, vec2(18.0, 18.0)),
        icon,
        color,
        false,
    );
    response
        .on_hover_text(hint)
        .on_hover_cursor(CursorIcon::PointingHand)
}
