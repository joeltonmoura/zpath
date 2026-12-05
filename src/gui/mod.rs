//! Interface gráfica (eframe/egui) no estilo GNOME/libadwaita.

#[cfg(debug_assertions)]
mod devshot;
mod theme;
mod widgets;

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use anyhow::{anyhow, Result};
use eframe::egui::{
    self, vec2, Align, Align2, Color32, CornerRadius, CursorIcon, FontFamily, FontId, Frame, Id,
    Key, Layout, Margin, Rect, RectAlign, ResizeDirection, RichText, ScrollArea, Sense, Stroke,
    StrokeKind, UiBuilder, ViewportCommand,
};

use crate::config::{self, absolutize, tildify, AppPaths, Config, Entry};
use crate::detect::{self, Health, Suggestion};
use crate::zsh;
use theme::Palette;
use widgets::Icon;

const HEADER_H: f32 = 47.0;
const BANNER_H: f32 = 50.0;
const CONTENT_MAX_W: f32 = 620.0;

pub fn run() -> Result<()> {
    let paths = AppPaths::detect()?;
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("zpath")
            .with_app_id("zpath")
            .with_decorations(false)
            .with_transparent(true)
            .with_inner_size([520.0, 700.0])
            .with_min_inner_size([400.0, 420.0]),
        renderer: renderer(),
        ..Default::default()
    };
    eframe::run_native(
        "zpath",
        options,
        Box::new(move |cc| {
            theme::setup(&cc.egui_ctx);
            Ok(Box::new(ZpathApp::new(paths, &cc.egui_ctx)))
        }),
    )
    .map_err(|e| anyhow!("falha ao abrir a interface: {e}"))
}

/// OpenGL (glow) é o padrão por ser o mais compatível entre drivers no Linux;
/// `ZPATH_RENDERER=wgpu` usa o wgpu (Vulkan) no lugar.
fn renderer() -> eframe::Renderer {
    match std::env::var("ZPATH_RENDERER").as_deref() {
        Ok("wgpu") => eframe::Renderer::Wgpu,
        _ => eframe::Renderer::Glow,
    }
}

struct Toast {
    text: String,
    undo: Option<(usize, Entry)>,
    born: Instant,
}

impl Toast {
    const LIFETIME: Duration = Duration::from_millis(4500);
}

enum Dialog {
    Rename { index: usize, text: String },
    Preview,
}

enum RowAction {
    Up(usize),
    Down(usize),
    Move { from: usize, to: usize },
    Remove(usize),
    Rename(usize),
    CopyPath(usize),
    Open(usize),
    Toggled,
}

struct ZpathApp {
    paths: AppPaths,
    cfg: Config,
    integrated: bool,
    suggestions: Vec<Suggestion>,
    health: HashMap<String, Health>,
    health_at: Instant,
    toast: Option<Toast>,
    dialog: Option<Dialog>,
    dragging: Option<usize>,
    row_rects: Vec<Rect>,
    frame_no: u64,
}

impl ZpathApp {
    fn new(paths: AppPaths, ctx: &egui::Context) -> Self {
        let (cfg, toast) = match Config::load(&paths.config_file) {
            Ok(cfg) => (cfg, None),
            Err(e) => (
                Config::default(),
                Some(Toast {
                    text: format!("Erro ao ler a config: {e:#}"),
                    undo: None,
                    born: Instant::now(),
                }),
            ),
        };
        apply_theme(ctx, cfg.ui.theme);
        // Atualiza o paths.zsh se ele foi gerado por uma versão antiga.
        let toast = match zsh::refresh_paths_file(&cfg, &paths) {
            Err(e) => Some(Toast {
                text: format!("Erro ao atualizar o paths.zsh: {e:#}"),
                undo: None,
                born: Instant::now(),
            }),
            Ok(_) => toast,
        };
        let mut app = Self {
            integrated: false,
            cfg,
            paths,
            suggestions: Vec::new(),
            health: HashMap::new(),
            health_at: Instant::now(),
            toast,
            dialog: None,
            dragging: None,
            row_rects: Vec::new(),
            frame_no: 0,
        };
        app.refresh();
        app
    }

    fn refresh(&mut self) {
        self.suggestions = detect::suggestions(&self.paths.home, &self.cfg);
        self.health = self
            .cfg
            .entries
            .iter()
            .map(|e| (e.path.clone(), detect::health(Path::new(&e.path))))
            .collect();
        self.health_at = Instant::now();
        self.integrated = zsh::check_integration(&self.paths);
    }

