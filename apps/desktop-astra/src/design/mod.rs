//! Design systems: the open seam between how Hermes looks and what its views do.
//!
//! Views read every color, size, radius and font from a [`Theme`], which is a [`DesignSystem`]
//! resolved for one [`Mode`] and accent. Two systems are built in ([`portal`], the Electron
//! desktop's language and the default, and [`classic`]); any number more load from JSON files in
//! `<hermes home>/desktop/design-systems/` (format in `README.md`). A JSON system may `extends`
//! another and override only the fields it changes.

pub mod classic;
pub mod portal;
pub mod tokens;

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::Value;

pub use tokens::{Colors, FontFiles, Radii, Rgba, Space, TypeScale};

/// Dark or light.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    #[default]
    Dark,
    Light,
}

impl Mode {
    #[must_use]
    pub const fn toggled(self) -> Self {
        match self {
            Mode::Dark => Mode::Light,
            Mode::Light => Mode::Dark,
        }
    }
}

/// A brand color a person can pick, with the inks that keep it readable in both modes.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Accent {
    pub name: String,
    pub fill: Rgba,
    pub on: Rgba,
    pub ink_light: Rgba,
    pub ink_dark: Rgba,
}

/// Fonts compiled into the app for a built-in system.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BuiltinFonts {
    pub sans: &'static [u8],
    pub sans_weights: [f32; 3],
    pub display: &'static [u8],
    pub display_weight: f32,
}

/// One complete design system.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DesignSystem {
    pub name: String,
    pub label: String,
    #[serde(default)]
    pub description: String,
    pub dark: Colors,
    pub light: Colors,
    #[serde(rename = "type")]
    pub type_scale: TypeScale,
    pub radii: Radii,
    pub space: Space,
    #[serde(default)]
    pub accents: Vec<Accent>,
    #[serde(default)]
    pub fonts: FontFiles,
    #[serde(skip)]
    pub builtin_fonts: Option<BuiltinFonts>,
}

/// Which font slot a file goes to (mirrors astra's `FontStyle` without depending on it here).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FontSlot {
    Sans,
    SansMedium,
    SansBold,
    Display,
}

impl DesignSystem {
    /// The font files to bind, `(slot, bytes, wght)`. Unreadable files are skipped (system face).
    #[must_use]
    pub fn font_bindings(&self) -> Vec<(FontSlot, Vec<u8>, Option<f32>)> {
        let mut out = Vec::new();
        let mut sans = |bytes: Vec<u8>, weights: Option<[f32; 3]>| {
            let w = weights.map_or([None; 3], |w| w.map(Some));
            out.push((FontSlot::Sans, bytes.clone(), w[0]));
            out.push((FontSlot::SansMedium, bytes.clone(), w[1]));
            out.push((FontSlot::SansBold, bytes, w[2]));
        };
        if let Some(path) = &self.fonts.sans {
            if let Ok(bytes) = std::fs::read(path) {
                sans(bytes, self.fonts.sans_weights);
            }
        } else if let Some(builtin) = self.builtin_fonts {
            sans(builtin.sans.to_vec(), Some(builtin.sans_weights));
        }
        if let Some(path) = &self.fonts.display {
            if let Ok(bytes) = std::fs::read(path) {
                out.push((FontSlot::Display, bytes, self.fonts.display_weight));
            }
        } else if let Some(builtin) = self.builtin_fonts {
            out.push((
                FontSlot::Display,
                builtin.display.to_vec(),
                Some(builtin.display_weight),
            ));
        }
        out
    }

