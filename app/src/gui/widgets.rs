//! Custom widgets: Discord-style toggle, radio row, setting row, buttons, and the ring visualiser.

use std::{
    collections::VecDeque,
    f32::consts::{PI, TAU},
    sync::Arc,
};

use eframe::egui::{
    self, Align, Align2, Color32, CornerRadius, CursorIcon, Layout, Pos2, Rect, Response, RichText, Sense, Shape,
    Stroke, Ui, UiBuilder, Vec2, load::Bytes, pos2, vec2,
};

use super::{icons::Icons, theme::*};

pub fn toggle(ui: &mut Ui, on: &mut bool, enabled: bool) -> Response {
    let sense = if enabled { Sense::click() } else { Sense::hover() };
    let (rect, mut resp) = ui.allocate_exact_size(vec2(40.0, 24.0), sense);
    if resp.clicked() {
        *on = !*on;
        resp.mark_changed();
    }
    let t = ui.ctx().animate_bool_responsive(resp.id, *on);
    let mut track = mix(TOGGLE_OFF, BLURPLE, t);
    if !enabled {
        track = track.gamma_multiply(0.45);
    }
    let p = ui.painter();
    p.rect_filled(rect, CornerRadius::same(12), track);
    let x = egui::lerp(rect.left() + 12.0..=rect.right() - 12.0, t);
    p.circle_filled(pos2(x, rect.center().y), 9.0, if enabled { Color32::WHITE } else { Color32::from_gray(200) });
    if enabled {
        resp = resp.on_hover_cursor(CursorIcon::PointingHand);
    }
    resp
}

/// One option of a radio list: circle, title and a line of description. The whole row is clickable.
pub fn radio_row(ui: &mut Ui, selected: bool, title: &str, desc: &str) -> Response {
    let r = ui.scope_builder(UiBuilder::new().sense(Sense::click()), |ui| {
        ui.horizontal(|ui| {
            let (c, _) = ui.allocate_exact_size(vec2(24.0, 24.0), Sense::hover());
            let p = ui.painter();
            if selected {
                p.circle_filled(c.center(), 10.0, BLURPLE);
                p.circle_filled(c.center(), 4.0, Color32::WHITE);
            } else {
                p.circle_stroke(c.center(), 9.0, Stroke::new(2.0, TEXT_MUTED));
            }
            ui.add_space(6.0);
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                ui.label(RichText::new(title).font(semibold(14.0)).color(TEXT));
                ui.label(RichText::new(desc).font(regular(13.0)).color(TEXT_FAINT));
            });
        });
    });
    r.response.on_hover_cursor(CursorIcon::PointingHand)
}

/// Title and description on the left, a control on the right (width `right_w`).
pub fn setting_row(ui: &mut Ui, title: &str, desc: &str, right_w: f32, right: impl FnOnce(&mut Ui)) {
    ui.horizontal_top(|ui| {
        let left_w = (ui.available_width() - right_w - 24.0).max(120.0);
        ui.allocate_ui_with_layout(vec2(left_w, 0.0), Layout::top_down(Align::Min), |ui| {
            ui.spacing_mut().item_spacing.y = 4.0;
            ui.label(RichText::new(title).font(semibold(14.0)).color(TEXT));
            if !desc.is_empty() {
                ui.label(RichText::new(desc).font(regular(13.0)).color(TEXT_FAINT));
            }
        });
        ui.with_layout(Layout::right_to_left(Align::Min), right);
    });
}

#[derive(Clone, Copy, PartialEq)]
pub enum ButtonKind {
    Primary,
    Danger,
}

/// Rounded button, 40 px high with an 8 px corner radius (as measured on the Cloudflare client):
/// filled blurple (Primary) or outlined with red text (Danger).
pub fn pill_button(ui: &mut Ui, label: &str, kind: ButtonKind, enabled: bool) -> Response {
    let font = semibold(14.0);
    let text_w = ui.painter().layout_no_wrap(label.to_string(), font.clone(), Color32::WHITE).size().x;
    let size = vec2((text_w + 34.0).max(97.0), BUTTON_H);
    let sense = if enabled { Sense::click() } else { Sense::hover() };
    let (rect, resp) = ui.allocate_exact_size(size, sense);
    paint_button(ui, rect, &resp, label, kind, enabled);
    if enabled { resp.on_hover_cursor(CursorIcon::PointingHand) } else { resp }
}