    fn toast(&mut self, text: impl Into<String>) {
        self.toast = Some(Toast {
            text: text.into(),
            undo: None,
            born: Instant::now(),
        });
    }

    /// Salva tudo imediatamente (como os apps GNOME: sem botão "Salvar").
    fn persist(&mut self) -> bool {
        match zsh::save_all(&mut self.cfg, &self.paths) {
            Ok(_) => {
                self.refresh();
                true
            }
            Err(e) => {
                self.toast(format!("Erro ao salvar: {e:#}"));
                false
            }
        }
    }

    fn persist_with_toast(&mut self) {
        let was_integrated = self.integrated;
        if self.persist() {
            let hint = if was_integrated {
                zsh::RELOAD_HINT
            } else {
                zsh::FIRST_TIME_HINT
            };
            self.toast(format!("Salvo! {hint}"));
        }
    }

    fn integrate(&mut self) {
        let res =
            zsh::integrate(&self.paths).and_then(|_| zsh::write_paths_file(&self.cfg, &self.paths));
        match res {
            Ok(()) => {
                self.integrated = zsh::check_integration(&self.paths);
                self.toast(format!("Integrado ao zsh! {}", zsh::FIRST_TIME_HINT));
            }
            Err(e) => self.toast(format!("Erro ao integrar: {e:#}")),
        }
    }

    fn set_theme(&mut self, ctx: &egui::Context, t: config::Theme) {
        self.cfg.ui.theme = t;
        apply_theme(ctx, t);
        if let Err(e) = self.cfg.save(&self.paths.config_file) {
            self.toast(format!("Erro ao salvar tema: {e:#}"));
        }
    }

    fn add_path(&mut self, path: &Path, alias: Option<String>) {
        let abs = match absolutize(&path.to_string_lossy(), &self.paths.home) {
            Ok(p) => p,
            Err(e) => return self.toast(format!("{e:#}")),
        };
        if !abs.is_dir() {
            return self.toast(format!("{} não é uma pasta", abs.display()));
        }
        match self.cfg.add(Entry::new(abs.to_string_lossy(), alias)) {
            Ok(()) => self.persist_with_toast(),
            Err(e) => self.toast(format!("{e:#}")),
        }
    }

    fn pick_folder(&mut self) {
        let picked = rfd::FileDialog::new()
            .set_title("Escolha uma pasta para o PATH")
            .set_directory(&self.paths.home)
            .pick_folder();
        if let Some(p) = picked {
            self.add_path(&p, None);
        }
    }

    fn apply(&mut self, action: RowAction, ctx: &egui::Context) {
        let len = self.cfg.entries.len();
        match action {
            RowAction::Up(i) if i > 0 && i < len => {
                self.cfg.entries.swap(i, i - 1);
                self.persist_with_toast();
            }
            RowAction::Down(i) if i + 1 < len => {
                self.cfg.entries.swap(i, i + 1);
                self.persist_with_toast();
            }
            RowAction::Move { from, to } if from < len && to < len && from != to => {
                let e = self.cfg.entries.remove(from);
                self.cfg.entries.insert(to, e);
                self.persist_with_toast();
            }
            RowAction::Remove(i) if i < len => {
                let e = self.cfg.entries.remove(i);
                let name = e.display_name();
                if self.persist() {
                    self.toast = Some(Toast {
                        text: format!("\"{name}\" removida do PATH"),
                        undo: Some((i, e)),
                        born: Instant::now(),
                    });
                }
            }
            RowAction::Rename(i) if i < len => {
                let text = self.cfg.entries[i].alias.clone().unwrap_or_default();
                self.dialog = Some(Dialog::Rename { index: i, text });
            }
            RowAction::CopyPath(i) if i < len => {
                ctx.copy_text(self.cfg.entries[i].path.clone());
                self.toast("Caminho copiado");
            }
            RowAction::Open(i) if i < len => {
                let path = self.cfg.entries[i].path.clone();
                if let Err(e) = std::process::Command::new("xdg-open").arg(&path).spawn() {
                    self.toast(format!("Não foi possível abrir a pasta: {e}"));
                }
            }
            RowAction::Toggled => self.persist_with_toast(),
            _ => {}
        }
    }

