#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod config;
mod stats;
mod theme;

use app::SysStatsApp;
use eframe::egui::{IconData, ViewportBuilder};
use std::sync::Arc;

pub const ICON_RGBA: &[u8] = include_bytes!("../assets/icon.rgba");
pub const ICON_SIZE: u32 = 64;

fn main() -> eframe::Result {
    let icon = Arc::new(IconData {
        rgba: ICON_RGBA.to_vec(),
        width: ICON_SIZE,
        height: ICON_SIZE,
    });
    let options = eframe::NativeOptions {
        viewport: ViewportBuilder::default()
            .with_title("SysStats")
            .with_icon(icon)
            .with_inner_size([560.0, 620.0])
            .with_min_inner_size([460.0, 380.0])
            .with_position([18.0, 18.0])
            .with_transparent(true),
        ..Default::default()
    };

    eframe::run_native(
        "SysStats",
        options,
        Box::new(|cc| Ok(Box::new(SysStatsApp::new(cc)))),
    )
}
