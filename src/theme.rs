//! The app's appearance preferences: light, dark or the system's; an accent
//! colour; an overall style; and a text size. Choices live in the workspace
//! file, and each change rebuilds the design tokens the whole UI draws with.

use std::sync::atomic::{AtomicI32, AtomicU32, Ordering};
use std::sync::OnceLock;

use nsh_core::color::Hsla;
use nsh_core::element::{AdaptiveColor, Tokens};
use nsh_core::platform::Appearance;

use crate::model::Workspace;

/// One selectable accent colour, with the shade used on light and on dark
/// surfaces.
pub struct Accent {
    pub id: &'static str,
    pub name: &'static str,
    pub light: u32,
    pub dark: u32,
}

pub const ACCENTS: &[Accent] = &[
    Accent {
        id: "blue",
        name: "经典蓝",
        light: 0x2F6BFF,
        dark: 0x5B8CFF,
    },
    Accent {
        id: "indigo",
        name: "靛青",
        light: 0x4F46E5,
        dark: 0x8B8CF8,
    },
    Accent {
        id: "teal",
        name: "青碧",
        light: 0x0D9488,
        dark: 0x2DD4BF,
    },
    Accent {
        id: "green",
        name: "松绿",
        light: 0x16A34A,
        dark: 0x4ADE80,
    },
    Accent {
        id: "orange",
        name: "琥珀",
        light: 0xD97706,
        dark: 0xFBBF24,
    },
    Accent {
        id: "rose",
        name: "玫瑰",
        light: 0xE11D48,
        dark: 0xFB7185,
    },
    Accent {
        id: "violet",
        name: "紫罗兰",
        light: 0x7C3AED,
        dark: 0xA78BFA,
    },
    Accent {
        id: "graphite",
        name: "石墨",
        light: 0x475569,
        dark: 0x94A3B8,
    },
];

/// One selectable overall style: corner radius and border weight.
pub struct Style {
    pub id: &'static str,
    pub name: &'static str,
    pub detail: &'static str,
    /// Points added to (or taken from) every corner radius.
    pub radius_delta: f32,
}

pub const STYLES: &[Style] = &[
    Style {
        id: "default",
        name: "默认",
        detail: "原生圆角，均衡密度",
        radius_delta: 0.0,
    },
    Style {
        id: "rounded",
        name: "圆润",
        detail: "更大的圆角，更轻的描边",
        radius_delta: 3.0,
    },
    Style {
        id: "compact",
        name: "紧凑",
        detail: "更小的圆角，更清晰的边界",
        radius_delta: -2.0,
    },
];

pub const FONT_SCALES: &[f32] = &[0.6, 0.8, 1.0, 1.2, 1.4];

pub fn accent(id: &str) -> &'static Accent {
    ACCENTS
        .iter()
        .find(|accent| accent.id == id)
        .unwrap_or(&ACCENTS[0])
}

pub fn style(id: &str) -> &'static Style {
    STYLES
        .iter()
        .find(|style| style.id == id)
        .unwrap_or(&STYLES[0])
}

/// The person's appearance choices, kept as plain strings so an older or
/// hand-edited workspace still opens (an unknown value falls back).
#[derive(Clone, PartialEq, Debug)]
pub struct ThemePrefs {
    pub mode: String,
    pub accent: String,
    pub style: String,
    pub font_scale: f32,
}

impl Default for ThemePrefs {
    fn default() -> Self {
        Self {
            mode: "system".to_string(),
            accent: "blue".to_string(),
            style: "default".to_string(),
            font_scale: 1.0,
        }
    }
}

/// The workspace file to read before the reactive runtime exists.
///
/// `nsh_core::element::data_dir()` may only be called on the engine thread
/// inside a running component; at process start it panics with "no reactive
/// runtime", which made the app close straight away. This resolves the same
/// directory the platform uses (`<support dir>/<app id>`) without touching
/// the reactive graph.
fn startup_workspace_path() -> Option<std::path::PathBuf> {
    if let Some(path) = std::env::var_os("RUSTAPI_WORKSPACE") {
        return Some(std::path::PathBuf::from(path));
    }
    let env_path = |name: &str| {
        std::env::var_os(name)
            .filter(|value| !value.is_empty())
            .map(std::path::PathBuf::from)
    };
    let home = env_path("HOME");
    let support = match std::env::consts::OS {
        "macos" | "ios" => home.map(|home| home.join("Library/Application Support")),
        "windows" => env_path("APPDATA"),
        _ => env_path("XDG_DATA_HOME").or_else(|| home.map(|home| home.join(".local/share"))),
    };
    support.map(|root| {
        root.join("com.example.rustapi-studio")
            .join("workspace.json")
    })
}

