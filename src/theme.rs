use eframe::egui::Color32;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum ThemeId {
    #[default]
    FrostedLight,
    MidnightDark,
    PureGlass,
    NordFrost,
    ForestSage,
    WarmSand,
    Custom,
}

impl ThemeId {
    pub const PRESETS: [ThemeId; 6] = [
        ThemeId::FrostedLight,
        ThemeId::MidnightDark,
        ThemeId::PureGlass,
        ThemeId::NordFrost,
        ThemeId::ForestSage,
        ThemeId::WarmSand,
    ];

    pub fn name(self) -> &'static str {
        match self {
            ThemeId::FrostedLight => "Frosted Light",
            ThemeId::MidnightDark => "Midnight Dark",
            ThemeId::PureGlass => "Pure Glass",
            ThemeId::NordFrost => "Nord Frost",
            ThemeId::ForestSage => "Forest Sage",
            ThemeId::WarmSand => "Warm Sand",
            ThemeId::Custom => "Custom",
        }
    }

    pub fn is_dark_with(self, custom: CustomColors) -> bool {
        match self {
            ThemeId::MidnightDark | ThemeId::NordFrost | ThemeId::ForestSage => true,
            ThemeId::Custom => custom.is_dark(),
            _ => false,
        }
    }

    pub fn palette_with(self, custom: CustomColors) -> ThemePalette {
        match self {
            ThemeId::Custom => custom.to_palette(),
            other => other.palette(),
        }
    }

    pub fn palette(self) -> ThemePalette {
        match self {
            ThemeId::FrostedLight => ThemePalette {
                window_bg: Color32::from_rgb(242, 244, 252),
                surface_bg: Color32::from_rgb(255, 255, 255),
                surface_border: Color32::from_rgba_unmultiplied(30, 34, 55, 22),
                text_primary: Color32::from_rgb(26, 28, 36),
                text_muted: Color32::from_rgb(98, 102, 120),
                accent: Color32::from_rgb(30, 30, 36),
                accent_text: Color32::WHITE,
                preview_bg_a: Color32::from_rgb(225, 230, 255),
                preview_bg_b: Color32::from_rgb(138, 149, 255),
                // Floating dock colors matching the minimalist frosted pill aesthetic.
                dock_bg: Color32::from_rgba_unmultiplied(245, 247, 255, 246),
                dock_border: Color32::from_rgba_unmultiplied(255, 255, 255, 225),
                dock_shadow: Color32::from_rgba_unmultiplied(28, 34, 72, 34),
                tile_bg: Color32::from_rgb(255, 255, 255),
                tile_border: Color32::from_rgba_unmultiplied(30, 34, 55, 16),
                tile_shadow: Color32::from_rgba_unmultiplied(28, 34, 72, 22),
                tile_value: Color32::from_rgb(32, 34, 42),
                tile_unit: Color32::from_rgb(112, 116, 132),
                tile_label: Color32::from_rgb(76, 80, 94),
                divider: Color32::from_rgba_unmultiplied(30, 34, 55, 32),
                active_tile_bg: Color32::from_rgb(28, 28, 32),
                active_tile_value: Color32::WHITE,
                active_tile_unit: Color32::from_rgb(205, 208, 218),
                active_label: Color32::from_rgb(28, 28, 32),
            },
            ThemeId::MidnightDark => ThemePalette {
                window_bg: Color32::from_rgb(17, 18, 24),
                surface_bg: Color32::from_rgb(26, 28, 37),
                surface_border: Color32::from_rgba_unmultiplied(255, 255, 255, 18),
                text_primary: Color32::from_rgb(238, 240, 248),
                text_muted: Color32::from_rgb(142, 148, 168),
                accent: Color32::from_rgb(238, 240, 248),
                accent_text: Color32::from_rgb(18, 20, 26),
                preview_bg_a: Color32::from_rgb(30, 34, 52),
                preview_bg_b: Color32::from_rgb(70, 56, 118),
                dock_bg: Color32::from_rgba_unmultiplied(22, 24, 32, 244),
                dock_border: Color32::from_rgba_unmultiplied(255, 255, 255, 28),
                dock_shadow: Color32::from_rgba_unmultiplied(0, 0, 0, 110),
                tile_bg: Color32::from_rgb(36, 39, 50),
                tile_border: Color32::from_rgba_unmultiplied(255, 255, 255, 18),
                tile_shadow: Color32::from_rgba_unmultiplied(0, 0, 0, 58),
                tile_value: Color32::from_rgb(242, 244, 250),
                tile_unit: Color32::from_rgb(154, 160, 180),
                tile_label: Color32::from_rgb(168, 174, 194),
                divider: Color32::from_rgba_unmultiplied(255, 255, 255, 30),
                active_tile_bg: Color32::from_rgb(240, 243, 252),
                active_tile_value: Color32::from_rgb(18, 20, 28),
                active_tile_unit: Color32::from_rgb(78, 84, 102),
                active_label: Color32::from_rgb(242, 244, 250),
            },
            ThemeId::PureGlass => ThemePalette {
                window_bg: Color32::from_rgb(235, 241, 248),
                surface_bg: Color32::from_rgba_unmultiplied(255, 255, 255, 235),
                surface_border: Color32::from_rgba_unmultiplied(36, 56, 86, 22),
                text_primary: Color32::from_rgb(22, 32, 48),
                text_muted: Color32::from_rgb(90, 106, 128),
                accent: Color32::from_rgb(34, 112, 214),
                accent_text: Color32::WHITE,
                preview_bg_a: Color32::from_rgb(198, 224, 248),
                preview_bg_b: Color32::from_rgb(112, 166, 232),
                dock_bg: Color32::from_rgba_unmultiplied(255, 255, 255, 196),
                dock_border: Color32::from_rgba_unmultiplied(255, 255, 255, 215),
                dock_shadow: Color32::from_rgba_unmultiplied(24, 48, 84, 34),
                tile_bg: Color32::from_rgba_unmultiplied(255, 255, 255, 228),
                tile_border: Color32::from_rgba_unmultiplied(36, 56, 86, 16),
                tile_shadow: Color32::from_rgba_unmultiplied(24, 48, 84, 18),
                tile_value: Color32::from_rgb(24, 36, 56),
                tile_unit: Color32::from_rgb(92, 110, 136),
                tile_label: Color32::from_rgb(62, 78, 100),
                divider: Color32::from_rgba_unmultiplied(36, 56, 86, 30),
                active_tile_bg: Color32::from_rgb(34, 112, 214),
                active_tile_value: Color32::WHITE,
                active_tile_unit: Color32::from_rgb(214, 232, 255),
                active_label: Color32::from_rgb(24, 88, 176),
            },
            ThemeId::NordFrost => ThemePalette {
                window_bg: Color32::from_rgb(46, 52, 64),
                surface_bg: Color32::from_rgb(59, 66, 82),
                surface_border: Color32::from_rgba_unmultiplied(216, 222, 233, 24),
                text_primary: Color32::from_rgb(236, 239, 244),
                text_muted: Color32::from_rgb(168, 178, 196),
                accent: Color32::from_rgb(136, 192, 208),
                accent_text: Color32::from_rgb(36, 42, 54),
                preview_bg_a: Color32::from_rgb(67, 76, 94),
                preview_bg_b: Color32::from_rgb(94, 129, 172),
                dock_bg: Color32::from_rgba_unmultiplied(46, 52, 64, 238),
                dock_border: Color32::from_rgba_unmultiplied(216, 222, 233, 36),
                dock_shadow: Color32::from_rgba_unmultiplied(15, 19, 26, 104),
                tile_bg: Color32::from_rgb(59, 66, 82),
                tile_border: Color32::from_rgba_unmultiplied(216, 222, 233, 22),
                tile_shadow: Color32::from_rgba_unmultiplied(15, 19, 26, 48),
                tile_value: Color32::from_rgb(236, 239, 244),
                tile_unit: Color32::from_rgb(168, 178, 196),
                tile_label: Color32::from_rgb(196, 204, 218),
                divider: Color32::from_rgba_unmultiplied(216, 222, 233, 34),
                active_tile_bg: Color32::from_rgb(136, 192, 208),
                active_tile_value: Color32::from_rgb(32, 38, 48),
                active_tile_unit: Color32::from_rgb(46, 56, 72),
                active_label: Color32::from_rgb(163, 214, 228),
            },
            ThemeId::ForestSage => ThemePalette {
                window_bg: Color32::from_rgb(22, 31, 28),
                surface_bg: Color32::from_rgb(32, 45, 40),
                surface_border: Color32::from_rgba_unmultiplied(190, 226, 206, 22),
                text_primary: Color32::from_rgb(232, 244, 236),
                text_muted: Color32::from_rgb(142, 168, 154),
                accent: Color32::from_rgb(152, 216, 176),
                accent_text: Color32::from_rgb(20, 32, 26),
                preview_bg_a: Color32::from_rgb(36, 56, 48),
                preview_bg_b: Color32::from_rgb(76, 128, 102),
                dock_bg: Color32::from_rgba_unmultiplied(24, 34, 30, 238),
                dock_border: Color32::from_rgba_unmultiplied(190, 226, 206, 30),
                dock_shadow: Color32::from_rgba_unmultiplied(4, 12, 8, 110),
                tile_bg: Color32::from_rgb(36, 50, 44),
                tile_border: Color32::from_rgba_unmultiplied(190, 226, 206, 20),
                tile_shadow: Color32::from_rgba_unmultiplied(4, 12, 8, 52),
                tile_value: Color32::from_rgb(236, 246, 240),
                tile_unit: Color32::from_rgb(146, 176, 160),
                tile_label: Color32::from_rgb(168, 194, 180),
                divider: Color32::from_rgba_unmultiplied(190, 226, 206, 32),
                active_tile_bg: Color32::from_rgb(152, 216, 176),
                active_tile_value: Color32::from_rgb(18, 30, 24),
                active_tile_unit: Color32::from_rgb(42, 68, 54),
                active_label: Color32::from_rgb(168, 228, 190),
            },
            ThemeId::WarmSand | ThemeId::Custom => ThemePalette {
                window_bg: Color32::from_rgb(245, 239, 230),
                surface_bg: Color32::from_rgb(255, 252, 247),
                surface_border: Color32::from_rgba_unmultiplied(84, 62, 42, 24),
                text_primary: Color32::from_rgb(44, 34, 26),
                text_muted: Color32::from_rgb(122, 106, 92),
                accent: Color32::from_rgb(48, 36, 26),
                accent_text: Color32::from_rgb(255, 250, 242),
                preview_bg_a: Color32::from_rgb(242, 226, 202),
                preview_bg_b: Color32::from_rgb(218, 178, 134),
                dock_bg: Color32::from_rgba_unmultiplied(247, 241, 232, 246),
                dock_border: Color32::from_rgba_unmultiplied(255, 252, 246, 220),
                dock_shadow: Color32::from_rgba_unmultiplied(74, 50, 28, 34),
                tile_bg: Color32::from_rgb(255, 252, 247),
                tile_border: Color32::from_rgba_unmultiplied(84, 62, 42, 18),
                tile_shadow: Color32::from_rgba_unmultiplied(74, 50, 28, 20),
                tile_value: Color32::from_rgb(44, 34, 26),
                tile_unit: Color32::from_rgb(128, 110, 96),
                tile_label: Color32::from_rgb(92, 76, 62),
                divider: Color32::from_rgba_unmultiplied(84, 62, 42, 32),
                active_tile_bg: Color32::from_rgb(48, 36, 26),
                active_tile_value: Color32::from_rgb(255, 250, 242),
                active_tile_unit: Color32::from_rgb(218, 206, 192),
                active_label: Color32::from_rgb(44, 34, 26),
            },
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct ThemePalette {
    pub window_bg: Color32,
    pub surface_bg: Color32,
    pub surface_border: Color32,
    pub text_primary: Color32,
    pub text_muted: Color32,
    pub accent: Color32,
    pub accent_text: Color32,
    pub preview_bg_a: Color32,
    pub preview_bg_b: Color32,
    pub dock_bg: Color32,
    pub dock_border: Color32,
    pub dock_shadow: Color32,
    pub tile_bg: Color32,
    pub tile_border: Color32,
    pub tile_shadow: Color32,
    pub tile_value: Color32,
    pub tile_unit: Color32,
    pub tile_label: Color32,
    pub divider: Color32,
    pub active_tile_bg: Color32,
    pub active_tile_value: Color32,
    pub active_tile_unit: Color32,
    pub active_label: Color32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct CustomColors {
    pub bar_bg: [u8; 4],
    pub tile_bg: [u8; 4],
    pub text: [u8; 3],
    pub accent: [u8; 3],
}

impl Default for CustomColors {
    fn default() -> Self {
        Self {
            bar_bg: [245, 247, 255, 246],
            tile_bg: [255, 255, 255, 255],
            text: [32, 34, 42],
            accent: [46, 98, 224],
        }
    }
}

impl CustomColors {
    pub fn from_palette(p: ThemePalette) -> Self {
        Self {
            bar_bg: [p.dock_bg.r(), p.dock_bg.g(), p.dock_bg.b(), p.dock_bg.a()],
            tile_bg: [p.tile_bg.r(), p.tile_bg.g(), p.tile_bg.b(), p.tile_bg.a()],
            text: [p.tile_value.r(), p.tile_value.g(), p.tile_value.b()],
            accent: [
                p.active_tile_bg.r(),
                p.active_tile_bg.g(),
                p.active_tile_bg.b(),
            ],
        }
    }

    pub fn is_dark(self) -> bool {
        luminance(self.bar_bg[0], self.bar_bg[1], self.bar_bg[2]) < 128.0
    }

    pub fn to_palette(self) -> ThemePalette {
        let dark = self.is_dark();
        let dock_bg = Color32::from_rgba_unmultiplied(
            self.bar_bg[0],
            self.bar_bg[1],
            self.bar_bg[2],
            self.bar_bg[3],
        );
        let tile_bg = Color32::from_rgba_unmultiplied(
            self.tile_bg[0],
            self.tile_bg[1],
            self.tile_bg[2],
            self.tile_bg[3],
        );
        let text = Color32::from_rgb(self.text[0], self.text[1], self.text[2]);
        let accent = Color32::from_rgb(self.accent[0], self.accent[1], self.accent[2]);
        let accent_dark = luminance(self.accent[0], self.accent[1], self.accent[2]) < 145.0;
        let active_text = if accent_dark {
            Color32::WHITE
        } else {
            Color32::from_rgb(20, 22, 28)
        };
        let window_base = if dark {
            blend_rgb(self.bar_bg[0], self.bar_bg[1], self.bar_bg[2], 12, 12, 16, 0.25)
        } else {
            blend_rgb(self.bar_bg[0], self.bar_bg[1], self.bar_bg[2], 246, 247, 250, 0.18)
        };
        let border = if dark {
            Color32::from_rgba_unmultiplied(255, 255, 255, 26)
        } else {
            Color32::from_rgba_unmultiplied(28, 32, 48, 22)
        };
        let shadow = if dark {
            Color32::from_rgba_unmultiplied(0, 0, 0, 108)
        } else {
            Color32::from_rgba_unmultiplied(24, 28, 52, 34)
        };
        let tile_shadow = if dark {
            Color32::from_rgba_unmultiplied(0, 0, 0, 52)
        } else {
            Color32::from_rgba_unmultiplied(24, 28, 52, 20)
        };
        let muted = blend_rgb(
            self.text[0],
            self.text[1],
            self.text[2],
            self.bar_bg[0],
            self.bar_bg[1],
            self.bar_bg[2],
            0.38,
        );
        let tile_unit = blend_rgb(
            self.text[0],
            self.text[1],
            self.text[2],
            self.tile_bg[0],
            self.tile_bg[1],
            self.tile_bg[2],
            0.40,
        );
        let active_unit = blend_rgb(
            active_text.r(),
            active_text.g(),
            active_text.b(),
            self.accent[0],
            self.accent[1],
            self.accent[2],
            0.28,
        );
        let preview_a = blend_rgb(
            self.bar_bg[0],
            self.bar_bg[1],
            self.bar_bg[2],
            self.accent[0],
            self.accent[1],
            self.accent[2],
            0.16,
        );
        let preview_b = blend_rgb(
            self.accent[0],
            self.accent[1],
            self.accent[2],
            self.bar_bg[0],
            self.bar_bg[1],
            self.bar_bg[2],
            if dark { 0.30 } else { 0.42 },
        );

        ThemePalette {
            window_bg: window_base,
            surface_bg: Color32::from_rgb(self.tile_bg[0], self.tile_bg[1], self.tile_bg[2]),
            surface_border: border,
            text_primary: text,
            text_muted: muted,
            accent,
            accent_text: active_text,
            preview_bg_a: preview_a,
            preview_bg_b: preview_b,
            dock_bg,
            dock_border: if dark {
                Color32::from_rgba_unmultiplied(255, 255, 255, 32)
            } else {
                Color32::from_rgba_unmultiplied(255, 255, 255, 220)
            },
            dock_shadow: shadow,
            tile_bg,
            tile_border: if dark {
                Color32::from_rgba_unmultiplied(255, 255, 255, 20)
            } else {
                Color32::from_rgba_unmultiplied(28, 32, 48, 16)
            },
            tile_shadow,
            tile_value: text,
            tile_unit,
            tile_label: blend_rgb(
                self.text[0],
                self.text[1],
                self.text[2],
                self.bar_bg[0],
                self.bar_bg[1],
                self.bar_bg[2],
                0.24,
            ),
            divider: if dark {
                Color32::from_rgba_unmultiplied(255, 255, 255, 32)
            } else {
                Color32::from_rgba_unmultiplied(28, 32, 48, 32)
            },
            active_tile_bg: accent,
            active_tile_value: active_text,
            active_tile_unit: active_unit,
            active_label: if dark { active_text } else { text },
        }
    }
}

fn luminance(r: u8, g: u8, b: u8) -> f32 {
    0.299 * r as f32 + 0.587 * g as f32 + 0.114 * b as f32
}

fn blend_rgb(r1: u8, g1: u8, b1: u8, r2: u8, g2: u8, b2: u8, t: f32) -> Color32 {
    let mix = |a: u8, b: u8| -> u8 {
        ((a as f32 * (1.0 - t)) + (b as f32 * t))
            .round()
            .clamp(0.0, 255.0) as u8
    };
    Color32::from_rgb(mix(r1, r2), mix(g1, g2), mix(b1, b2))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn custom_palette_picks_contrasting_accent_text() {
        let dark_accent = CustomColors {
            bar_bg: [20, 22, 28, 240],
            tile_bg: [32, 35, 44, 255],
            text: [240, 242, 248],
            accent: [18, 24, 64],
        };
        assert!(dark_accent.is_dark());
        assert_eq!(dark_accent.to_palette().active_tile_value, Color32::WHITE);

        let light_accent = CustomColors {
            bar_bg: [248, 248, 252, 240],
            accent: [230, 240, 250],
            ..CustomColors::default()
        };
        assert!(!light_accent.is_dark());
        assert_eq!(
            light_accent.to_palette().active_tile_value,
            Color32::from_rgb(20, 22, 28)
        );
    }
}
