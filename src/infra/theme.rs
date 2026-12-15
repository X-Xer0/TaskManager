use crate::domain::parse::{
    parse_color_scheme_path, parse_palette_colors, portal_dark_from_gdbus_output,
};
use std::fs;
use std::path::PathBuf;
use std::process::Command;
use std::time::SystemTime;

#[derive(Debug, Clone, PartialEq)]
pub struct ThemeChoice {
    pub dark: bool,
    pub palette: Vec<[u8; 3]>,
    pub palette_path: Option<PathBuf>,
    pub palette_modified: Option<SystemTime>,
    pub source: String,
}

fn home() -> Option<PathBuf> {
    std::env::var("HOME").ok().map(PathBuf::from)
}

fn qt6ct_palette_path() -> Option<PathBuf> {
    let config = super::config_dir()?;
    let text = fs::read_to_string(config.join("qt6ct/qt6ct.conf")).ok()?;
    let raw = parse_color_scheme_path(&text)?;
    let stripped = raw.strip_prefix("$HOME").or_else(|| raw.strip_prefix('~'));
    Some(if let Some(stripped) = stripped {
        home()?.join(stripped.trim_start_matches('/'))
    } else if raw.starts_with('/') {
        PathBuf::from(raw)
    } else {
        config.join("qt6ct/colors").join(raw)
    })
}

fn portal_dark() -> Option<bool> {
    let output = Command::new("gdbus")
        .args([
            "call",
            "--session",
            "--dest",
            "org.freedesktop.portal.Desktop",
            "--object-path",
            "/org/freedesktop/portal/settings",
            "--method",
            "org.freedesktop.DBus.Properties.Get",
            "org.freedesktop.appearance",
            "color-scheme",
        ])
        .output()
        .ok()?;
    let text = String::from_utf8_lossy(&output.stdout);
    portal_dark_from_gdbus_output(&text)
}

fn gsettings_get(key: &str) -> Option<String> {
    let output = Command::new("gsettings")
        .args(["get", "org.gnome.desktop.interface", key])
        .output()
        .ok()?;
    Some(String::from_utf8_lossy(&output.stdout).into_owned())
}

fn gsettings_dark() -> Option<bool> {
    let text = gsettings_get("color-scheme")?;
    if text.contains("prefer-dark") {
        Some(true)
    } else if text.contains("prefer-light") {
        Some(false)
    } else {
        None
    }
}

fn gtk_theme_dark() -> Option<bool> {
    let text = gsettings_get("gtk-theme")?.to_lowercase();
    if text.contains("dark") {
        Some(true)
    } else if !text.is_empty() {
        Some(false)
    } else {
        None
    }
}

pub fn detect() -> ThemeChoice {
    let palette_path = qt6ct_palette_path();
    let palette_text = palette_path
        .as_ref()
        .and_then(|p| fs::read_to_string(p).ok())
        .unwrap_or_default();
    let palette = parse_palette_colors(&palette_text);
    let modified = palette_path
        .as_ref()
        .and_then(|p| fs::metadata(p).ok())
        .and_then(|m| m.modified().ok());

    let by_name = palette_path
        .as_ref()
        .and_then(|p| p.file_name())
        .map(|n| n.to_string_lossy().to_lowercase())
        .and_then(|name| {
            if name.contains("latte") || name.contains("light") {
                Some(false)
            } else if name.contains("mocha") || name.contains("dark") {
                Some(true)
            } else {
                None
            }
        })
        .map(|dark| (dark, "palette-name"));
    let (dark, source) = portal_dark()
        .map(|dark| (dark, "portal"))
        .or(by_name)
        .or_else(|| gsettings_dark().map(|dark| (dark, "gsettings-scheme")))
        .or_else(|| gtk_theme_dark().map(|dark| (dark, "gsettings-theme")))
        .unwrap_or((true, "default-dark"));

    ThemeChoice {
        dark,
        palette,
        palette_path,
        palette_modified: modified,
        source: source.to_string(),
    }
}