impl ThemePrefs {
    /// The choices saved with `ws`, or the defaults.
    pub fn load(ws: &Workspace) -> Self {
        Self {
            mode: ws.ui_theme_mode.clone(),
            accent: ws.ui_theme_accent.clone(),
            style: ws.ui_theme_style.clone(),
            font_scale: ws.ui_font_scale,
        }
        .with_environment()
    }

    /// The choices to open with: the saved workspace's, or the defaults for
    /// the demo workspace a screenshot uses.
    pub fn startup() -> Self {
        let screenshot = std::env::args_os().any(|arg| {
            let arg = arg.to_string_lossy();
            arg == "--screenshot" || arg.starts_with("--screenshot=")
        });
        if screenshot && std::env::var_os("RUSTAPI_WORKSPACE").is_none() {
            // Screenshot mode is for comparing against the reference screens,
            // which are light. Open light even when the machine is in dark
            // mode, unless RUSTAPI_THEME asks for a particular appearance.
            return Self {
                mode: "light".to_string(),
                ..Self::default()
            }
            .with_environment();
        }
        let Some(path) = startup_workspace_path() else {
            return Self::default().with_environment();
        };
        let Ok(text) = std::fs::read_to_string(path) else {
            return Self::default().with_environment();
        };
        let Ok(value) = serde_json::from_str::<serde_json::Value>(&text) else {
            return Self::default().with_environment();
        };
        Self {
            mode: value
                .get("ui_theme_mode")
                .and_then(|v| v.as_str())
                .unwrap_or("system")
                .to_string(),
            accent: value
                .get("ui_theme_accent")
                .and_then(|v| v.as_str())
                .unwrap_or("blue")
                .to_string(),
            style: value
                .get("ui_theme_style")
                .and_then(|v| v.as_str())
                .unwrap_or("default")
                .to_string(),
            font_scale: value
                .get("ui_font_scale")
                .and_then(|v| v.as_f64())
                .map(|v| v as f32)
                .unwrap_or(1.0),
        }
        .with_environment()
    }

    /// The development variables let a screenshot open a particular
    /// appearance without changing the saved workspace.
    fn with_environment(mut self) -> Self {
        if let Ok(value) = std::env::var("RUSTAPI_THEME") {
            self.mode = value;
        }
        if let Ok(value) = std::env::var("RUSTAPI_ACCENT") {
            self.accent = value;
        }
        if let Ok(value) = std::env::var("RUSTAPI_STYLE") {
            self.style = value;
        }
        if let Ok(value) = std::env::var("RUSTAPI_FONT_SCALE") {
            if let Ok(scale) = value.trim().parse::<f32>() {
                self.font_scale = scale;
            }
        }
        self.normalized()
    }

    pub fn normalized(mut self) -> Self {
        if !matches!(self.mode.as_str(), "system" | "light" | "dark") {
            self.mode = "system".to_string();
        }
        if !ACCENTS.iter().any(|accent| accent.id == self.accent) {
            self.accent = "blue".to_string();
        }
        if !STYLES.iter().any(|style| style.id == self.style) {
            self.style = "default".to_string();
        }
        if !self.font_scale.is_finite() || !(0.5..=1.6).contains(&self.font_scale) {
            self.font_scale = 1.0;
        }
        self
    }

    pub fn write_to(&self, ws: &mut Workspace) {
        ws.ui_theme_mode = self.mode.clone();
        ws.ui_theme_accent = self.accent.clone();
        ws.ui_theme_style = self.style.clone();
        ws.ui_font_scale = self.font_scale;
    }

    /// What the app asks the platform for: its own light or dark chrome, or
    /// the system's.
    pub fn appearance(&self) -> Appearance {
        match self.mode.as_str() {
            "light" => Appearance::Light,
            "dark" => Appearance::Dark,
            _ => Appearance::System,
        }
    }

    pub fn mode_label(&self) -> &'static str {
        match self.mode.as_str() {
            "light" => "浅色",
            "dark" => "深色",
            _ => "跟随系统",
        }
    }
}

/// The design tokens for `prefs`: the app's theme with the chosen accent and
/// style painted over it.
pub fn tokens_for(prefs: &ThemePrefs) -> Tokens {
    let mut tokens = base().clone();
    let chosen = accent(&prefs.accent);
    if chosen.id != "blue" {
        apply_accent(&mut tokens, chosen);
    }
    apply_style(&mut tokens, style(&prefs.style));
    tokens
}

/// Publish the style and text-size values the small helpers read while they
/// draw. Called just before new tokens arrive, so the redraw sees both.
pub fn publish(prefs: &ThemePrefs) {
    let delta = style(&prefs.style).radius_delta;
    CORNER_DELTA.store((delta * 10.0).round() as i32, Ordering::Relaxed);
    FONT_SCALE.store(prefs.font_scale.to_bits(), Ordering::Relaxed);
}