    // ------------------------------------------------------------ barra

    fn header_bar(&mut self, ui: &mut egui::Ui, rect: Rect, p: Palette, radius: u8) {
        let ctx = ui.ctx().clone();
        let painter = ui.painter();
        painter.rect_filled(
            rect,
            CornerRadius {
                nw: radius,
                ne: radius,
                sw: 0,
                se: 0,
            },
            p.header,
        );
        let line = if p.dark {
            Color32::from_black_alpha(90)
        } else {
            p.card_stroke
        };
        painter.hline(rect.x_range(), rect.bottom() - 0.5, Stroke::new(1.0, line));

        // Área arrastável: mover / maximizar com duplo clique.
        let drag = ui.interact(
            rect,
            ui.scope_id().with("titlebar"),
            Sense::click_and_drag(),
        );
        if drag.double_clicked() {
            let max = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
            ctx.send_viewport_cmd(ViewportCommand::Maximized(!max));
        } else if drag.drag_started() {
            ctx.send_viewport_cmd(ViewportCommand::StartDrag);
        }

        // Título centralizado.
        let c = rect.center();
        painter.text(
            c - vec2(0.0, 8.0),
            Align2::CENTER_CENTER,
            "zpath",
            FontId::new(15.0, FontFamily::Name(theme::BOLD.into())),
            p.text,
        );
        painter.text(
            c + vec2(0.0, 9.0),
            Align2::CENTER_CENTER,
            "Pastas do PATH",
            FontId::proportional(12.5),
            p.dim,
        );

        let inner = rect.shrink2(vec2(7.0, 0.0));
        ui.scope_builder(
            UiBuilder::new()
                .max_rect(inner)
                .layout(Layout::left_to_right(Align::Center)),
            |ui| {
                if widgets::icon_button(ui, Icon::Plus, "Adicionar pasta", p).clicked() {
                    self.pick_folder();
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    if widgets::close_button(ui, p).clicked() {
                        ctx.send_viewport_cmd(ViewportCommand::Close);
                    }
                    let menu = widgets::icon_button(ui, Icon::Menu, "Menu principal", p);
                    self.main_menu(&menu, &ctx, p);
                });
            },
        );
    }

    fn main_menu(&mut self, anchor: &egui::Response, ctx: &egui::Context, p: Palette) {
        egui::Popup::menu(anchor)
            .align(RectAlign::BOTTOM_END)
            .gap(4.0)
            .show(|ui| {
                if widgets::menu_item(ui, "Prévia do paths.zsh", None).clicked() {
                    self.dialog = Some(Dialog::Preview);
                }
                let dark = self.cfg.ui.theme == config::Theme::Dark;
                let label = if dark {
                    "Usar tema claro"
                } else {
                    "Usar tema escuro"
                };
                if widgets::menu_item(ui, label, None).clicked() {
                    let t = if dark {
                        config::Theme::Light
                    } else {
                        config::Theme::Dark
                    };
                    self.set_theme(ctx, t);
                }
                if widgets::menu_item(ui, "Procurar sugestões de novo", None).clicked() {
                    self.refresh();
                }
                if widgets::menu_item(ui, "Abrir pasta de configuração", None).clicked() {
                    let _ = std::process::Command::new("xdg-open")
                        .arg(&self.paths.config_dir)
                        .spawn();
                }
                ui.separator();
                if self.integrated {
                    ui.add_enabled(
                        false,
                        egui::Button::new(
                            RichText::new("✓ Integrado ao ~/.zshrc").color(p.success),
                        )
                        .frame_when_inactive(false)
                        .min_size(vec2(210.0, 32.0)),
                    );
                } else if widgets::menu_item(ui, "Integrar ao zsh", Some(p.accent_text)).clicked() {
                    self.integrate();
                }
            });
    }

    fn banner(&mut self, ui: &mut egui::Ui, rect: Rect, p: Palette) {
        ui.painter().rect_filled(rect, 0.0, p.banner);
        ui.scope_builder(
            UiBuilder::new()
                .max_rect(rect.shrink2(vec2(16.0, 0.0)))
                .layout(Layout::left_to_right(Align::Center)),
            |ui| {
                ui.label("O zsh ainda não carrega as pastas do zpath.");
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if widgets::suggested_button(ui, "Integrar ao zsh", p)
                        .on_hover_text(format!(
                            "Adiciona ao final do ~/.zshrc (com backup):\n{}\n{}",
                            zsh::MARKER,
                            zsh::SOURCE_LINE
                        ))
                        .clicked()
                    {
                        self.integrate();
                    }
                });
            },
        );
    }

    // ------------------------------------------------------------ conteúdo

    fn content(&mut self, ui: &mut egui::Ui, p: Palette) {
        let ctx = ui.ctx().clone();
        widgets::group_header(
            ui,
            "Pastas no PATH",
            "A primeira pasta ativa tem prioridade.",
            p,
        );

        if self.cfg.entries.is_empty() {
            self.empty_state(ui, p);
        } else {
            let mut actions = Vec::new();
            self.row_rects.clear();
            widgets::boxed_list(p).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.spacing_mut().item_spacing.y = 0.0;
                let len = self.cfg.entries.len();
                for i in 0..len {
                    if i > 0 {
                        widgets::row_separator(ui, p);
                    }
                    self.entry_row(ui, i, len, p, &mut actions);
                }
            });
            self.drag_feedback(ui, p, &mut actions);
            for a in actions {
                self.apply(a, &ctx);
            }
        }

        if !self.suggestions.is_empty() {
            ui.add_space(26.0);
            widgets::group_header(ui, "Sugestões", "Pastas encontradas neste computador.", p);
            self.suggestion_list(ui, p);
        }
    }

    fn empty_state(&mut self, ui: &mut egui::Ui, p: Palette) {
        ui.add_space(24.0);
        ui.vertical_centered(|ui| {
            let (r, _) = ui.allocate_exact_size(vec2(80.0, 70.0), Sense::hover());
            widgets::paint_icon(
                ui.painter(),
                Icon::Folder,
                r.center(),
                p.dim.gamma_multiply(0.6),
            );
            ui.add_space(8.0);
            ui.label(
                RichText::new("Nenhuma pasta ainda")
                    .font(FontId::new(20.0, FontFamily::Name(theme::BOLD.into()))),
            );
            ui.label(RichText::new("Escolha uma pasta para colocar no PATH do zsh.").color(p.dim));
            ui.add_space(10.0);
            if widgets::suggested_button(ui, "Adicionar pasta", p).clicked() {
                self.pick_folder();
            }
        });
        ui.add_space(12.0);
    }

    fn entry_row(
        &mut self,
        ui: &mut egui::Ui,
        i: usize,
        len: usize,
        p: Palette,
        actions: &mut Vec<RowAction>,
    ) {
        let health = self
            .health
            .get(&self.cfg.entries[i].path)
            .copied()
            .unwrap_or(Health::Ok);
        let shown_path = tildify(&self.cfg.entries[i].path, &self.paths.home);
        let full_path = self.cfg.entries[i].path.clone();
        let title = self.cfg.entries[i].display_name();
        let active = self.cfg.entries[i].active;

        let resp = ui.push_id(&full_path, |ui| {
            Frame::new()
                .inner_margin(Margin {
                    left: 4,
                    right: 10,
                    top: 9,
                    bottom: 9,
                })
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;
                        // Alça para arrastar.
                        let (hr, handle) = ui.allocate_exact_size(vec2(28.0, 40.0), Sense::drag());
                        let grabbing = self.dragging == Some(i);
                        let hc = if handle.hovered() || grabbing {
                            p.text
                        } else {
                            p.dim
                        };
                        widgets::paint_icon(ui.painter(), Icon::Handle, hr.center(), hc);
                        let cursor = if grabbing {
                            CursorIcon::Grabbing
                        } else {
                            CursorIcon::Grab
                        };
                        let handle = handle.on_hover_cursor(cursor);
                        if handle.drag_started() {
                            self.dragging = Some(i);
                        }

                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            let kebab = widgets::icon_button(ui, Icon::Kebab, "Mais opções", p);
                            row_menu(&kebab, i, len, p, actions);
                            ui.add_space(2.0);
                            if widgets::switch(ui, &mut self.cfg.entries[i].active, p)
                                .on_hover_text(if active { "Desativar" } else { "Ativar" })
                                .changed()
                            {
                                actions.push(RowAction::Toggled);
                            }
                            if let Some(msg) = row_problem(health) {
                                let (wr, w) =
                                    ui.allocate_exact_size(vec2(22.0, 22.0), Sense::hover());
                                widgets::paint_icon(
                                    ui.painter(),
                                    Icon::Warning,
                                    wr.center(),
                                    p.warn,
                                );
                                w.on_hover_text(msg);
                            }
                            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                                ui.vertical(|ui| {
                                    ui.spacing_mut().item_spacing.y = 2.0;
                                    if !active {
                                        ui.multiply_opacity(0.5);
                                    }
                                    ui.add(egui::Label::new(RichText::new(&title)).truncate());
                                    let sub = match row_problem(health) {
                                        Some(msg) => RichText::new(format!("{msg} · {shown_path}"))
                                            .color(p.warn),
                                        None => RichText::new(&shown_path).color(p.dim),
                                    };
                                    ui.add(egui::Label::new(sub.monospace()).truncate())
                                        .on_hover_text(&full_path);
                                });
                            });
                        });
                    });
                })
                .response
        });
        self.row_rects.push(resp.inner.rect);
    }

    /// Linha indicando onde a pasta arrastada vai cair.
    fn drag_feedback(&mut self, ui: &mut egui::Ui, p: Palette, actions: &mut Vec<RowAction>) {
        let Some(from) = self.dragging else { return };
        let Some(pointer) = ui.ctx().pointer_interact_pos() else {
            return;
        };
        let target = self
            .row_rects
            .iter()
            .filter(|r| r.center().y < pointer.y)
            .count();
        if let Some(r) = self.row_rects.get(from) {
            ui.painter()
                .rect_filled(*r, 0.0, p.accent.gamma_multiply(0.12));
        }
        let y = match target {
            0 => self.row_rects.first().map(|r| r.top()),
            t => self.row_rects.get(t - 1).map(|r| r.bottom()),
        };
        if let (Some(y), Some(first)) = (y, self.row_rects.first()) {
            ui.painter()
                .hline(first.x_range().shrink(8.0), y, Stroke::new(2.5, p.accent));
        }
        if ui.input(|i| i.pointer.any_released()) {
            let to = if target > from { target - 1 } else { target };
            actions.push(RowAction::Move { from, to });
            self.dragging = None;
        }
        ui.ctx().request_repaint();
    }

    fn suggestion_list(&mut self, ui: &mut egui::Ui, p: Palette) {
        let mut to_add: Option<Suggestion> = None;
        widgets::boxed_list(p).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 0.0;
            for (n, s) in self.suggestions.iter().enumerate() {
                if n > 0 {
                    widgets::row_separator(ui, p);
                }
                Frame::new()
                    .inner_margin(Margin::symmetric(14, 9))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal(|ui| {
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if widgets::button(ui, "Adicionar", p).clicked() {
                                    to_add = Some(s.clone());
                                }
                                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                                    ui.vertical(|ui| {
                                        ui.spacing_mut().item_spacing.y = 2.0;
                                        ui.add(egui::Label::new(&s.label).truncate());
                                        let path =
                                            tildify(&s.path.to_string_lossy(), &self.paths.home);
                                        ui.add(
                                            egui::Label::new(
                                                RichText::new(path).monospace().color(p.dim),
                                            )
                                            .truncate(),
                                        );
                                    });
                                });
                            });
                        });
                    });
            }
        });
        if let Some(s) = to_add {
            self.add_path(&s.path, Some(s.label));
        }
    }

    // ------------------------------------------------------------ diálogos

    fn dialogs(&mut self, ctx: &egui::Context, p: Palette) {
        let Some(dialog) = &mut self.dialog else {
            return;
        };
        let frame = Frame::new()
            .fill(if p.dark { p.header } else { p.card })
            .corner_radius(CornerRadius::same(14))
            .inner_margin(Margin::same(22))
            .shadow(ctx.global_style().visuals.window_shadow);
        let mut close = false;
        let mut commit: Option<(usize, String)> = None;

        let modal = match dialog {
            Dialog::Rename { index, text } => {
                let index = *index;
                let path = self
                    .cfg
                    .entries
                    .get(index)
                    .map(|e| tildify(&e.path, &self.paths.home))
                    .unwrap_or_default();
                egui::Modal::new(Id::unique("zpath-rename"))
                    .frame(frame)
                    .show(ctx, |ui| {
                        ui.set_width(340.0);
                        ui.vertical_centered(|ui| {
                            ui.label(
                                RichText::new("Renomear pasta")
                                    .font(FontId::new(18.0, FontFamily::Name(theme::BOLD.into()))),
                            );
                            ui.label(RichText::new(path).monospace().color(p.dim));
                        });
                        ui.add_space(12.0);
                        let edit = ui.add(
                            egui::TextEdit::singleline(text)
                                .hint_text("Nome (vazio = nome da pasta)")
                                .desired_width(f32::INFINITY)
                                .margin(Margin::symmetric(10, 8)),
                        );
                        edit.request_focus();
                        if edit.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                            commit = Some((index, text.clone()));
                        }
                        ui.add_space(16.0);
                        ui.columns(2, |cols| {
                            cols[0].with_layout(Layout::top_down_justified(Align::Center), |ui| {
                                if widgets::button(ui, "Cancelar", p).clicked() {
                                    close = true;
                                }
                            });
                            cols[1].with_layout(Layout::top_down_justified(Align::Center), |ui| {
                                if widgets::suggested_button(ui, "Renomear", p).clicked() {
                                    commit = Some((index, text.clone()));
                                }
                            });
                        });
                    })
            }
            Dialog::Preview => {
                let script = zsh::generate(&self.cfg.entries, &self.paths.home);
                egui::Modal::new(Id::unique("zpath-preview"))
                    .frame(frame)
                    .show(ctx, |ui| {
                        let w = (ctx.content_rect().width() - 80.0).clamp(300.0, 620.0);
                        ui.set_width(w);
                        ui.label(
                            RichText::new("Prévia do paths.zsh")
                                .font(FontId::new(18.0, FontFamily::Name(theme::BOLD.into()))),
                        );
                        ui.label(
                            RichText::new(
                                "Gerado em ~/.config/zpath/paths.zsh. O ~/.zshrc só ganha a linha abaixo, que carrega este arquivo.",
                            )
                            .color(p.dim)
                            .small(),
                        );
                        ui.add_space(8.0);
                        code_block(ui, p, "paths-zsh", &script, 280.0);
                        ui.add_space(10.0);
                        ui.label(RichText::new("Linha no ~/.zshrc").heading());
                        code_block(
                            ui,
                            p,
                            "zshrc-line",
                            &format!("{}\n{}", zsh::MARKER, zsh::SOURCE_LINE),
                            80.0,
                        );
                        ui.add_space(14.0);
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if widgets::suggested_button(ui, "Fechar", p).clicked() {
                                close = true;
                            }
                            if widgets::button(ui, "Copiar", p).clicked() {
                                ctx.copy_text(script.clone());
                            }
                        });
                    })
            }
        };

        if modal.should_close() {
            close = true;
        }
        if let Some((i, value)) = commit {
            close = self.commit_rename(i, value.trim().to_string());
        }
        if close {
            self.dialog = None;
        }
    }

    /// Retorna `true` se o diálogo pode fechar.
    fn commit_rename(&mut self, i: usize, value: String) -> bool {
        let alias = (!value.is_empty()).then_some(value);
        if let Some(a) = &alias {
            let taken = self
                .cfg
                .entries
                .iter()
                .enumerate()
                .any(|(j, e)| j != i && e.alias.as_ref() == Some(a));
            if taken {
                self.toast(format!("O nome \"{a}\" já está em uso"));
                return false;
            }
        }
        if let Some(e) = self.cfg.entries.get_mut(i) {
            e.alias = alias;
        }
        self.persist();
        true
    }

    fn toast_ui(&mut self, ctx: &egui::Context, p: Palette) {
        let Some(t) = &self.toast else { return };
        let age = t.born.elapsed();
        if age > Toast::LIFETIME {
            self.toast = None;
            return;
        }
        let remaining = (Toast::LIFETIME - age).as_secs_f32();
        let alpha = (remaining / 0.35)
            .min(age.as_secs_f32() / 0.15)
            .clamp(0.0, 1.0);
        let mut undo_clicked = false;
        let mut dismiss = false;
        egui::Area::new(Id::unique("zpath-toast"))
            .anchor(Align2::CENTER_BOTTOM, vec2(0.0, -22.0))
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                ui.multiply_opacity(alpha);
                Frame::new()
                    .fill(p.toast)
                    .corner_radius(CornerRadius::same(255))
                    .inner_margin(Margin {
                        left: 20,
                        right: 8,
                        top: 6,
                        bottom: 6,
                    })
                    .shadow(ctx.global_style().visuals.popup_shadow)
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(&t.text).color(Color32::WHITE));
                            if t.undo.is_some() {
                                let b = ui.add(
                                    egui::Button::new(
                                        RichText::new("Desfazer").color(Color32::WHITE).strong(),
                                    )
                                    .fill(Color32::from_white_alpha(20))
                                    .corner_radius(CornerRadius::same(255)),
                                );
                                undo_clicked = b.clicked();
                            }
                            let (r, x) = ui.allocate_exact_size(vec2(28.0, 28.0), Sense::click());
                            if x.hovered() {
                                ui.painter().circle_filled(
                                    r.center(),
                                    13.0,
                                    Color32::from_white_alpha(25),
                                );
                            }
                            widgets::paint_icon(
                                ui.painter(),
                                Icon::Close,
                                r.center(),
                                Color32::WHITE,
                            );
                            dismiss = x.clicked();
                        });
                    });
            });
        if undo_clicked {
            if let Some((i, e)) = self.toast.take().and_then(|t| t.undo) {
                let idx = i.min(self.cfg.entries.len());
                self.cfg.entries.insert(idx, e);
                self.persist();
            }
        } else if dismiss {
            self.toast = None;
        }
        ctx.request_repaint_after(Duration::from_millis(50));
    }

    /// Bordas invisíveis para redimensionar a janela (sem decoração do sistema).
    fn resize_edges(&self, ui: &mut egui::Ui, full: Rect) {
        const T: f32 = 6.0;
        const C: f32 = 14.0;
        let zones = [
            (
                Rect::from_min_max(full.min, full.min + vec2(C, C)),
                ResizeDirection::NorthWest,
                CursorIcon::ResizeNorthWest,
            ),
            (
                Rect::from_min_max(
                    full.right_top() + vec2(-C, 0.0),
                    full.right_top() + vec2(0.0, C),
                ),
                ResizeDirection::NorthEast,
                CursorIcon::ResizeNorthEast,
            ),
            (
                Rect::from_min_max(
                    full.left_bottom() + vec2(0.0, -C),
                    full.left_bottom() + vec2(C, 0.0),
                ),
                ResizeDirection::SouthWest,
                CursorIcon::ResizeSouthWest,
            ),
            (
                Rect::from_min_max(full.max - vec2(C, C), full.max),
                ResizeDirection::SouthEast,
                CursorIcon::ResizeSouthEast,
            ),
            (
                Rect::from_x_y_ranges(full.x_range(), full.top()..=full.top() + T),
                ResizeDirection::North,
                CursorIcon::ResizeNorth,
            ),
            (
                Rect::from_x_y_ranges(full.x_range(), full.bottom() - T..=full.bottom()),
                ResizeDirection::South,
                CursorIcon::ResizeSouth,
            ),
            (
                Rect::from_x_y_ranges(full.left()..=full.left() + T, full.y_range()),
                ResizeDirection::West,
                CursorIcon::ResizeWest,
            ),
            (
                Rect::from_x_y_ranges(full.right() - T..=full.right(), full.y_range()),
                ResizeDirection::East,
                CursorIcon::ResizeEast,
            ),
        ];
        for (n, (rect, dir, cursor)) in zones.into_iter().enumerate() {
            let r = ui.interact(rect, ui.scope_id().with(("resize", n)), Sense::drag());
            if r.hovered() || r.dragged() {
                ui.ctx().set_cursor_icon(cursor);
            }
            if r.drag_started() {
                ui.ctx()
                    .send_viewport_cmd(ViewportCommand::BeginResize(dir));
            }
        }
    }
}

