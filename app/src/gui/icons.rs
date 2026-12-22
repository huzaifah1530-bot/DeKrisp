//! Discord's own UI icons, loaded from SVG files at runtime.
//!
//! The SVGs are Discord's and are not committed. Put them in `app/assets/icons/` (development) or
//! an `icons` folder next to dekrisp.exe, named as Discord names them (e.g. `Microphone.svg`).
//! A missing icon is simply not drawn.

use std::{collections::HashMap, path::PathBuf, sync::Arc};

use eframe::egui::{self, Color32, Rect, Ui, Vec2, load::Bytes};

pub const MICROPHONE: &str = "Microphone";
pub const HOME: &str = "Home";
pub const SETTINGS: &str = "Settings";
pub const INFO: &str = "CircleInformation";
pub const PANEL_OPEN: &str = "PanelOpen";
pub const PANEL_CLOSED: &str = "PanelClosed";
pub const CHEVRON_DOWN: &str = "ChevronSmallDown";

pub const ALL: [&str; 7] = [MICROPHONE, HOME, SETTINGS, INFO, PANEL_OPEN, PANEL_CLOSED, CHEVRON_DOWN];

pub struct Icons {
    items: HashMap<&'static str, Arc<[u8]>>,
    pub missing: Vec<&'static str>,
    pub folder: PathBuf,
}

impl Icons {
    pub fn load() -> Icons {
        let mut dirs = Vec::new();
        if let Some(d) = std::env::current_exe().ok().and_then(|p| p.parent().map(|p| p.join("icons"))) {
            dirs.push(d);
        }
        dirs.push(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets").join("icons"));

        let mut items = HashMap::new();
        let mut missing = Vec::new();
        for name in ALL {
            let found = dirs.iter().map(|d| d.join(format!("{name}.svg"))).find(|p| p.is_file());
            match found.and_then(|p| std::fs::read_to_string(p).ok()) {
                // Paint the icon white so `tint` can colour it.
                Some(svg) => {
                    let svg = svg.replace("currentColor", "#ffffff");
                    items.insert(name, Arc::from(svg.into_bytes().into_boxed_slice()));
                }
                None => missing.push(name),
            }
        }
        let folder = dirs.last().cloned().unwrap_or_default();
        Icons { items, missing, folder }
    }

    fn image(&self, name: &str) -> Option<egui::Image<'static>> {
        let b = self.items.get(name)?;
        Some(egui::Image::from_bytes(format!("bytes://dekrisp/{name}.svg"), Bytes::Shared(b.clone())))
    }

    pub fn paint(&self, ui: &Ui, name: &str, rect: Rect, tint: Color32) {
        if let Some(img) = self.image(name) {
            img.tint(tint).fit_to_exact_size(rect.size()).paint_at(ui, rect);
        }
    }

    pub fn paint_rotated(&self, ui: &Ui, name: &str, rect: Rect, tint: Color32, angle: f32) {
        if let Some(img) = self.image(name) {
            img.tint(tint).fit_to_exact_size(rect.size()).rotate(angle, Vec2::splat(0.5)).paint_at(ui, rect);
        }
    }

    /// Raw bytes, for closures that must own the icon (e.g. a combo box arrow).
    pub fn bytes(&self, name: &str) -> Option<Arc<[u8]>> {
        self.items.get(name).cloned()
    }
}
