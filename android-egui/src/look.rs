//! Visual customisation preferences and resolved surface styling, matching Acrux's `ui::look`:
//! theme shapes & effects, visual overrides (corners, surface finish, border weight, backdrop
//! intensity, UI scale, quick accent override) and speech-bubble customisation.
//!
//! Every visual override defaults to `Theme`, so each built-in theme drives its own shapes and
//! effects out of the box (e.g. Laptop's crisp 4 px corners, bold `#b25435` borders and warm
//! amber shadows vs Naron's rounded cosmic glass) while letting the user override any single
//! dimension in Settings > Look.

use crate::settings::ThemeMode;
use egui::Color32;
use serde::{Deserialize, Serialize};

/// Corner geometry across cards, panels, controls, tabs, and popups.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum CornerStyle {
    /// Follow the active theme's own shape profile.
    #[default]
    Theme,
    /// Razor-sharp 2 px corners.
    Sharp,
    /// Crisp 4 px corners (dotfiles Paper / Laptop standard).
    Crisp,
    /// Naron's signature rounded glass (14 px cards, 20 px composer, full pills).
    Rounded,
    /// Extra-soft pill geometry (18 px cards, 24 px composer).
    Soft,
}

impl CornerStyle {
    pub const ALL: [Self; 5] = [Self::Theme, Self::Sharp, Self::Crisp, Self::Rounded, Self::Soft];

    pub fn label(self) -> &'static str {
        match self {
            Self::Theme => "Theme",
            Self::Sharp => "Sharp",
            Self::Crisp => "Crisp (4 px)",
            Self::Rounded => "Rounded",
            Self::Soft => "Soft",
        }
    }
}

/// Panel and floating surface finish.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum SurfaceFinish {
    /// Follow the active theme's surface effects.
    #[default]
    Theme,
    /// Frosted translucent glass with ribbons and sheen.
    Glass,
    /// Clean solid panels without glass ribbons, blobs, or sheen.
    Solid,
    /// Crisp framed parchment/sheet look with bold accent trim and offset shadow.
    Framed,
}

impl SurfaceFinish {
    pub const ALL: [Self; 4] = [Self::Theme, Self::Glass, Self::Solid, Self::Framed];

    pub fn label(self) -> &'static str {
        match self {
            Self::Theme => "Theme",
            Self::Glass => "Glass",
            Self::Solid => "Solid",
            Self::Framed => "Framed",
        }
    }
}

/// Panel, card, and control outline thickness.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum BorderWeight {
    /// Follow the active theme (Laptop: 2 px, others: 1 px).
    #[default]
    Theme,
    /// 1 px hairline.
    Hairline,
    /// 2 px crisp frame.
    Bold,
    /// 3 px heavy frame.
    Heavy,
}

impl BorderWeight {
    pub const ALL: [Self; 4] = [Self::Theme, Self::Hairline, Self::Bold, Self::Heavy];

    pub fn label(self) -> &'static str {
        match self {
            Self::Theme => "Theme",
            Self::Hairline => "1 px",
            Self::Bold => "2 px",
            Self::Heavy => "3 px",
        }
    }
}

/// Intensity of the backdrop behind panels.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum SkyStyle {
    /// Active theme's backdrop balance.
    #[default]
    Theme,
    /// Stronger glows and nebula detail.
    Vivid,
    /// Quieter backdrop.
    Subtle,
    /// Soft colour mesh only (no stars or orbit arc).
    Minimal,
    /// Flat single background colour.
    Solid,
}

impl SkyStyle {
    pub const ALL: [Self; 5] = [Self::Theme, Self::Vivid, Self::Subtle, Self::Minimal, Self::Solid];

    pub fn label(self) -> &'static str {
        match self {
            Self::Theme => "Theme",
            Self::Vivid => "Vivid",
            Self::Subtle => "Subtle",
            Self::Minimal => "Mesh only",
            Self::Solid => "Flat",
        }
    }
}

/// Quick one-click UI scale (applied as egui zoom factor).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum UiScale {
    S90,
    #[default]
    S100,
    S110,
    S120,
}

impl UiScale {
    pub const ALL: [Self; 4] = [Self::S90, Self::S100, Self::S110, Self::S120];

