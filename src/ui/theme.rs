use crate::infra::theme::ThemeChoice;
use egui::{Color32, Visuals};

#[derive(Debug, Clone, Copy)]
pub struct Palette {
    pub dark: bool,
    pub panel: Color32,
    pub surface: Color32,
    pub text: Color32,
    pub muted: Color32,
    pub blue: Color32,
    pub green: Color32,
    pub red: Color32,
    pub peach: Color32,
    pub yellow: Color32,
}

fn rgb(c: [u8; 3]) -> Color32 {
    Color32::from_rgb(c[0], c[1], c[2])
}

fn pick(palette: &[[u8; 3]], index: usize, fallback: [u8; 3]) -> [u8; 3] {
    palette.get(index).copied().unwrap_or(fallback)
}

pub fn palette_from(choice: &ThemeChoice) -> Palette {
    let p = &choice.palette;
    if choice.dark {
        Palette {
            dark: true,
            panel: rgb(pick(p, 10, [0x18, 0x18, 0x25])),
            surface: rgb(pick(p, 4, [0x31, 0x32, 0x44])),
            text: rgb(pick(p, 6, [0xcd, 0xd6, 0xf4])),
            muted: rgb(pick(p, 11, [0x7f, 0x84, 0x9c])),
            blue: rgb(pick(p, 12, [0x89, 0xb4, 0xfa])),
            green: rgb([0xa6, 0xe3, 0xa1]),
            red: rgb(pick(p, 15, [0xf3, 0x8b, 0xa8])),
            peach: rgb([0xfa, 0xb3, 0x87]),
            yellow: rgb([0xf9, 0xe2, 0xaf]),
        }
    } else {
        Palette {
            dark: false,
            panel: rgb(pick(p, 10, [0xe6, 0xe9, 0xef])),
            surface: rgb(pick(p, 4, [0xbc, 0xc0, 0xcc])),
            text: rgb(pick(p, 6, [0x4c, 0x4f, 0x69])),
            muted: rgb(pick(p, 11, [0x9c, 0xa0, 0xb0])),
            blue: rgb(pick(p, 12, [0x1e, 0x66, 0xf5])),
            green: rgb([0x40, 0xa0, 0x2b]),
            red: rgb(pick(p, 15, [0xd2, 0x0f, 0x39])),
            peach: rgb([0xfe, 0x64, 0x0b]),
            yellow: rgb([0xdf, 0x8e, 0x1d]),
        }
    }
}

pub fn build_visuals(palette: &Palette) -> Visuals {
    let mut visuals = if palette.dark {
        Visuals::dark()
    } else {
        Visuals::light()
    };
    visuals.panel_fill = palette.panel;
    visuals.window_fill = palette.surface;
    visuals.extreme_bg_color = palette.panel;
    visuals.override_text_color = Some(palette.text);
    visuals.selection.bg_fill = palette.blue;
    visuals.selection.stroke.color = palette.blue;
    visuals.hyperlink_color = palette.blue;
    visuals.widgets.noninteractive.bg_fill = palette.surface;
    visuals.widgets.noninteractive.weak_bg_fill = palette.surface;
    visuals.widgets.noninteractive.fg_stroke.color = palette.text;
    visuals.widgets.inactive.bg_fill = palette.surface;
    visuals.widgets.inactive.weak_bg_fill = palette.surface;
    visuals.widgets.inactive.fg_stroke.color = palette.text;
    visuals.widgets.hovered.bg_fill = palette.muted;
    visuals.widgets.hovered.weak_bg_fill = palette.muted;
    visuals.widgets.hovered.fg_stroke.color = palette.text;
    visuals.widgets.active.bg_fill = palette.blue;
    visuals.widgets.active.fg_stroke.color = palette.text;
    visuals.widgets.open.bg_fill = palette.muted;
    visuals.faint_bg_color = palette.surface;
    visuals.grid.striped = true;
    visuals.table.striped = true;
    visuals
}
