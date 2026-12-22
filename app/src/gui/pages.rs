//! The three pages: Home (connect), Settings (Discord-style voice settings) and About.

use eframe::egui::{self, Align, Align2, Frame, Layout, Margin, Rect, RichText, ScrollArea, Sense, TextWrapMode, Ui, UiBuilder, pos2, vec2};

use dekrisp::{
    controller::{Phase, Shared},
    settings::{DeviceRef, Noise, Profile},
};

use super::{
    App, icons,
    theme::*,
    widgets::{self, ButtonKind},
};

const VERSION: &str = env!("CARGO_PKG_VERSION");

fn resolve<'a>(list: &'a [DeviceRef], want: Option<&DeviceRef>) -> Option<&'a DeviceRef> {
    let want = want?;
    list.iter().find(|d| d.id == want.id).or_else(|| list.iter().find(|d| d.name == want.name))
}

/// The output the engine will use: the saved choice, else VB-Cable if installed.
fn effective_output(app: &App, snap: &Shared) -> Option<DeviceRef> {
    resolve(&snap.outputs, app.settings.output.as_ref()).cloned().or_else(|| snap.virtual_mic.clone())
}

fn disconnected_line(app: &App, snap: &Shared) -> String {
    let virtual_out = effective_output(app, snap).is_some_and(|d| dekrisp::controller::is_virtual_output(&d.name));
    if app.settings.passthrough_when_disconnected && virtual_out {
        "Your mic is passing through unprocessed.".into()
    } else {
        "Your mic isn't being sent to other apps.".into()
    }
}

fn status_line(app: &App) -> String {
    match app.settings.profile {
        Profile::VoiceIsolation => "Voice Isolation is cleaning up your mic.".into(),
        Profile::Studio => "Studio: your mic goes out untouched.".into(),
        Profile::Custom => match app.settings.noise {
            Noise::Krisp => "Krisp is cleaning up your mic.".into(),
            Noise::Standard => "Standard noise suppression is on.".into(),
            Noise::None => "Noise suppression is off.".into(),
        },
    }
}

/// Shorten `text` so it fits a combo box of `width` (so long device names cannot widen the page).
fn fit(text: &str, width: f32) -> String {
    let max = (((width - 52.0) / 7.2).max(6.0)) as usize;
    if text.chars().count() <= max {
        text.to_string()
    } else {
        format!("{}…", text.chars().take(max.saturating_sub(1)).collect::<String>().trim_end())
    }
}

/// A dropdown like the Cloudflare client's: 36 px high, 1 px border, 14 px text, small grey chevron.
fn combo<'a>(app: &App, id: &str, width: f32, text: &str) -> egui::ComboBox<'a> {
    let c = egui::ComboBox::from_id_salt(id.to_string())
        .width(width)
        .selected_text(RichText::new(fit(text, width)).font(medium(14.0)).color(TEXT));
    match widgets::chevron_icon_fn(app.icons.bytes(icons::CHEVRON_DOWN)) {
        Some(f) => c.icon(f),
        None => c,
    }
}

/// Open a web page in the default browser.
fn open_url(url: &str) {
    use windows_sys::Win32::UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL};
    let w = |s: &str| s.encode_utf16().chain(std::iter::once(0)).collect::<Vec<u16>>();
    let (op, url) = (w("open"), w(url));
    unsafe { ShellExecuteW(std::ptr::null_mut(), op.as_ptr(), url.as_ptr(), std::ptr::null(), std::ptr::null(), SW_SHOWNORMAL) };
}

/// Draw text so that the top of its tallest letters sits at `glyph_top` (matches how the reference was measured).
fn text_at(ui: &Ui, x: f32, glyph_top: f32, align: Align2, text: &str, font: egui::FontId, color: egui::Color32) {
    let top = glyph_top - 0.215 * font.size;
    ui.painter().text(pos2(x, top), align, text, font, color);
}
// ------------------------------------------------------------------ Home