    pub fn label(self) -> &'static str {
        match self {
            Self::S90 => "90%",
            Self::S100 => "100%",
            Self::S110 => "110%",
            Self::S120 => "120%",
        }
    }

    pub fn factor(self) -> f32 {
        match self {
            Self::S90 => 0.90,
            Self::S100 => 1.0,
            Self::S110 => 1.10,
            Self::S120 => 1.20,
        }
    }
}

/// One-click accent colour override (overrides agent/theme accents without editing hex codes).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum AccentPreset {
    #[default]
    Theme,
    Gold,
    Cyan,
    Ember,
    Violet,
    Emerald,
    PaperOrange,
    PaperBlue,
}

impl AccentPreset {
    pub const ALL: [Self; 8] = [
        Self::Theme,
        Self::Gold,
        Self::Cyan,
        Self::Ember,
        Self::Violet,
        Self::Emerald,
        Self::PaperOrange,
        Self::PaperBlue,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Theme => "Theme",
            Self::Gold => "Gold",
            Self::Cyan => "Cyan",
            Self::Ember => "Ember",
            Self::Violet => "Violet",
            Self::Emerald => "Emerald",
            Self::PaperOrange => "Rust",
            Self::PaperBlue => "Cobalt",
        }
    }

    /// 3-stop agent accent ramp `(agent-1, agent-2, agent-3)` when overriding theme accent.
    pub fn ramp(self) -> Option<[Color32; 3]> {
        let h = crate::theme::hex;
        match self {
            Self::Theme => None,
            Self::Gold => Some([h(0xffe29a), h(0xffc24b), h(0xff9a3d)]),
            Self::Cyan => Some([h(0x7fe3ff), h(0x36bdd8), h(0x3f8cff)]),
            Self::Ember => Some([h(0xffd08a), h(0xf0a35e), h(0xef7a6b)]),
            Self::Violet => Some([h(0xf0b3ff), h(0xc084fc), h(0xe879c9)]),
            Self::Emerald => Some([h(0xa7f3d0), h(0x34d399), h(0x22c1c3)]),
            Self::PaperOrange => Some([h(0xef8528), h(0xb25435), h(0x8a4526)]),
            Self::PaperBlue => Some([h(0x5eb4ff), h(0x2892ef), h(0x1a5d99)]),
        }
    }

    /// Matching solid fill stops `(fill-1, fill-2, fill-3)` readable under white text.
    pub fn fill_ramp(self) -> Option<[Color32; 3]> {
        let h = crate::theme::hex;
        match self {
            Self::Theme => None,
            Self::Gold => Some([h(0xa16207), h(0xca8a04), h(0xc2410c)]),
            Self::Cyan => Some([h(0x17739f), h(0x1f5fcc), h(0x3b4fd6)]),
            Self::Ember => Some([h(0xad5326), h(0xb63d4e), h(0x943d96)]),
            Self::Violet => Some([h(0x7e22ce), h(0xa21caf), h(0xbe123c)]),
            Self::Emerald => Some([h(0x0f766e), h(0x0d8a61), h(0x0369a1)]),
            Self::PaperOrange => Some([h(0xb25435), h(0x8a4526), h(0x763720)]),
            Self::PaperBlue => Some([h(0x1a5d99), h(0x184b82), h(0x163d6b)]),
        }
    }

    /// Readable ink colour for dark and light themes.
    pub fn ink(self, light: bool) -> Option<Color32> {
        let h = crate::theme::hex;
        match (self, light) {
            (Self::Theme, _) => None,
            (Self::Gold, false) => Some(h(0xfef3c7)),
            (Self::Gold, true) => Some(h(0x854d0e)),
            (Self::Cyan, false) => Some(h(0x7fd6ee)),
            (Self::Cyan, true) => Some(h(0x0c5d99)),
            (Self::Ember, false) => Some(h(0xf6a98f)),
            (Self::Ember, true) => Some(h(0x9e3522)),
            (Self::Violet, false) => Some(h(0xe879f9)),
            (Self::Violet, true) => Some(h(0x7d158a)),
            (Self::Emerald, false) => Some(h(0x6ee7b7)),
            (Self::Emerald, true) => Some(h(0x08684d)),
            (Self::PaperOrange, false) => Some(h(0xf6a98f)),
            (Self::PaperOrange, true) => Some(h(0x8a4526)),
            (Self::PaperBlue, false) => Some(h(0x93c5fd)),
            (Self::PaperBlue, true) => Some(h(0x1a5d99)),
        }
    }
}

