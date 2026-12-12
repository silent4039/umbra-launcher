use eframe::egui::{
    self, Color32, ColorImage, CornerRadius, IconData, Painter, Rect, TextureHandle,
    TextureOptions, pos2,
};

use crate::library::Cover;

pub struct Artwork {
    pub mark: TextureHandle,
    pub ambient: TextureHandle,
    pub hero: TextureHandle,
    covers: [TextureHandle; 4],
}

impl Artwork {
    pub fn new(ctx: &egui::Context) -> Self {
        let mark = window_icon();
        let mark = ctx.load_texture(
            "brand mark",
            ColorImage::from_rgba_unmultiplied(
                [mark.width as usize, mark.height as usize],
                &mark.rgba,
            ),
            TextureOptions::LINEAR,
        );
        let ambient = texture(ctx, "ambient", [720, 410], |x, y| {
            10.0 + 15.0 * wave(x, y) / 250.0 + 13.0 * band(y, 0.8 - 0.64 * x, 0.13)
        });
        let hero = texture(ctx, "hero", [1000, 380], |x, y| {
            let visibility = smoothstep(0.23, 0.69, x);
            10.0 + visibility * wave(x, y) * 0.9
        });
        let covers = Cover::ALL.map(|cover| {
            texture(ctx, cover.label(), [320, 140], |x, y| {
                cover_value(cover, x, y)
            })
        });
        Self {
            mark,
            ambient,
            hero,
            covers,
        }
    }

    pub fn cover(&self, cover: Cover) -> &TextureHandle {
        &self.covers[cover as usize]
    }
}

/// Paints a texture so it fills `rect`, cropping instead of stretching.
pub fn paint_fill(
    painter: &Painter,
    texture: &TextureHandle,
    rect: Rect,
    radius: impl Into<CornerRadius>,
) {
    let [width, height] = texture.size();
    let texture_aspect = width as f32 / height as f32;
    let rect_aspect = rect.width() / rect.height().max(1.0);
    let uv = if rect_aspect > texture_aspect {
        let visible = texture_aspect / rect_aspect;
        Rect::from_min_max(
            pos2(0.0, 0.5 - visible / 2.0),
            pos2(1.0, 0.5 + visible / 2.0),
        )
    } else {
        let visible = rect_aspect / texture_aspect;
        Rect::from_min_max(
            pos2(0.5 - visible / 2.0, 0.0),
            pos2(0.5 + visible / 2.0, 1.0),
        )
    };
    painter.add(
        egui::epaint::RectShape::filled(rect, radius, Color32::WHITE)
            .with_texture(texture.id(), uv),
    );
}

fn texture(
    ctx: &egui::Context,
    name: &str,
    size: [usize; 2],
    brightness: impl Fn(f32, f32) -> f32,
) -> TextureHandle {
    let [width, height] = size;
    let pixels = (0..height)
        .flat_map(|row| (0..width).map(move |column| (row, column)))
        .map(|(row, column)| {
            let x = column as f32 / (width - 1) as f32;
            let y = row as f32 / (height - 1) as f32;
            let grain =
                ((row.wrapping_mul(131) ^ column.wrapping_mul(61)) % 11) as f32 / 11.0 - 0.5;
            Color32::from_gray((brightness(x, y) + grain * 2.0).clamp(0.0, 255.0) as u8)
        })
        .collect();
    ctx.load_texture(name, ColorImage::new(size, pixels), TextureOptions::LINEAR)
}

fn band(value: f32, center: f32, spread: f32) -> f32 {
    (-((value - center) / spread).powi(2)).exp()
}

fn smoothstep(start: f32, end: f32, value: f32) -> f32 {
    let value = ((value - start) / (end - start)).clamp(0.0, 1.0);
    value * value * (3.0 - 2.0 * value)
}

fn wave(x: f32, y: f32) -> f32 {
    // Two widening ribbons cross along the right edge, with a deep shadow between them.
    let upper = 0.02 + 0.38 * x - 0.55 * (x - 0.62).powi(2);
    let lower = 0.93 - 0.35 * x - 1.9 * (x - 0.49).max(0.0).powi(2);
    let reflection = 1.16 - 0.67 * (x - 0.64).max(0.0);
    105.0 * band(y, upper - 0.17, 0.22)
        + 125.0 * band(y, lower, 0.059 + x * 0.066)
        + 42.0 * band(y, lower + 0.13, 0.21)
        + 126.0 * band(x, 0.94, 0.083) * band(y, reflection, 0.23)
        + 52.0 * band(x, 1.02, 0.14) * band(y, 0.13, 0.28)
}

fn cover_value(cover: Cover, x: f32, y: f32) -> f32 {
    match cover {
        Cover::Lunar => {
            let moon = ((x - 0.7).powi(2) + ((y - 0.29) * 0.45).powi(2)).sqrt();
            let ridge = 0.54 + (x * 21.0).sin() * 0.12 + (x * 39.0).sin() * 0.06;
            if y > ridge {
                24.0 + band(y, ridge, 0.11) * 54.0
            } else {
                15.0 + 172.0 * (1.0 - smoothstep(0.056, 0.063, moon))
                    + 32.0 * band(moon, 0.067, 0.044)
            }
        }
        Cover::Echoes => {
            11.0 + 62.0 * band(y, 0.33 + (x - 0.78) * 0.51, 0.34)
                + 112.0 * band(y, 0.23 + 1.4 * (x - 0.79).powi(2), 0.072) * band(x, 0.86, 0.45)
        }
        Cover::Fracture => {
            let angle = (y - 0.55).atan2((x - 0.74) * 2.3);
            28.0 + 60.0 * (angle * 8.0).cos().max(0.0) + 45.0 * band(x, 0.75, 0.25)
        }
        Cover::Solstice => {
            12.0 + 142.0
                * band(x, 0.66, 0.35)
                * band(y, 0.57, 0.21)
                * if y < 0.61 { 1.0 } else { 0.31 }
        }
    }
}

pub fn window_icon() -> IconData {
    let size = 48;
    let mut rgba = Vec::with_capacity(size * size * 4);
    for y in 0..size {
        for x in 0..size {
            let radius = (x as f32 - 23.5).hypot(y as f32 - 25.0);
            let stem = (8..15).contains(&x) || (33..40).contains(&x);
            let marked = ((8..26).contains(&y) && stem)
                || (y >= 25 && (9.0..16.0).contains(&radius))
                || ((21..27).contains(&x) && (8..24).contains(&y));
            rgba.extend(if marked {
                [246, 246, 246, 255]
            } else {
                [0, 0, 0, 0]
            });
        }
    }
    IconData {
        rgba,
        width: size as u32,
        height: size as u32,
    }
}
