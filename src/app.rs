use crate::config::{
    AppConfig, DEFAULT_TILE_HEIGHT, DEFAULT_TILE_WIDTH, MAX_TILE_HEIGHT, MAX_TILE_WIDTH,
    MIN_TILE_HEIGHT, MIN_TILE_WIDTH, ViewMode,
};
use crate::stats::{StatDisplay, StatKind, StatsCollector, StatsSnapshot};
use crate::theme::{CustomColors, ThemeId, ThemePalette};
use eframe::egui::{
    self, Align2, CentralPanel, Color32, CornerRadius, CursorIcon, FontData, FontDefinitions,
    FontFamily, FontId, Frame, Margin, Pos2, Rect, RichText, ScrollArea, Sense, Stroke,
    StrokeKind, SystemTheme, Ui, Vec2, ViewportBuilder, ViewportClass, ViewportCommand,
    ViewportId, WindowLevel,
    color_picker::{Alpha, color_edit_button_srgb, color_edit_button_srgba},
};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

// Dock layout constants (logical px) matching the minimalist pill dock aesthetic.
const TILE_RADIUS: u8 = 14;
const ITEM_GAP: f32 = 10.0;
const LABEL_GAP: f32 = 5.0;
const LABEL_HEIGHT: f32 = 15.0;
const PILL_PAD_X: f32 = 12.0;
const PILL_PAD_TOP: f32 = 11.0;
const PILL_PAD_BOTTOM: f32 = 9.0;
const PILL_RADIUS: u8 = 22;
const DIVIDER_SPACE: f32 = 18.0;
const SHADOW_PAD_X: f32 = 14.0;
const SHADOW_PAD_TOP: f32 = 10.0;
const SHADOW_PAD_BOTTOM: f32 = 16.0;
const DOCK_TITLE: &str = "SysStats Bar";
const POPUP_TITLE: &str = "SysStats Usage";
const HOVER_POPUP_WIDTH: f32 = 228.0;
const HOVER_SHADOW_PAD: f32 = 10.0;

const BOLD_FONT: &str = "systats-bold";

fn bold_family() -> FontFamily {
    FontFamily::Name(BOLD_FONT.into())
}

#[derive(Default)]
struct DockActions {
    focus_settings: bool,
    toggle_always_on_top: bool,
    toggle_highlight: bool,
    switch_view_mode: Option<ViewMode>,
    hide_bar: bool,
    quit: bool,
    moved_pos: Option<[f32; 2]>,
}

struct SharedState {
    config: AppConfig,
    snapshot: StatsSnapshot,
    actions: DockActions,
    last_dock_size: Vec2,
    last_view_mode: ViewMode,
    last_always_on_top: bool,
    reset_pos_requested: bool,
    dock_was_open: bool,
    win_chrome_stripped: bool,
    hovered_stat: Option<StatKind>,
    hovered_anchor_x: f32,
    hover_popup_was_open: bool,
    hover_chrome_stripped: bool,
    hover_popup_last_size: Vec2,
    hover_popup_last_pos: Option<[f32; 2]>,
}

pub struct SysStatsApp {
    collector: StatsCollector,
    config: AppConfig,
    snapshot: StatsSnapshot,
    shared: Arc<Mutex<SharedState>>,
    dock_id: ViewportId,
    hover_popup_id: ViewportId,
    next_refresh: Instant,
    last_breakdown_kind: Option<StatKind>,
    keep_top: Arc<AtomicBool>,
    stop_guard: Arc<AtomicBool>,
    logo_tex: egui::TextureHandle,
    quit_requested: bool,
}

impl SysStatsApp {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        install_fonts(&cc.egui_ctx);

        let mut config = AppConfig::load();
        if !StatsCollector::has_battery() && config.floating_pos.is_none() {
            // Leave saved choices untouched; only swap the default Battery slot on desktops.
            if let Some(slot) = config
                .enabled_stats
                .iter_mut()
                .find(|k| **k == StatKind::Battery)
            {
                *slot = StatKind::Swap;
            }
        }

        let mut collector = StatsCollector::new();
        let snapshot = collector.collect(&config.enabled_stats, None);
        let initial_size = active_window_size(&config);
        let always_on_top = config.always_on_top;

        let shared = Arc::new(Mutex::new(SharedState {
            config: config.clone(),
            snapshot: snapshot.clone(),
            actions: DockActions::default(),
            last_dock_size: initial_size,
            last_view_mode: config.view_mode,
            last_always_on_top: always_on_top,
            reset_pos_requested: false,
            dock_was_open: config.show_floating,
            win_chrome_stripped: false,
            hovered_stat: None,
            hovered_anchor_x: 0.0,
            hover_popup_was_open: false,
            hover_chrome_stripped: false,
            hover_popup_last_size: Vec2::ZERO,
            hover_popup_last_pos: None,
        }));

        apply_egui_theme(&cc.egui_ctx);

        let keep_top = Arc::new(AtomicBool::new(
            config.show_floating
                && (config.view_mode == ViewMode::DeskDock || config.always_on_top),
        ));
        let stop_guard = Arc::new(AtomicBool::new(false));
        spawn_topmost_guard(DOCK_TITLE, Arc::clone(&keep_top), Arc::clone(&stop_guard));

        let logo_img = egui::ColorImage::from_rgba_unmultiplied(
            [crate::ICON_SIZE as usize, crate::ICON_SIZE as usize],
            crate::ICON_RGBA,
        );
        let logo_tex =
            cc.egui_ctx
                .load_texture("systats_logo", logo_img, egui::TextureOptions::LINEAR);

        let app = Self {
            collector,
            config,
            snapshot,
            shared,
            dock_id: ViewportId::from_hash_of("systats_floating_dock"),
            hover_popup_id: ViewportId::from_hash_of("systats_hover_popup"),
            next_refresh: Instant::now() + Duration::from_millis(250),
            last_breakdown_kind: None,
            keep_top,
            stop_guard,
            logo_tex,
            quit_requested: false,
        };
        app
    }

    fn sync_shared(&self) {
        if let Ok(mut shared) = self.shared.lock() {
            shared.config = self.config.clone();
            shared.snapshot = self.snapshot.clone();
        }
    }

    fn save_and_sync(&self, ctx: &egui::Context) {
        self.config.save();
        self.sync_shared();
        ctx.request_repaint_of(self.dock_id);
        ctx.request_repaint();
    }

    fn ensure_dock_viewport(&self, ctx: &egui::Context) {
        if !self.config.show_floating {
            if let Ok(mut shared) = self.shared.lock() {
                if shared.dock_was_open {
                    shared.dock_was_open = false;
                    ctx.send_viewport_cmd_to(self.dock_id, ViewportCommand::Close);
                }
            }
            return;
        }

        let size = active_window_size(&self.config);
        let pos = match self.config.view_mode {
            ViewMode::Floating => self
                .config
                .floating_pos
                .unwrap_or_else(|| default_dock_pos(ctx, size)),
            ViewMode::DeskDock => desk_dock_pos(ctx, size),
        };
        let mut builder = ViewportBuilder::default()
            .with_title(DOCK_TITLE)
            .with_decorations(false)
            .with_transparent(true)
            .with_has_shadow(false)
            .with_resizable(false)
            .with_taskbar(false)
            .with_inner_size(size)
            .with_position(Pos2::new(pos[0], pos[1]));
        if self.config.always_on_top {
            builder = builder.with_always_on_top();
        }

        if let Ok(mut shared) = self.shared.lock() {
            if !shared.dock_was_open {
                shared.win_chrome_stripped = false;
            }
            shared.dock_was_open = true;
        }

        let shared = Arc::clone(&self.shared);
        ctx.show_viewport_deferred(self.dock_id, builder, move |ui, class| {
            render_floating_dock(ui, class, &shared);
        });
    }

    fn ensure_hover_popup_viewport(&self, ctx: &egui::Context) {
        let (active_stat, anchor_x, prev_size, prev_pos) = {
            let Ok(mut shared) = self.shared.lock() else {
                return;
            };
            let active = if self.config.show_floating && self.config.view_mode == ViewMode::DeskDock
            {
                shared.hovered_stat
            } else {
                None
            };
            if active.is_none() {
                shared.hovered_stat = None;
                if shared.hover_popup_was_open {
                    shared.hover_popup_was_open = false;
                    shared.hover_chrome_stripped = false;
                    shared.hover_popup_last_size = Vec2::ZERO;
                    shared.hover_popup_last_pos = None;
                    ctx.send_viewport_cmd_to(self.hover_popup_id, ViewportCommand::Close);
                }
                return;
            }
            (
                active,
                shared.hovered_anchor_x,
                shared.hover_popup_last_size,
                shared.hover_popup_last_pos,
            )
        };

        let Some(kind) = active_stat else {
            return;
        };
        let popup_size = hover_popup_size(kind);
        let dock_size = active_window_size(&self.config);
        let dock_pos = desk_dock_pos(ctx, dock_size);
        let screen_left = logical_work_area(ctx).map(|w| w[0]).unwrap_or(0.0);
        let screen_right = logical_work_area(ctx).map(|w| w[2]).unwrap_or(1920.0);
        let ideal_x = dock_pos[0] + anchor_x - popup_size.x * 0.5;
        let x = ideal_x
            .clamp(
                screen_left + 4.0,
                (screen_right - popup_size.x - 4.0).max(screen_left + 4.0),
            )
            .round();
        let y = (dock_pos[1] - popup_size.y + 4.0).max(4.0).round();

        let builder = ViewportBuilder::default()
            .with_title(POPUP_TITLE)
            .with_decorations(false)
            .with_transparent(true)
            .with_has_shadow(false)
            .with_resizable(false)
            .with_taskbar(false)
            .with_always_on_top()
            .with_inner_size(popup_size)
            .with_position(Pos2::new(x, y));

        let size_changed = prev_size != Vec2::ZERO && (prev_size - popup_size).length() > 0.5;
        let pos_changed = prev_pos
            .is_some_and(|p| (p[0] - x).abs() > 0.5 || (p[1] - y).abs() > 0.5);

        if let Ok(mut shared) = self.shared.lock() {
            if !shared.hover_popup_was_open || size_changed {
                shared.hover_chrome_stripped = false;
            }
            shared.hover_popup_was_open = true;
            shared.hover_popup_last_size = popup_size;
            shared.hover_popup_last_pos = Some([x, y]);
        }

        let shared = Arc::clone(&self.shared);
        ctx.show_viewport_deferred(self.hover_popup_id, builder, move |ui, class| {
            render_hover_popup(
                ui,
                class,
                &shared,
                kind,
                popup_size,
                [x, y],
                size_changed,
                pos_changed,
            );
        });
    }
}