/// Geometry of the user's speech bubble in the conversation stream.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum BubbleShape {
    /// Follow the active theme (Naron: Chat, Black Hole: Card, Laptop: Sharp).
    #[default]
    Theme,
    /// Classic speech bubble with a tucked bottom tail corner (`18 18 6 18`).
    Chat,
    /// Soft pill (`20 20 20 20`).
    Pill,
    /// Clean rounded card (`10 10 10 10`).
    Card,
    /// Crisp 4 px framed box (Laptop / Paper aesthetic).
    Sharp,
    /// Minimal accent bar with subtle wash.
    Minimal,
}

impl BubbleShape {
    pub const ALL: [Self; 6] = [Self::Theme, Self::Chat, Self::Pill, Self::Card, Self::Sharp, Self::Minimal];

    pub fn label(self) -> &'static str {
        match self {
            Self::Theme => "Theme",
            Self::Chat => "Chat",
            Self::Pill => "Pill",
            Self::Card => "Card",
            Self::Sharp => "Sharp",
            Self::Minimal => "Minimal",
        }
    }
}

/// Fill and border treatment of the user's speech bubble.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum BubbleStyle {
    /// Follow the active theme (Naron: cosmic indigo gradient, Laptop: warm charcoal solid with rust trim).
    #[default]
    Theme,
    /// 135° gradient.
    Gradient,
    /// Matches the active agent's fill gradient.
    Agent,
    /// Soft translucent tint with a border and theme body text.
    Soft,
    /// Crisp outline only, with theme body text.
    Outlined,
    /// Flat solid fill.
    Solid,
}

impl BubbleStyle {
    pub const ALL: [Self; 6] = [Self::Theme, Self::Gradient, Self::Agent, Self::Soft, Self::Outlined, Self::Solid];

    pub fn label(self) -> &'static str {
        match self {
            Self::Theme => "Theme",
            Self::Gradient => "Gradient",
            Self::Agent => "Agent",
            Self::Soft => "Soft glass",
            Self::Outlined => "Outlined",
            Self::Solid => "Solid",
        }
    }
}

/// Horizontal placement of the user's speech bubble.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum BubbleAlign {
    #[default]
    Right,
    Left,
    Full,
}

impl BubbleAlign {
    pub const ALL: [Self; 3] = [Self::Right, Self::Left, Self::Full];

    pub fn label(self) -> &'static str {
        match self {
            Self::Right => "Right",
            Self::Left => "Left",
            Self::Full => "Full width",
        }
    }
}

/// Quick one-click speech bubble colour swatches `(label, hex)`.
pub const BUBBLE_SWATCHES: [(&str, &str); 8] = [
    ("Theme", ""),
    ("Indigo", "#4f46e5"),
    ("Slate", "#6f6b60"),
    ("Rust", "#b25435"),
    ("Amber", "#d97706"),
    ("Cobalt", "#1a5d99"),
    ("Emerald", "#1c7c54"),
    ("Plum", "#7d3fbf"),
];

/// Speech-bubble preferences persisted in `settings.json`.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct BubblePrefs {
    pub shape: BubbleShape,
    pub style: BubbleStyle,
    pub align: BubbleAlign,
    /// Optional `#rrggbb` override for the bubble colour; empty = theme default.
    pub color: String,
}

impl BubblePrefs {
    pub fn parsed_color(&self) -> Option<Color32> {
        let s = self.color.trim();
        if s.is_empty() {
            return None;
        }
        Color32::from_hex(s).ok()
    }

    pub fn is_default(&self) -> bool {
        self.shape == BubbleShape::Theme
            && self.style == BubbleStyle::Theme
            && self.align == BubbleAlign::Right
            && self.color.trim().is_empty()
    }
}

/// All visual customisation preferences persisted in `settings.json`.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct LookPrefs {
    pub corners: CornerStyle,
    pub surface: SurfaceFinish,
    pub border: BorderWeight,
    pub sky: SkyStyle,
    pub accent: AccentPreset,
    pub ui_scale: UiScale,
    pub bubble: BubblePrefs,
}