/// Positions below are the Cloudflare client's, measured from the top of its content area.
pub fn home(app: &mut App, ui: &mut Ui, snap: &Shared, now: f64) {
    let area = ui.max_rect();
    let (cx, top) = (area.center().x, area.top());
    let phase = snap.phase.clone().unwrap_or(Phase::Starting(String::new()));
    let running = phase == Phase::Running;
    let have_mic = effective_output(app, snap).is_some();
    // `app.connected` is what the user asked for; it only counts once the engine is running and an output exists.
    let connected = app.connected && running && have_mic;
    let on = ui.ctx().animate_bool_with_time(egui::Id::new("connected-anim"), connected, 0.35);

    // Ring and microphone, centred 140 px down.
    let ring_c = pos2(cx, top + 140.0);
    app.viz.paint(ui, ring_c, 60.0, on);
    widgets::paint_mic(ui, &app.icons, ring_c, on, app.viz.level());

    let (title, subtitle) = match &phase {
        Phase::Starting(m) => ("Starting".to_string(), format!("{m}…")),
        Phase::Failed(e) => ("Engine unavailable".to_string(), e.clone()),
        Phase::Running if !have_mic => {
            ("No virtual mic".to_string(), "DeKrisp needs a virtual microphone driver (VB-Cable) to send your voice to other apps.".to_string())
        }
        Phase::Running if connected => ("Connected".to_string(), status_line(app)),
        Phase::Running => ("Disconnected".to_string(), disconnected_line(app, snap)),
    };
    text_at(ui, cx, top + 252.0, Align2::CENTER_TOP, &title, bold(30.0), TEXT);
    let galley = ui.painter().layout(subtitle, medium(16.0), TEXT, 380.0);
    ui.painter().galley(pos2(cx - galley.size().x / 2.0, top + 293.0 - 0.215 * 16.0), galley, TEXT);

    // Button, 40 px high, 330 px down.
    let btn_w = |ui: &Ui, label: &str| (ui.painter().layout_no_wrap(label.to_string(), semibold(14.0), TEXT).size().x + 34.0).max(97.0);
    let button = |ui: &Ui, label: &str| Rect::from_center_size(pos2(cx, top + 330.0 + BUTTON_H / 2.0), vec2(btn_w(ui, label), BUTTON_H));
    match &phase {
        Phase::Failed(_) => {
            let r = button(ui, "Retry");
            if widgets::pill_button_at(ui, r, "retry", "Retry", ButtonKind::Primary, true).clicked() {
                app.ctrl.restart();
            }
        }
        Phase::Running if !have_mic => {
            let r = button(ui, "Get VB-Cable");
            if widgets::pill_button_at(ui, r, "getcable", "Get VB-Cable", ButtonKind::Primary, true).clicked() {
                open_url("https://vb-audio.com/Cable/");
            }
        }
        _ if connected => {
            let r = button(ui, "Disconnect");
            if widgets::pill_button_at(ui, r, "disc", "Disconnect", ButtonKind::Danger, true).clicked() {
                app.connected = false;
                app.changed(now);
            }
        }
        _ => {
            let r = button(ui, "Connect");
            if widgets::pill_button_at(ui, r, "conn", "Connect", ButtonKind::Primary, running).clicked() {
                app.connected = true;
                app.changed(now);
            }
        }
    }

    // Input Profile dropdown: label 422 px down, field (280 x 36) at 442.
    let field = Rect::from_min_size(pos2(cx - FIELD_W / 2.0, top + 442.0), vec2(FIELD_W, FIELD_H));
    text_at(ui, field.left(), top + 422.0, Align2::LEFT_TOP, "Input Profile", semibold(14.0), TEXT);
    let mut p = app.settings.profile;
    ui.scope_builder(UiBuilder::new().max_rect(field), |ui| {
        combo(app, "home-profile", FIELD_W, p.label()).show_ui(ui, |ui| {
            for x in Profile::ALL {
                ui.selectable_value(&mut p, x, RichText::new(x.label()).font(medium(14.0)));
            }
        });
    });
    if p != app.settings.profile {
        app.settings.profile = p;
        app.changed(now);
    }

    let footer = format!("DeKrisp {VERSION}  |  Not affiliated with Discord or Krisp");
    text_at(ui, cx + 3.0, top + 681.0, Align2::CENTER_TOP, &footer, regular(12.0), TEXT_FAINT);
}
// ------------------------------------------------------------------ Settings

