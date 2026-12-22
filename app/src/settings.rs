//! User settings, saved as JSON in `%LOCALAPPDATA%\DeKrisp\settings.json`.

use serde::{Deserialize, Serialize};

use crate::{Processing, install::app_dir};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DeviceRef {
    pub id: String,
    pub name: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Profile {
    VoiceIsolation,
    Studio,
    Custom,
}

impl Profile {
    pub const ALL: [Profile; 3] = [Profile::VoiceIsolation, Profile::Studio, Profile::Custom];

    pub fn label(self) -> &'static str {
        match self {
            Profile::VoiceIsolation => "Voice Isolation",
            Profile::Studio => "Studio",
            Profile::Custom => "Custom",
        }
    }

    pub fn description(self) -> &'static str {
        match self {
            Profile::VoiceIsolation => "Just your voice. Krisp removes everything around it.",
            Profile::Studio => "Your mic as it is, with no processing at all.",
            Profile::Custom => "Choose every setting yourself.",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Noise {
    Krisp,
    Standard,
    None,
}

impl Noise {
    pub const ALL: [Noise; 3] = [Noise::Krisp, Noise::Standard, Noise::None];

    pub fn label(self) -> &'static str {
        match self {
            Noise::Krisp => "Krisp",
            Noise::Standard => "Standard",
            Noise::None => "None",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub input: Option<DeviceRef>,
    /// Where the processed mic is played. None means "use VB-Cable (CABLE Input) if it is installed".
    pub output: Option<DeviceRef>,
    /// 0..=100, as Discord's input volume slider.
    pub input_volume: f32,
    pub profile: Profile,
    /// Used when `profile` is Custom.
    pub noise: Noise,
    pub echo_cancellation: bool,
    pub automatic_gain_control: bool,
    pub bypass_system_processing: bool,
    /// While open but disconnected, play the raw mic into the (virtual) output instead of silence.
    pub passthrough_when_disconnected: bool,
    /// Register DeKrisp to open when the user signs in to Windows.
    pub start_with_windows: bool,
    /// When started by Windows: open minimised.
    pub start_minimised: bool,
    /// When started by Windows: connect as soon as the engine is ready.
    pub start_connected: bool,
    pub sidebar_collapsed: bool,
    /// Last build id the engine accepted.
    pub build_id: Option<String>,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            input: None,
            output: None,
            input_volume: 100.0,
            profile: Profile::VoiceIsolation,
            noise: Noise::Krisp,
            echo_cancellation: true,
            automatic_gain_control: true,
            bypass_system_processing: true,
            passthrough_when_disconnected: true,
            start_with_windows: false,
            start_minimised: false,
            start_connected: false,
            sidebar_collapsed: false,
            build_id: None,
        }
    }
}

impl Settings {
    /// Engine flags for the selected profile (recorded from Discord's own settings page).
    pub fn processing(&self) -> Processing {
        match self.profile {
            Profile::VoiceIsolation => Processing::KRISP,
            Profile::Studio => Processing::STUDIO,
            Profile::Custom => Processing {
                echo_cancellation: self.echo_cancellation,
                noise_suppression: self.noise == Noise::Standard,
                noise_cancellation: self.noise == Noise::Krisp,
                automatic_gain_control: self.automatic_gain_control,
            },
        }
    }

    fn path() -> std::path::PathBuf {
        app_dir().join("settings.json")
    }

    pub fn load() -> Settings {
        std::fs::read(Self::path()).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
    }

    pub fn save(&self) {
        let p = Self::path();
        if let Some(d) = p.parent() {
            let _ = std::fs::create_dir_all(d);
        }
        if let Ok(json) = serde_json::to_vec_pretty(self) {
            let tmp = p.with_extension("json.tmp");
            if std::fs::write(&tmp, json).is_ok() {
                let _ = std::fs::rename(&tmp, &p);
            }
        }
    }
}
