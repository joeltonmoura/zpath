//! Visual no estilo GNOME/libadwaita: paletas, espaçamento e fontes.

use std::fs;
use std::sync::Arc;

use eframe::egui::{
    self, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Margin, Shadow,
    Stroke, TextStyle, Vec2, Visuals,
};

/// Família usada para títulos (semibold/bold, se disponível no sistema).
pub const BOLD: &str = "zpath-bold";

/// Cores do tema (inspiradas na paleta do libadwaita).
#[derive(Clone, Copy)]
pub struct Palette {
    pub dark: bool,
    pub window: Color32,
    pub header: Color32,
    pub card: Color32,
    pub card_stroke: Color32,
    pub separator: Color32,
    pub text: Color32,
    pub dim: Color32,
    pub accent: Color32,
    pub accent_text: Color32,
    pub button: Color32,
    pub button_hover: Color32,
    pub switch_off: Color32,
    pub warn: Color32,
    pub destructive: Color32,
    pub success: Color32,
    pub code: Color32,
    pub toast: Color32,
    pub banner: Color32,
}

impl Palette {
    pub fn dark() -> Self {
        Self {
            dark: true,
            window: Color32::from_rgb(0x24, 0x24, 0x24),
            header: Color32::from_rgb(0x2E, 0x2E, 0x2E),
            card: Color32::from_rgb(0x33, 0x33, 0x33),
            card_stroke: Color32::from_rgb(0x2B, 0x2B, 0x2B),
            separator: Color32::from_rgb(0x28, 0x28, 0x28),
            text: Color32::from_rgb(0xFF, 0xFF, 0xFF),
            dim: Color32::from_rgb(0x9A, 0x9A, 0x9A),
            accent: Color32::from_rgb(0x35, 0x84, 0xE4),
            accent_text: Color32::from_rgb(0x78, 0xAE, 0xED),
            button: Color32::from_rgb(0x45, 0x45, 0x45),
            button_hover: Color32::from_rgb(0x50, 0x50, 0x50),
            switch_off: Color32::from_rgb(0x5A, 0x5A, 0x5A),
            warn: Color32::from_rgb(0xE5, 0xC5, 0x42),
            destructive: Color32::from_rgb(0xFF, 0x7B, 0x63),
            success: Color32::from_rgb(0x8F, 0xF0, 0xA4),
            code: Color32::from_rgb(0x1E, 0x1E, 0x1E),
            toast: Color32::from_rgb(0x45, 0x45, 0x45),
            banner: Color32::from_rgb(0x2A, 0x3A, 0x52),
        }
    }

    pub fn light() -> Self {
        Self {
            dark: false,
            window: Color32::from_rgb(0xFA, 0xFA, 0xFA),
            header: Color32::from_rgb(0xEB, 0xEB, 0xEB),
            card: Color32::WHITE,
            card_stroke: Color32::from_rgb(0xDE, 0xDE, 0xDE),
            separator: Color32::from_rgb(0xE8, 0xE8, 0xE8),
            text: Color32::from_rgb(0x2E, 0x2E, 0x2E),
            dim: Color32::from_rgb(0x77, 0x77, 0x77),
            accent: Color32::from_rgb(0x35, 0x84, 0xE4),
            accent_text: Color32::from_rgb(0x1C, 0x71, 0xD8),
            button: Color32::from_rgb(0xEB, 0xEB, 0xEB),
            button_hover: Color32::from_rgb(0xE0, 0xE0, 0xE0),
            switch_off: Color32::from_rgb(0xD4, 0xD4, 0xD4),
            warn: Color32::from_rgb(0x9C, 0x6E, 0x03),
            destructive: Color32::from_rgb(0xC0, 0x1C, 0x28),
            success: Color32::from_rgb(0x1B, 0x85, 0x53),
            code: Color32::from_rgb(0xF0, 0xF0, 0xF0),
            toast: Color32::from_rgb(0x30, 0x30, 0x30),
            banner: Color32::from_rgb(0xD9, 0xE7, 0xF8),
        }
    }