impl LookPrefs {
    /// True when any visual override differs from the pure theme default.
    pub fn has_overrides(&self) -> bool {
        self.corners != CornerStyle::Theme
            || self.surface != SurfaceFinish::Theme
            || self.border != BorderWeight::Theme
            || self.sky != SkyStyle::Theme
            || self.accent != AccentPreset::Theme
            || self.ui_scale != UiScale::S100
    }

    /// Resets shape/surface/backdrop/accent/scale overrides back to theme defaults (keeps speech bubble).
    pub fn reset_overrides(&mut self) {
        self.corners = CornerStyle::Theme;
        self.surface = SurfaceFinish::Theme;
        self.border = BorderWeight::Theme;
        self.sky = SkyStyle::Theme;
        self.accent = AccentPreset::Theme;
        self.ui_scale = UiScale::S100;
    }
}

/// Resolved numeric shape and surface tokens carried in [`crate::theme::Theme`] and
/// [`crate::fx::Tokens`]. Derived from `(ThemeMode, &LookPrefs)`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SurfaceStyle {
    /// Cards, popovers, tool cards, work surfaces (Naron: 14, Laptop: 4).
    pub card_radius: f32,
    /// Small controls, buttons, inputs, agent tiles (Naron: 8, Laptop: 4).
    pub ctrl_radius: f32,
    /// Composer outer container radius (Naron: 20, Laptop: 4).
    pub composer_radius: f32,
    /// 0.0 = pills use `ctrl_radius` (Laptop crisp 4 px), 1.0 = full half-height capsule.
    pub pill_roundness: f32,
    /// Modal sheet top corners (Naron: 22, Laptop: 6).
    pub sheet_radius: f32,
    /// Primary structural/active border width in points (Naron: 1.0, Laptop: 2.0).
    pub border_width: f32,
    /// Secondary hairline/card border width in points (Naron: 1.0, Laptop: 1.5).
    pub border_subtle: f32,
    /// Glass decoration multiplier (1.0 = full ribbons/sheen/blobs/frost, 0.0 = flat/matte/framed).
    pub glass_strength: f32,
    /// Directional offset for elevation shadows (Laptop: `[-3.0, 3.0]`, Naron: `[0.0, 6.0]`).
    pub shadow_offset: [f32; 2],
    /// Optional shadow colour tint (Laptop: warm amber `#ffaa00`).
    pub shadow_tint: Option<Color32>,
    /// Laptop/Paper framed trim & high-contrast frame cues.
    pub paper_trim: bool,
    /// Resolved speech bubble shape (never `Theme`).
    pub bubble_shape: BubbleShape,
    /// Resolved speech bubble style (never `Theme`).
    pub bubble_style: BubbleStyle,
    /// Resolved speech bubble alignment.
    pub bubble_align: BubbleAlign,
    /// Optional user-chosen speech bubble colour.
    pub bubble_color: Option<Color32>,
}

