//! DeKrisp: Discord's voice processing as a standalone virtual-mic app.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod gui;
mod tray;

use windows_sys::Win32::{
    Foundation::{ERROR_ALREADY_EXISTS, GetLastError},
    System::Threading::CreateMutexW,
    UI::WindowsAndMessaging::{FindWindowW, SW_RESTORE, SW_SHOW, SetForegroundWindow, ShowWindow},
};

const TITLE: &str = "DeKrisp";

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Only one DeKrisp may run: two engines would fight over the mic and the cable.
/// If one is already running, bring its window forward and exit.
fn already_running() -> bool {
    unsafe {
        let name = wide("Local\\DeKrisp.SingleInstance");
        let h = CreateMutexW(std::ptr::null(), 0, name.as_ptr());
        if !h.is_null() && GetLastError() == ERROR_ALREADY_EXISTS {
            let title = wide(TITLE);
            let w = FindWindowW(std::ptr::null(), title.as_ptr());
            if !w.is_null() {
                ShowWindow(w, SW_SHOW);
                ShowWindow(w, SW_RESTORE);
                SetForegroundWindow(w);
            }
            return true;
        }
        // The mutex handle stays open (never closed) for the life of the process.
    }
    false
}

/// The window/taskbar icon, loaded from `app-icon.png` next to the exe (or the assets folder in development).
fn window_icon() -> Option<eframe::egui::IconData> {
    let exe_dir = std::env::current_exe().ok()?.parent()?.to_path_buf();
    let candidates = [exe_dir.join("app-icon.png"), std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets").join("app-icon.png")];
    let bytes = candidates.iter().find_map(|p| std::fs::read(p).ok())?;
    let img = image::load_from_memory_with_format(&bytes, image::ImageFormat::Png).ok()?.into_rgba8();
    let (width, height) = img.dimensions();
    Some(eframe::egui::IconData { rgba: img.into_raw(), width, height })
}

fn main() -> eframe::Result {
    // Called by the uninstaller: remove the "Start with Windows" entry and exit.
    if std::env::args().any(|a| a == "--remove-autostart") {
        let _ = dekrisp::autostart::set_enabled(false);
        return Ok(());
    }
    if already_running() {
        return Ok(());
    }
    let mut viewport = eframe::egui::ViewportBuilder::default()
            .with_title(TITLE)
            // Fixed size, like the Cloudflare client: no resizing and no maximise button.
            .with_inner_size([734.0, 711.0])
            .with_resizable(false)
            .with_maximize_button(false);
    // Started by Windows with "Start minimised" on: open in the taskbar instead of on screen.
    let st = dekrisp::settings::Settings::load();
    if std::env::args().any(|a| a == "--autostart") && st.start_with_windows && st.start_minimised {
        // Started by Windows with "Start minimised": the window is created hidden and lives in the tray.
        viewport = viewport.with_visible(false).with_position([-32000.0, -32000.0]);
    }
    if let Some(icon) = window_icon() {
        viewport = viewport.with_icon(icon);
    }
    let options = eframe::NativeOptions { viewport, ..Default::default() };
    eframe::run_native(TITLE, options, Box::new(|cc| Ok(Box::new(gui::App::new(cc)))))
}
