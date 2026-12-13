//! User-facing appearance settings, persisted as JSON.
//!
//! Windows exposes backdrop *materials* (blur behind, Mica, Mica Alt) but not a
//! blur radius. The `blur` value therefore scales how translucent the acrylic
//! tint is, which is what users perceive as "more or less blur".

use std::{fs, path::PathBuf};

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Backdrop {
    Opaque,
    Blurred,
    Mica,
    MicaAlt,
}

impl Backdrop {
    pub fn label(self) -> &'static str {
        match self {
            Backdrop::Opaque => "Opaque",
            Backdrop::Blurred => "Blur",
            Backdrop::Mica => "Mica",
            Backdrop::MicaAlt => "Mica Alt",
        }
    }

    pub fn description(self) -> &'static str {
        match self {
            Backdrop::Opaque => "Solid window background (works everywhere)",
            Backdrop::Blurred => "Acrylic blur behind the window (Windows 10/11)",
            Backdrop::Mica => "Mica material (Windows 11 22H2+)",
            Backdrop::MicaAlt => "Mica Alt / tabbed material (Windows 11 22H2+)",
        }
    }
}

impl Default for Backdrop {
    fn default() -> Self {
        Backdrop::Opaque
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ThemePreset {
    Sky,
    Violet,
    Emerald,
    Amber,
}

impl Default for ThemePreset {
    fn default() -> Self {
        ThemePreset::Sky
    }
}

impl ThemePreset {
    pub const ALL: [ThemePreset; 4] = [
        ThemePreset::Sky,
        ThemePreset::Violet,
        ThemePreset::Emerald,
        ThemePreset::Amber,
    ];

    pub fn label(self) -> &'static str {
        match self {
            ThemePreset::Sky => "Sky",
            ThemePreset::Violet => "Violet",
            ThemePreset::Emerald => "Emerald",
            ThemePreset::Amber => "Amber",
        }
    }
}

pub struct Palette {
    pub canvas: u32,
    pub sidebar: u32,
    pub accent: u32,
}

pub fn palette(preset: ThemePreset) -> Palette {
    match preset {
        ThemePreset::Sky => Palette {
            canvas: 0x0D0E12,
            sidebar: 0x111318,
            accent: 0x38BDF8,
        },
        ThemePreset::Violet => Palette {
            canvas: 0x0E0B16,
            sidebar: 0x120F1E,
            accent: 0xA78BFA,
        },
        ThemePreset::Emerald => Palette {
            canvas: 0x0A0F0D,
            sidebar: 0x0E1512,
            accent: 0x34D399,
        },
        ThemePreset::Amber => Palette {
            canvas: 0x100D0A,
            sidebar: 0x17120D,
            accent: 0xF59E0B,
        },
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Appearance {
    pub backdrop: Backdrop,
    pub preset: ThemePreset,
    /// 0-100. 100 = fully opaque surfaces.
    pub window_opacity: u8,
    /// 0-100. Independent sidebar tint.
    pub sidebar_opacity: u8,
    /// 0-100. Higher values make the acrylic layer more translucent.
    pub blur: u8,
}

impl Default for Appearance {
    fn default() -> Self {
        Self {
            backdrop: Backdrop::Opaque,
            preset: ThemePreset::Sky,
            window_opacity: 96,
            sidebar_opacity: 90,
            blur: 45,
        }
    }
}

impl Appearance {
    pub fn canvas_alpha(&self) -> f32 {
        if self.backdrop == Backdrop::Opaque {
            return 1.0;
        }
        let base = (self.window_opacity as f32 / 100.0).clamp(0.35, 1.0);
        (base * (1.0 - 0.45 * (self.blur as f32 / 100.0))).clamp(0.25, 1.0)
    }

    pub fn sidebar_alpha(&self) -> f32 {
        if self.backdrop == Backdrop::Opaque {
            return 1.0;
        }
        let base = (self.sidebar_opacity as f32 / 100.0).clamp(0.25, 1.0);
        (base * (1.0 - 0.35 * (self.blur as f32 / 100.0))).clamp(0.18, 1.0)
    }

    pub fn palette(&self) -> Palette {
        palette(self.preset)
    }

    pub fn load() -> Self {
        config_path()
            .and_then(|path| fs::read_to_string(path).ok())
            .and_then(|text| serde_json::from_str::<Appearance>(&text).ok())
            .unwrap_or_default()
    }

    pub fn save(&self) {
        let Some(path) = config_path() else {
            return;
        };
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        if let Ok(text) = serde_json::to_string_pretty(self) {
            let _ = fs::write(path, text);
        }
    }
}

fn config_path() -> Option<PathBuf> {
    #[cfg(target_os = "windows")]
    {
        let base = std::env::var_os("APPDATA")?;
        Some(PathBuf::from(base).join("ContainO").join("appearance.json"))
    }

    #[cfg(not(target_os = "windows"))]
    {
        let base = std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".config")))?;
        Some(base.join("containo").join("appearance.json"))
    }
}
