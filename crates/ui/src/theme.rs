//! Design tokens for Air's themes.
//!
//! Colors are kept as `0xRRGGBB` values in one `Theme` struct; widgets read
//! them through the small accessor methods below, so switching a theme is just
//! swapping one value in app state.

use gpui::{BoxShadow, Rgba, px};

/// Primary UI font. Microsoft YaHei UI ships with Windows 10/11 and renders
/// Chinese labels with the right metrics.
pub const FONT_UI: &str = "Microsoft YaHei UI";

/// Convert a `0xRRGGBB` literal and an alpha (0..=1) into a GPUI color.
pub fn with_alpha(hex: u32, alpha: f32) -> Rgba {
    Rgba {
        r: ((hex >> 16) & 0xff) as f32 / 255.0,
        g: ((hex >> 8) & 0xff) as f32 / 255.0,
        b: (hex & 0xff) as f32 / 255.0,
        a: alpha,
    }
}

/// The bundled themes. Each one is a complete palette, not just an accent swap.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ThemeId {
    /// LeagueAkari-style light theme: soft grey canvas, white cards, rose accent.
    Light,
    /// Deep indigo + pink/cyan stage lights.
    Starlight,
    /// Deep sea navy + brushed gold, close to the game client.
    Hextech,
}

impl ThemeId {
    /// The default theme: LeagueAkari's light white palette.
    pub const DEFAULT: Self = Self::Light;

    pub const ALL: [Self; 3] = [Self::Light, Self::Starlight, Self::Hextech];

    pub fn key(self) -> &'static str {
        match self {
            Self::Light => "light",
            Self::Starlight => "starlight",
            Self::Hextech => "hextech",
        }
    }

    pub fn from_key(key: &str) -> Option<Self> {
        match key.trim().to_ascii_lowercase().as_str() {
            "light" | "akari" | "浅白" => Some(Self::Light),
            // The earlier warm-paper theme was replaced by the LeagueAkari light theme.
            "paper" | "浅色纸面" => Some(Self::Light),
            "starlight" | "星籁夜场" => Some(Self::Starlight),
            "hextech" | "海克斯科技" => Some(Self::Hextech),
            _ => None,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Light => "浅白",
            Self::Starlight => "星籁夜场",
            Self::Hextech => "海克斯科技",
        }
    }

    pub fn subtitle(self) -> &'static str {
        match self {
            Self::Light => "LeagueAkari 风格 · 浅灰底白卡片 · 玫红点缀",
            Self::Starlight => "暗蓝紫底色 · 粉青霓虹光晕",
            Self::Hextech => "深海蓝底色 · 鎏金点缀",
        }
    }

    pub fn palette(self) -> Theme {
        match self {
            Self::Light => Theme {
                id: self,
                dark: false,
                bg: 0xF3F3F4,
                sidebar: 0xE9EAEC,
                card: 0xFAFAFB,
                card_raised: 0xFFFFFF,
                border: 0xE3E4E8,
                border_strong: 0xC9CBD2,
                text: 0x1F2225,
                text_muted: 0x5E656C,
                text_subtle: 0x8A9198,
                accent: 0xE61D4F,
                accent_hover: 0xF83F6F,
                on_accent: 0xFFFFFF,
                secondary: 0x2563EB,
                tertiary: 0x7C5CFF,
                success: 0x2F9E69,
                danger: 0xDC2626,
                warning: 0xC47A1F,
                win: 0x2563EB,
                loss: 0xDC2626,
                hero_from: 0xFFFFFF,
                hero_to: 0xF1F3F6,
                glow_a: 0xE61D4F,
                glow_b: 0x2563EB,
                shadow: 0x1F2225,
            },
            Self::Starlight => Theme {
                id: self,
                dark: true,
                bg: 0x0B0D1B,
                sidebar: 0x0F1224,
                card: 0x151A31,
                card_raised: 0x1B2140,
                border: 0x272E4F,
                border_strong: 0x39426E,
                text: 0xF4F5FF,
                text_muted: 0xA9B0D6,
                text_subtle: 0x737BA6,
                accent: 0xFF6FB2,
                accent_hover: 0xFF8CC4,
                on_accent: 0x210A1A,
                secondary: 0x67D8FF,
                tertiary: 0xB195FF,
                success: 0x4CE0A5,
                danger: 0xFF6B81,
                warning: 0xFFC66D,
                win: 0x4CE0A5,
                loss: 0xFF6B81,
                hero_from: 0x33206B,
                hero_to: 0x164E74,
                glow_a: 0xFF5FAE,
                glow_b: 0x4FC8FF,
                shadow: 0x000000,
            },
            Self::Hextech => Theme {
                id: self,
                dark: true,
                bg: 0x07111F,
                sidebar: 0x091627,
                card: 0x0E1F35,
                card_raised: 0x132A45,
                border: 0x1E3A59,
                border_strong: 0x2F547B,
                text: 0xF4ECD8,
                text_muted: 0xAFBECF,
                text_subtle: 0x748BA3,
                accent: 0xCDA65E,
                accent_hover: 0xE6C37E,
                on_accent: 0x1A1508,
                secondary: 0x45C4F5,
                tertiary: 0x27C7B8,
                success: 0x50D6A0,
                danger: 0xFF7272,
                warning: 0xF6C65A,
                win: 0x50D6A0,
                loss: 0xFF7272,
                hero_from: 0x0C3554,
                hero_to: 0x14263E,
                glow_a: 0xD8B36A,
                glow_b: 0x2BB7E8,
                shadow: 0x000000,
            },
        }
    }
}

