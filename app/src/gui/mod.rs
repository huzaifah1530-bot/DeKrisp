pub mod icons;
pub mod pages;
pub mod theme;
pub mod widgets;

use eframe::egui::{self, Align2, CornerRadius, CursorIcon, Frame, Margin, Rect, Sense, Stroke, Ui, Vec2, pos2, vec2};

use dekrisp::{
    controller::{Controller, Desired},
    settings::Settings,
};

use crate::tray;

use icons::Icons;
use theme::*;
use widgets::Visualiser;

#[derive(Clone, Copy, PartialEq)]
pub enum Page {
    Home,
    Settings,
    About,
}

pub struct App {
    pub ctrl: Controller,
    pub settings: Settings,
    pub connected: bool,
    pub page: Page,
    pub icons: Icons,
    pub viz: Visualiser,
    pub advanced_open: bool,
    pub startup_open: bool,
    quit_sent: bool,
    /// Started by Windows with "Start minimised": hide to the tray a few frames in (eframe shows the window after frame 1).
    start_hidden: bool,
    frames: u32,
    last_time: f64,
    dirty_at: Option<f64>,
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>) -> App {
        egui_extras::install_image_loaders(&cc.egui_ctx);
        install_fonts(&cc.egui_ctx);
        apply_style(&cc.egui_ctx);
        let settings = Settings::load();
        let settings_start_hidden = settings.start_with_windows && settings.start_minimised;
        // "Start connected": when Windows started us, begin connected (the engine thread waits until it is ready).
        let start_connected = std::env::args().any(|a| a == "--autostart") && settings.start_with_windows && settings.start_connected;
        // Keep the startup entry pointing at this exe (it may have moved since it was registered).
        if settings.start_with_windows {
            let _ = dekrisp::autostart::set_enabled(true);
        }
        let ctx = cc.egui_ctx.clone();
        let ctrl = Controller::spawn(Desired { settings: settings.clone(), connected: start_connected }, move || ctx.request_repaint());
        tray::spawn(cc.egui_ctx.clone());
        App {
            ctrl,
            settings,
            connected: start_connected,
            // `--page settings|about` opens that page first (used for screenshots).
            page: match std::env::args().skip_while(|a| a != "--page").nth(1).as_deref() {
                Some("settings") => Page::Settings,
                Some("about") => Page::About,
                _ => Page::Home,
            },
            icons: Icons::load(),
            viz: Visualiser::new(),
            advanced_open: std::env::args().any(|a| a == "--advanced"),
            startup_open: std::env::args().any(|a| a == "--startup-open"),
            quit_sent: false,
            start_hidden: std::env::args().any(|a| a == "--autostart") && settings_start_hidden,
            frames: 0,
            last_time: 0.0,
            dirty_at: None,
        }
    }

    /// Call after changing `settings` or `connected`: tells the engine and schedules a save.
    pub fn changed(&mut self, now: f64) {
        self.ctrl.apply(Desired { settings: self.settings.clone(), connected: self.connected });
        self.dirty_at = Some(now);
    }

    fn sidebar(&mut self, ui: &mut Ui, collapsed: bool, now: f64) {
        let rect = ui.max_rect();
        // Header row: logo on the left, collapse button on the right (centred at y = 28).
        let cy = rect.top() + 28.0;
        let btn = if collapsed {
            Rect::from_center_size(pos2(rect.center().x, cy), Vec2::splat(28.0))
        } else {
            Rect::from_center_size(pos2(rect.left() + 132.5, cy), Vec2::splat(28.0))
        };
        if !collapsed {
            let logo = Rect::from_center_size(pos2(rect.left() + 26.0, cy), Vec2::splat(22.0));
            self.icons.paint(ui, icons::MICROPHONE, logo, BLURPLE);
            ui.painter().text(pos2(logo.right() + 8.0, cy), Align2::LEFT_CENTER, "DeKrisp", semibold(15.0), TEXT);
        }
        let resp = ui.interact(btn, ui.id().with("collapse"), Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
        if resp.hovered() {
            ui.painter().rect_filled(btn, CornerRadius::same(NAV_RADIUS), NAV_HOVER);
        }
        let icon = if collapsed { icons::PANEL_CLOSED } else { icons::PANEL_OPEN };
        self.icons.paint(ui, icon, Rect::from_center_size(btn.center(), Vec2::splat(15.0)), TEXT);
        if resp.clicked() {
            self.settings.sidebar_collapsed = !collapsed;
            self.dirty_at = Some(now);
        }

        // Nav items: 40 px high, 4 px apart, 8 px in from the sidebar edges; the first starts 52 px down.
        let top = rect.top() + 52.0;
        for (i, (page, icon, label)) in
            [(Page::Home, icons::HOME, "Home"), (Page::Settings, icons::SETTINGS, "Settings"), (Page::About, icons::INFO, "About")]
                .into_iter()
                .enumerate()
        {
            let selected = self.page == page;
            let y = top + i as f32 * (NAV_ITEM_H + NAV_GAP);
            let item = Rect::from_min_size(pos2(rect.left() + NAV_PAD, y), vec2(rect.width() - 2.0 * NAV_PAD + 1.0, NAV_ITEM_H));
            let resp = ui.interact(item, ui.id().with(("nav", i)), Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
            let resp = if collapsed { resp.on_hover_text(label) } else { resp };
            let bg = if selected { NAV_SELECTED } else if resp.hovered() { NAV_HOVER } else { egui::Color32::TRANSPARENT };
            ui.painter().rect_filled(item, CornerRadius::same(NAV_RADIUS), bg);
            let ic = if collapsed { item.center() } else { pos2(item.left() + 19.0, item.center().y) };
            self.icons.paint(ui, icon, Rect::from_center_size(ic, Vec2::splat(16.0)), TEXT);
            if !collapsed {
                ui.painter().text(pos2(item.left() + 40.0, item.center().y), Align2::LEFT_CENTER, label, semibold(14.0), TEXT);
            }
            if resp.clicked() {
                self.page = page;
            }
        }
    }
}

impl Drop for App {
    fn drop(&mut self) {
        tray::remove_icon();
        self.settings.save();
        self.ctrl.quit();
    }
}

impl eframe::App for App {
    fn clear_color(&self, _v: &egui::Visuals) -> [f32; 4] {
        BG_MAIN.to_normalized_gamma_f32()
    }

    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        let now = ctx.input(|i| i.time);
        let dt = ((now - self.last_time) as f32).clamp(0.0, 0.1);
        self.last_time = now;
        let snap = self.ctrl.snapshot();

        // Remember the build id the engine accepted, so the next launch gets it right first time.
        if snap.build_id.is_some() && snap.build_id != self.settings.build_id {
            self.settings.build_id = snap.build_id.clone();
            self.dirty_at = Some(now);
        }
        if let Some(t) = self.dirty_at {
            if now - t > 0.6 {
                self.settings.save();
                self.dirty_at = None;
            }
        }

        // Closing the window (X) hides it to the tray; only "Quit" in the tray menu really closes it.
        if tray::QUIT_REQUESTED.load(std::sync::atomic::Ordering::SeqCst) {
            if !self.quit_sent {
                self.quit_sent = true;
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        } else if ctx.input(|i| i.viewport().close_requested()) {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            tray::hide_main();
        }

        if self.start_hidden {
            self.frames += 1;
            if self.frames >= 3 {
                self.start_hidden = false;
                tray::hide_main();
                // The window was created off-screen to avoid a flash; put it where a normal start would show it.
                if let Some(m) = ctx.input(|i| i.viewport().monitor_size) {
                    let p = pos2(((m.x - 750.0) / 2.0).max(0.0), ((m.y - 750.0) / 2.0).max(0.0));
                    ctx.send_viewport_cmd(egui::ViewportCommand::OuterPosition(p));
                }
            }
            ctx.request_repaint();
        }

        // Animate only while the window is focused; unfocused, the ring holds still and we use no CPU.
        if ctx.input(|i| i.focused) {
            self.viz.step(self.ctrl.level_db(), dt);
            ctx.request_repaint();
        }

        let collapsed = self.settings.sidebar_collapsed;
        let width = ctx.animate_value_with_time(
            egui::Id::new("sidebar-width"),
            if collapsed { SIDEBAR_COLLAPSED_W } else { SIDEBAR_W },
            0.15,
        );
        egui::Panel::left("nav")
            .exact_size(width)
            .resizable(false)
            .show_separator_line(false)
            .frame(Frame::new().fill(BG_SIDEBAR).inner_margin(Margin::ZERO))
            .show(ui, |ui| self.sidebar(ui, width < 100.0, now));

        egui::CentralPanel::default().frame(Frame::new().fill(BG_MAIN)).show(ui, |ui| {
            let r = ui.max_rect();
            // 1 px divider on the sidebar's edge (drawn inside the main area's first column).
            ui.painter().vline(r.left() + 0.5, r.y_range(), Stroke::new(1.0, DIVIDER));
            match self.page {
                Page::Home => pages::home(self, ui, &snap, now),
                Page::Settings => pages::settings(self, ui, &snap, now),
                Page::About => pages::about(self, ui, &snap),
            }
        });
    }
}
