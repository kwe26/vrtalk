//! Ume on Android. She herself, her room and her conversation are the desktop app's own files; here
//! is what a phone needs around them. The buttons and text fields are in Java.
#![allow(dead_code)]

#[path = "../../../src/avatar.rs"]
mod avatar;
#[path = "../../../src/bloom.rs"]
mod bloom;
#[path = "../../../src/brain.rs"]
mod brain;
#[path = "../../../src/chess.rs"]
mod chess;
#[path = "../../../src/documents.rs"]
mod documents;
#[path = "../../../src/gesture.rs"]
mod gesture;
#[path = "../../../src/news.rs"]
mod news;
#[path = "../../../src/outfit.rs"]
mod outfit;
#[path = "../../../src/render.rs"]
mod render;
#[path = "../../../src/room.rs"]
mod room;
#[path = "../../../src/sarvam.rs"]
mod sarvam;
#[path = "../../../src/scene.rs"]
mod scene;
#[path = "../../../src/seal.rs"]
mod seal;
#[path = "../../../src/spring.rs"]
mod spring;
#[path = "../../../src/store.rs"]
mod store;
#[path = "../../../src/listen.rs"]
mod listen;
#[path = "../../../src/takeover.rs"]
mod takeover;
#[path = "../../../src/trial.rs"]
mod trial;
#[path = "../../../src/vrm.rs"]
mod vrm;
#[path = "../../../src/weather.rs"]
mod weather;
#[path = "../../../src/web.rs"]
mod web;
mod app;
#[cfg(target_os = "android")]
mod glue;
mod net;
/// The names of the phone's buttons, where the desktop has those of its keys.
mod desktop {
    pub fn key_code(name: &str) -> Option<u16> {
        crate::takeover::PHONE_KEYS.iter().position(|k| *k == name).map(|i| i as u16)
    }
}
/// There are no commands on a phone.
mod shell {
    pub fn only_looks(_: &str) -> bool {
        false
    }
}
mod stage;

pub use app::{App, View};
pub use stage::Stage;

/// Whether she runs on a computer or a phone.
const ON_COMPUTER: bool = false;