impl eframe::App for SysStatsApp {
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        // Transparent so the floating dock viewport renders only the rounded pill & shadow.
        [0.0, 0.0, 0.0, 0.0]
    }

    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        // Closing Settings hides it while keeping the live stats overlay running.
        // Only right-click "Quit SysStats" (or closing when the bar is hidden) exits.
        let close_req = ctx.input(|i| i.viewport().close_requested());
        if close_req && self.config.show_floating && !self.quit_requested {
            self.config.save();
            ctx.send_viewport_cmd_to(ViewportId::ROOT, ViewportCommand::CancelClose);
            ctx.send_viewport_cmd_to(ViewportId::ROOT, ViewportCommand::Visible(false));
        }

        // Drain user actions initiated from the floating dock window.
        let actions = {
            let Ok(mut shared) = self.shared.lock() else {
                return;
            };
            std::mem::take(&mut shared.actions)
        };

        let mut dirty = false;
        if actions.focus_settings {
            if let Ok(mut shared) = self.shared.lock() {
                shared.hovered_stat = None;
            }
            ctx.send_viewport_cmd_to(ViewportId::ROOT, ViewportCommand::Visible(true));
            ctx.send_viewport_cmd_to(ViewportId::ROOT, ViewportCommand::Minimized(false));
            ctx.send_viewport_cmd_to(ViewportId::ROOT, ViewportCommand::Focus);
        }
        if actions.toggle_always_on_top {
            self.config.always_on_top = !self.config.always_on_top;
            dirty = true;
        }
        if actions.toggle_highlight {
            self.config.highlight_high_load = !self.config.highlight_high_load;
            dirty = true;
        }
        if let Some(mode) = actions.switch_view_mode {
            if self.config.view_mode != mode {
                self.config.view_mode = mode;
                dirty = true;
            }
        }
        if actions.hide_bar {
            self.config.show_floating = false;
            dirty = true;
        }
        if let Some(pos) = actions.moved_pos {
            if self.config.view_mode == ViewMode::Floating {
                let changed = match self.config.floating_pos {
                    Some(old) => (old[0] - pos[0]).abs() >= 1.0 || (old[1] - pos[1]).abs() >= 1.0,
                    None => true,
                };
                if changed {
                    self.config.floating_pos = Some(pos);
                    dirty = true;
                }
            }
        }
        if actions.quit {
            self.quit_requested = true;
            self.config.save();
            ctx.send_viewport_cmd_to(ViewportId::ROOT, ViewportCommand::Close);
            return;
        }
        if dirty {
            self.save_and_sync(ctx);
        }

        let should_pin = self.config.show_floating
            && (self.config.view_mode == ViewMode::DeskDock || self.config.always_on_top);
        self.keep_top.store(should_pin, Ordering::Relaxed);

        // Poll system metrics at the configured interval (and immediately when hovering a Desk Dock stat).
        let hovered_kind = if self.config.show_floating && self.config.view_mode == ViewMode::DeskDock {
            self.shared.lock().ok().and_then(|s| s.hovered_stat)
        } else {
            None
        };
        let breakdown_kind = hovered_kind.filter(|k| stat_has_breakdown(*k));
        let hover_switched = breakdown_kind != self.last_breakdown_kind;
        let now = Instant::now();
        if now >= self.next_refresh || (hover_switched && breakdown_kind.is_some()) {
            self.last_breakdown_kind = breakdown_kind;
            self.snapshot = self
                .collector
                .collect(&self.config.enabled_stats, breakdown_kind);
            let interval = if breakdown_kind.is_some()
                && matches!(breakdown_kind, Some(StatKind::Cpu | StatKind::DiskIo))
                && self.collector.needs_proc_followup()
            {
                Duration::from_millis(260)
            } else {
                Duration::from_millis(self.config.refresh_ms)
            };
            self.next_refresh = now + interval;
            self.sync_shared();
            ctx.request_repaint_of(self.dock_id);
            if hovered_kind.is_some() {
                ctx.request_repaint_of(self.hover_popup_id);
            }
        }

        self.ensure_dock_viewport(ctx);
        self.ensure_hover_popup_viewport(ctx);

        let wait = self
            .next_refresh
            .saturating_duration_since(Instant::now())
            .max(Duration::from_millis(80));
        ctx.request_repaint_after(wait);
    }

    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        // Keep the Settings app on a fixed readable light palette; theme/colors only affect Floating Bar.
        let palette = ThemeId::FrostedLight.palette();
        let mut changed = false;
        let mut stats_changed = false;
        let mut live_sync_only = false;

        CentralPanel::no_frame()
            .frame(Frame::NONE.fill(palette.window_bg).inner_margin(Margin::same(18)))
            .show(ui, |ui| {
                ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        // Header row.
                        ui.horizontal(|ui| {
                            ui.add(
                                egui::Image::new(&self.logo_tex)
                                    .fit_to_exact_size(Vec2::splat(36.0)),
                            );
                            ui.add_space(6.0);
                            ui.vertical(|ui| {
                                ui.spacing_mut().item_spacing.y = 2.0;
                                ui.label(
                                    RichText::new("SysStats")
                                        .font(FontId::new(22.0, bold_family()))
                                        .color(palette.text_primary),
                                );
                                ui.label(
                                    RichText::new("Live floating system stats bar")
                                        .font(FontId::proportional(12.5))
                                        .color(palette.text_muted),
                                );
                            });

                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                let label = if self.config.show_floating {
                                    "Hide"
                                } else {
                                    "Show"
                                };
                                let fill = if self.config.show_floating {
                                    palette.accent
                                } else {
                                    palette.surface_bg
                                };
                                let text_color = if self.config.show_floating {
                                    palette.accent_text
                                } else {
                                    palette.text_primary
                                };
                                let btn = egui::Button::new(
                                    RichText::new(label)
                                        .font(FontId::new(12.5, bold_family()))
                                        .color(text_color),
                                )
                                .fill(fill)
                                .stroke(Stroke::new(1.0, palette.surface_border))
                                .corner_radius(CornerRadius::same(10))
                                .min_size(Vec2::new(68.0, 32.0));
                                if ui.add(btn).clicked() {
                                    self.config.show_floating = !self.config.show_floating;
                                    changed = true;
                                }
                            });
                        });

                        ui.add_space(12.0);

                        // View mode switcher: Floating pill vs bottom-left Desk Dock.
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new("View mode")
                                    .font(FontId::new(12.5, bold_family()))
                                    .color(palette.text_muted),
                            );
                            ui.add_space(6.0);
                            for (mode, label) in [
                                (ViewMode::Floating, "Floating Bar"),
                                (ViewMode::DeskDock, "Desk Dock (Taskbar)"),
                            ] {
                                if option_pill_toggle(
                                    ui,
                                    label,
                                    self.config.view_mode == mode,
                                    palette,
                                ) && self.config.view_mode != mode
                                {
                                    self.config.view_mode = mode;
                                    changed = true;
                                }
                            }
                        });

                        ui.add_space(12.0);

                        // Live preview banner using the exact renderer for the active mode.
                        draw_preview_banner(ui, &self.config, &self.snapshot);

                        ui.add_space(16.0);

                        // Theme & custom color controls.
                        match self.config.view_mode {
                            ViewMode::Floating => {
                                section_heading(ui, "Theme", palette);
                                ui.add_space(8.0);
                                let avail_w = ui.available_width();
                                let cols = 3usize;
                                let gap = 10.0;
                                let card_w =
                                    ((avail_w - gap * (cols as f32 - 1.0)) / cols as f32).max(120.0);
                                for row in ThemeId::PRESETS.chunks(cols) {
                                    ui.horizontal(|ui| {
                                        ui.spacing_mut().item_spacing.x = gap;
                                        for &theme_id in row {
                                            if theme_swatch_card(
                                                ui,
                                                theme_id,
                                                self.config.theme == theme_id,
                                                card_w,
                                                palette,
                                            ) {
                                                self.config.theme = theme_id;
                                                changed = true;
                                            }
                                        }
                                    });
                                    ui.add_space(8.0);
                                }

                                // Custom color editor card.
                                let (custom_changed, custom_live) = custom_theme_card(
                                    ui,
                                    &mut self.config.theme,
                                    &mut self.config.custom_colors,
                                    palette,
                                );
                                if custom_changed {
                                    changed = true;
                                } else if custom_live {
                                    live_sync_only = true;
                                }

                                ui.add_space(10.0);
                            }
                            ViewMode::DeskDock => {
                                ui.horizontal(|ui| {
                                    section_heading(ui, "Usage Popup Theme", palette);
                                    ui.with_layout(
                                        egui::Layout::right_to_left(egui::Align::Center),
                                        |ui| {
                                            ui.label(
                                                RichText::new("Top 3 apps + Other on click")
                                                    .font(FontId::proportional(11.5))
                                                    .color(palette.text_muted),
                                            );
                                        },
                                    );
                                });
                                ui.add_space(8.0);
                                let avail_w = ui.available_width();
                                let cols = 3usize;
                                let gap = 10.0;
                                let card_w =
                                    ((avail_w - gap * (cols as f32 - 1.0)) / cols as f32).max(120.0);
                                for row in ThemeId::PRESETS.chunks(cols) {
                                    ui.horizontal(|ui| {
                                        ui.spacing_mut().item_spacing.x = gap;
                                        for &theme_id in row {
                                            if theme_swatch_card(
                                                ui,
                                                theme_id,
                                                self.config.hover_theme == theme_id,
                                                card_w,
                                                palette,
                                            ) {
                                                self.config.hover_theme = theme_id;
                                                changed = true;
                                            }
                                        }
                                    });
                                    ui.add_space(8.0);
                                }

                                let (custom_changed, custom_live) = custom_theme_card(
                                    ui,
                                    &mut self.config.hover_theme,
                                    &mut self.config.hover_custom_colors,
                                    palette,
                                );
                                if custom_changed {
                                    changed = true;
                                } else if custom_live {
                                    live_sync_only = true;
                                }

                                ui.add_space(10.0);
                            }
                        }

                        let avail_w = ui.available_width();
                        let gap = 10.0;

                        // Stat visibility toggles.
                        let stats_heading = match self.config.view_mode {
                            ViewMode::Floating => "Stats on Floating Bar",
                            ViewMode::DeskDock => "Stats on Desk Dock",
                        };
                        ui.horizontal(|ui| {
                            section_heading(ui, stats_heading, palette);
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                ui.label(
                                    RichText::new(format!(
                                        "{} selected",
                                        self.config.enabled_stats.len()
                                    ))
                                    .font(FontId::proportional(11.5))
                                    .color(palette.text_muted),
                                );
                            });
                        });
                        ui.add_space(8.0);

                        let stat_cols = 2usize;
                        let stat_w =
                            ((avail_w - gap * (stat_cols as f32 - 1.0)) / stat_cols as f32).max(180.0);
                        for row in StatKind::ALL.chunks(stat_cols) {
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = gap;
                                for &kind in row {
                                    let enabled = self.config.is_enabled(kind);
                                    let display = self.snapshot.get(kind);
                                    if stat_toggle_card(ui, kind, &display, enabled, stat_w, palette)
                                    {
                                        self.config.toggle_stat(kind);
                                        changed = true;
                                        stats_changed = true;
                                    }
                                }
                            });
                            ui.add_space(7.0);
                        }

                        ui.add_space(10.0);

                        // Window options card.
                        let opts_title = match self.config.view_mode {
                            ViewMode::Floating => "Floating Window",
                            ViewMode::DeskDock => "Desk Dock Window",
                        };
                        section_heading(ui, opts_title, palette);
                        ui.add_space(8.0);
                        Frame::NONE
                            .fill(palette.surface_bg)
                            .stroke(Stroke::new(1.0, palette.surface_border))
                            .corner_radius(CornerRadius::same(14))
                            .inner_margin(Margin::symmetric(14, 12))
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    if option_pill_toggle(
                                        ui,
                                        "Always on top",
                                        self.config.always_on_top,
                                        palette,
                                    ) {
                                        self.config.always_on_top = !self.config.always_on_top;
                                        changed = true;
                                    }
                                    ui.add_space(6.0);
                                    if option_pill_toggle(
                                        ui,
                                        "Highlight high load",
                                        self.config.highlight_high_load,
                                        palette,
                                    ) {
                                        self.config.highlight_high_load =
                                            !self.config.highlight_high_load;
                                        changed = true;
                                    }
                                });

                                ui.add_space(10.0);

                                // Width & height sliders map cleanly to the active view mode.
                                let fixed_w = dock_fixed_width(&self.config.enabled_stats);
                                let fixed_h = dock_fixed_height();
                                let count = self.config.enabled_stats.len().max(1) as f32;
                                let (min_w, max_w, mut bar_w, min_h, max_h, mut bar_h) =
                                    match self.config.view_mode {
                                        ViewMode::Floating => (
                                            (fixed_w + count * MIN_TILE_WIDTH).round(),
                                            (fixed_w + count * MAX_TILE_WIDTH).round(),
                                            dock_pill_size(&self.config).x,
                                            (fixed_h + MIN_TILE_HEIGHT).round(),
                                            (fixed_h + MAX_TILE_HEIGHT).round(),
                                            dock_pill_size(&self.config).y,
                                        ),
                                        ViewMode::DeskDock => (
                                            desk_strip_width_for_tile(
                                                &self.config.enabled_stats,
                                                MIN_TILE_WIDTH,
                                            )
                                            .round(),
                                            desk_strip_width_for_tile(
                                                &self.config.enabled_stats,
                                                MAX_TILE_WIDTH,
                                            )
                                            .round(),
                                            desk_card_size(&self.config).x,
                                            desk_strip_height_for_tile(MIN_TILE_HEIGHT).round(),
                                            desk_strip_height_for_tile(MAX_TILE_HEIGHT).round(),
                                            desk_card_size(&self.config).y,
                                        ),
                                    };

                                ui.horizontal(|ui| {
                                    ui.label(
                                        RichText::new("Width")
                                            .font(FontId::proportional(12.5))
                                            .color(palette.text_muted),
                                    );
                                    let w_resp = ui.add(
                                        egui::Slider::new(&mut bar_w, min_w..=max_w)
                                            .max_decimals(0)
                                            .suffix(" px"),
                                    );
                                    if w_resp.changed() {
                                        self.config.tile_width = match self.config.view_mode {
                                            ViewMode::Floating => (bar_w - fixed_w) / count,
                                            ViewMode::DeskDock => tile_width_for_desk_strip(
                                                &self.config.enabled_stats,
                                                bar_w,
                                            ),
                                        }
                                        .clamp(MIN_TILE_WIDTH, MAX_TILE_WIDTH);
                                        live_sync_only = true;
                                    }
                                    if w_resp.drag_stopped()
                                        || (!w_resp.dragged() && w_resp.changed())
                                    {
                                        changed = true;
                                    }
                                });

                                ui.add_space(6.0);

                                ui.horizontal(|ui| {
                                    ui.label(
                                        RichText::new("Height")
                                            .font(FontId::proportional(12.5))
                                            .color(palette.text_muted),
                                    );
                                    let h_resp = ui.add(
                                        egui::Slider::new(&mut bar_h, min_h..=max_h)
                                            .max_decimals(0)
                                            .suffix(" px"),
                                    );
                                    if h_resp.changed() {
                                        self.config.tile_height = match self.config.view_mode {
                                            ViewMode::Floating => bar_h - fixed_h,
                                            ViewMode::DeskDock => {
                                                tile_height_for_desk_strip(bar_h)
                                            }
                                        }
                                        .clamp(MIN_TILE_HEIGHT, MAX_TILE_HEIGHT);
                                        live_sync_only = true;
                                    }
                                    if h_resp.drag_stopped()
                                        || (!h_resp.dragged() && h_resp.changed())
                                    {
                                        changed = true;
                                    }
                                });

                                ui.add_space(10.0);

                                ui.horizontal(|ui| {
                                    ui.label(
                                        RichText::new("Refresh rate")
                                            .font(FontId::proportional(12.5))
                                            .color(palette.text_muted),
                                    );
                                    ui.add_space(4.0);
                                    for (ms, text) in [(500, "0.5s"), (1000, "1s"), (2000, "2s")] {
                                        if option_pill_toggle(
                                            ui,
                                            text,
                                            self.config.refresh_ms == ms,
                                            palette,
                                        ) {
                                            self.config.refresh_ms = ms;
                                            self.next_refresh =
                                                Instant::now() + Duration::from_millis(ms);
                                            changed = true;
                                        }
                                    }

                                    ui.with_layout(
                                        egui::Layout::right_to_left(egui::Align::Center),
                                        |ui| {
                                            if self.config.view_mode == ViewMode::Floating {
                                                let reset = egui::Button::new(
                                                    RichText::new("Reset pos")
                                                        .font(FontId::proportional(12.0))
                                                        .color(palette.text_primary),
                                                )
                                                .fill(Color32::TRANSPARENT)
                                                .stroke(Stroke::new(1.0, palette.surface_border))
                                                .corner_radius(CornerRadius::same(8))
                                                .min_size(Vec2::new(0.0, 26.0));
                                                if ui.add(reset).clicked() {
                                                    let sz = active_window_size(&self.config);
                                                    self.config.floating_pos =
                                                        Some(default_dock_pos(&ctx, sz));
                                                    if let Ok(mut shared) = self.shared.lock() {
                                                        shared.reset_pos_requested = true;
                                                    }
                                                    changed = true;
                                                }
                                            }

                                            let reset_size = egui::Button::new(
                                                RichText::new("Reset size")
                                                    .font(FontId::proportional(12.0))
                                                    .color(palette.text_primary),
                                            )
                                            .fill(Color32::TRANSPARENT)
                                            .stroke(Stroke::new(1.0, palette.surface_border))
                                            .corner_radius(CornerRadius::same(8))
                                            .min_size(Vec2::new(0.0, 26.0));
                                            if ui.add(reset_size).clicked() {
                                                self.config.tile_width = DEFAULT_TILE_WIDTH;
                                                self.config.tile_height = DEFAULT_TILE_HEIGHT;
                                                changed = true;
                                            }
                                        },
                                    );
                                });
                            });

                        ui.add_space(12.0);
                        ui.vertical_centered(|ui| {
                            let hint = match self.config.view_mode {
                                ViewMode::Floating => "Drag anywhere • Double-click for settings • Closing hides Settings (Right-click → Quit to exit)",
                                ViewMode::DeskDock => "Double-click for settings • Closing hides Settings (Right-click → Quit to exit)",
                            };
                            ui.label(
                                RichText::new(hint)
                                    .font(FontId::proportional(11.0))
                                    .color(palette.text_muted),
                            );
                        });
                    });
            });

        if changed {
            if stats_changed {
                self.snapshot = self
                    .collector
                    .collect(&self.config.enabled_stats, self.last_breakdown_kind);
            }
            self.save_and_sync(&ctx);
            if self.config.view_mode == ViewMode::DeskDock {
                ctx.request_repaint_of(self.hover_popup_id);
            }
        } else if live_sync_only {
            self.sync_shared();
            ctx.request_repaint_of(self.dock_id);
            if self.config.view_mode == ViewMode::DeskDock {
                ctx.request_repaint_of(self.hover_popup_id);
            }
        }
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.stop_guard.store(true, Ordering::Relaxed);
        self.config.save();
    }
}