    pub fn of(ctx: &egui::Context) -> Self {
        if ctx.global_style().visuals.dark_mode {
            Self::dark()
        } else {
            Self::light()
        }
    }
}

fn visuals(p: Palette) -> Visuals {
    let mut v = if p.dark {
        Visuals::dark()
    } else {
        Visuals::light()
    };
    let r = CornerRadius::same(8);

    v.override_text_color = Some(p.text);
    v.panel_fill = p.window;
    v.window_fill = p.card;
    v.window_stroke = Stroke::new(1.0, p.card_stroke);
    v.window_corner_radius = CornerRadius::same(14);
    v.window_shadow = Shadow {
        offset: [0, 8],
        blur: 28,
        spread: 0,
        color: Color32::from_black_alpha(if p.dark { 120 } else { 50 }),
    };
    v.popup_shadow = Shadow {
        offset: [0, 4],
        blur: 16,
        spread: 0,
        color: Color32::from_black_alpha(if p.dark { 110 } else { 40 }),
    };
    v.menu_corner_radius = CornerRadius::same(12);
    v.extreme_bg_color = p.code;
    v.text_edit_bg_color = Some(if p.dark { p.button } else { p.card });
    v.faint_bg_color = p.card;
    v.hyperlink_color = p.accent_text;
    v.warn_fg_color = p.warn;
    v.error_fg_color = p.destructive;
    v.selection.bg_fill = p.accent.gamma_multiply(0.5);
    v.selection.stroke = Stroke::new(2.0, p.accent);

    let w = &mut v.widgets;
    for wv in [
        &mut w.noninteractive,
        &mut w.inactive,
        &mut w.hovered,
        &mut w.active,
        &mut w.open,
    ] {
        wv.corner_radius = r;
        wv.expansion = 0.0;
    }
    w.noninteractive.bg_stroke = Stroke::new(1.0, p.separator);
    w.noninteractive.fg_stroke = Stroke::new(1.0, p.text);
    w.inactive.weak_bg_fill = p.button;
    w.inactive.bg_fill = p.button;
    w.inactive.bg_stroke = Stroke::NONE;
    w.inactive.fg_stroke = Stroke::new(1.0, p.text);
    w.hovered.weak_bg_fill = p.button_hover;
    w.hovered.bg_fill = p.button_hover;
    w.hovered.bg_stroke = Stroke::NONE;
    w.hovered.fg_stroke = Stroke::new(1.0, p.text);
    w.active.weak_bg_fill = p.button_hover.gamma_multiply(0.9);
    w.active.bg_fill = p.button_hover;
    w.active.bg_stroke = Stroke::NONE;
    w.active.fg_stroke = Stroke::new(1.0, p.text);
    w.open.weak_bg_fill = p.button_hover;
    w.open.bg_fill = p.button_hover;
    w.open.bg_stroke = Stroke::NONE;
    v
}

/// Configura estilos de ambos os temas e fontes. Chamado uma vez.
pub fn setup(ctx: &egui::Context) {
    install_fonts(ctx);

    for (theme, pal) in [
        (egui::Theme::Dark, Palette::dark()),
        (egui::Theme::Light, Palette::light()),
    ] {
        ctx.style_mut_of(theme, |style| {
            style.visuals = visuals(pal);
            let s = &mut style.spacing;
            s.item_spacing = Vec2::new(8.0, 6.0);
            s.button_padding = Vec2::new(14.0, 6.0);
            s.interact_size.y = 34.0;
            s.window_margin = Margin::same(20);
            s.menu_margin = Margin::same(6);

            let body = FontFamily::Proportional;
            style.text_styles = [
                (
                    TextStyle::Heading,
                    FontId::new(15.0, FontFamily::Name(BOLD.into())),
                ),
                (TextStyle::Body, FontId::new(15.0, body.clone())),
                (TextStyle::Button, FontId::new(15.0, body.clone())),
                (TextStyle::Small, FontId::new(13.0, body)),
                (
                    TextStyle::Monospace,
                    FontId::new(13.0, FontFamily::Monospace),
                ),
            ]
            .into();
        });
    }
}

