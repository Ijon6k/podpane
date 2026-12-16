use std::fmt;

use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::error::CoreError;

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct HexColor(String);

impl HexColor {
    pub fn parse(raw: &str) -> Result<Self, CoreError> {
        let trimmed = raw.trim();
        let hex = trimmed.strip_prefix('#').ok_or_else(|| {
            CoreError::InvalidTheme(format!("color '{trimmed}' must start with '#'"))
        })?;

        if hex.len() != 6 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err(CoreError::InvalidTheme(format!(
                "color '{trimmed}' must be 6 hex digits (#RRGGBB)"
            )));
        }

        Ok(Self(format!("#{}", hex.to_ascii_uppercase())))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    pub fn with_alpha_hex(&self, alpha: u8) -> String {
        format!("{}{alpha:02X}", self.0)
    }

    pub fn to_rgb_tuple(&self) -> (u8, u8, u8) {
        let hex = self.0.trim_start_matches('#');
        let r = u8::from_str_radix(&hex[0..2], 16).unwrap_or(0);
        let g = u8::from_str_radix(&hex[2..4], 16).unwrap_or(0);
        let b = u8::from_str_radix(&hex[4..6], 16).unwrap_or(0);
        (r, g, b)
    }
}

impl fmt::Display for HexColor {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl Serialize for HexColor {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.0)
    }
}