fn render_floating_dock(ui: &mut Ui, _class: ViewportClass, shared: &Arc<Mutex<SharedState>>) {
    let ctx = ui.ctx().clone();
    let (config, snapshot, need_resize, mode_changed, need_level, reset_pos, strip_chrome) = {
        let Ok(mut state) = shared.lock() else {
            return;
        };
        let desired_size = active_window_size(&state.config);
        let resize = (state.last_dock_size - desired_size).length() > 0.5;
        if resize {
            state.last_dock_size = desired_size;
            state.win_chrome_stripped = false;
        }
        let mode_sw = state.last_view_mode != state.config.view_mode;
        if mode_sw {
            state.last_view_mode = state.config.view_mode;
            state.win_chrome_stripped = false;
        }
        let level_changed = state.last_always_on_top != state.config.always_on_top;
        if level_changed {
            state.last_always_on_top = state.config.always_on_top;
        }
        let reset = state.reset_pos_requested;
        state.reset_pos_requested = false;
        let strip = !state.win_chrome_stripped;
        (
            state.config.clone(),
            state.snapshot.clone(),
            resize.then_some(desired_size),
            mode_sw,
            level_changed.then_some(state.config.always_on_top),
            reset,
            strip,
        )
    };

    if strip_chrome && !need_resize.is_some() && !mode_changed
        && strip_windows_undecorated_chrome(DOCK_TITLE)
    {
        if let Ok(mut state) = shared.lock() {
            state.win_chrome_stripped = true;
        }
    }
    if let Some(size) = need_resize {
        ctx.send_viewport_cmd(ViewportCommand::InnerSize(size));
    }
    if let Some(on_top) = need_level {
        let level = if on_top {
            WindowLevel::AlwaysOnTop
        } else {
            WindowLevel::Normal
        };
        ctx.send_viewport_cmd(ViewportCommand::WindowLevel(level));
    }
    match config.view_mode {
        ViewMode::Floating => {
            if reset_pos || mode_changed {
                let sz = active_window_size(&config);
                let p = config
                    .floating_pos
                    .unwrap_or_else(|| default_dock_pos(&ctx, sz));
                ctx.send_viewport_cmd(ViewportCommand::OuterPosition(Pos2::new(p[0], p[1])));
            }
            // Track user-dragged position after mouse release so restarts restore it cleanly.
            let pointer_down = ctx.input(|i| i.pointer.primary_down());
            if !pointer_down {
                if let Some(outer) = ctx.input(|i| i.viewport().outer_rect) {
                    if let Ok(mut state) = shared.lock() {
                        state.actions.moved_pos = Some([outer.min.x, outer.min.y]);
                    }
                }
            }
        }
        ViewMode::DeskDock => {
            // Always keep the Desk Dock anchored flush at the bottom-left above the taskbar.
            if need_resize.is_some() || mode_changed || strip_chrome {
                let sz = active_window_size(&config);
                let p = desk_dock_pos(&ctx, sz);
                ctx.send_viewport_cmd(ViewportCommand::OuterPosition(Pos2::new(p[0], p[1])));
            }
        }
    }

    let palette = config.theme.palette_with(config.custom_colors);
    let total_size = active_window_size(&config);

    CentralPanel::no_frame()
        .frame(Frame::NONE.fill(Color32::TRANSPARENT))
        .show(ui, |ui| {
            let (outer_rect, _) = ui.allocate_exact_size(total_size, Sense::hover());
            let body_rect = match config.view_mode {
                ViewMode::Floating => Rect::from_min_size(
                    Pos2::new(
                        outer_rect.min.x + SHADOW_PAD_X,
                        outer_rect.min.y + SHADOW_PAD_TOP,
                    ),
                    dock_pill_size(&config),
                ),
                ViewMode::DeskDock => outer_rect,
            };

            let sense = match config.view_mode {
                ViewMode::Floating => Sense::click_and_drag(),
                ViewMode::DeskDock => Sense::click(),
            };
            let resp = ui.interact(
                body_rect,
                egui::Id::unique("floating_dock_drag_area"),
                sense,
            );
            if config.view_mode == ViewMode::Floating {
                if resp.hovered() {
                    ctx.set_cursor_icon(CursorIcon::Grab);
                }
                if resp.drag_started_by(egui::PointerButton::Primary) {
                    ctx.send_viewport_cmd(ViewportCommand::StartDrag);
                }
            }
            if resp.double_clicked() {
                if let Ok(mut state) = shared.lock() {
                    state.actions.focus_settings = true;
                }
            }

            let pointer_pos = ui.input(|i| i.pointer.hover_pos());
            let (hovered_stat, hovered_anchor_x) = match config.view_mode {
                ViewMode::Floating => (
                    draw_dock(
                        ui,
                        body_rect,
                        &config.enabled_stats,
                        &snapshot,
                        palette,
                        config.highlight_high_load,
                        Vec2::new(config.tile_width, config.tile_height),
                        pointer_pos,
                        1.0,
                    ),
                    0.0,
                ),
                ViewMode::DeskDock => {
                    let hit = draw_desk_dock(
                        ui,
                        body_rect,
                        &config.enabled_stats,
                        &snapshot,
                        config.highlight_high_load,
                        pointer_pos,
                        1.0,
                    );
                    match hit {
                        Some((kind, cx)) => (Some(kind), cx - body_rect.min.x),
                        None => (None, 0.0),
                    }
                }
            };

            if config.view_mode == ViewMode::DeskDock {
                if resp.hovered() {
                    ctx.set_cursor_icon(CursorIcon::PointingHand);
                }
                if resp.clicked() {
                    if let Ok(mut state) = shared.lock() {
                        match hovered_stat {
                            Some(kind) if state.hovered_stat == Some(kind) => {
                                state.hovered_stat = None;
                            }
                            Some(kind) => {
                                state.hovered_stat = Some(kind);
                                state.hovered_anchor_x = hovered_anchor_x;
                            }
                            None => {
                                state.hovered_stat = None;
                            }
                        }
                    }
                    ctx.request_repaint_of(ViewportId::ROOT);
                }
            } else if let Some(kind) = hovered_stat {
                let d = snapshot.get(kind);
                let unit = d.unit.map(|u| format!(" {u}")).unwrap_or_default();
                resp.clone().on_hover_ui(|ui| {
                    ui.label(
                        RichText::new(format!("{}: {}{}", kind.title(), d.value, unit))
                            .font(FontId::new(12.5, bold_family())),
                    );
                    ui.label(RichText::new(d.detail).font(FontId::proportional(11.5)));
                    ui.add_space(2.0);
                    ui.label(
                        RichText::new("Drag to move • Double-click for settings")
                            .font(FontId::proportional(10.5))
                            .color(palette.text_muted),
                    );
                });
            }

            resp.context_menu(|ui| {
                ui.set_min_width(172.0);
                if ui.button("Open Settings").clicked() {
                    if let Ok(mut state) = shared.lock() {
                        state.actions.focus_settings = true;
                    }
                    ui.close();
                }
                let (next_mode, mode_label) = match config.view_mode {
                    ViewMode::Floating => (ViewMode::DeskDock, "Switch to Desk Dock"),
                    ViewMode::DeskDock => (ViewMode::Floating, "Switch to Floating Bar"),
                };
                if ui.button(mode_label).clicked() {
                    if let Ok(mut state) = shared.lock() {
                        state.actions.switch_view_mode = Some(next_mode);
                    }
                    ui.close();
                }
                let mut on_top = config.always_on_top;
                if ui.checkbox(&mut on_top, "Always on top").changed() {
                    if let Ok(mut state) = shared.lock() {
                        state.actions.toggle_always_on_top = true;
                    }
                    ui.close();
                }
                let mut hl = config.highlight_high_load;
                if ui.checkbox(&mut hl, "Highlight high load").changed() {
                    if let Ok(mut state) = shared.lock() {
                        state.actions.toggle_highlight = true;
                    }
                    ui.close();
                }
                ui.separator();
                if ui.button("Hide").clicked() {
                    if let Ok(mut state) = shared.lock() {
                        state.actions.hide_bar = true;
                    }
                    ui.close();
                }
                if ui.button("Quit SysStats").clicked() {
                    if let Ok(mut state) = shared.lock() {
                        state.actions.quit = true;
                    }
                    ui.close();
                }
            });
        });
}