fn row_problem(h: Health) -> Option<&'static str> {
    match h {
        Health::Ok => None,
        Health::Missing => Some("Pasta não encontrada"),
        Health::NotADir => Some("Não é uma pasta"),
        Health::NoExecutables => Some("Nenhum executável"),
    }
}

fn row_menu(
    anchor: &egui::Response,
    i: usize,
    len: usize,
    p: Palette,
    actions: &mut Vec<RowAction>,
) {
    egui::Popup::menu(anchor)
        .align(RectAlign::BOTTOM_END)
        .gap(4.0)
        .show(|ui| {
            if widgets::menu_item(ui, "Renomear…", None).clicked() {
                actions.push(RowAction::Rename(i));
            }
            if i > 0 && widgets::menu_item(ui, "Mover para cima", None).clicked() {
                actions.push(RowAction::Up(i));
            }
            if i + 1 < len && widgets::menu_item(ui, "Mover para baixo", None).clicked() {
                actions.push(RowAction::Down(i));
            }
            ui.separator();
            if widgets::menu_item(ui, "Abrir pasta", None).clicked() {
                actions.push(RowAction::Open(i));
            }
            if widgets::menu_item(ui, "Copiar caminho", None).clicked() {
                actions.push(RowAction::CopyPath(i));
            }
            ui.separator();
            if widgets::menu_item(ui, "Remover", Some(p.destructive)).clicked() {
                actions.push(RowAction::Remove(i));
            }
        });
}

