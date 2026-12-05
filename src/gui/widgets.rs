//! Widgets no estilo libadwaita: ícones desenhados, switch, listas em bloco.

use eframe::egui::{
    self, pos2, vec2, Color32, CornerRadius, CursorIcon, Frame, Margin, Painter, Pos2, Rect,
    Response, RichText, Sense, Shape, Stroke, Ui, Vec2,
};

use super::theme::Palette;

/// Ícones simbólicos desenhados com primitivas (nada de emoji).
#[derive(Clone, Copy)]
pub enum Icon {
    Plus,
    Menu,
    Kebab,
    Close,
    Handle,
    Warning,
    Folder,
}

pub fn paint_icon(painter: &Painter, icon: Icon, c: Pos2, color: Color32) {
    let s = Stroke::new(1.8, color);
    match icon {
        Icon::Plus => {
            painter.line_segment([c - vec2(7.0, 0.0), c + vec2(7.0, 0.0)], s);
            painter.line_segment([c - vec2(0.0, 7.0), c + vec2(0.0, 7.0)], s);
        }
        Icon::Menu => {
            for dy in [-5.0, 0.0, 5.0] {
                painter.line_segment([c + vec2(-7.0, dy), c + vec2(7.0, dy)], s);
            }
        }
        Icon::Kebab => {
            for dy in [-5.5, 0.0, 5.5] {
                painter.circle_filled(c + vec2(0.0, dy), 1.9, color);
            }
        }
        Icon::Close => {
            let s = Stroke::new(1.6, color);
            painter.line_segment([c + vec2(-4.0, -4.0), c + vec2(4.0, 4.0)], s);
            painter.line_segment([c + vec2(4.0, -4.0), c + vec2(-4.0, 4.0)], s);
        }
        Icon::Handle => {
            for dx in [-2.75, 2.75] {
                for dy in [-5.5, 0.0, 5.5] {
                    painter.circle_filled(c + vec2(dx, dy), 1.4, color);
                }
            }
        }
        Icon::Warning => {
            let pts = vec![c + vec2(0.0, -7.5), c + vec2(8.0, 6.5), c + vec2(-8.0, 6.5)];
            painter.add(Shape::convex_polygon(pts, color, Stroke::new(1.5, color)));
            let ink = Color32::from_rgb(0x24, 0x24, 0x24);
            painter.line_segment(
                [c + vec2(0.0, -3.0), c + vec2(0.0, 1.8)],
                Stroke::new(1.8, ink),
            );
            painter.circle_filled(c + vec2(0.0, 4.3), 1.1, ink);
        }
        Icon::Folder => {
            let r = Rect::from_center_size(c, vec2(64.0, 48.0));
            let tab = Rect::from_min_size(r.min - vec2(0.0, 6.0), vec2(26.0, 14.0));
            painter.rect_filled(tab, 4.0, color.gamma_multiply(0.7));
            painter.rect_filled(r, 6.0, color);
        }
    }
}

/// Botão plano com ícone (estilo `.flat` do GTK).
pub fn icon_button(ui: &mut Ui, icon: Icon, tip: &str, p: Palette) -> Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(34.0), Sense::click());
    if resp.hovered() || resp.is_pointer_button_down_on() {
        let fill = if resp.is_pointer_button_down_on() {
            p.button_hover.gamma_multiply(1.1)
        } else {
            p.button_hover
        };
        ui.painter().rect_filled(rect, 8.0, fill);
    }
    paint_icon(ui.painter(), icon, rect.center(), p.text);
    resp.on_hover_text(tip)
        .on_hover_cursor(CursorIcon::PointingHand)
}