fn stat_has_breakdown(kind: StatKind) -> bool {
    matches!(
        kind,
        StatKind::Cpu | StatKind::Memory | StatKind::DiskIo | StatKind::Disk
    )
}

fn breakdown_heading(kind: StatKind) -> &'static str {
    match kind {
        StatKind::Disk => "Drives",
        _ => "Top applications",
    }
}

fn hover_card_body_size(kind: StatKind) -> Vec2 {
    let height = if stat_has_breakdown(kind) {
        156.0 // Fixed height for header + detail + divider + heading + up to 4 rows (Top 3 + Other)
    } else {
        50.0
    };
    Vec2::new(HOVER_POPUP_WIDTH, height)
}

fn hover_popup_size(kind: StatKind) -> Vec2 {
    let body = hover_card_body_size(kind);
    Vec2::new(
        (body.x + HOVER_SHADOW_PAD * 2.0).round(),
        (body.y + HOVER_SHADOW_PAD * 2.0).round(),
    )
}

#[allow(clippy::too_many_arguments)]
fn render_hover_popup(
    ui: &mut Ui,
    _class: ViewportClass,
    shared: &Arc<Mutex<SharedState>>,
    kind: StatKind,
    popup_size: Vec2,
    popup_pos: [f32; 2],
    size_changed: bool,
    pos_changed: bool,
) {
    let ctx = ui.ctx().clone();
    let (config, snapshot, strip_chrome) = {
        let Ok(state) = shared.lock() else {
            return;
        };
        (
            state.config.clone(),
            state.snapshot.clone(),
            !state.hover_chrome_stripped,
        )
    };

    if strip_chrome && strip_windows_undecorated_chrome(POPUP_TITLE) {
        if let Ok(mut state) = shared.lock() {
            state.hover_chrome_stripped = true;
        }
    }

    if size_changed {
        ctx.send_viewport_cmd(ViewportCommand::InnerSize(popup_size));
    }
    if pos_changed {
        ctx.send_viewport_cmd(ViewportCommand::OuterPosition(Pos2::new(
            popup_pos[0],
            popup_pos[1],
        )));
    }

    let display = snapshot.get(kind);
    let palette = config.hover_theme.palette_with(config.hover_custom_colors);
    let body_size = hover_card_body_size(kind);

    CentralPanel::no_frame()
        .frame(Frame::NONE.fill(Color32::TRANSPARENT))
        .show(ui, |ui| {
            let (outer_rect, _) = ui.allocate_exact_size(popup_size, Sense::hover());
            let card_rect = Rect::from_min_size(
                Pos2::new(
                    outer_rect.min.x + HOVER_SHADOW_PAD,
                    outer_rect.min.y + HOVER_SHADOW_PAD,
                ),
                body_size,
            );
            let card_resp = ui.interact(
                card_rect,
                egui::Id::unique("usage_popup_close_area"),
                Sense::click(),
            );
            if card_resp.clicked() {
                if let Ok(mut state) = shared.lock() {
                    state.hovered_stat = None;
                }
                ctx.request_repaint_of(ViewportId::ROOT);
            }
            draw_hover_card(
                ui,
                card_rect,
                kind,
                &display,
                palette,
                config.highlight_high_load,
            );
        });
}

fn draw_hover_card(
    ui: &Ui,
    rect: Rect,
    kind: StatKind,
    display: &StatDisplay,
    palette: ThemePalette,
    highlight_high_load: bool,
) {
    let painter = ui.painter_at(rect.expand(HOVER_SHADOW_PAD));
    let radius = CornerRadius::same(12);
    draw_soft_shadow(&painter, rect, radius, palette.dock_shadow, 1.0, 2);
    painter.rect_filled(rect, radius, palette.dock_bg);
    painter.rect_stroke(
        rect,
        radius,
        Stroke::new(1.0, palette.dock_border),
        StrokeKind::Inside,
    );

    let pad_x = 12.0;
    let left = rect.min.x + pad_x;
    let right = rect.max.x - pad_x;
    let accent = desk_stat_accent(kind, highlight_high_load && display.is_high);
    let val_text = match display.unit {
        Some(u) => format!("{} {u}", display.value),
        None => display.value.clone(),
    };

    // Header row: title left, live value right.
    let header_y = rect.min.y + 15.0;
    painter.text(
        Pos2::new(left, header_y),
        Align2::LEFT_CENTER,
        kind.title(),
        FontId::new(12.2, bold_family()),
        palette.tile_value,
    );
    painter.text(
        Pos2::new(right, header_y),
        Align2::RIGHT_CENTER,
        val_text,
        FontId::new(12.2, bold_family()),
        accent,
    );

    // Detail line.
    painter.text(
        Pos2::new(left, rect.min.y + 31.0),
        Align2::LEFT_CENTER,
        &display.detail,
        FontId::proportional(10.5),
        palette.tile_unit,
    );

    if !stat_has_breakdown(kind) {
        return;
    }

    // Subtle divider + section label.
    let div_y = rect.min.y + 42.0;
    painter.line_segment(
        [Pos2::new(left, div_y), Pos2::new(right, div_y)],
        Stroke::new(1.0, palette.divider),
    );
    painter.text(
        Pos2::new(left, div_y + 11.0),
        Align2::LEFT_CENTER,
        breakdown_heading(kind),
        FontId::new(9.5, bold_family()),
        palette.tile_unit,
    );

    let mut row_y = div_y + 24.0;
    let content_w = (right - left).max(40.0);
    if display.breakdown.is_empty() {
        painter.text(
            Pos2::new(left, row_y + 2.0),
            Align2::LEFT_CENTER,
            "Measuring...",
            FontId::proportional(10.5),
            palette.tile_unit,
        );
        return;
    }

    for item in display.breakdown.iter().take(4) {
        let is_other = item.name == "Other";
        let name_col = if is_other {
            palette.tile_unit
        } else {
            palette.tile_value
        };
        let bar_col = if is_other { palette.tile_unit } else { accent };
        let truncated = truncate_label(&item.name, 20);

        painter.text(
            Pos2::new(left, row_y),
            Align2::LEFT_CENTER,
            truncated,
            FontId::new(
                10.8,
                if is_other {
                    FontFamily::Proportional
                } else {
                    bold_family()
                },
            ),
            name_col,
        );
        painter.text(
            Pos2::new(right, row_y),
            Align2::RIGHT_CENTER,
            &item.value,
            FontId::proportional(10.6),
            palette.tile_value,
        );

        let bar_y = row_y + 9.0;
        let bar_h = 2.5;
        let bar_r = CornerRadius::same(2);
        let bar_bg = Rect::from_min_size(Pos2::new(left, bar_y), Vec2::new(content_w, bar_h));
        painter.rect_filled(bar_bg, bar_r, palette.divider);
        let frac = item.fraction.clamp(0.0, 1.0);
        if frac > 0.005 {
            let fw = (content_w * frac).max(3.0).min(content_w);
            painter.rect_filled(
                Rect::from_min_size(Pos2::new(left, bar_y), Vec2::new(fw, bar_h)),
                bar_r,
                bar_col,
            );
        }
        row_y += 21.0;
    }
}

fn truncate_label(s: &str, max_chars: usize) -> String {
    if s.chars().count() <= max_chars {
        s.to_string()
    } else {
        let mut out: String = s.chars().take(max_chars.saturating_sub(1)).collect();
        out.push('…');
        out
    }
}

fn split_groups(enabled: &[StatKind]) -> (Vec<StatKind>, Vec<StatKind>) {
    let core: Vec<StatKind> = enabled.iter().copied().filter(|k| k.is_core()).collect();
    let extra: Vec<StatKind> = enabled.iter().copied().filter(|k| !k.is_core()).collect();
    (core, extra)
}

fn dock_fixed_width(enabled: &[StatKind]) -> f32 {
    let (core, extra) = split_groups(enabled);
    let count = core.len() + extra.len();
    let mut width = PILL_PAD_X * 2.0;
    if count > 0 {
        let core_gaps = core.len().saturating_sub(1);
        let extra_gaps = extra.len().saturating_sub(1);
        width += (core_gaps + extra_gaps) as f32 * ITEM_GAP;
        if !core.is_empty() && !extra.is_empty() {
            width += DIVIDER_SPACE;
        }
    }
    width
}

fn dock_fixed_height() -> f32 {
    PILL_PAD_TOP + LABEL_GAP + LABEL_HEIGHT + PILL_PAD_BOTTOM
}

fn dock_pill_size(config: &AppConfig) -> Vec2 {
    let count = config.enabled_stats.len() as f32;
    let width = dock_fixed_width(&config.enabled_stats) + count * config.tile_width;
    let height = dock_fixed_height() + config.tile_height;
    Vec2::new(width.round(), height.round())
}

const DESK_PAD_X: f32 = 10.0;
const DESK_ITEM_GAP: f32 = 10.0;
const DESK_DIV_SPACE: f32 = 14.0;

fn ordered_desk_stats(enabled: &[StatKind]) -> Vec<StatKind> {
    let mut items = enabled.to_vec();
    items.sort_by_key(|k| k.dock_group());
    items
}

fn desk_item_factor(kind: StatKind) -> f32 {
    match kind {
        StatKind::NetDown | StatKind::NetUp | StatKind::DiskIo | StatKind::CpuFreq => 1.32,
        StatKind::Uptime => 1.18,
        _ => 0.96,
    }
}

fn desk_strip_fixed_width(enabled: &[StatKind]) -> f32 {
    let ordered = ordered_desk_stats(enabled);
    let mut extra = DESK_PAD_X * 2.0;
    for pair in ordered.windows(2) {
        if pair[0].dock_group() != pair[1].dock_group() {
            extra += DESK_DIV_SPACE;
        } else {
            extra += DESK_ITEM_GAP;
        }
    }
    extra
}

fn desk_strip_width_for_tile(enabled: &[StatKind], tile_w: f32) -> f32 {
    let factor_sum: f32 = enabled.iter().copied().map(desk_item_factor).sum();
    desk_strip_fixed_width(enabled) + factor_sum * tile_w
}

fn tile_width_for_desk_strip(enabled: &[StatKind], strip_w: f32) -> f32 {
    let factor_sum = enabled
        .iter()
        .copied()
        .map(desk_item_factor)
        .sum::<f32>()
        .max(0.5);
    (strip_w - desk_strip_fixed_width(enabled)) / factor_sum
}

fn desk_strip_height_for_tile(tile_h: f32) -> f32 {
    (tile_h * 0.72).clamp(28.0, 56.0)
}

fn tile_height_for_desk_strip(strip_h: f32) -> f32 {
    strip_h / 0.72
}

fn desk_card_size(config: &AppConfig) -> Vec2 {
    let w = desk_strip_width_for_tile(&config.enabled_stats, config.tile_width);
    let h = desk_strip_height_for_tile(config.tile_height);
    Vec2::new(w.round(), h.round())
}

fn active_window_size(config: &AppConfig) -> Vec2 {
    match config.view_mode {
        ViewMode::Floating => {
            let body = dock_pill_size(config);
            Vec2::new(
                body.x + SHADOW_PAD_X * 2.0,
                body.y + SHADOW_PAD_TOP + SHADOW_PAD_BOTTOM,
            )
        }
        ViewMode::DeskDock => desk_card_size(config),
    }
}

fn desk_stat_accent(kind: StatKind, is_high: bool) -> Color32 {
    if is_high {
        return Color32::from_rgb(248, 92, 92);
    }
    match kind {
        StatKind::Cpu => Color32::from_rgb(82, 214, 152),
        StatKind::Memory => Color32::from_rgb(122, 154, 255),
        StatKind::NetDown => Color32::from_rgb(76, 208, 232),
        StatKind::NetUp => Color32::from_rgb(176, 134, 255),
        StatKind::Disk => Color32::from_rgb(245, 162, 68),
        StatKind::DiskIo => Color32::from_rgb(240, 192, 82),
        StatKind::Gpu => Color32::from_rgb(244, 114, 156),
        StatKind::Swap => Color32::from_rgb(138, 130, 255),
        StatKind::Temp => Color32::from_rgb(248, 112, 92),
        StatKind::Battery => Color32::from_rgb(92, 224, 142),
        StatKind::CpuFreq => Color32::from_rgb(96, 188, 255),
        StatKind::Processes => Color32::from_rgb(148, 168, 204),
        StatKind::Uptime => Color32::from_rgb(86, 204, 192),
    }
}