pub fn settings(app: &mut App, ui: &mut Ui, snap: &Shared, now: f64) {
    ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
        Frame::new().inner_margin(Margin { left: 40, right: 40, top: 34, bottom: 40 }).show(ui, |ui| {
            let w = ui.available_width().clamp(300.0, 680.0);
            ui.set_width(w);
            ui.label(RichText::new("Voice").font(semibold(22.0)).color(TEXT));
            ui.add_space(18.0);
            devices(app, ui, snap, now);
            ui.add_space(22.0);
            divider(ui);
            ui.add_space(22.0);
            processing(app, ui, now);
            ui.add_space(22.0);
            divider(ui);
            ui.add_space(22.0);
            general(app, ui, now);
        });
    });
}

fn divider(ui: &mut Ui) {
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 1.0), Sense::hover());
    ui.painter().rect_filled(r, 0.0, DIVIDER);
}

fn section_label(ui: &mut Ui, text: &str) {
    ui.label(RichText::new(text).font(semibold(14.0)).color(TEXT));
}

fn devices(app: &mut App, ui: &mut Ui, snap: &Shared, now: f64) {
    let col = ui.available_width().min(FIELD_W * 1.6);
    section_label(ui, "Input Device");
    let current = resolve(&snap.inputs, app.settings.input.as_ref()).or(snap.inputs.first());
    let label = current.map(|d| d.name.clone()).unwrap_or_else(|| "No microphones found".into());
    let mut pick: Option<DeviceRef> = None;
    ui.style_mut().wrap_mode = Some(TextWrapMode::Truncate);
    combo(app, "input-device", col, &label).show_ui(ui, |ui| {
        for d in &snap.inputs {
            if ui.selectable_label(current.is_some_and(|c| c.id == d.id), RichText::new(&d.name).font(regular(14.0))).clicked() {
                pick = Some(d.clone());
            }
        }
    });
    if let Some(d) = pick {
        app.settings.input = Some(d);
        app.changed(now);
    }

    ui.style_mut().wrap_mode = Some(TextWrapMode::Wrap);
    ui.add_space(18.0);
    section_label(ui, "Output Device");
    let current_out = effective_output(app, snap);
    let label_out = current_out.as_ref().map(|d| d.name.clone()).unwrap_or_else(|| "Choose an output".into());
    let mut pick_out: Option<DeviceRef> = None;
    combo(app, "output-device", col, &label_out).show_ui(ui, |ui| {
        for d in &snap.outputs {
            let sel = current_out.as_ref().is_some_and(|c| c.id == d.id);
            if ui.selectable_label(sel, RichText::new(&d.name).font(regular(14.0))).clicked() {
                pick_out = Some(d.clone());
            }
        }
    });
    if let Some(d) = pick_out {
        app.settings.output = Some(d);
        app.changed(now);
    }
    ui.style_mut().wrap_mode = Some(TextWrapMode::Wrap);
    ui.add_space(4.0);
    let hint = match &current_out {
        Some(d) if d.name.starts_with("CABLE Input") => {
            "Leave this on CABLE Input. In other apps, pick CABLE Output as your microphone.".to_string()
        }
        Some(_) => "Other apps will hear your voice from this device's recording side, if it has one.".to_string(),
        None if snap.virtual_mic.is_none() => "VB-Cable isn't installed. Get it from vb-audio.com/Cable, then restart DeKrisp.".to_string(),
        None => "Choose where your processed voice is sent.".to_string(),
    };
    ui.label(RichText::new(hint).font(regular(13.0)).color(TEXT_FAINT));
    ui.add_space(18.0);
    ui.horizontal(|ui| {
        section_label(ui, "Input Volume");
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.label(RichText::new(format!("{:.0}%", app.settings.input_volume)).font(regular(13.0)).color(TEXT_MUTED));
        });
    });
    ui.spacing_mut().slider_width = ui.available_width();
    let mut v = app.settings.input_volume;
    ui.add(egui::Slider::new(&mut v, 0.0..=100.0).show_value(false).trailing_fill(true));
    if v != app.settings.input_volume {
        app.settings.input_volume = v;
        app.changed(now);
    }
}
fn processing(app: &mut App, ui: &mut Ui, now: f64) {
    ui.label(RichText::new("Input Profile").font(semibold(16.0)).color(TEXT));
    ui.add_space(10.0);
    for p in Profile::ALL {
        if widgets::radio_row(ui, app.settings.profile == p, p.label(), p.description()).clicked() && app.settings.profile != p {
            app.settings.profile = p;
            app.changed(now);
        }
        ui.add_space(8.0);
    }
    let custom = app.settings.profile == Profile::Custom;

    if custom {
        ui.add_space(14.0);
        let mut noise = app.settings.noise;
        widgets::setting_row(ui, "Noise Suppression", "Reduces background noise from your mic. Powered by Krisp.", 200.0, |ui| {
            combo(app, "noise", 200.0, noise.label()).show_ui(ui, |ui| {
                for n in Noise::ALL {
                    ui.selectable_value(&mut noise, n, RichText::new(n.label()).font(regular(15.0)));
                }
            });
        });
        if noise != app.settings.noise {
            app.settings.noise = noise;
            app.changed(now);
        }
        ui.add_space(18.0);
        let mut echo = app.settings.echo_cancellation;
        widgets::setting_row(ui, "Echo Cancellation", "Stops sound from your speakers getting picked up again by your mic.", 40.0, |ui| {
            widgets::toggle(ui, &mut echo, true);
        });
        if echo != app.settings.echo_cancellation {
            app.settings.echo_cancellation = echo;
            app.changed(now);
        }
    }

    ui.add_space(22.0);
    let angle = ui.ctx().animate_bool_with_time(egui::Id::unique("adv-chevron"), app.advanced_open, 0.15) * std::f32::consts::PI;
    let mut toggle_adv = false;
    widgets::setting_row(
        ui,
        "Show Advanced Voice Settings",
        "Automatic Gain Control, Bypass System Audio Input Processing",
        40.0,
        |ui| {
            if widgets::icon_button(ui, &app.icons, icons::CHEVRON_DOWN, 40.0, angle).clicked() {
                toggle_adv = true;
            }
        },
    );
    if toggle_adv {
        app.advanced_open = !app.advanced_open;
    }
    if app.advanced_open {
        ui.add_space(18.0);
        let mut agc = if custom { app.settings.automatic_gain_control } else { app.settings.processing().automatic_gain_control };
        let desc = if custom {
            "Keeps your volume steady when you move closer to or further from the mic.".to_string()
        } else {
            format!("Set by the {} profile. Switch to Custom to change it.", app.settings.profile.label())
        };
        widgets::setting_row(ui, "Automatic Gain Control", &desc, 40.0, |ui| {
            widgets::toggle(ui, &mut agc, custom);
        });
        if custom && agc != app.settings.automatic_gain_control {
            app.settings.automatic_gain_control = agc;
            app.changed(now);
        }
        ui.add_space(18.0);
        let mut bypass = app.settings.bypass_system_processing;
        widgets::setting_row(
            ui,
            "Bypass System Audio Input Processing",
            "Ignores Windows' own microphone effects so only these settings apply.",
            40.0,
            |ui| {
                widgets::toggle(ui, &mut bypass, true);
            },
        );
        if bypass != app.settings.bypass_system_processing {
            app.settings.bypass_system_processing = bypass;
            app.changed(now);
        }
    }
}

