#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod audio;
mod avatar;
mod brain;
mod gesture;
mod render;
mod sarvam;
mod scene;
mod spring;
mod vrm;
mod wardrobe;

use eframe::egui;
use std::path::PathBuf;

fn main() -> eframe::Result {
    let mut options = app::Options { snapshot: None, outfit: Vec::new(), zoom: None, gesture: None, panel: false, say: Vec::new(), posture: None, scene: None, yaw: 0.0, frames: 30 };
    // Command-line switches are for checking the rendering during development only.
    let mut args = std::env::args_os().skip(if cfg!(debug_assertions) { 1 } else { usize::MAX });
    while let Some(arg) = args.next() {
        match arg.to_str() {
            Some("--snapshot") => options.snapshot = args.next().map(PathBuf::from),
            Some("--outfit") => options.outfit.extend(args.next().and_then(|a| a.into_string().ok())),
            Some("--gesture") => options.gesture = args.next().and_then(|a| a.into_string().ok()),
            Some("--say") => options.say.extend(args.next().and_then(|a| a.into_string().ok())),
            Some("--posture") => options.posture = args.next().and_then(|a| a.into_string().ok()),
            Some("--scene") => options.scene = args.next().and_then(|a| a.into_string().ok()),
            Some("--yaw") => options.yaw = args.next().and_then(|a| a.to_str()?.parse().ok()).unwrap_or(0.0),
            Some("--frames") => options.frames = args.next().and_then(|a| a.to_str()?.parse().ok()).unwrap_or(30),
            Some("--panel") => options.panel = true,
            Some("--zoom") => options.zoom = args.next().and_then(|a| a.to_str()?.parse().ok()),
            _ => {}
        }
    }

    let native = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("VRTalk")
            .with_inner_size([400.0, 680.0])
            .with_min_inner_size([340.0, 500.0]),
        depth_buffer: 24,
        multisampling: 4,
        ..Default::default()
    };
    eframe::run_native("VRTalk", native, Box::new(|cc| Ok(Box::new(app::App::new(cc, options)))))
}