/// Splits `"12%"` into `("12", "%")` or uses `display.unit` when already separated.
fn split_inline_value_unit(display: &StatDisplay) -> (&str, &str) {
    if let Some(u) = display.unit {
        return (display.value.as_str(), u);
    }
    if let Some(num) = display.value.strip_suffix('%') {
        return (num, "%");
    }
    if let Some(num) = display.value.strip_suffix("°C") {
        return (num, "°C");
    }
    (display.value.as_str(), "")
}

/// Fixed high-contrast white-text palette used exclusively by the transparent taskbar Desk Dock.
fn desk_dock_palette() -> ThemePalette {
    let mut p = ThemeId::MidnightDark.palette();
    p.tile_value = Color32::WHITE;
    p.tile_unit = Color32::from_rgb(190, 196, 210);
    p.divider = Color32::from_rgba_unmultiplied(255, 255, 255, 44);
    p
}

/// Shared taskbar-style horizontal Desk Dock strip renderer (transparent, fixed white text).
/// Returns `(hovered_stat, center_x)` for the item under the pointer.
fn draw_desk_dock(
    ui: &Ui,
    strip_rect: Rect,
    enabled: &[StatKind],
    snapshot: &StatsSnapshot,
    highlight_high_load: bool,
    pointer_pos: Option<Pos2>,
    scale: f32,
) -> Option<(StatKind, f32)> {
    let palette = desk_dock_palette();
    let painter = ui.painter();
    let ordered = ordered_desk_stats(enabled);
    if ordered.is_empty() {
        return None;
    }

    let fixed_w = desk_strip_fixed_width(&ordered) * scale;
    let factor_sum = ordered
        .iter()
        .copied()
        .map(desk_item_factor)
        .sum::<f32>()
        .max(0.5);
    let unit_w = ((strip_rect.width() - fixed_w) / factor_sum).max(22.0);
    let text_scale = (strip_rect.height() / 38.0).clamp(0.70, 1.35);

    let mut x = strip_rect.min.x + DESK_PAD_X * scale;
    let bar_h = (2.5 * text_scale).clamp(2.0, 4.0);
    let h = strip_rect.height();
    let val_center_y = strip_rect.min.y + h * 0.28;
    let label_center_y = strip_rect.min.y + h * 0.61;
    let bar_y = strip_rect.max.y - bar_h - 3.5 * scale;
    let div_top = strip_rect.min.y + h * 0.20;
    let div_bottom = strip_rect.max.y - h * 0.20;
    let mut hovered = None;

    for (idx, &kind) in ordered.iter().enumerate() {
        let item_w = desk_item_factor(kind) * unit_w;
        let item_rect = Rect::from_min_max(
            Pos2::new(x, strip_rect.min.y + 2.0 * scale),
            Pos2::new(x + item_w, strip_rect.max.y - 2.0 * scale),
        );
        let display = snapshot.get(kind);
        let is_hover = pointer_pos.is_some_and(|p| item_rect.contains(p));
        let is_high = highlight_high_load && display.is_high;
        if is_hover {
            hovered = Some((kind, item_rect.center().x));
            painter.rect_filled(
                item_rect.expand2(Vec2::new(3.0 * scale, 0.0)),
                CornerRadius::same(5),
                palette.divider,
            );
        }

        // Stacked layout: value (+ unit) on top, label centered below, progress bar at bottom.
        let (val_str, unit_str) = split_inline_value_unit(&display);
        let val_font = FontId::new((12.4 * text_scale).max(9.0), bold_family());
        let unit_font = FontId::new((9.0 * text_scale).max(7.0), FontFamily::Proportional);
        let label_font = FontId::new((9.2 * text_scale).max(7.2), FontFamily::Proportional);
        let val_color = if is_high {
            desk_stat_accent(kind, true)
        } else {
            palette.tile_value
        };

        let val_galley = painter.layout_no_wrap(val_str.to_string(), val_font, val_color);
        let unit_galley = if unit_str.is_empty() {
            None
        } else {
            Some(painter.layout_no_wrap(unit_str.to_string(), unit_font, palette.tile_unit))
        };
        let total_val_w = val_galley.size().x
            + unit_galley
                .as_ref()
                .map(|ug| 1.5 * text_scale + ug.size().x)
                .unwrap_or(0.0);
        let mut vx = item_rect.center().x - total_val_w * 0.5;
        let val_y = val_center_y - val_galley.size().y * 0.5;
        painter.galley(Pos2::new(vx, val_y), val_galley.clone(), val_color);
        vx += val_galley.size().x + 1.5 * text_scale;
        if let Some(ug) = unit_galley {
            let unit_y = val_center_y - ug.size().y * 0.5 + 1.0 * text_scale;
            painter.galley(Pos2::new(vx, unit_y), ug, palette.tile_unit);
        }

        painter.text(
            Pos2::new(item_rect.center().x, label_center_y),
            Align2::CENTER_CENTER,
            kind.label(),
            label_font,
            palette.tile_unit,
        );

        // Thin colored progress bar directly below the label.
        let bar_rect = Rect::from_min_max(Pos2::new(x, bar_y), Pos2::new(x + item_w, bar_y + bar_h));
        let bar_r = CornerRadius::same((bar_h * 0.5).ceil() as u8);
        painter.rect_filled(bar_rect, bar_r, palette.divider);
        let frac = display.progress.unwrap_or(0.0).clamp(0.0, 1.0);
        let fill_w = (bar_rect.width() * frac).max(if frac > 0.001 { 3.5 * scale } else { 0.0 });
        if fill_w > 0.5 {
            painter.rect_filled(
                Rect::from_min_size(bar_rect.min, Vec2::new(fill_w.min(bar_rect.width()), bar_h)),
                bar_r,
                desk_stat_accent(kind, is_high),
            );
        }

        x += item_w;
        if let Some(&next) = ordered.get(idx + 1) {
            if next.dock_group() != kind.dock_group() {
                let dx = x + (DESK_DIV_SPACE * scale) * 0.5;
                painter.line_segment(
                    [Pos2::new(dx, div_top), Pos2::new(dx, div_bottom)],
                    Stroke::new(1.0, palette.divider),
                );
                x += DESK_DIV_SPACE * scale;
            } else {
                x += DESK_ITEM_GAP * scale;
            }
        }
    }

    hovered
}

/// Shared painter for both the real floating dock viewport and the settings preview banner.
#[allow(clippy::too_many_arguments)]
fn draw_dock(
    ui: &Ui,
    pill_rect: Rect,
    enabled: &[StatKind],
    snapshot: &StatsSnapshot,
    palette: ThemePalette,
    highlight_high_load: bool,
    tile_size: Vec2,
    pointer_pos: Option<Pos2>,
    scale: f32,
) -> Option<StatKind> {
    let painter = ui.painter();
    let pill_r = CornerRadius::same((PILL_RADIUS as f32 * scale).round().clamp(4.0, 40.0) as u8);

    // Layered soft drop shadow behind the outer pill.
    draw_soft_shadow(painter, pill_rect, pill_r, palette.dock_shadow, scale, 3);

    // Outer translucent frosted pill container.
    painter.rect_filled(pill_rect, pill_r, palette.dock_bg);
    painter.rect_stroke(
        pill_rect,
        pill_r,
        Stroke::new(1.0, palette.dock_border),
        StrokeKind::Inside,
    );

    let (core, extra) = split_groups(enabled);
    let tile_w = tile_size.x * scale;
    let tile_h = tile_size.y * scale;
    let item_gap = ITEM_GAP * scale;
    let div_space = DIVIDER_SPACE * scale;
    let mut x = pill_rect.min.x + PILL_PAD_X * scale;
    let tile_y = pill_rect.min.y + PILL_PAD_TOP * scale;
    let mut hovered = None;

    for (i, &kind) in core.iter().enumerate() {
        let tile_rect = Rect::from_min_size(Pos2::new(x, tile_y), Vec2::new(tile_w, tile_h));
        let display = snapshot.get(kind);
        let is_hover = pointer_pos.is_some_and(|p| tile_rect.contains(p));
        if is_hover {
            hovered = Some(kind);
        }
        draw_stat_tile(
            painter,
            tile_rect,
            kind,
            &display,
            palette,
            is_hover || (highlight_high_load && display.is_high),
            scale,
        );
        x += tile_w;
        if i + 1 < core.len() {
            x += item_gap;
        }
    }

    if !core.is_empty() && !extra.is_empty() {
        let div_x = x + div_space * 0.5;
        let div_top = tile_y + tile_h * 0.22;
        let div_bottom = tile_y + tile_h * 0.78;
        painter.line_segment(
            [Pos2::new(div_x, div_top), Pos2::new(div_x, div_bottom)],
            Stroke::new(1.0, palette.divider),
        );
        x += div_space;
    }

    for (i, &kind) in extra.iter().enumerate() {
        let tile_rect = Rect::from_min_size(Pos2::new(x, tile_y), Vec2::new(tile_w, tile_h));
        let display = snapshot.get(kind);
        let is_hover = pointer_pos.is_some_and(|p| tile_rect.contains(p));
        if is_hover {
            hovered = Some(kind);
        }
        draw_stat_tile(
            painter,
            tile_rect,
            kind,
            &display,
            palette,
            is_hover || (highlight_high_load && display.is_high),
            scale,
        );
        x += tile_w;
        if i + 1 < extra.len() {
            x += item_gap;
        }
    }

    hovered
}

fn draw_stat_tile(
    painter: &egui::Painter,
    tile_rect: Rect,
    kind: StatKind,
    display: &StatDisplay,
    palette: ThemePalette,
    active: bool,
    scale: f32,
) {
    let min_side = tile_rect.width().min(tile_rect.height());
    let text_scale = (min_side / 54.0).clamp(0.62, 1.85);
    let width_cap = (tile_rect.width() / 54.0).clamp(0.62, 1.85);
    let val_scale = text_scale.min(width_cap);
    let r_px = (TILE_RADIUS as f32 * (min_side / 54.0))
        .round()
        .clamp(6.0, 28.0) as u8;
    let radius = CornerRadius::same(r_px);
    if active {
        draw_soft_shadow(painter, tile_rect, radius, palette.dock_shadow, scale, 2);
    } else {
        draw_soft_shadow(painter, tile_rect, radius, palette.tile_shadow, scale, 2);
    }

    let bg = if active {
        palette.active_tile_bg
    } else {
        palette.tile_bg
    };
    let value_col = if active {
        palette.active_tile_value
    } else {
        palette.tile_value
    };
    let unit_col = if active {
        palette.active_tile_unit
    } else {
        palette.tile_unit
    };
    let label_col = if active {
        palette.active_label
    } else {
        palette.tile_label
    };

    painter.rect_filled(tile_rect, radius, bg);
    painter.rect_stroke(
        tile_rect,
        radius,
        Stroke::new(1.0, if active { bg } else { palette.tile_border }),
        StrokeKind::Inside,
    );

    let center = tile_rect.center();
    if let Some(unit) = display.unit {
        let val_size = if display.value.len() >= 5 { 12.5 } else { 14.5 } * val_scale;
        let gap = (min_side * 0.12).clamp(5.0, 12.0);
        painter.text(
            Pos2::new(center.x, center.y - gap * 0.85),
            Align2::CENTER_CENTER,
            &display.value,
            FontId::new(val_size, bold_family()),
            value_col,
        );
        painter.text(
            Pos2::new(center.x, center.y + gap * 1.45),
            Align2::CENTER_CENTER,
            unit,
            FontId::new((9.0 * val_scale).max(7.0), FontFamily::Proportional),
            unit_col,
        );
    } else {
        let val_size = match display.value.len() {
            0..=3 => 16.0,
            4 => 14.0,
            _ => 11.8,
        } * val_scale;
        painter.text(
            center,
            Align2::CENTER_CENTER,
            &display.value,
            FontId::new(val_size, bold_family()),
            value_col,
        );
    }

    let label_pos = Pos2::new(
        center.x,
        tile_rect.max.y + (LABEL_GAP + LABEL_HEIGHT * 0.45) * scale,
    );
    let label_size = (11.0 * scale).max(8.5);
    let label_font = if active {
        FontId::new(label_size, bold_family())
    } else {
        FontId::new(label_size, FontFamily::Proportional)
    };
    painter.text(
        label_pos,
        Align2::CENTER_CENTER,
        kind.label(),
        label_font,
        label_col,
    );
}

fn draw_soft_shadow(
    painter: &egui::Painter,
    rect: Rect,
    radius: CornerRadius,
    base_color: Color32,
    scale: f32,
    layers: u8,
) {
    let base_a = base_color.a() as f32;
    for i in (1..=layers).rev() {
        let t = i as f32;
        let expand = t * 2.4 * scale;
        let y_off = t * 1.9 * scale;
        let alpha = (base_a / (layers as f32 * 1.55)).round().clamp(1.0, 255.0) as u8;
        let col = Color32::from_rgba_unmultiplied(base_color.r(), base_color.g(), base_color.b(), alpha);
        let r = rect.expand(expand).translate(Vec2::new(0.0, y_off));
        painter.rect_filled(r, radius, col);
    }
}

