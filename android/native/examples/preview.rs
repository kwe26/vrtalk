//! Shows the phone's drawing in a window on a PC and saves it as a picture:
//! preview <out.png> <width> <height> <posture> <scene> <mood> [close|chess] [outfit] [zoom,right,up]

use desktop::egui;
use std::sync::{Arc, Mutex};
use ume::{Stage, View};

/// Only ever touched on the one thread that draws.
struct Here(Option<Stage>);
unsafe impl Send for Here {}

struct Preview {
    stage: Arc<Mutex<Here>>,
    view: View,
    out: String,
    frames: u32,
}

impl desktop::App for Preview {
    fn ui(&mut self, ui: &mut egui::Ui, _: &mut desktop::Frame) {
        let ctx = ui.ctx().clone();
        let (stage, view) = (self.stage.clone(), self.view.clone());
        let callback = desktop::egui_glow::CallbackFn::new(move |info, painter| {
            let mut stage = stage.lock().unwrap();
            let stage = stage.0.get_or_insert_with(|| {
                let mut s = Stage::new(painter.gl().clone()).unwrap();
                s.step = Some(0.1);
                s
            });
            stage.draw(&view, info.screen_size_px[0], info.screen_size_px[1]);
        });
        ui.painter().add(egui::PaintCallback { rect: ctx.content_rect(), callback: Arc::new(callback) });
        if self.stage.lock().unwrap().0.as_ref().is_some_and(Stage::ready) {
            self.frames += 1;
        }
        if self.frames == 40 {
            let (path, close) = (self.out.clone(), ctx.clone());
            ctx.request_screenshot(move |image: Arc<egui::ColorImage>| {
                let bytes: Vec<u8> = image.pixels.iter().flat_map(|p| p.to_array()).collect();
                image::save_buffer(&path, &bytes, image.size[0] as u32, image.size[1] as u32, image::ExtendedColorType::Rgba8).unwrap();
                close.send_viewport_cmd(egui::ViewportCommand::Close);
            });
        }
        ctx.request_repaint();
    }
}

fn main() -> desktop::Result {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let size = [a[1].parse().unwrap(), a[2].parse().unwrap()];
    let view = View::sample(&a[5], &a[3], &a[4], a.get(6).is_some_and(|x| x == "close"));
    let view = if a.get(6).is_some_and(|x| x == "chess") { view.with_chess() } else { view };
    let view = view.dressed(a.get(7).map_or("", String::as_str));
    let view = match a.get(8).map(|p| p.split(',').map(|n| n.parse().unwrap()).collect::<Vec<f32>>()).as_deref() {
        Some(&[scale, x, y]) => view.pinched(scale, x, y),
        _ => view,
    };
    let options = desktop::NativeOptions {
        viewport: egui::ViewportBuilder::default().with_inner_size(size).with_decorations(false),
        depth_buffer: 24,
        multisampling: 4,
        ..Default::default()
    };
    let preview = Preview { stage: Arc::new(Mutex::new(Here(None))), view, out: a[0].clone(), frames: 0 };
    desktop::run_native("Ume preview", options, Box::new(|_| Ok(Box::new(preview))))
}
