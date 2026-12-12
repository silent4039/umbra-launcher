//! Art for games that are missing some. Every game gets a cover, a banner, a logo and an
//! icon: the real picture when one was found, otherwise one drawn here from whatever art
//! the game does have, its name, and a colour picked from that name.

use crate::artwork;
use crate::covers::{Cover, GameArt};
use crate::widgets::display;
use eframe::egui::{
    self, Align, Color32, CornerRadius, FontId, Mesh, Painter, Rect, TextureHandle,
    text::LayoutJob, vec2,
};

/// Two colours from a game's name, so its placeholder looks the same every time.
pub fn colours(title: &str) -> (Color32, Color32) {
    let hash = title.bytes().fold(2166136261_u32, |hash, byte| {
        (hash ^ u32::from(byte)).wrapping_mul(16777619)
    });
    let hue = (hash % 360) as f32 / 360.0;
    let shift = 0.08 + ((hash >> 9) % 10) as f32 / 100.0;
    let first = egui::ecolor::Hsva::new(hue, 0.72, 0.62, 1.0);
    let second = egui::ecolor::Hsva::new((hue + shift) % 1.0, 0.85, 0.22, 1.0);
    (first.into(), second.into())
}

/// The background every placeholder starts from: the game's own art blurred when it has
/// any, otherwise a diagonal gradient in its colours with Umbra's texture on top.
pub fn paint_base(painter: &Painter, rect: Rect, radius: u8, title: &str, art: Option<&GameArt>) {
    let found = art.and_then(GameArt::backdrop);
    match found {
        Some(found) => {
            artwork::paint_fill(painter, &found.backdrop, rect, radius);
            painter.rect_filled(rect, radius, Color32::from_black_alpha(70));
        }
        None => {
            let gradient = gradient_texture(painter.ctx(), title);
            painter.add(
                egui::epaint::RectShape::filled(rect, radius, Color32::WHITE).with_texture(
                    gradient.id(),
                    // Sample between texel centres so the four colours blend smoothly.
                    Rect::from_min_max(egui::pos2(0.25, 0.25), egui::pos2(0.75, 0.75)),
                ),
            );
        }
    }
}

/// A 2 by 2 texture of a game's colours. Drawn large with linear filtering it is a
/// smooth diagonal gradient that keeps rounded corners. Made once per game.
fn gradient_texture(ctx: &egui::Context, title: &str) -> TextureHandle {
    let id = egui::Id::new(("placeholder-gradient", title));
    if let Some(texture) = ctx.data(|data| data.get_temp::<TextureHandle>(id)) {
        return texture;
    }
    let (light, dark) = colours(title);
    let image = egui::ColorImage::new(
        [2, 2],
        vec![
            light,
            light.lerp_to_gamma(dark, 0.5),
            light.lerp_to_gamma(dark, 0.75),
            dark,
        ],
    );
    let texture = ctx.load_texture(
        format!("placeholder-{title}"),
        image,
        egui::TextureOptions::LINEAR,
    );
    ctx.data_mut(|data| data.insert_temp(id, texture.clone()));
    texture
}

/// A full tall cover: banner art across the top when there is one, then the logo,
/// or the icon and the name.
pub fn paint_cover(painter: &Painter, rect: Rect, radius: u8, title: &str, art: Option<&GameArt>) {
    paint_base(painter, rect, radius, title, art);
    let hero = art.and_then(|art| art.hero.as_ref());
    if let Some(hero) = hero {
        let band = Rect::from_min_max(
            rect.min,
            egui::pos2(rect.right(), rect.top() + rect.height() * 0.52),
        );
        paint_fading(painter, &hero.texture, band, radius);
    }
    let width = rect.width() - 28.0;
    let logo_box = Rect::from_center_size(
        egui::pos2(
            rect.center().x,
            rect.top() + rect.height() * if hero.is_some() { 0.68 } else { 0.5 },
        ),
        vec2(width, rect.height() * 0.22),
    );
    if paint_logo(painter, logo_box, art) {
        return;
    }
    let icon = art.and_then(|art| art.icon.as_ref());
    let mut text_top = if hero.is_some() {
        rect.top() + rect.height() * 0.56
    } else {
        rect.top() + rect.height() * 0.36
    };
    if let Some(icon) = icon
        && hero.is_none()
    {
        let size = (rect.width() * 0.34).min(72.0);
        let place = Rect::from_center_size(
            egui::pos2(rect.center().x, text_top - size * 0.2),
            vec2(size, size),
        );
        paint_contained(painter, &icon.texture, icon.aspect, place);
        text_top = place.bottom() + 14.0;
    }
    let size = (rect.width() / 8.0).clamp(15.0, 26.0);
    let galley = painter.layout_job(centred(title, display(size), Color32::WHITE, width));
    // Centred rows are laid out around x = 0.
    let at = egui::pos2(rect.center().x, text_top);
    painter.galley(at, galley, Color32::WHITE);
}