fn draw_preview_banner(ui: &mut Ui, config: &AppConfig, snapshot: &StatsSnapshot) {
    let ui_palette = ThemeId::FrostedLight.palette();
    let dock_palette = config.theme.palette_with(config.custom_colors);
    let width = ui.available_width();
    let base_body = match config.view_mode {
        ViewMode::Floating => dock_pill_size(config),
        ViewMode::DeskDock => desk_card_size(config),
    };
    let max_body_w = (width - 36.0).max(160.0);
    let max_body_h = 128.0;
    let scale = (max_body_w / base_body.x)
        .min(max_body_h / base_body.y)
        .min(1.0);
    let body_sz = base_body * scale;
    let banner_h = match config.view_mode {
        ViewMode::Floating => (body_sz.y + 36.0).clamp(112.0, 168.0),
        ViewMode::DeskDock => 236.0,
    };

    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, banner_h), Sense::hover());
    let painter = ui.painter_at(rect);
    let radius = CornerRadius::same(16);

    // Subtle soft wallpaper-like split backdrop so translucent themes pop immediately.
    let (bg_a, bg_b, is_dark_bg) = match config.view_mode {
        ViewMode::Floating => (
            dock_palette.preview_bg_a,
            dock_palette.preview_bg_b,
            config.theme.is_dark_with(config.custom_colors),
        ),
        ViewMode::DeskDock => (
            Color32::from_rgb(38, 42, 58),
            Color32::from_rgb(86, 78, 128),
            true,
        ),
    };
    painter.rect_filled(rect, radius, bg_a);
    let accent_blob = Pos2::new(rect.right() - width * 0.14, rect.bottom() + 24.0);
    painter.circle_filled(accent_blob, width * 0.42, bg_b);
    painter.rect_stroke(
        rect,
        radius,
        Stroke::new(1.0, ui_palette.surface_border),
        StrokeKind::Inside,
    );

    let body_rect = match config.view_mode {
        ViewMode::Floating => Rect::from_center_size(rect.center() - Vec2::new(0.0, 1.0), body_sz),
        ViewMode::DeskDock => Rect::from_min_size(
            Pos2::new(rect.left() + 10.0, rect.bottom() - body_sz.y - 8.0),
            body_sz,
        ),
    };
    let pointer_pos = ui.input(|i| i.pointer.hover_pos()).filter(|p| rect.contains(*p));
    match config.view_mode {
        ViewMode::Floating => {
            draw_dock(
                ui,
                body_rect,
                &config.enabled_stats,
                snapshot,
                dock_palette,
                config.highlight_high_load,
                Vec2::new(config.tile_width, config.tile_height),
                pointer_pos,
                scale,
            );
        }
        ViewMode::DeskDock => {
            // Dark taskbar band behind the white-text Desk Dock preview.
            let tb_top = rect.bottom() - (body_sz.y + 14.0);
            painter.rect_filled(
                Rect::from_min_max(Pos2::new(rect.left(), tb_top), rect.max),
                CornerRadius {
                    nw: 0,
                    ne: 0,
                    sw: 16,
                    se: 16,
                },
                Color32::from_rgb(28, 28, 32),
            );
            draw_desk_dock(
                ui,
                body_rect,
                &config.enabled_stats,
                snapshot,
                config.highlight_high_load,
                pointer_pos,
                scale,
            );

            // Sample hover breakdown popup right above the Desk Dock strip so theme changes preview live.
            let sample_kind = StatKind::Cpu;
            let mut sample_display = snapshot.get(sample_kind);
            if sample_display.breakdown.is_empty() {
                sample_display.breakdown = vec![
                    crate::stats::BreakdownItem {
                        name: "chrome".into(),
                        value: "18.4%".into(),
                        fraction: 0.54,
                    },
                    crate::stats::BreakdownItem {
                        name: "Code".into(),
                        value: "7.2%".into(),
                        fraction: 0.21,
                    },
                    crate::stats::BreakdownItem {
                        name: "Discord".into(),
                        value: "3.1%".into(),
                        fraction: 0.09,
                    },
                    crate::stats::BreakdownItem {
                        name: "Other".into(),
                        value: "5.3%".into(),
                        fraction: 0.16,
                    },
                ];
            }
            let hover_pal = config.hover_theme.palette_with(config.hover_custom_colors);
            let card_sz = hover_card_body_size(sample_kind);
            let card_rect = Rect::from_min_size(
                Pos2::new(
                    body_rect.left() + 4.0,
                    (tb_top - card_sz.y - 6.0).max(rect.top() + 20.0),
                ),
                Vec2::new(card_sz.x, card_sz.y.min(tb_top - rect.top() - 24.0).max(80.0)),
            );
            draw_hover_card(
                ui,
                card_rect,
                sample_kind,
                &sample_display,
                hover_pal,
                config.highlight_high_load,
            );
        }
    }

    painter.text(
        Pos2::new(rect.left() + 12.0, rect.top() + 11.0),
        Align2::LEFT_CENTER,
        match config.view_mode {
            ViewMode::Floating => "LIVE PREVIEW  •  FLOATING",
            ViewMode::DeskDock => "LIVE PREVIEW  •  TASKBAR DESK DOCK",
        },
        FontId::new(9.5, bold_family()),
        if is_dark_bg {
            Color32::from_rgba_unmultiplied(255, 255, 255, 145)
        } else {
            Color32::from_rgba_unmultiplied(30, 34, 55, 120)
        },
    );
}

/// Returns `(commit_save, live_repaint_only)`.
fn custom_theme_card(
    ui: &mut Ui,
    selected_theme: &mut ThemeId,
    colors: &mut CustomColors,
    palette: ThemePalette,
) -> (bool, bool) {
    let selected = *selected_theme == ThemeId::Custom;
    let mut commit = false;
    let mut live = false;
    let dragging = ui.input(|i| i.pointer.primary_down());

    Frame::NONE
        .fill(palette.surface_bg)
        .stroke(if selected {
            Stroke::new(2.0, palette.accent)
        } else {
            Stroke::new(1.0, palette.surface_border)
        })
        .corner_radius(CornerRadius::same(12))
        .inner_margin(Margin::symmetric(12, 10))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                let custom_pal = colors.to_palette();
                let (swatch_r, swatch_resp) =
                    ui.allocate_exact_size(Vec2::new(44.0, 20.0), Sense::click());
                if swatch_resp.hovered() {
                    ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                }
                let p = ui.painter();
                p.rect_filled(swatch_r, CornerRadius::same(6), custom_pal.dock_bg);
                p.rect_stroke(
                    swatch_r,
                    CornerRadius::same(6),
                    Stroke::new(1.0, palette.surface_border),
                    StrokeKind::Inside,
                );
                for (idx, col) in [custom_pal.tile_bg, custom_pal.active_tile_bg]
                    .into_iter()
                    .enumerate()
                {
                    let tr = Rect::from_min_size(
                        Pos2::new(swatch_r.min.x + 8.0 + idx as f32 * 16.0, swatch_r.min.y + 4.0),
                        Vec2::splat(12.0),
                    );
                    p.rect_filled(tr, CornerRadius::same(3), col);
                }

                let label_resp = ui.add(
                    egui::Label::new(
                        RichText::new("Custom colors")
                            .font(FontId::new(12.2, bold_family()))
                            .color(palette.text_primary),
                    )
                    .sense(Sense::click()),
                );
                if swatch_resp.clicked() || label_resp.clicked() {
                    *selected_theme = ThemeId::Custom;
                    commit = true;
                }

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let btn_label = if selected { "Reset" } else { "Copy preset" };
                    let btn = egui::Button::new(
                        RichText::new(btn_label)
                            .font(FontId::proportional(11.0))
                            .color(palette.text_primary),
                    )
                    .fill(Color32::TRANSPARENT)
                    .stroke(Stroke::new(1.0, palette.surface_border))
                    .corner_radius(CornerRadius::same(7))
                    .min_size(Vec2::new(0.0, 22.0));
                    if ui.add(btn).clicked() {
                        *colors = if selected {
                            CustomColors::default()
                        } else {
                            CustomColors::from_palette(palette)
                        };
                        *selected_theme = ThemeId::Custom;
                        commit = true;
                    }
                });
            });

            ui.add_space(8.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 14.0;
                let c = colors;

                let mut bar = Color32::from_rgba_unmultiplied(
                    c.bar_bg[0],
                    c.bar_bg[1],
                    c.bar_bg[2],
                    c.bar_bg[3],
                );
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 5.0;
                    ui.label(
                        RichText::new("Bar")
                            .font(FontId::proportional(11.5))
                            .color(palette.text_muted),
                    );
                    if color_edit_button_srgba(ui, &mut bar, Alpha::BlendOrAdditive).changed() {
                        c.bar_bg = [bar.r(), bar.g(), bar.b(), bar.a()];
                        *selected_theme = ThemeId::Custom;
                        live = true;
                        commit = !dragging;
                    }
                });

                let mut tile = Color32::from_rgba_unmultiplied(
                    c.tile_bg[0],
                    c.tile_bg[1],
                    c.tile_bg[2],
                    c.tile_bg[3],
                );
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 5.0;
                    ui.label(
                        RichText::new("Tile")
                            .font(FontId::proportional(11.5))
                            .color(palette.text_muted),
                    );
                    if color_edit_button_srgba(ui, &mut tile, Alpha::BlendOrAdditive).changed() {
                        c.tile_bg = [tile.r(), tile.g(), tile.b(), tile.a()];
                        *selected_theme = ThemeId::Custom;
                        live = true;
                        commit = !dragging;
                    }
                });

                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 5.0;
                    ui.label(
                        RichText::new("Text")
                            .font(FontId::proportional(11.5))
                            .color(palette.text_muted),
                    );
                    if color_edit_button_srgb(ui, &mut c.text).changed() {
                        *selected_theme = ThemeId::Custom;
                        live = true;
                        commit = !dragging;
                    }
                });

                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 5.0;
                    ui.label(
                        RichText::new("Accent")
                            .font(FontId::proportional(11.5))
                            .color(palette.text_muted),
                    );
                    if color_edit_button_srgb(ui, &mut c.accent).changed() {
                        *selected_theme = ThemeId::Custom;
                        live = true;
                        commit = !dragging;
                    }
                });
            });
        });

    (commit, live)
}

fn section_heading(ui: &mut Ui, text: &str, palette: ThemePalette) {
    ui.label(
        RichText::new(text)
            .font(FontId::new(13.5, bold_family()))
            .color(palette.text_primary),
    );
}

fn theme_swatch_card(
    ui: &mut Ui,
    theme_id: ThemeId,
    selected: bool,
    width: f32,
    active_palette: ThemePalette,
) -> bool {
    let pal = theme_id.palette();
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, 64.0), Sense::click());
    if resp.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    let painter = ui.painter();
    let radius = CornerRadius::same(12);
    painter.rect_filled(rect, radius, active_palette.surface_bg);

    let border = if selected {
        Stroke::new(2.0, active_palette.accent)
    } else if resp.hovered() {
        Stroke::new(1.5, active_palette.text_muted)
    } else {
        Stroke::new(1.0, active_palette.surface_border)
    };
    painter.rect_stroke(rect, radius, border, StrokeKind::Inside);

    // Mini dock swatch.
    let swatch = Rect::from_min_size(
        Pos2::new(rect.min.x + 10.0, rect.min.y + 10.0),
        Vec2::new(rect.width() - 20.0, 26.0),
    );
    painter.rect_filled(swatch, CornerRadius::same(8), pal.preview_bg_a);
    painter.rect_filled(
        Rect::from_min_size(
            Pos2::new(swatch.center().x, swatch.min.y),
            Vec2::new(swatch.width() * 0.5, swatch.height()),
        ),
        CornerRadius::same(8),
        pal.preview_bg_b,
    );
    let mini_pill = Rect::from_center_size(swatch.center(), Vec2::new(66.0, 18.0));
    painter.rect_filled(mini_pill, CornerRadius::same(6), pal.dock_bg);
    for idx in 0..3 {
        let tx = mini_pill.min.x + 9.0 + idx as f32 * 18.0;
        let t_rect = Rect::from_min_size(Pos2::new(tx, mini_pill.min.y + 3.0), Vec2::splat(12.0));
        let fill = if idx == 2 {
            pal.active_tile_bg
        } else {
            pal.tile_bg
        };
        painter.rect_filled(t_rect, CornerRadius::same(3), fill);
    }

    painter.text(
        Pos2::new(rect.center().x, rect.bottom() - 13.0),
        Align2::CENTER_CENTER,
        theme_id.name(),
        FontId::new(
            11.5,
            if selected {
                bold_family()
            } else {
                FontFamily::Proportional
            },
        ),
        active_palette.text_primary,
    );

    resp.clicked()
}