/// Same button at an exact position.
pub fn pill_button_at(ui: &mut Ui, rect: Rect, id: &str, label: &str, kind: ButtonKind, enabled: bool) -> Response {
    let sense = if enabled { Sense::click() } else { Sense::hover() };
    let resp = ui.interact(rect, ui.id().with(id), sense);
    paint_button(ui, rect, &resp, label, kind, enabled);
    if enabled { resp.on_hover_cursor(CursorIcon::PointingHand) } else { resp }
}

fn paint_button(ui: &Ui, rect: Rect, resp: &Response, label: &str, kind: ButtonKind, enabled: bool) {
    let hot = enabled && resp.hovered();
    let down = enabled && resp.is_pointer_button_down_on();
    let r = CornerRadius::same(CONTROL_RADIUS);
    let (fill, stroke, text) = match kind {
        ButtonKind::Primary => {
            let f = if down { BLURPLE_HOVER } else if hot { mix(BLURPLE, BLURPLE_HOVER, 0.5) } else { BLURPLE };
            (f, Stroke::NONE, Color32::WHITE)
        }
        ButtonKind::Danger => {
            let f = if down { RED.gamma_multiply(0.18) } else if hot { RED.gamma_multiply(0.10) } else { Color32::TRANSPARENT };
            (f, Stroke::new(1.0, if hot { RED.gamma_multiply(0.6) } else { BORDER }), RED)
        }
    };
    let alpha = if enabled { 1.0 } else { 0.4 };
    ui.painter().rect(rect, r, fill.gamma_multiply(alpha), Stroke::new(stroke.width, stroke.color.gamma_multiply(alpha)), egui::StrokeKind::Inside);
    ui.painter().text(rect.center(), Align2::CENTER_CENTER, label, semibold(14.0), text.gamma_multiply(alpha));
}
/// Square button holding an icon (e.g. the Advanced Voice Settings chevron).
pub fn icon_button(ui: &mut Ui, icons: &Icons, icon: &str, size: f32, angle: f32) -> Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(size), Sense::click());
    let fill = if resp.hovered() { SURFACE_HOVER } else { BG_MAIN };
    ui.painter().rect(rect, CornerRadius::same(FIELD_RADIUS), fill, Stroke::new(1.0, BORDER), egui::StrokeKind::Inside);
    let ir = Rect::from_center_size(rect.center(), Vec2::splat(size * 0.5));
    icons.paint_rotated(ui, icon, ir, TEXT_MUTED, angle);
    resp.on_hover_cursor(CursorIcon::PointingHand)
}

/// Combo box arrow drawn with Discord's chevron icon (if available).
pub fn chevron_icon_fn(
    bytes: Option<Arc<[u8]>>,
) -> Option<impl FnOnce(&Ui, Rect, &egui::style::WidgetVisuals, bool) + 'static> {
    let bytes = bytes?;
    Some(move |ui: &Ui, rect: Rect, _v: &egui::style::WidgetVisuals, open: bool| {
        let r = Rect::from_center_size(rect.center(), Vec2::splat(18.0));
        egui::Image::from_bytes("bytes://dekrisp/ChevronSmallDown.svg", Bytes::Shared(bytes))
            .tint(CHEVRON)
            .fit_to_exact_size(r.size())
            .rotate(if open { PI } else { 0.0 }, Vec2::splat(0.5))
            .paint_at(ui, r);
    })
}

// ------------------------------------------------------------------ ring visualiser

const SEGMENTS: usize = 72;
/// How many samples the wave keeps; at 60 per second this is how long a sound takes to travel from
/// the top of the ring to the bottom.
const HISTORY: usize = 54;
const SAMPLE_RATE: f32 = 60.0;

/// A ring of segments around the microphone. The newest mic level enters at the top and travels
/// down both sides, so loud sounds ripple around the ring.
pub struct Visualiser {
    history: VecDeque<f32>,
    smooth: f32,
    segments: Vec<f32>,
    acc: f32,
}

impl Visualiser {
    pub fn new() -> Self {
        Visualiser { history: VecDeque::from(vec![0.0; HISTORY]), smooth: 0.0, segments: vec![0.0; SEGMENTS], acc: 0.0 }
    }