impl SurfaceStyle {
    /// Theme-native shape & effect profile (before user overrides).
    pub fn for_theme(mode: ThemeMode) -> Self {
        match mode {
            ThemeMode::Dark => Self {
                card_radius: 14.0,
                ctrl_radius: 8.0,
                composer_radius: 20.0,
                pill_roundness: 1.0,
                sheet_radius: 22.0,
                border_width: 1.0,
                border_subtle: 1.0,
                glass_strength: 1.0,
                shadow_offset: [0.0, 6.0],
                shadow_tint: None,
                paper_trim: false,
                bubble_shape: BubbleShape::Chat,
                bubble_style: BubbleStyle::Gradient,
                bubble_align: BubbleAlign::Right,
                bubble_color: None,
            },
            ThemeMode::BlackHole => Self {
                card_radius: 8.0,
                ctrl_radius: 6.0,
                composer_radius: 12.0,
                pill_roundness: 0.55,
                sheet_radius: 14.0,
                border_width: 1.0,
                border_subtle: 1.0,
                glass_strength: 0.45,
                shadow_offset: [0.0, 4.0],
                shadow_tint: None,
                paper_trim: false,
                bubble_shape: BubbleShape::Card,
                bubble_style: BubbleStyle::Gradient,
                bubble_align: BubbleAlign::Right,
                bubble_color: None,
            },
            ThemeMode::Slate => Self {
                card_radius: 10.0,
                ctrl_radius: 6.0,
                composer_radius: 14.0,
                pill_roundness: 0.7,
                sheet_radius: 16.0,
                border_width: 1.0,
                border_subtle: 1.0,
                glass_strength: 0.55,
                shadow_offset: [0.0, 5.0],
                shadow_tint: None,
                paper_trim: false,
                bubble_shape: BubbleShape::Chat,
                bubble_style: BubbleStyle::Gradient,
                bubble_align: BubbleAlign::Right,
                bubble_color: None,
            },
            ThemeMode::Light => Self {
                card_radius: 14.0,
                ctrl_radius: 8.0,
                composer_radius: 20.0,
                pill_roundness: 1.0,
                sheet_radius: 22.0,
                border_width: 1.0,
                border_subtle: 1.0,
                glass_strength: 0.95,
                shadow_offset: [0.0, 6.0],
                shadow_tint: None,
                paper_trim: false,
                bubble_shape: BubbleShape::Chat,
                bubble_style: BubbleStyle::Gradient,
                bubble_align: BubbleAlign::Right,
                bubble_color: None,
            },
            ThemeMode::LightColor => Self {
                card_radius: 16.0,
                ctrl_radius: 10.0,
                composer_radius: 22.0,
                pill_roundness: 1.0,
                sheet_radius: 24.0,
                border_width: 1.0,
                border_subtle: 1.0,
                glass_strength: 1.15,
                shadow_offset: [0.0, 8.0],
                shadow_tint: None,
                paper_trim: false,
                bubble_shape: BubbleShape::Chat,
                bubble_style: BubbleStyle::Gradient,
                bubble_align: BubbleAlign::Right,
                bubble_color: None,
            },
            ThemeMode::Laptop => Self {
                card_radius: 4.0,
                ctrl_radius: 4.0,
                composer_radius: 4.0,
                pill_roundness: 0.0,
                sheet_radius: 6.0,
                border_width: 2.0,
                border_subtle: 1.5,
                glass_strength: 0.0,
                shadow_offset: [-3.0, 3.0],
                shadow_tint: Some(Color32::from_rgba_unmultiplied(0xff, 0xaa, 0x00, 0x55)),
                paper_trim: true,
                bubble_shape: BubbleShape::Sharp,
                bubble_style: BubbleStyle::Solid,
                bubble_align: BubbleAlign::Right,
                bubble_color: None,
            },
            ThemeMode::Custom => Self {
                card_radius: 12.0,
                ctrl_radius: 8.0,
                composer_radius: 18.0,
                pill_roundness: 0.9,
                sheet_radius: 20.0,
                border_width: 1.0,
                border_subtle: 1.0,
                glass_strength: 0.75,
                shadow_offset: [0.0, 6.0],
                shadow_tint: None,
                paper_trim: false,
                bubble_shape: BubbleShape::Chat,
                bubble_style: BubbleStyle::Gradient,
                bubble_align: BubbleAlign::Right,
                bubble_color: None,
            },
        }
    }

