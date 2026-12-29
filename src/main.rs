#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod audio;
mod avatar;
mod bloom;
mod brain;
mod camera;
mod chess;
mod controls;
mod desktop;
mod documents;
mod files;
mod gesture;
mod listen;
mod net;
mod news;
mod outfit;
mod panel;
mod papers;
mod render;
mod room;
mod sarvam;
mod scene;
mod seal;
mod setup;
mod shell;
mod spring;
mod store;
mod takeover;
mod trial;
mod vrm;
mod weather;
mod web;

use eframe::egui;
use std::path::PathBuf;

/// Whether she runs on a computer or a phone.
pub const ON_COMPUTER: bool = true;

/// The window title; her window is also found by it.
pub const APP_NAME: &str = "VRTalk - Assistant from Ume";

fn main() -> eframe::Result {
    let mut options = app::Options { setup: None, document: None, wind: false, art: false, wide: false, hour: None, ask_screen: false, takeover: false, chess: None, close: false, dark: false, snapshot: None, outfit: None, zoom: None, gesture: None, panel: false, say: Vec::new(), posture: None, scene: None, yaw: 0.0, frames: 30 };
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
            Some("--setup") => options.setup = args.next().and_then(|a| a.to_str()?.parse().ok()),
            Some("--art") => options.art = true,
            Some("--wide") => (options.art, options.wide) = (true, true),
            Some("--wind") => options.wind = true,
            Some("--panel") => options.panel = true,
            Some("--close") => options.close = true,
            Some("--takeover") => options.takeover = true,
            Some("--document") => options.document = args.next().and_then(|a| a.into_string().ok()),
            Some("--ask-screen") => options.ask_screen = true,
            Some("--chess") => options.chess = args.next().and_then(|a| a.into_string().ok()),
            Some("--hour") => options.hour = args.next().and_then(|a| a.to_str()?.parse().ok()),
            Some("--dark") => options.dark = true,
            Some("--zoom") => options.zoom = args.next().and_then(|a| a.to_str()?.parse().ok()),
            _ => {}
        }
    }

    if options.snapshot.is_none() && app::nothing_set_up() {
        options.setup = Some(0);
    }
    let setup = options.setup.is_some();
    let native = eframe::NativeOptions {
        centered: setup,
        viewport: egui::ViewportBuilder::default()
            .with_title(APP_NAME)
            .with_icon(eframe::icon_data::from_png_bytes(include_bytes!("../assets/icon.png")).unwrap_or_default())
            .with_decorations(!setup)
            .with_inner_size(if setup { setup::SIZE } else if options.wide { [1600.0, 900.0] } else if options.art { [986.0, 624.0] } else { app::SIZE })
            .with_resizable(false)
            .with_maximize_button(false),
        depth_buffer: 24,
        multisampling: 4,
        ..Default::default()
    };
    eframe::run_native("VRTalk", native, Box::new(|cc| Ok(Box::new(app::App::new(cc, options)))))
}