/// A corner radius in the chosen style.
pub fn round(base: f32) -> f32 {
    let delta = CORNER_DELTA.load(Ordering::Relaxed) as f32 / 10.0;
    (base + delta).max(0.0)
}

/// A text size at the chosen text scale.
pub fn font(size: f32) -> f32 {
    size * f32::from_bits(FONT_SCALE.load(Ordering::Relaxed))
}

static CORNER_DELTA: AtomicI32 = AtomicI32::new(0);
static FONT_SCALE: AtomicU32 = AtomicU32::new(0x3F80_0000); // 1.0

fn base() -> &'static Tokens {
    static BASE: OnceLock<Tokens> = OnceLock::new();
    BASE.get_or_init(|| {
        nsh_base::tokens_of(Some(include_str!("../theme.json"))).unwrap_or_else(|error| {
            eprintln!("theme tokens: {error}");
            Tokens::default()
        })
    })
}

fn h(hex: u32) -> Hsla {
    AdaptiveColor::rgb(hex, hex).light
}

fn white() -> Hsla {
    h(0xFFFF_FFFF)
}

fn black() -> Hsla {
    h(0x0000_0000)
}

fn apply_accent(tokens: &mut Tokens, accent: &Accent) {
    let light = h(accent.light);
    let dark = h(accent.dark);
    let set = |tokens: &mut Tokens, name: &str, light: Hsla, dark: Hsla| {
        tokens.set_color(name, AdaptiveColor::new(light, dark));
    };

    let on_light = light.readable_text();
    let on_dark = dark.readable_text();
    set(tokens, "primary", light, dark);
    set(tokens, "primary-foreground", on_light, on_dark);
    set(tokens, "ring", light, dark);
    set(tokens, "sidebar-primary", light, dark);
    set(tokens, "sidebar-primary-foreground", on_light, on_dark);
    set(tokens, "info", light, dark);

    // Soft surfaces pick up the hue; their labels sit one step darker.
    set(
        tokens,
        "secondary",
        white().mix(light, 0.91),
        h(0x252833).mix(dark, 0.82),
    );
    set(
        tokens,
        "secondary-foreground",
        light.darken(0.18),
        white().mix(dark, 0.38),
    );
    set(
        tokens,
        "accent",
        white().mix(light, 0.92),
        h(0x242B3A).mix(dark, 0.80),
    );
    set(
        tokens,
        "accent-foreground",
        light.darken(0.22),
        white().mix(dark, 0.42),
    );
    set(
        tokens,
        "sidebar-accent",
        white().mix(light, 0.92),
        h(0x242B3A).mix(dark, 0.80),
    );
    set(
        tokens,
        "sidebar-accent-foreground",
        light.darken(0.22),
        white().mix(dark, 0.42),
    );

    // Text and lines carry a hint of the chosen hue without losing contrast.
    let base_foreground = tokens
        .color("foreground")
        .unwrap_or(AdaptiveColor::rgb(0x1D2129, 0xE9EAEC));
    let base_muted = tokens
        .color("muted-foreground")
        .unwrap_or(AdaptiveColor::rgb(0x6B7280, 0x9AA0AA));
    let base_border = tokens
        .color("border")
        .unwrap_or(AdaptiveColor::rgb(0xE5E7EB, 0x2C2F36));
    let base_input = tokens
        .color("input")
        .unwrap_or(AdaptiveColor::rgb(0xE0E3E8, 0x333740));
    set(
        tokens,
        "foreground",
        base_foreground.light.mix(light, 0.90),
        base_foreground.dark.mix(dark, 0.90),
    );
    set(
        tokens,
        "muted-foreground",
        base_muted.light.mix(light, 0.85),
        base_muted.dark.mix(dark, 0.85),
    );
    set(
        tokens,
        "border",
        base_border.light.mix(light, 0.88),
        base_border.dark.mix(dark, 0.88),
    );
    set(
        tokens,
        "input",
        base_input.light.mix(light, 0.85),
        base_input.dark.mix(dark, 0.85),
    );

    // Highlights in code and JSON follow the accent too.
    set(tokens, "json-key", light, dark);
    set(tokens, "syntax-keyword", light, dark);
    set(tokens, "syntax-function", light, dark);
}