    /// Resolve for `mode` and `accent` (by name; unknown or empty keeps the system's own brand).
    #[must_use]
    pub fn theme(&self, mode: Mode, accent: &str) -> Theme {
        let mut c = match mode {
            Mode::Dark => self.dark,
            Mode::Light => self.light,
        };
        if let Some(a) = self.accents.iter().find(|a| a.name == accent) {
            let ink = match mode {
                Mode::Dark => a.ink_dark,
                Mode::Light => a.ink_light,
            };
            c.brand = a.fill;
            c.brand_hover = a.fill.mix(c.text, 0.14);
            c.on_brand = a.on;
            c.brand_ink = ink;
            c.brand_tint = a.fill.alpha(c.brand_tint.0[3]);
        }
        Theme {
            mode,
            c,
            t: self.type_scale,
            r: self.radii,
            s: self.space,
        }
    }
}

/// A design system resolved for one mode: what every view reads.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Theme {
    pub mode: Mode,
    pub c: Colors,
    pub t: TypeScale,
    pub r: Radii,
    pub s: Space,
}

impl Theme {
    /// The default look: Hermes Portal, dark.
    #[cfg(test)]
    #[must_use]
    pub fn portal_dark() -> Self {
        portal::system().theme(Mode::Dark, "")
    }

    /// Astra's coarse widget tokens (switches, text fields, scroll chrome) from this theme.
    #[must_use]
    pub fn to_tokens(self) -> astra::prelude::ThemeTokens {
        use astra::prelude::{Color, ThemeTokens};
        let col = |c: Rgba| Color::rgba(c.0[0], c.0[1], c.0[2], c.0[3]);
        let mut tokens = match self.mode {
            Mode::Dark => ThemeTokens::dark(),
            Mode::Light => ThemeTokens::light(),
        };
        tokens.background = col(self.c.canvas);
        tokens.surface = col(self.c.stage);
        tokens.foreground = col(self.c.text);
        tokens.accent = col(self.c.brand);
        tokens
    }
}

/// Merges `patch` into `base`: objects merge key by key, anything else replaces.
fn merge(base: &mut Value, patch: Value) {
    match (base, patch) {
        (Value::Object(base), Value::Object(patch)) => {
            for (key, value) in patch {
                merge(base.entry(key).or_insert(Value::Null), value);
            }
        }
        (base, patch) => *base = patch,
    }
}

/// Parses a JSON design system. `extends` names a system in `known` to start from.
pub fn parse_system(json: &str, known: &[DesignSystem]) -> Result<DesignSystem, String> {
    let mut patch: Value = serde_json::from_str(json).map_err(|e| e.to_string())?;
    let parent = patch
        .as_object_mut()
        .and_then(|o| o.remove("extends"))
        .and_then(|v| v.as_str().map(str::to_owned));
    let (mut value, builtin_fonts) = match parent {
        Some(name) => {
            let base = known
                .iter()
                .find(|s| s.name == name)
                .ok_or_else(|| format!("extends {name:?}, which is not a known design system"))?;
            (
                serde_json::to_value(base).map_err(|e| e.to_string())?,
                base.builtin_fonts,
            )
        }
        None => (Value::Object(serde_json::Map::new()), None),
    };
    merge(&mut value, patch);
    let mut system: DesignSystem = serde_json::from_value(value).map_err(|e| e.to_string())?;
    // An extension keeps its parent's compiled-in fonts unless it names its own files.
    if system.fonts == FontFiles::default() {
        system.builtin_fonts = builtin_fonts;
    }
    Ok(system)
}

/// The folder JSON design systems are read from.
#[must_use]
pub fn user_dir() -> PathBuf {
    crate::api::setup::hermes_home().join("desktop/design-systems")
}

/// Built-ins first, then every readable `*.json` in `dir` (a broken file is reported, not fatal).
#[must_use]
pub fn load_all(dir: &Path) -> (Vec<DesignSystem>, Vec<String>) {
    let mut systems = vec![portal::system(), classic::system()];
    let mut problems = Vec::new();
    let mut files: Vec<PathBuf> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "json"))
        .collect();
    files.sort();
    for path in files {
        let parsed = std::fs::read_to_string(&path)
            .map_err(|e| e.to_string())
            .and_then(|json| parse_system(&json, &systems));
        match parsed {
            Ok(system) => {
                systems.retain(|s| s.name != system.name);
                systems.push(system);
            }
            Err(e) => problems.push(format!("{}: {e}", path.display())),
        }
    }
    (systems, problems)
}

