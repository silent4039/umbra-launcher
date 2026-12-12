use eframe::egui::Color32;
use serde::{Deserialize, Serialize};

/// Colour theme presets. The accent colours buttons, the active page, chips, meters and focus.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Theme {
    #[default]
    Mono,
    Ice,
    Violet,
    Rose,
    Ember,
    Gold,
    Mint,
    Crimson,
}

impl Theme {
    pub const ALL: [Self; 8] = [
        Self::Mono,
        Self::Ice,
        Self::Violet,
        Self::Rose,
        Self::Ember,
        Self::Gold,
        Self::Mint,
        Self::Crimson,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Mono => "Mono",
            Self::Ice => "Ice",
            Self::Violet => "Violet",
            Self::Rose => "Rose",
            Self::Ember => "Ember",
            Self::Gold => "Gold",
            Self::Mint => "Mint",
            Self::Crimson => "Crimson",
        }
    }

    pub fn accent(self) -> Color32 {
        match self {
            Self::Mono => Color32::from_rgb(242, 242, 242),
            Self::Ice => Color32::from_rgb(140, 207, 255),
            Self::Violet => Color32::from_rgb(180, 155, 255),
            Self::Rose => Color32::from_rgb(255, 143, 191),
            Self::Ember => Color32::from_rgb(255, 154, 92),
            Self::Gold => Color32::from_rgb(244, 207, 98),
            Self::Mint => Color32::from_rgb(110, 231, 183),
            Self::Crimson => Color32::from_rgb(255, 95, 109),
        }
    }

    /// Text and icon colour on top of the accent.
    pub fn on_accent(self) -> Color32 {
        match self {
            Self::Mono => Color32::from_rgb(13, 13, 13),
            Self::Ice => Color32::from_rgb(6, 18, 28),
            Self::Violet => Color32::from_rgb(18, 10, 36),
            Self::Rose => Color32::from_rgb(36, 8, 26),
            Self::Ember => Color32::from_rgb(31, 13, 2),
            Self::Gold => Color32::from_rgb(29, 22, 2),
            Self::Mint => Color32::from_rgb(4, 25, 15),
            Self::Crimson => Color32::from_rgb(31, 3, 6),
        }
    }
}

/// How much of the background shows through panels.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Glass {
    Frosted,
    #[default]
    Balanced,
    Clear,
}

impl Glass {
    pub const ALL: [Self; 3] = [Self::Frosted, Self::Balanced, Self::Clear];

    pub fn label(self) -> &'static str {
        match self {
            Self::Frosted => "Frosted",
            Self::Balanced => "Balanced",
            Self::Clear => "Clear",
        }
    }

    fn opacity(self) -> f32 {
        match self {
            Self::Frosted => 0.84,
            Self::Balanced => 0.64,
            Self::Clear => 0.42,
        }
    }
}

/// The colours a frame is drawn with, derived from the saved preferences.
#[derive(Clone, Copy)]
pub struct Palette {
    pub accent: Color32,
    pub on_accent: Color32,
    pub glass: Color32,
    pub glass_strong: Color32,
    pub line: Color32,
    pub text: Color32,
    pub muted: Color32,
    pub faint: Color32,
}

impl Palette {
    pub fn new(theme: Theme, glass: Glass) -> Self {
        let alpha = |opacity: f32| (opacity * 255.0) as u8;
        Self {
            accent: theme.accent(),
            on_accent: theme.on_accent(),
            glass: Color32::from_rgba_unmultiplied(20, 20, 23, alpha(glass.opacity())),
            glass_strong: Color32::from_rgba_unmultiplied(
                20,
                20,
                23,
                alpha((glass.opacity() + 0.22).min(0.96)),
            ),
            line: Color32::from_white_alpha(24),
            text: Color32::from_gray(245),
            muted: Color32::from_gray(166),
            faint: Color32::from_gray(112),
        }
    }
}