/// One resolved palette. All fields are `0xRRGGBB`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Theme {
    pub id: ThemeId,
    pub dark: bool,
    pub bg: u32,
    pub sidebar: u32,
    pub card: u32,
    pub card_raised: u32,
    pub border: u32,
    pub border_strong: u32,
    pub text: u32,
    pub text_muted: u32,
    pub text_subtle: u32,
    pub accent: u32,
    pub accent_hover: u32,
    pub on_accent: u32,
    pub secondary: u32,
    pub tertiary: u32,
    pub success: u32,
    pub danger: u32,
    pub warning: u32,
    /// Match result colours: LeagueAkari paints wins blue and losses red on light themes.
    pub win: u32,
    pub loss: u32,
    pub hero_from: u32,
    pub hero_to: u32,
    pub glow_a: u32,
    pub glow_b: u32,
    pub shadow: u32,
}

impl Theme {
    pub fn new(id: ThemeId) -> Self {
        id.palette()
    }

    pub fn bg(&self) -> Rgba {
        with_alpha(self.bg, 1.0)
    }
    pub fn sidebar(&self) -> Rgba {
        with_alpha(self.sidebar, 1.0)
    }
    pub fn card(&self) -> Rgba {
        with_alpha(self.card, 1.0)
    }
    pub fn card_raised(&self) -> Rgba {
        with_alpha(self.card_raised, 1.0)
    }
    pub fn border(&self) -> Rgba {
        with_alpha(self.border, 1.0)
    }
    pub fn border_strong(&self) -> Rgba {
        with_alpha(self.border_strong, 1.0)
    }
    pub fn text(&self) -> Rgba {
        with_alpha(self.text, 1.0)
    }
    pub fn text_muted(&self) -> Rgba {
        with_alpha(self.text_muted, 1.0)
    }
    pub fn text_subtle(&self) -> Rgba {
        with_alpha(self.text_subtle, 1.0)
    }
    pub fn accent(&self) -> Rgba {
        with_alpha(self.accent, 1.0)
    }
    pub fn accent_hover(&self) -> Rgba {
        with_alpha(self.accent_hover, 1.0)
    }
    pub fn on_accent(&self) -> Rgba {
        with_alpha(self.on_accent, 1.0)
    }
    pub fn secondary(&self) -> Rgba {
        with_alpha(self.secondary, 1.0)
    }
    pub fn tertiary(&self) -> Rgba {
        with_alpha(self.tertiary, 1.0)
    }
    pub fn success(&self) -> Rgba {
        with_alpha(self.success, 1.0)
    }
    pub fn danger(&self) -> Rgba {
        with_alpha(self.danger, 1.0)
    }
    pub fn warning(&self) -> Rgba {
        with_alpha(self.warning, 1.0)
    }
    /// Colour of a victory (blue on the light theme, mint on dark themes).
    pub fn win_color(&self) -> Rgba {
        with_alpha(self.win, 1.0)
    }
    /// Colour of a defeat.
    pub fn loss_color(&self) -> Rgba {
        with_alpha(self.loss, 1.0)
    }
    /// Soft result tint used as a match-card background.
    pub fn result_tint(&self, win: bool) -> Rgba {
        with_alpha(if win { self.win } else { self.loss }, if self.dark { 0.16 } else { 0.09 })
    }
    /// Lighter result wash paired with a crisp 4 px left accent bar (OP.GG / Akari style).
    pub fn result_wash(&self, win: bool) -> Rgba {
        with_alpha(if win { self.win } else { self.loss }, if self.dark { 0.10 } else { 0.048 })
    }
    /// Hover wash on top of `result_wash`.
    pub fn result_wash_hover(&self, win: bool) -> Rgba {
        with_alpha(if win { self.win } else { self.loss }, if self.dark { 0.16 } else { 0.095 })
    }
    /// Hairline border matching `result_tint`.
    pub fn result_line(&self, win: bool) -> Rgba {
        with_alpha(if win { self.win } else { self.loss }, if self.dark { 0.36 } else { 0.28 })
    }
    pub fn hero_from(&self) -> Rgba {
        with_alpha(self.hero_from, 1.0)
    }
    pub fn hero_to(&self) -> Rgba {
        with_alpha(self.hero_to, 1.0)
    }