/// Pastas onde procurar fontes do sistema (inclui o caminho usado dentro
/// de containers/toolbox).
const FONT_DIRS: &[&str] = &[
    "/usr/share/fonts",
    "/usr/local/share/fonts",
    "/run/host/fonts",
];

/// Arquivos candidatos em ordem de preferência.
const SANS: &[&str] = &[
    "opentype/fira/FiraSans-Regular.otf",
    "truetype/fira/FiraSans-Regular.ttf",
    "truetype/adwaita-sans/AdwaitaSans-Regular.ttf",
    "opentype/inter/Inter-Regular.otf",
    "truetype/inter/Inter-Regular.ttf",
    "opentype/cantarell/Cantarell-Regular.otf",
    "truetype/open-sans/OpenSans-Regular.ttf",
    "truetype/noto/NotoSans-Regular.ttf",
    "truetype/ubuntu/Ubuntu-R.ttf",
];
const SANS_BOLD: &[&str] = &[
    "opentype/fira/FiraSans-SemiBold.otf",
    "truetype/fira/FiraSans-SemiBold.ttf",
    "opentype/inter/Inter-SemiBold.otf",
    "truetype/inter/Inter-SemiBold.ttf",
    "opentype/cantarell/Cantarell-Bold.otf",
    "truetype/open-sans/OpenSans-SemiBold.ttf",
    "truetype/noto/NotoSans-SemiBold.ttf",
    "truetype/ubuntu/Ubuntu-M.ttf",
];
const MONO: &[&str] = &[
    "opentype/fira/FiraMono-Regular.otf",
    "truetype/fira/FiraMono-Regular.ttf",
    "truetype/adwaita-mono/AdwaitaMono-Regular.ttf",
    "truetype/jetbrains-mono/JetBrainsMono-Regular.ttf",
    "truetype/noto/NotoSansMono-Regular.ttf",
    "truetype/dejavu/DejaVuSansMono.ttf",
];

fn find_font(candidates: &[&str]) -> Option<Vec<u8>> {
    candidates.iter().find_map(|rel| {
        FONT_DIRS
            .iter()
            .find_map(|dir| fs::read(std::path::Path::new(dir).join(rel)).ok())
    })
}

/// Usa fontes do sistema quando disponíveis; mantém as do egui como fallback.
fn install_fonts(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    let defaults_prop = fonts
        .families
        .get(&FontFamily::Proportional)
        .cloned()
        .unwrap_or_default();

    let mut add = |name: &str, family: FontFamily, data: Option<Vec<u8>>| {
        if let Some(bytes) = data {
            fonts
                .font_data
                .insert(name.to_string(), Arc::new(FontData::from_owned(bytes)));
            fonts
                .families
                .entry(family)
                .or_default()
                .insert(0, name.to_string());
        }
    };
    add("sys-sans", FontFamily::Proportional, find_font(SANS));
    add("sys-mono", FontFamily::Monospace, find_font(MONO));

    // A família de títulos precisa sempre existir (o egui entra em pânico
    // com famílias desconhecidas); sem fonte bold, usa a proporcional.
    let mut bold = fonts
        .families
        .get(&FontFamily::Proportional)
        .cloned()
        .unwrap_or(defaults_prop);
    if let Some(bytes) = find_font(SANS_BOLD) {
        fonts
            .font_data
            .insert("sys-bold".into(), Arc::new(FontData::from_owned(bytes)));
        bold.insert(0, "sys-bold".into());
    }
    fonts.families.insert(FontFamily::Name(BOLD.into()), bold);

    ctx.set_fonts(fonts);
}