fn general(app: &mut App, ui: &mut Ui, now: f64) {
    ui.label(RichText::new("General").font(semibold(16.0)).color(TEXT));
    ui.add_space(12.0);

    let mut pass = app.settings.passthrough_when_disconnected;
    widgets::setting_row(
        ui,
        "Pass mic through when disconnected",
        "While DeKrisp is open but disconnected, your mic goes to the virtual mic as it is, with no processing. Only into a virtual output.",
        40.0,
        |ui| {
            widgets::toggle(ui, &mut pass, true);
        },
    );
    if pass != app.settings.passthrough_when_disconnected {
        app.settings.passthrough_when_disconnected = pass;
        app.changed(now);
    }

    ui.add_space(18.0);
    let mut sw = app.settings.start_with_windows;
    let mut toggle_adv = false;
    let angle = ui.ctx().animate_bool_with_time(egui::Id::new("startup-chevron"), app.startup_open, 0.15) * std::f32::consts::PI;
    widgets::setting_row(ui, "Start with Windows", "Open DeKrisp when you sign in to Windows.", 88.0, |ui| {
        if widgets::icon_button(ui, &app.icons, icons::CHEVRON_DOWN, 40.0, angle).clicked() {
            toggle_adv = true;
        }
        ui.allocate_ui_with_layout(vec2(40.0, 40.0), Layout::top_down(Align::Center), |ui| {
            ui.add_space(8.0);
            widgets::toggle(ui, &mut sw, true);
        });
    });
    if toggle_adv {
        app.startup_open = !app.startup_open;
    }
    if sw != app.settings.start_with_windows {
        if let Err(e) = dekrisp::autostart::set_enabled(sw) {
            eprintln!("start with Windows: {e}");
        } else {
            app.settings.start_with_windows = sw;
            app.changed(now);
        }
    }

    if app.startup_open {
        let enabled = app.settings.start_with_windows;
        ui.add_space(14.0);
        ui.indent("startup-options", |ui| {
            let mut min = app.settings.start_minimised;
            widgets::setting_row(ui, "Start minimised", "When Windows starts DeKrisp, open it hidden in the system tray.", 40.0, |ui| {
                widgets::toggle(ui, &mut min, enabled);
            });
            if enabled && min != app.settings.start_minimised {
                app.settings.start_minimised = min;
                app.changed(now);
            }
            ui.add_space(14.0);
            let mut conn = app.settings.start_connected;
            widgets::setting_row(ui, "Start connected", "When Windows starts DeKrisp, connect as soon as the audio engine is ready.", 40.0, |ui| {
                widgets::toggle(ui, &mut conn, enabled);
            });
            if enabled && conn != app.settings.start_connected {
                app.settings.start_connected = conn;
                app.changed(now);
            }
        });
    }
}
// ------------------------------------------------------------------ About