fn stat_toggle_card(
    ui: &mut Ui,
    kind: StatKind,
    display: &StatDisplay,
    enabled: bool,
    width: f32,
    palette: ThemePalette,
) -> bool {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, 46.0), Sense::click());
    if resp.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    let painter = ui.painter();
    let radius = CornerRadius::same(11);
    painter.rect_filled(rect, radius, palette.surface_bg);

    let border = if enabled {
        Stroke::new(1.5, palette.accent)
    } else if resp.hovered() {
        Stroke::new(1.0, palette.text_muted)
    } else {
        Stroke::new(1.0, palette.surface_border)
    };
    painter.rect_stroke(rect, radius, border, StrokeKind::Inside);

    // Minimal square checkbox indicator.
    let cb = Rect::from_center_size(Pos2::new(rect.min.x + 18.0, rect.center().y), Vec2::splat(16.0));
    let cb_r = CornerRadius::same(5);
    if enabled {
        painter.rect_filled(cb, cb_r, palette.accent);
        let c = cb.center();
        painter.line_segment(
            [Pos2::new(c.x - 4.0, c.y + 0.5), Pos2::new(c.x - 1.2, c.y + 3.2)],
            Stroke::new(1.8, palette.accent_text),
        );
        painter.line_segment(
            [Pos2::new(c.x - 1.2, c.y + 3.2), Pos2::new(c.x + 4.2, c.y - 3.0)],
            Stroke::new(1.8, palette.accent_text),
        );
    } else {
        painter.rect_stroke(cb, cb_r, Stroke::new(1.2, palette.text_muted), StrokeKind::Inside);
    }

    painter.text(
        Pos2::new(rect.min.x + 34.0, rect.center().y - 7.0),
        Align2::LEFT_CENTER,
        kind.title(),
        FontId::new(12.2, bold_family()),
        palette.text_primary,
    );
    painter.text(
        Pos2::new(rect.min.x + 34.0, rect.center().y + 8.5),
        Align2::LEFT_CENTER,
        &display.detail,
        FontId::proportional(10.3),
        palette.text_muted,
    );

    let live = match display.unit {
        Some(u) => format!("{} {u}", display.value),
        None => display.value.clone(),
    };
    painter.text(
        Pos2::new(rect.max.x - 12.0, rect.center().y),
        Align2::RIGHT_CENTER,
        live,
        FontId::new(12.5, bold_family()),
        if enabled {
            palette.text_primary
        } else {
            palette.text_muted
        },
    );

    resp.clicked()
}

fn option_pill_toggle(ui: &mut Ui, label: &str, active: bool, palette: ThemePalette) -> bool {
    let btn = egui::Button::new(
        RichText::new(label)
            .font(FontId::new(
                11.8,
                if active {
                    bold_family()
                } else {
                    FontFamily::Proportional
                },
            ))
            .color(if active {
                palette.accent_text
            } else {
                palette.text_primary
            }),
    )
    .fill(if active {
        palette.accent
    } else {
        Color32::TRANSPARENT
    })
    .stroke(Stroke::new(
        1.0,
        if active {
            palette.accent
        } else {
            palette.surface_border
        },
    ))
    .corner_radius(CornerRadius::same(8))
    .min_size(Vec2::new(0.0, 26.0));
    ui.add(btn).clicked()
}

fn apply_egui_theme(ctx: &egui::Context) {
    let mut visuals = egui::Visuals::light();
    let pal = ThemeId::FrostedLight.palette();
    visuals.window_fill = pal.surface_bg;
    visuals.panel_fill = pal.window_bg;
    visuals.widgets.noninteractive.fg_stroke.color = pal.text_primary;
    ctx.set_visuals(visuals);
    ctx.send_viewport_cmd_to(ViewportId::ROOT, ViewportCommand::SetTheme(SystemTheme::Light));
}

fn desk_dock_pos(ctx: &egui::Context, total_size: Vec2) -> [f32; 2] {
    if let Some([left, _, _, work_bottom]) = logical_work_area(ctx) {
        let screen_h = ctx
            .input(|i| i.viewport().monitor_size)
            .map(|m| m.y)
            .unwrap_or(work_bottom + 48.0);
        let taskbar_h = (screen_h - work_bottom).max(total_size.y + 4.0);
        let x = left + 8.0;
        let y = (work_bottom + (taskbar_h - total_size.y) * 0.5).max(8.0);
        return [x.round(), y.round()];
    }
    [8.0, 756.0]
}

fn default_dock_pos(ctx: &egui::Context, dock_size: Vec2) -> [f32; 2] {
    let area = ctx
        .input(|i| i.viewport().monitor_size)
        .map(|m| [m.x, m.y])
        .or_else(|| logical_work_area(ctx).map(|[l, t, r, b]| [r - l, b - t]));
    if let Some([screen_w, screen_h]) = area {
        let x = (screen_w - dock_size.x - 18.0).max(16.0);
        // On compact screens, place at bottom-right so it doesn't cover the Settings header.
        let y = if screen_w < 1000.0 {
            (screen_h - dock_size.y - 14.0).max(14.0)
        } else {
            16.0
        };
        return [x.round(), y.round()];
    }
    [400.0, 16.0]
}

#[cfg(target_os = "windows")]
fn logical_work_area(ctx: &egui::Context) -> Option<[f32; 4]> {
    #[repr(C)]
    struct RectW {
        left: i32,
        top: i32,
        right: i32,
        bottom: i32,
    }
    #[link(name = "user32")]
    unsafe extern "system" {
        fn SystemParametersInfoW(
            ui_action: u32,
            ui_param: u32,
            pv_param: *mut RectW,
            f_win_ini: u32,
        ) -> i32;
    }
    const SPI_GETWORKAREA: u32 = 0x0030;
    let mut rc = RectW {
        left: 0,
        top: 0,
        right: 0,
        bottom: 0,
    };
    // SAFETY: rc is a valid stack RECT matching SPI_GETWORKAREA.
    let ok = unsafe { SystemParametersInfoW(SPI_GETWORKAREA, 0, &mut rc, 0) };
    if ok == 0 || rc.right <= rc.left || rc.bottom <= rc.top {
        return None;
    }
    let ppp = ctx.pixels_per_point().max(1.0);
    Some([
        rc.left as f32 / ppp,
        rc.top as f32 / ppp,
        rc.right as f32 / ppp,
        rc.bottom as f32 / ppp,
    ])
}

#[cfg(not(target_os = "windows"))]
fn logical_work_area(_ctx: &egui::Context) -> Option<[f32; 4]> {
    None
}

/// Removes Windows 11's automatic border and rectangular DWM shadow on our transparent dock.
#[cfg(target_os = "windows")]
fn strip_windows_undecorated_chrome(title: &str) -> bool {
    use std::ffi::c_void;

    #[link(name = "user32")]
    unsafe extern "system" {
        fn EnumWindows(
            cb: unsafe extern "system" fn(*mut c_void, isize) -> i32,
            lparam: isize,
        ) -> i32;
        fn GetWindowThreadProcessId(hwnd: *mut c_void, lpdw_process_id: *mut u32) -> u32;
        fn GetWindowTextW(hwnd: *mut c_void, lp_string: *mut u16, n_max_count: i32) -> i32;
        fn GetWindowLongW(hwnd: *mut c_void, n_index: i32) -> i32;
        fn SetWindowLongW(hwnd: *mut c_void, n_index: i32, dw_new_long: i32) -> i32;
        fn SetWindowPos(
            hwnd: *mut c_void,
            hwnd_insert_after: *mut c_void,
            x: i32,
            y: i32,
            cx: i32,
            cy: i32,
            u_flags: u32,
        ) -> i32;
        fn GetClientRect(hwnd: *mut c_void, lp_rect: *mut RectC) -> i32;
        fn SetWindowRgn(hwnd: *mut c_void, h_rgn: *mut c_void, b_redraw: i32) -> i32;
    }
    #[link(name = "gdi32")]
    unsafe extern "system" {
        fn CreateRectRgn(x1: i32, y1: i32, x2: i32, y2: i32) -> *mut c_void;
    }
    #[repr(C)]
    struct RectC {
        left: i32,
        top: i32,
        right: i32,
        bottom: i32,
    }
    #[link(name = "dwmapi")]
    unsafe extern "system" {
        fn DwmSetWindowAttribute(
            hwnd: *mut c_void,
            dw_attribute: u32,
            pv_attribute: *const c_void,
            cb_attribute: u32,
        ) -> i32;
    }
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetCurrentProcessId() -> u32;
    }

    struct Ctx {
        pid: u32,
        target: Vec<u16>,
        found: bool,
    }

    unsafe extern "system" fn visit(hwnd: *mut c_void, lparam: isize) -> i32 {
        // SAFETY: lparam points to a live stack Ctx for the duration of EnumWindows.
        let ctx = unsafe { &mut *(lparam as *mut Ctx) };
        let mut wpid = 0u32;
        // SAFETY: hwnd is enumerated by EnumWindows and wpid is valid.
        unsafe { GetWindowThreadProcessId(hwnd, &mut wpid) };
        if wpid != ctx.pid {
            return 1;
        }
        let mut buf = [0u16; 128];
        // SAFETY: buf is valid UTF-16 storage of length 128.
        let len = unsafe { GetWindowTextW(hwnd, buf.as_mut_ptr(), buf.len() as i32) };
        if len > 0 && &buf[..len as usize] == ctx.target.as_slice() {
            const GWL_STYLE: i32 = -16;
            const GWL_EXSTYLE: i32 = -20;
            const WS_POPUP: i32 = 0x8000_0000_u32 as i32;
            const STRIP_STYLES: i32 = 0x00CF_0000; // WS_CAPTION | WS_THICKFRAME | WS_MINIMIZEBOX | WS_MAXIMIZEBOX | WS_SYSMENU
            const WS_EX_TOOLWINDOW: i32 = 0x0000_0080;
            const WS_EX_APPWINDOW: i32 = 0x0004_0000;
            const WS_EX_NOACTIVATE: i32 = 0x0800_0000;
            const WS_EX_TOPMOST: i32 = 0x0000_0008;
            const HWND_TOPMOST: isize = -1;
            const SWP_NOSIZE: u32 = 0x0001;
            const SWP_NOMOVE: u32 = 0x0002;
            const SWP_NOACTIVATE: u32 = 0x0010;
            const SWP_FRAMECHANGED: u32 = 0x0020;

            const DWMWA_NCRENDERING_POLICY: u32 = 2;
            const DWMNCRP_DISABLED: u32 = 1;
            const DWMWA_WINDOW_CORNER_PREFERENCE: u32 = 33;
            const DWMWCP_DONOTROUND: u32 = 1;
            const DWMWA_BORDER_COLOR: u32 = 34;
            const DWMWA_COLOR_NONE: u32 = 0xFFFF_FFFE;
            // SAFETY: pure WS_POPUP + TOOLWINDOW + NOACTIVATE keeps the overlay above the taskbar
            // without appearing in Alt+Tab or hiding when Settings is minimized.
            unsafe {
                let style = GetWindowLongW(hwnd, GWL_STYLE);
                let clean_style = (style & !STRIP_STYLES) | WS_POPUP;
                SetWindowLongW(hwnd, GWL_STYLE, clean_style);

                let ex_style = GetWindowLongW(hwnd, GWL_EXSTYLE);
                let clean_ex = (ex_style & !WS_EX_APPWINDOW)
                    | WS_EX_TOOLWINDOW
                    | WS_EX_NOACTIVATE
                    | WS_EX_TOPMOST;
                SetWindowLongW(hwnd, GWL_EXSTYLE, clean_ex);

                SetWindowPos(
                    hwnd,
                    HWND_TOPMOST as *mut c_void,
                    0,
                    0,
                    0,
                    0,
                    SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_FRAMECHANGED,
                );
                DwmSetWindowAttribute(
                    hwnd,
                    DWMWA_NCRENDERING_POLICY,
                    &DWMNCRP_DISABLED as *const u32 as *const c_void,
                    4,
                );
                DwmSetWindowAttribute(
                    hwnd,
                    DWMWA_WINDOW_CORNER_PREFERENCE,
                    &DWMWCP_DONOTROUND as *const u32 as *const c_void,
                    4,
                );
                DwmSetWindowAttribute(
                    hwnd,
                    DWMWA_BORDER_COLOR,
                    &DWMWA_COLOR_NONE as *const u32 as *const c_void,
                    4,
                );
                // Clip row 0 where Windows 11/GL leaves a 1px light top hairline on transparent popups.
                let mut cr = RectC {
                    left: 0,
                    top: 0,
                    right: 0,
                    bottom: 0,
                };
                if GetClientRect(hwnd, &mut cr) != 0 && cr.right > 0 && cr.bottom > 1 {
                    let rgn = CreateRectRgn(0, 1, cr.right, cr.bottom);
                    if !rgn.is_null() {
                        SetWindowRgn(hwnd, rgn, 1);
                    }
                }
            }
            ctx.found = true;
            return 0;
        }
        1
    }

    let target: Vec<u16> = title.encode_utf16().collect();
    // SAFETY: GetCurrentProcessId is always safe; EnumWindows is synchronous so &mut ctx outlives it.
    let pid = unsafe { GetCurrentProcessId() };
    let mut ctx = Ctx {
        pid,
        target,
        found: false,
    };
    unsafe {
        EnumWindows(visit, &mut ctx as *mut Ctx as isize);
    }
    ctx.found
}

