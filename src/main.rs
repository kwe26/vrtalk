#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod audio;
mod avatar;
mod brain;
mod chess;
mod controls;
mod desktop;
mod gesture;
mod outfit;
mod panel;
mod render;
mod room;
mod sarvam;
mod scene;
mod spring;
mod store;
mod takeover;
mod vrm;
mod weather;

use eframe::egui;
use std::path::PathBuf;

fn main() -> eframe::Result {
    let mut options = app::Options { ask_screen: false, takeover: false, chess: None, close: false, dark: false, snapshot: None, outfit: None, zoom: None, gesture: None, panel: false, say: Vec::new(), posture: None, scene: None, yaw: 0.0, frames: 30 };
    // Command-line switches are for checking the rendering during development only.
    let mut args = std::env::args_os().skip(if cfg!(debug_assertions) { 1 } else { usize::MAX });
    while let Some(arg) = args.next() {
        match arg.to_str() {
            Some("--snapshot") => options.snapshot = args.next().map(PathBuf::from),
            Some("--outfit") => options.outfit = args.next().and_then(|a| a.into_string().ok()),
            Some("--gesture") => options.gesture = args.next().and_then(|a| a.into_string().ok()),
            Some("--say") => options.say.extend(args.next().and_then(|a| a.into_string().ok())),
            Some("--posture") => options.posture = args.next().and_then(|a| a.into_string().ok()),
            Some("--scene") => options.scene = args.next().and_then(|a| a.into_string().ok()),
            Some("--yaw") => options.yaw = args.next().and_then(|a| a.to_str()?.parse().ok()).unwrap_or(0.0),
            Some("--frames") => options.frames = args.next().and_then(|a| a.to_str()?.parse().ok()).unwrap_or(30),
            Some("--panel") => options.panel = true,
            Some("--close") => options.close = true,
            Some("--takeover") => options.takeover = true,
            Some("--ask-screen") => options.ask_screen = true,
            Some("--chess") => options.chess = args.next().and_then(|a| a.into_string().ok()),
            Some("--dark") => options.dark = true,
            Some("--zoom") => options.zoom = args.next().and_then(|a| a.to_str()?.parse().ok()),
            _ => {}
        }
    }

    let native = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("VRTalk")
            .with_inner_size([400.0, 680.0])
            .with_resizable(false)
            .with_maximize_button(false),
        depth_buffer: 24,
        multisampling: 4,
        ..Default::default()
    };
    eframe::run_native("VRTalk", native, Box::new(|cc| Ok(Box::new(app::App::new(cc, options)))))
}