    /// Theme profile combined with the user's explicit visual overrides.
    pub fn resolve(mode: ThemeMode, look: &LookPrefs) -> Self {
        let mut s = Self::for_theme(mode);
        match look.corners {
            CornerStyle::Theme => {}
            CornerStyle::Sharp => {
                s.card_radius = 2.0;
                s.ctrl_radius = 2.0;
                s.composer_radius = 2.0;
                s.pill_roundness = 0.0;
                s.sheet_radius = 4.0;
            }
            CornerStyle::Crisp => {
                s.card_radius = 4.0;
                s.ctrl_radius = 4.0;
                s.composer_radius = 4.0;
                s.pill_roundness = 0.0;
                s.sheet_radius = 6.0;
            }
            CornerStyle::Rounded => {
                s.card_radius = 14.0;
                s.ctrl_radius = 8.0;
                s.composer_radius = 20.0;
                s.pill_roundness = 1.0;
                s.sheet_radius = 22.0;
            }
            CornerStyle::Soft => {
                s.card_radius = 18.0;
                s.ctrl_radius = 12.0;
                s.composer_radius = 24.0;
                s.pill_roundness = 1.0;
                s.sheet_radius = 26.0;
            }
        }
        match look.surface {
            SurfaceFinish::Theme => {}
            SurfaceFinish::Glass => {
                s.glass_strength = 1.0;
                s.paper_trim = false;
                if mode == ThemeMode::Laptop {
                    s.shadow_tint = None;
                    s.shadow_offset = [0.0, 6.0];
                }
            }
            SurfaceFinish::Solid => {
                s.glass_strength = 0.0;
                s.paper_trim = false;
            }
            SurfaceFinish::Framed => {
                s.glass_strength = 0.0;
                s.paper_trim = true;
                if look.border == BorderWeight::Theme {
                    s.border_width = s.border_width.max(2.0);
                    s.border_subtle = s.border_subtle.max(1.5);
                }
                s.shadow_offset = [-3.0, 3.0];
                if s.shadow_tint.is_none() {
                    s.shadow_tint = Some(Color32::from_rgba_unmultiplied(0xff, 0xaa, 0x00, 0x45));
                }
            }
        }
        match look.border {
            BorderWeight::Theme => {}
            BorderWeight::Hairline => {
                s.border_width = 1.0;
                s.border_subtle = 1.0;
            }
            BorderWeight::Bold => {
                s.border_width = 2.0;
                s.border_subtle = 1.5;
            }
            BorderWeight::Heavy => {
                s.border_width = 3.0;
                s.border_subtle = 2.0;
            }
        }
        if look.bubble.shape != BubbleShape::Theme {
            s.bubble_shape = look.bubble.shape;
        }
        if look.bubble.style != BubbleStyle::Theme {
            s.bubble_style = look.bubble.style;
        }
        s.bubble_align = look.bubble.align;
        s.bubble_color = look.bubble.parsed_color();
        s
    }

    pub fn pill_radius(self, height: f32) -> f32 {
        let cap = height * 0.5;
        let base = self.ctrl_radius.min(cap);
        base + (cap - base) * self.pill_roundness
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn laptop_theme_uses_paper_shapes_and_shadows() {
        let paper = SurfaceStyle::for_theme(ThemeMode::Laptop);
        assert_eq!(paper.card_radius, 4.0);
        assert_eq!(paper.ctrl_radius, 4.0);
        assert_eq!(paper.composer_radius, 4.0);
        assert_eq!(paper.pill_radius(32.0), 4.0);
        assert_eq!(paper.border_width, 2.0);
        assert_eq!(paper.shadow_offset, [-3.0, 3.0]);
        assert!(paper.paper_trim);
        assert_eq!(paper.bubble_shape, BubbleShape::Sharp);

        let dark = SurfaceStyle::for_theme(ThemeMode::Dark);
        assert_eq!(dark.card_radius, 14.0);
        assert_eq!(dark.pill_radius(32.0), 16.0);
        assert_eq!(dark.border_width, 1.0);
        assert!(!dark.paper_trim);
        assert_eq!(dark.bubble_shape, BubbleShape::Chat);
    }

    #[test]
    fn user_overrides_layer_cleanly_over_theme_profile() {
        let mut prefs = LookPrefs::default();
        assert!(!prefs.has_overrides());
        prefs.corners = CornerStyle::Rounded;
        prefs.border = BorderWeight::Hairline;
        prefs.surface = SurfaceFinish::Framed;
        prefs.bubble.shape = BubbleShape::Pill;
        prefs.bubble.color = "#2892ef".to_owned();
        assert!(prefs.has_overrides());

        let resolved = SurfaceStyle::resolve(ThemeMode::Laptop, &prefs);
        assert_eq!(resolved.card_radius, 14.0);
        assert_eq!(resolved.border_width, 1.0);
        assert!(resolved.paper_trim);
        assert_eq!(resolved.bubble_shape, BubbleShape::Pill);
        assert_eq!(resolved.bubble_color, Some(Color32::from_rgb(0x28, 0x92, 0xef)));

        prefs.reset_overrides();
        assert!(!prefs.has_overrides());
        assert_eq!(prefs.bubble.shape, BubbleShape::Pill, "reset_overrides keeps speech bubble");
    }
}