impl<'de> Deserialize<'de> for HexColor {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let raw = String::deserialize(deserializer)?;
        Self::parse(&raw).map_err(serde::de::Error::custom)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ThemeBase {
    Dark,
    Light,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum UiDensity {
    Compact,
    Default,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum BackdropStyle {
    Flat,
    Smoked,
    Islands,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[non_exhaustive]
pub struct BackdropConfig {
    pub style: BackdropStyle,
    pub color_a: HexColor,
    pub color_b: HexColor,
    pub brightness: f32,
    pub noise: f32,
}

impl BackdropConfig {
    pub fn new(
        style: BackdropStyle,
        color_a: HexColor,
        color_b: HexColor,
        brightness: f32,
        noise: f32,
    ) -> Result<Self, CoreError> {
        let cfg = Self {
            style,
            color_a,
            color_b,
            brightness,
            noise,
        };
        cfg.validate()?;
        Ok(cfg)
    }

    pub fn validate(&self) -> Result<(), CoreError> {
        if !self.brightness.is_finite() || !(0.0..=1.0).contains(&self.brightness) {
            return Err(CoreError::InvalidTheme(
                "backdrop.brightness must be between 0.00 and 1.00".to_string(),
            ));
        }
        if !self.noise.is_finite() || !(0.0..=0.08).contains(&self.noise) {
            return Err(CoreError::InvalidTheme(
                "backdrop.noise must be between 0.00 and 0.08".to_string(),
            ));
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[non_exhaustive]
pub struct PodpaneTheme {
    pub name: String,
    pub base: ThemeBase,
    pub density: UiDensity,
    pub backdrop: BackdropConfig,
    pub accent: HexColor,
}

impl PodpaneTheme {
    pub fn dark_obsidian() -> Self {
        Self {
            name: "Dark Obsidian".to_string(),
            base: ThemeBase::Dark,
            density: UiDensity::Default,
            backdrop: BackdropConfig {
                style: BackdropStyle::Flat,
                color_a: HexColor("#0A0B0D".to_string()),
                color_b: HexColor("#111215".to_string()),
                brightness: 0.25,
                noise: 0.0,
            },
            accent: HexColor("#5E6AD2".to_string()),
        }
    }

    pub fn smoked_gray_matte() -> Self {
        Self {
            name: "Smoked Gray Matte".to_string(),
            base: ThemeBase::Dark,
            density: UiDensity::Default,
            backdrop: BackdropConfig {
                style: BackdropStyle::Smoked,
                color_a: HexColor("#1D1E22".to_string()),
                color_b: HexColor("#13151A".to_string()),
                brightness: 0.30,
                noise: 0.02,
            },
            accent: HexColor("#5E6AD2".to_string()),
        }
    }

    pub fn clean_light() -> Self {
        Self {
            name: "Clean Light".to_string(),
            base: ThemeBase::Light,
            density: UiDensity::Default,
            backdrop: BackdropConfig {
                style: BackdropStyle::Flat,
                color_a: HexColor("#E6E8EC".to_string()),
                color_b: HexColor("#F9FAFB".to_string()),
                brightness: 0.85,
                noise: 0.0,
            },
            accent: HexColor("#5E6AD2".to_string()),
        }
    }

    pub fn islands_frosted() -> Self {
        Self {
            name: "Teal Indigo Matte".to_string(),
            base: ThemeBase::Dark,
            density: UiDensity::Default,
            backdrop: BackdropConfig {
                style: BackdropStyle::Islands,
                color_a: HexColor("#10282E".to_string()),
                color_b: HexColor("#241936".to_string()),
                brightness: 0.32,
                noise: 0.03,
            },
            accent: HexColor("#5E6AD2".to_string()),
        }
    }

    pub fn default_accent() -> HexColor {
        HexColor("#5E6AD2".to_string())
    }

    pub fn preset_accents() -> [(&'static str, &'static str); 5] {
        [
            ("Indigo", "#5E6AD2"),
            ("Teal", "#14B8A6"),
            ("Rose", "#EC4899"),
            ("Amber", "#D97706"),
            ("Emerald", "#10B981"),
        ]
    }

    pub fn preset_gradient_pairs() -> [(&'static str, &'static str, &'static str); 3] {
        [
            ("Teal Indigo", "#10282E", "#241936"),
            ("Midnight Slate", "#0F172A", "#1E1B4B"),
            ("Obsidian Pine", "#0D1B1E", "#192A26"),
        ]
    }

    pub fn sample_valid_custom_json() -> String {
        let mut preset = Self::islands_frosted();
        preset.accent = HexColor("#EC4899".to_string());
        preset.to_json_pretty().unwrap_or_default()
    }

    pub fn sample_invalid_noise_json() -> &'static str {
        r##"{"name":"Bad Noise","base":"dark","density":"default","backdrop":{"style":"flat","color_a":"#0A0B0D","color_b":"#111215","brightness":0.3,"noise":0.5},"accent":"#5E6AD2"}"##
    }

    pub fn from_json_str(json: &str) -> Result<Self, CoreError> {
        let theme: Self =
            serde_json::from_str(json).map_err(|err| CoreError::InvalidTheme(err.to_string()))?;
        theme.validate()?;
        Ok(theme)
    }

    pub fn to_json_pretty(&self) -> Result<String, CoreError> {
        self.validate()?;
        serde_json::to_string_pretty(self).map_err(|err| CoreError::InvalidTheme(err.to_string()))
    }

    pub fn validate(&self) -> Result<(), CoreError> {
        if self.name.trim().is_empty() {
            return Err(CoreError::InvalidTheme(
                "theme name cannot be empty".to_string(),
            ));
        }
        self.backdrop.validate()?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_exact_figma_theme_json_round_trip() {
        let json = r##"{
  "name": "Teal Indigo Matte",
  "base": "dark",
  "density": "default",
  "backdrop": {
    "style": "islands",
    "color_a": "#10282E",
    "color_b": "#241936",
    "brightness": 0.32,
    "noise": 0.03
  },
  "accent": "#5E6AD2"
}"##;

        let parsed = PodpaneTheme::from_json_str(json).expect("valid Figma theme JSON");
        assert_eq!(parsed, PodpaneTheme::islands_frosted());

        let re_encoded = parsed.to_json_pretty().expect("serialize theme");
        let reparsed = PodpaneTheme::from_json_str(&re_encoded).expect("reparse theme");
        assert_eq!(parsed, reparsed);
    }

    #[test]
    fn rejects_out_of_range_noise_and_invalid_hex() {
        let bad_noise = r##"{
  "name": "Bad Noise",
  "base": "dark",
  "density": "default",
  "backdrop": {
    "style": "smoked",
    "color_a": "#10282E",
    "color_b": "#241936",
    "brightness": 0.3,
    "noise": 0.25
  },
  "accent": "#5E6AD2"
}"##;
        assert!(PodpaneTheme::from_json_str(bad_noise).is_err());

        let bad_hex = r##"{
  "name": "Bad Hex",
  "base": "dark",
  "density": "compact",
  "backdrop": {
    "style": "flat",
    "color_a": "10282E",
    "color_b": "#241936",
    "brightness": 0.3,
    "noise": 0.03
  },
  "accent": "#5E6AD2"
}"##;
        assert!(PodpaneTheme::from_json_str(bad_hex).is_err());
    }
}