/// Draws the game's logo to fit inside `rect`. Returns false when it has none.
pub fn paint_logo(painter: &Painter, rect: Rect, art: Option<&GameArt>) -> bool {
    let Some(logo) = art.and_then(|art| art.logo.as_ref()) else {
        return false;
    };
    paint_contained(painter, &logo.texture, logo.aspect, rect);
    true
}

/// A square icon: the real one, or the name's initials on its colours.
pub fn paint_icon(painter: &Painter, rect: Rect, radius: u8, title: &str, art: Option<&GameArt>) {
    if let Some(icon) = art.and_then(|art| art.icon.as_ref()) {
        painter.rect_filled(rect, radius, Color32::from_black_alpha(90));
        paint_contained(
            painter,
            &icon.texture,
            icon.aspect,
            rect.shrink(rect.width() * 0.08),
        );
        return;
    }
    paint_base(painter, rect, radius, title, art);
    painter.text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        initials(title),
        display((rect.height() * 0.42).max(10.0)),
        Color32::WHITE,
    );
}

/// The first letters of the first two words, such as "HP" for Hollow Peaks.
pub fn initials(title: &str) -> String {
    let mut letters: String = title
        .split(|c: char| !c.is_alphanumeric())
        .filter(|word| {
            !word.is_empty() && !matches!(word.to_lowercase().as_str(), "the" | "of" | "a")
        })
        .filter_map(|word| word.chars().next())
        .take(2)
        .collect();
    if letters.is_empty() {
        letters = title.chars().take(1).collect();
    }
    letters.to_uppercase()
}

/// Fits a picture inside `rect` without cropping, centred.
pub fn paint_contained(painter: &Painter, texture: &TextureHandle, aspect: f32, rect: Rect) {
    let aspect = aspect.max(0.05);
    let size = if rect.width() / rect.height() > aspect {
        vec2(rect.height() * aspect, rect.height())
    } else {
        vec2(rect.width(), rect.width() / aspect)
    };
    let place = Rect::from_center_size(rect.center(), size);
    painter.image(
        texture.id(),
        place,
        Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
        Color32::WHITE,
    );
}

/// A cover the real one stands in for: tall art when found, else a drawn one.
pub fn paint_cover_or_real(
    painter: &Painter,
    rect: Rect,
    radius: u8,
    title: &str,
    art: Option<&GameArt>,
) {
    match art
        .and_then(|art| art.cover.as_ref())
        .filter(|cover| Cover::is_tall(cover))
    {
        Some(cover) => artwork::paint_fill(painter, &cover.texture, rect, radius),
        None => paint_cover(painter, rect, radius, title, art),
    }
}

fn centred(text: &str, font: FontId, color: Color32, width: f32) -> LayoutJob {
    let mut job = LayoutJob::simple(text.to_owned(), font, color, width);
    job.halign = Align::Center;
    job.wrap.max_rows = 4;
    job
}

/// Paints `texture` over `rect` with rounded top corners, fading out towards the bottom.
fn paint_fading(painter: &Painter, texture: &TextureHandle, rect: Rect, radius: u8) {
    let uv = artwork::cover_uv(texture, rect);
    let split = 0.6;
    let solid = Rect::from_min_max(rect.min, rect.lerp_inside(vec2(1.0, split)));
    let solid_uv = Rect::from_min_max(uv.min, uv.lerp_inside(vec2(1.0, split)));
    painter.add(
        egui::epaint::RectShape::filled(
            solid,
            CornerRadius {
                nw: radius,
                ne: radius,
                sw: 0,
                se: 0,
            },
            Color32::WHITE,
        )
        .with_texture(texture.id(), solid_uv),
    );
    let mut mesh = Mesh::with_texture(texture.id());
    for (v, alpha) in [(split, 1.0_f32), (1.0, 0.0)] {
        for u in [0.0, 1.0] {
            mesh.vertices.push(egui::epaint::Vertex {
                pos: rect.lerp_inside(vec2(u, v)),
                uv: uv.lerp_inside(vec2(u, v)),
                color: Color32::WHITE.gamma_multiply(alpha),
            });
        }
    }
    mesh.add_triangle(0, 1, 3);
    mesh.add_triangle(0, 3, 2);
    painter.add(mesh);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picks_steady_colours_and_initials() {
        assert_eq!(colours("Night Ferry"), colours("Night Ferry"));
        assert_ne!(colours("Night Ferry"), colours("Quiet Harbor"));
        assert_eq!(initials("Quiet Harbor"), "QH");
        assert_eq!(initials("lumen"), "L");
    }
}