fn apply_style(tokens: &mut Tokens, style: &Style) {
    match style.id {
        "rounded" => {
            tokens.set_number("radius", 13.0);
            if let Some(border) = tokens.color("border") {
                tokens.set_color(
                    "border",
                    AdaptiveColor::new(
                        border.light.mix(white(), 0.55),
                        border.dark.mix(h(0x141518), 0.55),
                    ),
                );
            }
        }
        "compact" => {
            tokens.set_number("radius", 4.0);
            if let Some(border) = tokens.color("border") {
                tokens.set_color(
                    "border",
                    AdaptiveColor::new(
                        border.light.mix(black(), 0.72),
                        border.dark.mix(white(), 0.82),
                    ),
                );
            }
            if let Some(muted) = tokens.color("muted") {
                tokens.set_color(
                    "muted",
                    AdaptiveColor::new(muted.light.mix(black(), 0.88), muted.dark),
                );
            }
        }
        _ => {
            tokens.set_number("radius", 8.0);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn startup_reads_settings_without_a_reactive_runtime() {
        // Regression: this used to call `nsh_core::element::data_dir()` on
        // the main thread before `run_app` installed the reactive runtime,
        // which panicked and closed the app right after launch.
        let prefs = ThemePrefs::startup();
        assert!(matches!(prefs.mode.as_str(), "system" | "light" | "dark"));
        assert!(ACCENTS.iter().any(|accent| accent.id == prefs.accent));
        assert!(STYLES.iter().any(|style| style.id == prefs.style));
        assert!((0.5..=1.6).contains(&prefs.font_scale));
    }

    #[test]
    fn the_default_palette_matches_the_app_theme() {
        let prefs = ThemePrefs::default();
        let tokens = tokens_for(&prefs);
        let base = nsh_base::tokens_of(Some(include_str!("../theme.json"))).unwrap();
        assert_eq!(
            tokens.color("primary").unwrap(),
            base.color("primary").unwrap()
        );
        assert_eq!(
            tokens.color("background").unwrap(),
            base.color("background").unwrap()
        );
    }

    #[test]
    fn a_new_accent_repaints_buttons_and_text() {
        let prefs = ThemePrefs {
            accent: "teal".to_string(),
            ..ThemePrefs::default()
        };
        let tokens = tokens_for(&prefs);
        assert_eq!(
            tokens.color("primary").unwrap(),
            AdaptiveColor::rgb(0x0D9488, 0x2DD4BF)
        );
        assert_eq!(
            tokens.color("ring").unwrap(),
            tokens.color("primary").unwrap()
        );
        let plain = tokens_for(&ThemePrefs::default());
        assert_ne!(
            tokens.color("foreground").unwrap(),
            plain.color("foreground").unwrap()
        );
    }

    #[test]
    fn every_mode_resolves_to_the_platform_appearance() {
        let mut prefs = ThemePrefs::default();
        assert_eq!(prefs.appearance(), Appearance::System);
        prefs.mode = "light".to_string();
        assert_eq!(prefs.appearance(), Appearance::Light);
        prefs.mode = "dark".to_string();
        assert_eq!(prefs.appearance(), Appearance::Dark);
        prefs.mode = "nonsense".to_string();
        assert_eq!(prefs.clone().normalized().appearance(), Appearance::System);
    }

    #[test]
    fn styles_change_the_corner_radius_and_font_scale_changes_text() {
        let rounded = ThemePrefs {
            style: "rounded".to_string(),
            ..ThemePrefs::default()
        };
        publish(&rounded);
        assert_eq!(round(6.0), 9.0);
        let compact = ThemePrefs {
            style: "compact".to_string(),
            ..ThemePrefs::default()
        };
        publish(&compact);
        assert_eq!(round(6.0), 4.0);
        let large = ThemePrefs {
            font_scale: 1.2,
            ..ThemePrefs::default()
        };
        publish(&large);
        assert!((font(10.0) - 12.0).abs() < f32::EPSILON);
        publish(&ThemePrefs::default());
    }

    #[test]
    fn choices_survive_a_workspace_round_trip() {
        let mut ws = crate::seed::demo_workspace();
        let prefs = ThemePrefs {
            mode: "dark".to_string(),
            accent: "rose".to_string(),
            style: "compact".to_string(),
            font_scale: 1.2,
        };
        prefs.write_to(&mut ws);
        let text = serde_json::to_string(&ws).unwrap();
        let back: Workspace = serde_json::from_str(&text).unwrap();
        assert_eq!(ThemePrefs::load(&back), prefs);
    }

    #[test]
    fn unknown_saved_values_fall_back_instead_of_breaking() {
        let prefs = ThemePrefs {
            mode: "sepia".to_string(),
            accent: "neon".to_string(),
            style: "neon".to_string(),
            font_scale: 9.0,
        }
        .normalized();
        assert_eq!(prefs.mode, "system");
        assert_eq!(prefs.accent, "blue");
        assert_eq!(prefs.style, "default");
        assert_eq!(prefs.font_scale, 1.0);
    }
}