fn apply_theme(ctx: &egui::Context, t: config::Theme) {
    ctx.set_theme(match t {
        config::Theme::Dark => egui::ThemePreference::Dark,
        config::Theme::Light => egui::ThemePreference::Light,
    });
}

fn code_block(ui: &mut egui::Ui, p: Palette, id: &str, text: &str, max_h: f32) {
    Frame::new()
        .fill(p.code)
        .corner_radius(CornerRadius::same(10))
        .inner_margin(Margin::same(12))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ScrollArea::both()
                .id_salt(id)
                .max_height(max_h)
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    ui.add(
                        egui::Label::new(RichText::new(text.trim_end()).monospace())
                            .selectable(true)
                            .extend(),
                    );
                });
        });
}

impl eframe::App for ZpathApp {
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        [0.0; 4] // janela transparente → cantos arredondados
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        let p = Palette::of(&ctx);
        let maximized = ctx.input(|i| {
            i.viewport().maximized.unwrap_or(false) || i.viewport().fullscreen.unwrap_or(false)
        });
        let radius: u8 = if maximized { 0 } else { 12 };
        let full = ui.max_rect();

        // Arrastar pastas do gerenciador de arquivos para a janela.
        let dropped: Vec<PathBuf> = ctx.input(|i| {
            i.raw
                .dropped_files
                .iter()
                .map(|f| f.path().to_path_buf())
                .filter(|p| !p.as_os_str().is_empty())
                .collect()
        });
        for d in dropped {
            self.add_path(&d, None);
        }
        if self.health_at.elapsed() > Duration::from_secs(5) && self.dragging.is_none() {
            self.refresh();
        }

