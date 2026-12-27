use egui::{Color32, CornerRadius, FontData, FontDefinitions, FontFamily, Stroke, Visuals};
use std::fs;
use std::sync::Arc;

pub const BG_BASE: Color32 = Color32::from_rgb(15, 17, 23); // #0F1117
pub const BG_CARD: Color32 = Color32::from_rgb(23, 27, 36); // #171B24
pub const BG_INPUT: Color32 = Color32::from_rgb(18, 21, 29);
pub const BORDER: Color32 = Color32::from_rgb(38, 44, 58); // #262C3A
pub const TEXT_PRIMARY: Color32 = Color32::from_rgb(234, 238, 245);
pub const TEXT_MUTED: Color32 = Color32::from_rgb(148, 160, 180);

pub const ACCENT_CS2: Color32 = Color32::from_rgb(34, 211, 238); // #22D3EE
pub const ACCENT_LOL: Color32 = Color32::from_rgb(245, 158, 11); // #F59E0B
pub const ACCENT_OK: Color32 = Color32::from_rgb(16, 185, 129); // #10B981
pub const ACCENT_ERR: Color32 = Color32::from_rgb(239, 68, 68); // #EF4444

pub fn apply_theme(ctx: &egui::Context) {
    install_cyrillic_fonts(ctx);

    let mut visuals = Visuals::dark();
    visuals.window_fill = BG_BASE;
    visuals.panel_fill = BG_BASE;
    visuals.faint_bg_color = BG_CARD;
    visuals.extreme_bg_color = BG_INPUT;

    visuals.widgets.noninteractive.bg_fill = BG_CARD;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, BORDER);
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, TEXT_PRIMARY);
    visuals.widgets.noninteractive.corner_radius = CornerRadius::same(8);

    visuals.widgets.inactive.bg_fill = Color32::from_rgb(31, 37, 50);
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, BORDER);
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, TEXT_PRIMARY);
    visuals.widgets.inactive.corner_radius = CornerRadius::same(6);

    visuals.widgets.hovered.bg_fill = Color32::from_rgb(44, 52, 70);
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, ACCENT_CS2);
    visuals.widgets.hovered.corner_radius = CornerRadius::same(6);

    visuals.widgets.active.bg_fill = Color32::from_rgb(26, 62, 76);
    visuals.widgets.active.bg_stroke = Stroke::new(1.0_f32, ACCENT_CS2);
    visuals.widgets.active.corner_radius = CornerRadius::same(6);

    visuals.selection.bg_fill = Color32::from_rgb(16, 86, 102);
    visuals.selection.stroke = Stroke::new(1.0_f32, ACCENT_CS2);

    ctx.set_visuals(visuals);

    let mut style = (*ctx.style()).clone();
    style.spacing.item_spacing = egui::vec2(8.0, 8.0);
    style.spacing.button_padding = egui::vec2(10.0, 6.0);
    ctx.set_style(style);
}

fn load_first_existing(paths: &[&str]) -> Option<Vec<u8>> {
    for p in paths {
        if let Ok(bytes) = fs::read(p) {
            return Some(bytes);
        }
    }
    None
}

fn install_cyrillic_fonts(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();

    let sans_candidates: &[&str] = if cfg!(target_os = "windows") {
        &[
            r"C:\Windows\Fonts\segoeui.ttf",
            r"C:\Windows\Fonts\arial.ttf",
            r"C:\Windows\Fonts\calibri.ttf",
        ]
    } else {
        &[
            "/usr/share/fonts/liberation-sans-fonts/LiberationSans-Regular.ttf",
            "/usr/share/fonts/google-noto/NotoSans-Regular.ttf",
            "/usr/share/fonts/dejavu-sans-fonts/DejaVuSans.ttf",
            "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
            "/usr/share/fonts/google-noto-vf/NotoSans[wght].ttf",
        ]
    };

    let mono_candidates: &[&str] = if cfg!(target_os = "windows") {
        &[
            r"C:\Windows\Fonts\consola.ttf",
            r"C:\Windows\Fonts\cour.ttf",
        ]
    } else {
        &[
            "/usr/share/fonts/liberation-mono-fonts/LiberationMono-Regular.ttf",
            "/usr/share/fonts/dejavu-sans-mono-fonts/DejaVuSansMono.ttf",
            "/usr/share/fonts/truetype/dejavu/DejaVuSansMono.ttf",
            "/usr/share/fonts/google-noto-vf/NotoSansMono[wght].ttf",
        ]
    };

    if let Some(bytes) = load_first_existing(sans_candidates) {
        fonts
            .font_data
            .insert("sys_sans".to_owned(), Arc::new(FontData::from_owned(bytes)));
        fonts
            .families
            .entry(FontFamily::Proportional)
            .or_default()
            .insert(0, "sys_sans".to_owned());
    }

    if let Some(bytes) = load_first_existing(mono_candidates) {
        fonts
            .font_data
            .insert("sys_mono".to_owned(), Arc::new(FontData::from_owned(bytes)));
        fonts
            .families
            .entry(FontFamily::Monospace)
            .or_default()
            .insert(0, "sys_mono".to_owned());
    }

    ctx.set_fonts(fonts);
}

pub fn card_frame(accent: Color32) -> egui::Frame {
    egui::Frame::new()
        .fill(BG_CARD)
        .stroke(Stroke::new(1.0_f32, accent.gamma_multiply(0.35)))
        .corner_radius(CornerRadius::same(10))
        .inner_margin(egui::Margin::same(14))
        .outer_margin(egui::Margin::same(0))
        .shadow(egui::Shadow::NONE)
}
