//! Captura de tela para desenvolvimento (só em builds de debug).
//!
//! `ZPATH_SCREENSHOT=/caminho/saida.ppm zpath` salva a janela e fecha.

use std::io::Write;

use eframe::egui;

pub fn tick(ctx: &egui::Context, frame_no: u64) {
    let Ok(out) = std::env::var("ZPATH_SCREENSHOT") else {
        return;
    };
    ctx.request_repaint();
    if frame_no != 30 {
        return;
    }
    let ctx2 = ctx.clone();
    ctx.request_screenshot(move |img| {
        let [w, h] = img.resolution();
        let mut buf = format!("P6\n{w} {h}\n255\n").into_bytes();
        for px in img.pixels() {
            buf.extend_from_slice(&[px.r(), px.g(), px.b()]);
        }
        if let Ok(mut f) = std::fs::File::create(&out) {
            let _ = f.write_all(&buf);
        }
        ctx2.send_viewport_cmd(egui::ViewportCommand::Close);
    });
}