        // Fundo da janela com cantos arredondados.
        let border = if p.dark {
            Color32::from_white_alpha(14)
        } else {
            Color32::from_black_alpha(40)
        };
        ui.painter().rect(
            full,
            radius,
            p.window,
            Stroke::new(1.0, border),
            StrokeKind::Inside,
        );

        let header = Rect::from_min_size(full.min, vec2(full.width(), HEADER_H));
        self.header_bar(ui, header, p, radius);

        let mut top = header.bottom();
        if !self.integrated {
            let banner =
                Rect::from_min_size(egui::pos2(full.left(), top), vec2(full.width(), BANNER_H));
            self.banner(ui, banner, p);
            top = banner.bottom();
        }

        let body = Rect::from_min_max(
            egui::pos2(full.left(), top),
            full.max - vec2(0.0, radius as f32 / 2.0),
        );
        ui.scope_builder(UiBuilder::new().max_rect(body), |ui| {
            ScrollArea::vertical()
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    let avail = ui.available_width();
                    let side = ((avail - CONTENT_MAX_W) / 2.0).max(14.0);
                    ui.add_space(20.0);
                    ui.horizontal_top(|ui| {
                        ui.spacing_mut().item_spacing.x = 0.0;
                        ui.add_space(side);
                        ui.vertical(|ui| {
                            ui.set_width(avail - 2.0 * side);
                            self.content(ui, p);
                        });
                    });
                    ui.add_space(64.0);
                });
        });

        self.dialogs(&ctx, p);
        self.toast_ui(&ctx, p);
        if !maximized {
            self.resize_edges(ui, full);
        }

        self.frame_no += 1;
        #[cfg(debug_assertions)]
        {
            if self.frame_no == 1 && std::env::var("ZPATH_DIALOG").as_deref() == Ok("preview") {
                self.dialog = Some(Dialog::Preview);
            }
            devshot::tick(&ctx, self.frame_no);
        }
    }
}