    /// Current smoothed level, 0..1.
    pub fn level(&self) -> f32 {
        self.smooth
    }

    /// Advance by `dt` seconds with the latest mic level in dB (-100 = silence).
    pub fn step(&mut self, db: f32, dt: f32) {
        // -100 dB (the engine's silence floor) maps to 0 and -30 dB (loud speech) to 1. Background
        // noise sits around -90 to -75 dB, which still visibly moves the ring.
        let x = ((db + 100.0) / 70.0).clamp(0.0, 1.0);
        let rate = if x > self.smooth { 28.0 } else { 7.0 };
        self.smooth += (x - self.smooth) * (1.0 - (-dt * rate).exp());

        self.acc += dt;
        while self.acc >= 1.0 / SAMPLE_RATE {
            self.acc -= 1.0 / SAMPLE_RATE;
            self.history.push_front(self.smooth);
            self.history.truncate(HISTORY);
        }
        let follow = 1.0 - (-dt * 18.0).exp();
        for (i, s) in self.segments.iter_mut().enumerate() {
            let theta = i as f32 / SEGMENTS as f32 * TAU;
            let d = theta.min(TAU - theta) / PI; // 0 at the top, 1 at the bottom
            let pos = d * (HISTORY - 1) as f32;
            let (a, b) = (pos.floor() as usize, (pos.ceil() as usize).min(HISTORY - 1));
            let f = pos - pos.floor();
            let target = self.history[a] * (1.0 - f) + self.history[b] * f;
            *s += (target - *s) * follow;
        }
    }

    /// `on` blends from the idle grey ring (0) to the blurple gradient ring (1).
    pub fn paint(&self, ui: &Ui, center: Pos2, radius: f32, on: f32) {
        let p = ui.painter();
        let thickness = 6.0;
        let max_extra = 20.0;
        let step = TAU / SEGMENTS as f32;
        let gap = step * 0.32;
        let mut shapes = Vec::with_capacity(SEGMENTS + 1);
        if on > 0.0 {
            let glow = BLURPLE.gamma_multiply(on * (0.06 + 0.10 * self.smooth));
            shapes.push(Shape::circle_filled(center, radius - 10.0, glow));
        }
        for (i, amp) in self.segments.iter().enumerate() {
            let mid = i as f32 * step;
            let (a0, a1) = (mid - step / 2.0 + gap / 2.0, mid + step / 2.0 - gap / 2.0);
            let r_in = radius - thickness / 2.0;
            let r_out = radius + thickness / 2.0 + amp * max_extra;
            let at = |a: f32, r: f32| center + vec2(a.sin(), -a.cos()) * r;
            let n = 3;
            let mut pts = Vec::with_capacity(2 * (n + 1));
            for j in 0..=n {
                pts.push(at(egui::lerp(a0..=a1, j as f32 / n as f32), r_out));
            }
            for j in (0..=n).rev() {
                pts.push(at(egui::lerp(a0..=a1, j as f32 / n as f32), r_in));
            }
            // Gradient from the top-left (blurple) to the bottom-right (light blurple).
            let g = ((mid.sin() - mid.cos()) / 2f32.sqrt() + 1.0) / 2.0;
            let lit = mix(mix(BLURPLE, BLURPLE_LIGHT, g), Color32::WHITE, amp * 0.25);
            let idle = mix(RING_IDLE, TEXT_FAINT, amp * 0.8);
            shapes.push(Shape::convex_polygon(pts, mix(idle, lit, on), Stroke::NONE));
        }
        p.extend(shapes);
    }
}

/// Draws the microphone in the middle of the ring. Lively (blurple, pulsing) when `on`, flat grey otherwise.
pub fn paint_mic(ui: &Ui, icons: &Icons, center: Pos2, on: f32, level: f32) {
    let size = 70.0 * (1.0 + 0.07 * level * on);
    let tint = mix(MIC_IDLE.gamma_multiply(0.75), mix(BLURPLE, BLURPLE_LIGHT, level * 0.8), on);
    icons.paint(ui, super::icons::MICROPHONE, Rect::from_center_size(center, Vec2::splat(size)), tint);
}