/// Botão de fechar da barra de título (círculo cinza).
pub fn close_button(ui: &mut Ui, p: Palette) -> Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(34.0), Sense::click());
    let fill = match (p.dark, resp.hovered()) {
        (true, false) => p.button,
        (true, true) => p.button_hover,
        (false, false) => p.button_hover,
        (false, true) => Color32::from_rgb(0xD2, 0xD2, 0xD2),
    };
    ui.painter().circle_filled(rect.center(), 11.0, fill);
    paint_icon(ui.painter(), Icon::Close, rect.center(), p.text);
    resp.on_hover_text("Fechar")
}

/// Interruptor no estilo GTK4.
pub fn switch(ui: &mut Ui, on: &mut bool, p: Palette) -> Response {
    let (rect, mut response) = ui.allocate_exact_size(vec2(48.0, 26.0), Sense::click());
    if response.clicked() {
        *on = !*on;
        response.mark_changed();
    }
    if ui.is_rect_visible(rect) {
        let t = ui.ctx().animate_bool_responsive(response.id, *on);
        let mut bg = p.switch_off.lerp_to_gamma(p.accent, t);
        if response.hovered() {
            bg = bg.lerp_to_gamma(Color32::WHITE, 0.06);
        }
        let radius = rect.height() / 2.0;
        ui.painter().rect_filled(rect, radius, bg);
        let x = egui::lerp((rect.left() + radius)..=(rect.right() - radius), t);
        let knob = pos2(x, rect.center().y);
        ui.painter().circle_filled(
            knob + vec2(0.0, 0.8),
            radius - 3.0,
            Color32::from_black_alpha(45),
        );
        ui.painter()
            .circle_filled(knob, radius - 3.0, Color32::from_rgb(0xFA, 0xFA, 0xFA));
    }
    response.on_hover_cursor(CursorIcon::PointingHand)
}

/// Container de lista em bloco (`.boxed-list`).
pub fn boxed_list(p: Palette) -> Frame {
    let f = Frame::new()
        .fill(p.card)
        .corner_radius(CornerRadius::same(12))
        .inner_margin(Margin::ZERO);
    if p.dark {
        f
    } else {
        f.stroke(Stroke::new(1.0, p.card_stroke))
    }
}

/// Divisória horizontal entre linhas de uma lista.
pub fn row_separator(ui: &mut Ui, p: Palette) {
    let r = ui.max_rect();
    let y = ui.cursor().top();
    ui.painter()
        .hline(r.left()..=r.right(), y, Stroke::new(1.0, p.separator));
}

/// Botão cinza padrão do GTK (`Adicionar`, `Cancelar`…).
pub fn button(ui: &mut Ui, text: &str, p: Palette) -> Response {
    ui.add(
        egui::Button::new(RichText::new(text).color(p.text))
            .fill(p.button)
            .corner_radius(CornerRadius::same(8))
            .min_size(vec2(0.0, 34.0)),
    )
    .on_hover_cursor(CursorIcon::PointingHand)
}

/// Botão de ação principal (`.suggested-action`).
pub fn suggested_button(ui: &mut Ui, text: &str, p: Palette) -> Response {
    ui.add(
        egui::Button::new(RichText::new(text).color(Color32::WHITE).strong())
            .fill(p.accent)
            .corner_radius(CornerRadius::same(8))
            .min_size(vec2(0.0, 34.0)),
    )
    .on_hover_cursor(CursorIcon::PointingHand)
}

/// Item de menu (texto à esquerda, ocupando a largura toda).
pub fn menu_item(ui: &mut Ui, text: &str, color: Option<Color32>) -> Response {
    let mut t = RichText::new(text);
    if let Some(c) = color {
        t = t.color(c);
    }
    ui.add(
        egui::Button::new(t)
            .frame_when_inactive(false)
            .min_size(vec2(210.0, 32.0)),
    )
}

/// Título de seção + legenda (como `AdwPreferencesGroup`).
pub fn group_header(ui: &mut Ui, title: &str, caption: &str, p: Palette) {
    ui.label(RichText::new(title).heading());
    ui.add_space(-3.0);
    ui.label(RichText::new(caption).color(p.dim).small());
    ui.add_space(8.0);
}
