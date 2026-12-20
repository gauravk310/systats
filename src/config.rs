use crate::stats::StatKind;
use crate::theme::{CustomColors, ThemeId};
use directories::ProjectDirs;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;

pub const DEFAULT_TILE_WIDTH: f32 = 54.0;
pub const DEFAULT_TILE_HEIGHT: f32 = 54.0;
pub const MIN_TILE_WIDTH: f32 = 36.0;
pub const MAX_TILE_WIDTH: f32 = 110.0;
pub const MIN_TILE_HEIGHT: f32 = 34.0;
pub const MAX_TILE_HEIGHT: f32 = 100.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum ViewMode {
    #[default]
    Floating,
    DeskDock,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AppConfig {
    pub theme: ThemeId,
    pub custom_colors: CustomColors,
    pub hover_theme: ThemeId,
    pub hover_custom_colors: CustomColors,
    pub view_mode: ViewMode,
    pub enabled_stats: Vec<StatKind>,
    pub always_on_top: bool,
    pub show_floating: bool,
    pub highlight_high_load: bool,
    pub refresh_ms: u64,
    pub tile_width: f32,
    pub tile_height: f32,
    pub floating_pos: Option<[f32; 2]>,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            theme: ThemeId::FrostedLight,
            custom_colors: CustomColors::default(),
            hover_theme: ThemeId::MidnightDark,
            hover_custom_colors: CustomColors {
                bar_bg: [22, 24, 32, 244],
                tile_bg: [36, 39, 50, 255],
                text: [238, 240, 248],
                accent: [82, 214, 152],
            },
            view_mode: ViewMode::Floating,
            enabled_stats: vec![
                StatKind::Cpu,
                StatKind::Memory,
                StatKind::NetDown,
                StatKind::NetUp,
                StatKind::Disk,
                StatKind::Battery,
            ],
            always_on_top: true,
            show_floating: true,
            highlight_high_load: true,
            refresh_ms: 1000,
            tile_width: DEFAULT_TILE_WIDTH,
            tile_height: DEFAULT_TILE_HEIGHT,
            floating_pos: None,
        }
    }
}

impl AppConfig {
    pub fn load() -> Self {
        let Some(path) = config_path() else {
            return Self::default();
        };
        let Ok(raw) = fs::read_to_string(&path) else {
            return Self::default();
        };
        let mut cfg: Self = serde_json::from_str(&raw).unwrap_or_default();
        cfg.normalize();
        cfg
    }

    pub fn save(&self) {
        let Some(path) = config_path() else {
            return;
        };
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        if let Ok(json) = serde_json::to_string_pretty(self) {
            let _ = fs::write(path, json);
        }
    }

    pub fn is_enabled(&self, kind: StatKind) -> bool {
        self.enabled_stats.contains(&kind)
    }

    /// Toggles a stat on/off while keeping at least one stat visible.
    pub fn toggle_stat(&mut self, kind: StatKind) {
        if let Some(pos) = self.enabled_stats.iter().position(|&k| k == kind) {
            if self.enabled_stats.len() > 1 {
                self.enabled_stats.remove(pos);
            }
        } else {
            self.enabled_stats.push(kind);
            self.normalize();
        }
    }

    /// Keeps enabled stats deduplicated and in canonical dock order.
    pub fn normalize(&mut self) {
        let mut ordered = Vec::with_capacity(self.enabled_stats.len());
        for kind in StatKind::ALL {
            if self.enabled_stats.contains(&kind) {
                ordered.push(kind);
            }
        }
        if ordered.is_empty() {
            ordered = Self::default().enabled_stats;
        }
        self.enabled_stats = ordered;
        if !matches!(self.refresh_ms, 500 | 1000 | 2000) {
            self.refresh_ms = 1000;
        }
        self.tile_width = clamp_finite(self.tile_width, DEFAULT_TILE_WIDTH, MIN_TILE_WIDTH, MAX_TILE_WIDTH);
        self.tile_height = clamp_finite(self.tile_height, DEFAULT_TILE_HEIGHT, MIN_TILE_HEIGHT, MAX_TILE_HEIGHT);
    }
}

fn clamp_finite(v: f32, fallback: f32, min: f32, max: f32) -> f32 {
    if v.is_finite() {
        v.clamp(min, max)
    } else {
        fallback
    }
}

fn config_path() -> Option<PathBuf> {
    ProjectDirs::from("com", "systats", "SysStats").map(|dirs| dirs.config_dir().join("config.json"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalize_clamps_invalid_tile_dimensions() {
        let mut cfg = AppConfig {
            tile_width: f32::NAN,
            tile_height: 999.0,
            ..AppConfig::default()
        };
        cfg.normalize();
        assert_eq!(cfg.tile_width, DEFAULT_TILE_WIDTH);
        assert_eq!(cfg.tile_height, MAX_TILE_HEIGHT);
    }
}