/// Appearance choices, kept in `<hermes home>/desktop/appearance.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Prefs {
    pub design_system: String,
    pub mode: Mode,
    pub accent: String,
}

impl Default for Prefs {
    fn default() -> Self {
        Self {
            design_system: "hermes-portal".into(),
            mode: Mode::Dark,
            accent: String::new(),
        }
    }
}

impl Prefs {
    fn path() -> PathBuf {
        crate::api::setup::hermes_home().join("desktop/appearance.json")
    }

    #[must_use]
    pub fn load() -> Self {
        std::fs::read_to_string(Self::path())
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default()
    }

    pub fn save(&self) {
        let path = Self::path();
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        if let Ok(json) = serde_json::to_string_pretty(self) {
            let _ = std::fs::write(path, json);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colors_round_trip_as_hex() {
        let c = Rgba::parse("#0000f2").unwrap();
        assert_eq!(c, Rgba::rgb(0, 0, 0xf2));
        assert_eq!(Rgba::parse("#ffffff80").unwrap().0[3], 128.0 / 255.0);
        assert!(Rgba::parse("blue").is_err());
        assert_eq!(serde_json::to_string(&c).unwrap(), "\"#0000f2\"");
    }

    #[test]
    fn a_json_system_extends_a_builtin_and_overrides_what_it_names() {
        let known = vec![portal::system()];
        let system = parse_system(
            r##"{"extends":"hermes-portal","name":"midnight","label":"Midnight",
                "dark":{"brand":"#ff0080"},"radii":{"card":10}}"##,
            &known,
        )
        .unwrap();
        assert_eq!(system.name, "midnight");
        assert_eq!(system.dark.brand, Rgba::rgb(0xff, 0x00, 0x80));
        assert_eq!(system.dark.canvas, known[0].dark.canvas);
        assert_eq!(system.radii.card, 10.0);
        assert_eq!(system.radii.frame, known[0].radii.frame);
        assert!(system.builtin_fonts.is_some(), "keeps the parent's fonts");
    }

    #[test]
    fn a_standalone_system_must_be_complete() {
        let err = parse_system(r#"{"name":"x","label":"X"}"#, &[]).unwrap_err();
        assert!(err.contains("missing field"), "{err}");
    }

    #[test]
    fn user_files_load_after_the_builtins_and_bad_ones_are_reported() {
        let dir = std::env::temp_dir().join(format!("hermes-ds-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("a.json"),
            r#"{"extends":"classic","name":"mine","label":"Mine"}"#,
        )
        .unwrap();
        std::fs::write(dir.join("b.json"), "{not json").unwrap();
        let (systems, problems) = load_all(&dir);
        let names: Vec<_> = systems.iter().map(|s| s.name.as_str()).collect();
        assert_eq!(names, ["hermes-portal", "classic", "mine"]);
        assert_eq!(problems.len(), 1);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn an_accent_repaints_only_the_brand_roles() {
        let system = portal::system();
        let blue = system.theme(Mode::Dark, "");
        let violet = system.theme(Mode::Dark, "violet");
        assert_ne!(blue.c.brand, violet.c.brand);
        assert_eq!(violet.c.brand_ink, Rgba::rgb(0xb7, 0x9c, 0xff));
        assert_eq!(blue.c.canvas, violet.c.canvas);
        assert_eq!(
            system.theme(Mode::Light, "violet").c.brand_ink,
            violet.c.brand
        );
    }

    #[test]
    fn the_portal_ships_its_fonts() {
        let bindings = portal::system().font_bindings();
        assert_eq!(bindings.len(), 4);
        assert_eq!(bindings[3].0, FontSlot::Display);
        assert_eq!(bindings[3].2, Some(300.0));
        assert!(classic::system().font_bindings().is_empty());
    }
}