pub fn about(app: &mut App, ui: &mut Ui, snap: &Shared) {
    ui.vertical_centered(|ui| {
        ui.add_space(64.0);
        let (r, _) = ui.allocate_exact_size(vec2(64.0, 64.0), Sense::hover());
        app.icons.paint(ui, icons::MICROPHONE, Rect::from_center_size(r.center(), vec2(60.0, 60.0)), BLURPLE);
        ui.add_space(10.0);
        ui.label(RichText::new("DeKrisp").font(semibold(28.0)).color(TEXT));
        ui.label(RichText::new(format!("Version {VERSION}")).font(regular(14.0)).color(TEXT_FAINT));
        ui.add_space(18.0);
        ui.scope(|ui| {
            ui.set_max_width(440.0);
            ui.label(
                RichText::new(
                    "DeKrisp runs Discord's own voice processing (Krisp noise removal, echo cancellation and \
                     gain control) without Discord, and sends your cleaned-up mic to any app through a virtual cable.",
                )
                .font(regular(15.0))
                .color(TEXT_MUTED),
            );
            ui.add_space(14.0);
            let engine = if snap.engine_source.is_empty() { "not prepared yet".to_string() } else { snap.engine_source.clone() };
            ui.label(RichText::new(format!("Engine: copied from Discord {engine}")).font(regular(13.0)).color(TEXT_FAINT));
            if let Some(b) = &snap.build_id {
                ui.label(RichText::new(format!("Engine build: {}", &b[..b.len().min(10)])).font(regular(13.0)).color(TEXT_FAINT));
            }
            ui.add_space(10.0);
            ui.label(
                RichText::new(
                    "Not affiliated with Discord or Krisp. Their files are copied from your own Discord install \
                     and never redistributed.",
                )
                .font(regular(13.0))
                .color(TEXT_FAINT),
            );
            if !app.icons.missing.is_empty() {
                ui.add_space(14.0);
                ui.label(
                    RichText::new(format!(
                        "Missing icons: {}. Put the SVGs in {}",
                        app.icons.missing.join(", "),
                        app.icons.folder.display()
                    ))
                    .font(regular(13.0))
                    .color(RED),
                );
            }
        });
    });
}