#[cfg(not(target_os = "windows"))]
fn strip_windows_undecorated_chrome(_title: &str) -> bool {
    true
}

/// Lightweight background watcher that instantly keeps the overlay above the taskbar
/// whenever switching apps, clicking the taskbar, or using Win+D.
#[cfg(target_os = "windows")]
fn spawn_topmost_guard(title: &'static str, keep_top: Arc<AtomicBool>, stop: Arc<AtomicBool>) {
    std::thread::spawn(move || {
        while !stop.load(Ordering::Relaxed) {
            if keep_top.load(Ordering::Relaxed) {
                ensure_above_taskbar(title);
                ensure_popup_no_chrome(POPUP_TITLE);
            }
            std::thread::sleep(Duration::from_millis(50));
        }
    });
}

#[cfg(not(target_os = "windows"))]
fn spawn_topmost_guard(_title: &'static str, _keep_top: Arc<AtomicBool>, _stop: Arc<AtomicBool>) {}

#[cfg(target_os = "windows")]
fn ensure_popup_no_chrome(title: &str) {
    use std::ffi::c_void;

    #[link(name = "user32")]
    unsafe extern "system" {
        fn EnumWindows(
            cb: unsafe extern "system" fn(*mut c_void, isize) -> i32,
            lparam: isize,
        ) -> i32;
        fn GetWindowThreadProcessId(hwnd: *mut c_void, lpdw_process_id: *mut u32) -> u32;
        fn GetWindowTextW(hwnd: *mut c_void, lp_string: *mut u16, n_max_count: i32) -> i32;
        fn GetWindowLongW(hwnd: *mut c_void, n_index: i32) -> i32;
    }
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetCurrentProcessId() -> u32;
    }

    struct Ctx {
        pid: u32,
        target: Vec<u16>,
        hwnd: *mut c_void,
    }

    unsafe extern "system" fn visit(hwnd: *mut c_void, lparam: isize) -> i32 {
        let ctx = unsafe { &mut *(lparam as *mut Ctx) };
        let mut wpid = 0u32;
        unsafe { GetWindowThreadProcessId(hwnd, &mut wpid) };
        if wpid != ctx.pid {
            return 1;
        }
        let mut buf = [0u16; 128];
        let len = unsafe { GetWindowTextW(hwnd, buf.as_mut_ptr(), buf.len() as i32) };
        if len > 0 && &buf[..len as usize] == ctx.target.as_slice() {
            ctx.hwnd = hwnd;
            return 0;
        }
        1
    }

    let target: Vec<u16> = title.encode_utf16().collect();
    let pid = unsafe { GetCurrentProcessId() };
    let mut ctx = Ctx {
        pid,
        target,
        hwnd: std::ptr::null_mut(),
    };
    unsafe {
        EnumWindows(visit, &mut ctx as *mut Ctx as isize);
    }
    if ctx.hwnd.is_null() {
        return;
    }
    const GWL_STYLE: i32 = -16;
    const WS_CAPTION_MASK: i32 = 0x00CF_0000;
    let has_caption = unsafe { (GetWindowLongW(ctx.hwnd, GWL_STYLE) & WS_CAPTION_MASK) != 0 };
    if has_caption {
        strip_windows_undecorated_chrome(title);
    }
}

/// Only calls SetWindowPos(HWND_TOPMOST) when the overlay is actually hidden, minimized,
/// or behind the Windows taskbar (`Shell_TrayWnd`), preventing flicker and wasted CPU.
#[cfg(target_os = "windows")]
fn ensure_above_taskbar(title: &str) {
    use std::ffi::c_void;

    #[link(name = "user32")]
    unsafe extern "system" {
        fn EnumWindows(
            cb: unsafe extern "system" fn(*mut c_void, isize) -> i32,
            lparam: isize,
        ) -> i32;
        fn GetWindowThreadProcessId(hwnd: *mut c_void, lpdw_process_id: *mut u32) -> u32;
        fn GetWindowTextW(hwnd: *mut c_void, lp_string: *mut u16, n_max_count: i32) -> i32;
        fn GetWindowLongW(hwnd: *mut c_void, n_index: i32) -> i32;
        fn FindWindowW(lp_class_name: *const u16, lp_window_name: *const u16) -> *mut c_void;
        fn GetWindow(hwnd: *mut c_void, u_cmd: u32) -> *mut c_void;
        fn ShowWindow(hwnd: *mut c_void, n_cmd_show: i32) -> i32;
        fn SetWindowPos(
            hwnd: *mut c_void,
            hwnd_insert_after: *mut c_void,
            x: i32,
            y: i32,
            cx: i32,
            cy: i32,
            u_flags: u32,
        ) -> i32;
        fn IsIconic(hwnd: *mut c_void) -> i32;
        fn IsWindowVisible(hwnd: *mut c_void) -> i32;
    }
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetCurrentProcessId() -> u32;
    }

    struct Ctx {
        pid: u32,
        target: Vec<u16>,
        hwnd: *mut c_void,
    }

    unsafe extern "system" fn visit(hwnd: *mut c_void, lparam: isize) -> i32 {
        // SAFETY: lparam points to a live stack Ctx for the duration of EnumWindows.
        let ctx = unsafe { &mut *(lparam as *mut Ctx) };
        let mut wpid = 0u32;
        unsafe { GetWindowThreadProcessId(hwnd, &mut wpid) };
        if wpid != ctx.pid {
            return 1;
        }
        let mut buf = [0u16; 128];
        let len = unsafe { GetWindowTextW(hwnd, buf.as_mut_ptr(), buf.len() as i32) };
        if len > 0 && &buf[..len as usize] == ctx.target.as_slice() {
            ctx.hwnd = hwnd;
            return 0;
        }
        1
    }

    let target: Vec<u16> = title.encode_utf16().collect();
    let pid = unsafe { GetCurrentProcessId() };
    let mut ctx = Ctx {
        pid,
        target,
        hwnd: std::ptr::null_mut(),
    };
    unsafe {
        EnumWindows(visit, &mut ctx as *mut Ctx as isize);
    }
    if ctx.hwnd.is_null() {
        return;
    }

    const GWL_STYLE: i32 = -16;
    const WS_CAPTION_MASK: i32 = 0x00CF_0000; // WS_CAPTION | WS_THICKFRAME | WS_MINIMIZEBOX | WS_MAXIMIZEBOX | WS_SYSMENU
    const GW_HWNDPREV: u32 = 3;
    const SW_SHOWNOACTIVATE: i32 = 4;
    const HWND_TOPMOST: isize = -1;
    const SWP_NOSIZE: u32 = 0x0001;
    const SWP_NOMOVE: u32 = 0x0002;
    const SWP_NOACTIVATE: u32 = 0x0010;
    const SWP_SHOWWINDOW: u32 = 0x0040;

        let has_caption =
            unsafe { (GetWindowLongW(ctx.hwnd, GWL_STYLE) & WS_CAPTION_MASK) != 0 };
        if has_caption {
            strip_windows_undecorated_chrome(title);
        }

    unsafe {
        let mut needs_raise = IsIconic(ctx.hwnd) != 0 || IsWindowVisible(ctx.hwnd) == 0;
        if !needs_raise {
            let class: Vec<u16> = "Shell_TrayWnd\0".encode_utf16().collect();
            let taskbar = FindWindowW(class.as_ptr(), std::ptr::null());
            if !taskbar.is_null() {
                // Walk upward from Shell_TrayWnd; if our overlay isn't above it, raise immediately.
                let mut cur = GetWindow(taskbar, GW_HWNDPREV);
                let mut found_above = false;
                while !cur.is_null() {
                    if cur == ctx.hwnd {
                        found_above = true;
                        break;
                    }
                    cur = GetWindow(cur, GW_HWNDPREV);
                }
                needs_raise = !found_above;
            }
        }

        if needs_raise {
            if IsIconic(ctx.hwnd) != 0 {
                ShowWindow(ctx.hwnd, SW_SHOWNOACTIVATE);
            }
            SetWindowPos(
                ctx.hwnd,
                HWND_TOPMOST as *mut c_void,
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW,
            );
        }
    }
}

fn install_fonts(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();

    #[cfg(target_os = "windows")]
    {
        let regular_path = r"C:\Windows\Fonts\segoeui.ttf";
        let bold_path = r"C:\Windows\Fonts\segoeuib.ttf";
        if let Ok(bytes) = std::fs::read(regular_path) {
            fonts
                .font_data
                .insert("segoe-ui".into(), Arc::new(FontData::from_owned(bytes)));
            fonts
                .families
                .entry(FontFamily::Proportional)
                .or_default()
                .insert(0, "segoe-ui".into());
        }
        if let Ok(bytes) = std::fs::read(bold_path) {
            fonts
                .font_data
                .insert("segoe-ui-bold".into(), Arc::new(FontData::from_owned(bytes)));
            fonts
                .families
                .entry(bold_family())
                .or_default()
                .insert(0, "segoe-ui-bold".into());
            return apply_fonts_with_fallback(ctx, fonts);
        }
    }

    // Fallback when Segoe UI Bold isn't present.
    let prop_fallback = fonts
        .families
        .get(&FontFamily::Proportional)
        .cloned()
        .unwrap_or_default();
    fonts.families.insert(bold_family(), prop_fallback);
    apply_fonts_with_fallback(ctx, fonts);
}

fn apply_fonts_with_fallback(ctx: &egui::Context, mut fonts: FontDefinitions) {
    let fallback: Vec<String> = fonts
        .families
        .get(&FontFamily::Proportional)
        .cloned()
        .unwrap_or_default();
    let bold_entry = fonts.families.entry(bold_family()).or_default();
    for name in fallback {
        if !bold_entry.contains(&name) {
            bold_entry.push(name);
        }
    }
    ctx.set_fonts(fonts);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dock_size_expands_with_divider_when_both_groups_present() {
        let only_core = AppConfig {
            enabled_stats: vec![StatKind::Cpu, StatKind::Memory],
            ..AppConfig::default()
        };
        let split = AppConfig {
            enabled_stats: vec![StatKind::Cpu, StatKind::Disk],
            ..AppConfig::default()
        };
        assert!(dock_pill_size(&split).x > dock_pill_size(&only_core).x);
        assert!(active_window_size(&split).x > dock_pill_size(&split).x);
        assert!(active_window_size(&split).y > dock_pill_size(&split).y);
    }

    #[test]
    fn dock_size_tracks_custom_tile_width_and_height() {
        let base = AppConfig::default();
        let bigger = AppConfig {
            tile_width: 80.0,
            tile_height: 76.0,
            ..AppConfig::default()
        };
        assert!(dock_pill_size(&bigger).x > dock_pill_size(&base).x);
        assert!(dock_pill_size(&bigger).y > dock_pill_size(&base).y);
    }

    #[test]
    fn desk_dock_size_grows_with_stats_and_tile_dimensions() {
        let small = AppConfig {
            view_mode: ViewMode::DeskDock,
            enabled_stats: vec![StatKind::Cpu, StatKind::Memory],
            ..AppConfig::default()
        };
        let more = AppConfig {
            view_mode: ViewMode::DeskDock,
            enabled_stats: vec![
                StatKind::Cpu,
                StatKind::Memory,
                StatKind::NetDown,
                StatKind::Disk,
            ],
            tile_height: 70.0,
            ..AppConfig::default()
        };
        assert!(desk_card_size(&more).x > desk_card_size(&small).x);
        assert!(desk_card_size(&more).y > desk_card_size(&small).y);
        assert_eq!(active_window_size(&more), desk_card_size(&more));
    }
}