    /// Text drawn on top of the hero gradient: white on dark themes, ink on Paper.
    pub fn hero_text(&self) -> Rgba {
        if self.dark {
            with_alpha(0xFFFFFF, 1.0)
        } else {
            self.text()
        }
    }

    /// Secondary text on the hero gradient.
    pub fn hero_text_muted(&self) -> Rgba {
        if self.dark {
            with_alpha(0xFFFFFF, 0.72)
        } else {
            with_alpha(self.text, 0.72)
        }
    }

    /// Tinted background for the active navigation item and selected chips.
    pub fn accent_soft(&self) -> Rgba {
        with_alpha(self.accent, if self.dark { 0.16 } else { 0.12 })
    }

    /// A soft accent border paired with `accent_soft`.
    pub fn accent_line(&self) -> Rgba {
        with_alpha(self.accent, if self.dark { 0.45 } else { 0.4 })
    }

    /// Subtle hover wash.
    pub fn wash(&self) -> Rgba {
        with_alpha(if self.dark { 0xFFFFFF } else { 0x1F2225 }, if self.dark { 0.06 } else { 0.05 })
    }

    /// Stronger wash (pressed, or hovered on an already filled item).
    pub fn wash_strong(&self) -> Rgba {
        with_alpha(if self.dark { 0xFFFFFF } else { 0x1F2225 }, if self.dark { 0.11 } else { 0.09 })
    }

    /// The card drop shadow, tuned per theme darkness.
    pub fn card_shadow(&self) -> Vec<BoxShadow> {
        vec![
            BoxShadow::new(px(0.), px(6.), with_alpha(self.shadow, if self.dark { 0.32 } else { 0.08 }).into())
                .blur_radius(px(20.))
                .spread_radius(px(-6.)),
        ]
    }

    /// A soft colored glow used behind the avatar or accent blocks.
    pub fn glow_shadow(&self, hex: u32) -> Vec<BoxShadow> {
        vec![
            BoxShadow::new(px(0.), px(6.), with_alpha(hex, if self.dark { 0.35 } else { 0.22 }).into())
                .blur_radius(px(22.)),
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_theme_round_trips_through_its_key() {
        for id in ThemeId::ALL {
            assert_eq!(ThemeId::from_key(id.key()), Some(id));
            assert_eq!(ThemeId::from_key(id.label()), Some(id));
        }
        assert_eq!(ThemeId::from_key("nope"), None);
    }

    #[test]
    fn palettes_are_distinct_and_complete() {
        let palettes: Vec<Theme> = ThemeId::ALL.iter().map(|id| Theme::new(*id)).collect();
        assert_ne!(palettes[0].accent, palettes[1].accent);
        assert_ne!(palettes[1].accent, palettes[2].accent);
        assert!(!palettes[0].dark && palettes[1].dark && palettes[2].dark);
        assert_eq!(palettes[0].hero_text(), palettes[0].text());
        assert_eq!(ThemeId::DEFAULT, ThemeId::Light);
        assert_eq!(ThemeId::from_key("paper"), Some(ThemeId::Light));
        // Light theme paints victories blue like LeagueAkari.
        assert_eq!(palettes[0].win, 0x2563EB);
        assert_eq!(palettes[0].loss, 0xDC2626);
    }

    #[test]
    fn alpha_helper_sets_channels() {
        let c = with_alpha(0xFF8000, 0.5);
        assert!((c.r - 1.0).abs() < 1e-6);
        assert!((c.g - 128.0 / 255.0).abs() < 1e-6);
        assert!(c.b.abs() < 1e-6);
        assert!((c.a - 0.5).abs() < 1e-6);
    }
}
