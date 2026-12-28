//! Draws her and her surroundings over the whole screen. Lives on the drawing thread.

use crate::app::{Part, View};
use crate::avatar::{Animator, Vertex};
use crate::bloom::Bloom;
use crate::chess::{self, Game};
use crate::gesture::seated;
use crate::outfit::Outfit;
use crate::render::{self, Blush, Lighting, Renderer};
use crate::room::{self, Room};
use crate::scene::{self, Scene};
use crate::vrm::Model;
use chrono::{Local, Timelike};
use eframe::egui::{self, Rect, pos2, vec2};
use eframe::egui_glow::Painter;
use eframe::glow::{self, HasContext};
use glam::camera::rh::proj::opengl as proj;
use glam::camera::rh::view::look_at_mat4;
use glam::{Mat4, Vec3};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, channel};
use std::time::Instant;

/// The height of the desktop window, for which the scenery is drawn.
const POINTS: f32 = 680.0;
/// The part of the screen she is composed in; the message bar is below, and during chess the chat.
pub const PART: f32 = 0.9;
const CHESS_PART: f32 = 0.78;
/// The shape of the desktop window at the chess table: narrower screens need a step back.
const CHESS_ASPECT: f32 = 0.65;
/// The glow indoors: on a small bright screen the full one looks like haze.
const INDOOR_GLOW: f32 = 0.4;
/// How much brighter she is lit indoors than on a computer.
const INDOOR_LIGHT: f32 = 1.12;

struct Avatar {
    outfit: Outfit,
    model: Model,
    animator: Animator,
    renderer: Renderer,
    vertices: Vec<Vec<Vertex>>,
    height: f32,
    seat: f32,
}

pub struct Stage {
    gl: Arc<glow::Context>,
    painter: Painter,
    egui: egui::Context,
    room: Room,
    bloom: Bloom,
    avatar: Option<Avatar>,
    /// An outfit being read in the background.
    loading: Option<(Outfit, Receiver<Result<Model, String>>)>,
    /// Not tried again.
    broken: Option<Outfit>,
    started: Instant,
    last: Instant,
    zoom: f32,
    camera: Vec3,
    eye: Vec3,
    curtains: f32,
    lamp: f32,
    blown: f32,
    part: f32,
    /// From the room to the screen in the last frame, for touches.
    room_view: Mat4,
    size: glam::Vec2,
    /// Where each part of her was in the last frame: a line on the screen and how far around it counts.
    parts: Vec<(Part, [glam::Vec2; 2], f32)>,
    /// Fixed steps, for the preview.
    pub step: Option<f32>,
}

fn smooth(x: f32) -> f32 {
    let x = x.clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

/// A gust builds up, blows in a few surges and dies down.
fn gust(since: f32) -> f32 {
    if (0.0..8.0).contains(&since) { smooth(since / 1.4) * smooth((8.0 - since) / 3.0) * (0.85 + 0.15 * (since * 2.1).sin()) } else { 0.0 }
}

fn breeze(scene: Scene, curtains: f32, time: f32) -> f32 {
    let breath = ((time * 0.31).sin() * (time * 0.13 + 1.0).sin()).max(0.0);
    match scene {
        Scene::Study => 0.05 * curtains * (0.4 + breath),
        Scene::Plain => 0.04,
        _ => 0.12 + 0.3 * breath,
    }
}

impl Stage {
    pub fn new(gl: Arc<glow::Context>) -> Result<Self, String> {
        let now = Instant::now();
        Ok(Stage {
            painter: Painter::new(gl.clone(), "", None, true).map_err(|e| e.to_string())?,
            room: Room::new(&gl)?,
            gl,
            egui: egui::Context::default(),
            bloom: Bloom::default(),
            avatar: None,
            loading: None,
            broken: None,
            started: now,
            last: now,
            zoom: 0.74,
            camera: Vec3::new(0.0, 0.7, 0.0),
            eye: Vec3::new(0.0, 0.9, 4.0),
            curtains: 1.0,
            lamp: 1.0,
            blown: 0.0,
            part: PART,
            room_view: Mat4::IDENTITY,
            size: glam::Vec2::ONE,
            parts: Vec::new(),
            step: None,
        })
    }

    pub fn ready(&self) -> bool {
        self.avatar.is_some()
    }

    /// Whether an outfit is on its way.
    pub fn changing(&self) -> bool {
        self.loading.is_some()
    }

    /// The chess square at this place, given as shares of the screen's width and height.
    pub fn pick(&self, game: &Game, x: f32, y: f32) -> Option<usize> {
        let screen = |p: Vec3| {
            let n = self.room_view.project_point3(p);
            glam::vec2(0.5 + n.x * 0.5, 0.5 - n.y * 0.5) * self.size
        };
        let square = screen(chess::square_centre(27)).distance(screen(chess::square_centre(28)));
        game.pick(glam::vec2(x, y) * self.size, screen, square)
    }

    /// The part of her at this place, given as shares of the screen's width and height.
    pub fn touched(&self, x: f32, y: f32) -> Option<Part> {
        let at = glam::vec2(x, y) * self.size;
        // A fingertip is not a point.
        let finger = self.size.y * 0.012;
        let hit = |(_, [a, b], around): &&(Part, [glam::Vec2; 2], f32)| {
            let along = *b - *a;
            let t = if along.length_squared() > 0.0 { ((at - *a).dot(along) / along.length_squared()).clamp(0.0, 1.0) } else { 0.0 };
            at.distance(*a + along * t) < around + finger
        };
        self.parts.iter().find(hit).map(|p| p.0)
    }

    /// Reads the wanted outfit in the background and puts it on when it is there.
    fn dress(&mut self, wanted: Outfit) {
        if let Some((outfit, found)) = &self.loading {
            let outfit = *outfit;
            let Ok(loaded) = found.try_recv() else { return };
            self.loading = None;
            let put_on = loaded.and_then(|mut model| {
                let renderer = Renderer::new(&self.gl, &model)?;
                model.images = Vec::new();
                let height = model.primitives.iter().flat_map(|p| p.positions.iter().map(|v| v.y)).fold(0.5, f32::max);
                let s = height / 1.6;
                let knee = model.bones.get("leftLowerLeg").map_or(0.45 * s, |&n| model.rest_position(n).y);
                let mut animator = Animator::new(&model);
                if let Some(old) = self.avatar.take() {
                    animator.place_at(old.animator.place);
                    old.renderer.destroy(&self.gl);
                }
                self.avatar = Some(Avatar { outfit, animator, renderer, vertices: Vec::new(), height, seat: knee / s - 0.055, model });
                Ok(())
            });
            if let Err(e) = put_on {
                eprintln!("outfit: {e}");
                self.broken = Some(outfit);
            }
        } else if self.avatar.as_ref().is_none_or(|a| a.outfit != wanted) && self.broken != Some(wanted) {
            let (send, receive) = channel();
            self.loading = Some((wanted, receive));
            std::thread::spawn(move || send.send(wanted.load().map_err(|e| format!("{e:#}"))));
        }
    }

    pub fn draw(&mut self, view: &View, width: u32, height: u32) {
        let (w, h) = (width.max(1), height.max(1));
        self.dress(view.outfit);
        let now = Instant::now();
        let dt = self.step.unwrap_or(now.duration_since(self.last).as_secs_f32().min(0.1));
        self.last = now;
        let time = now.duration_since(self.started).as_secs_f32();
        let study = view.scene == Scene::Study;
        self.curtains += (view.curtains_open as u8 as f32 - self.curtains) * (dt * 2.5).min(1.0);
        self.lamp += (view.lamp as u8 as f32 - self.lamp) * (dt * 3.0).min(1.0);
        self.blown += gust(view.gust) * dt * 120.0;

        unsafe {
            let gl = &self.gl;
            gl.disable(glow::SCISSOR_TEST);
            gl.viewport(0, 0, w as i32, h as i32);
            gl.color_mask(true, true, true, true);
            gl.clear_color(0.84, 0.81, 0.9, 1.0);
            gl.clear(glow::COLOR_BUFFER_BIT);
        }
        let Some(avatar) = &mut self.avatar else { return };

        let tall = avatar.height;
        let s = tall / 1.6;
        let spot = if study && seated(view.posture) { room::SIT_SPOT * s } else { Vec3::ZERO };
        if study {
            avatar.animator.go_to(spot);
        } else {
            avatar.animator.place_at(spot);
        }
        avatar.animator.update(time, dt, view.mood, view.posture, view.voice, view.attentive);
        avatar.animator.set_wind(breeze(view.scene, self.curtains, time).max(gust(view.gust)));
        let world = avatar.animator.pose(&avatar.model, time, dt);
        avatar.animator.skin(&avatar.model, &world, &mut avatar.vertices);
        let bone = |name: &str| avatar.model.bones.get(name).map(|&n| world[n]);

        let mut blush = Blush { amount: avatar.animator.blush(), ..Blush::default() };
        let mut face = Vec3::new(0.0, tall * 0.86, 0.0);
        if let Some(head) = bone("head") {
            let forward = if avatar.model.faces_back { -0.07 } else { 0.07 };
            for (cheek, x) in blush.cheeks.iter_mut().zip([-0.043, 0.043]) {
                *cheek = head.transform_point3(Vec3::new(x * s, 0.035 * s, forward * s)).into();
            }
            face = head.transform_point3(Vec3::ZERO) + Vec3::Y * 0.01 * s;
        }

        let playing = view.chess.is_some();
        let near = if playing { view.on_face } else { view.close_up || view.mood == "whisper" };
        let place = avatar.animator.place;
        let (target, zoom) = if near {
            (face, if playing { 2.3 } else { 2.1 })
        } else {
            let middle = if seated(view.posture) && study { 0.41 } else { 0.44 };
            (Vec3::new(place.x * 0.6, tall * middle, place.z * 0.6), if study { 0.78 } else { 0.82 })
        };
        let ease = (dt * 2.5).min(1.0);
        self.part += (if playing { CHESS_PART } else { PART } - self.part) * ease;
        let part = self.part;
        let aspect = w as f32 / (h as f32 * part);
        // A phone is narrower than the window she was composed for, so step back a little.
        let zoom = zoom * (aspect / 0.56).min(1.0);
        self.zoom += (zoom - self.zoom) * ease;
        let fov = 30f32.to_radians();
        let distance = tall * 0.56 / (fov * 0.5).tan() / self.zoom;
        let raise = if study && !near { 0.13 } else { 0.0 };
        let (target, eye) = if playing && !near {
            // Looking down over the table, with her face and the whole board in view.
            let (at, from) = chess::camera();
            (at * s, (at + (from - at) * (CHESS_ASPECT / aspect).max(1.0)) * s)
        } else {
            (target, target + Vec3::new(0.0, raise, 1.0).normalize() * distance)
        };
        self.camera = self.camera.lerp(target, ease);
        self.eye = self.eye.lerp(eye, ease);
        let lift = Mat4::from_translation(Vec3::new(0.0, 1.0 - part, 0.0)) * Mat4::from_scale(Vec3::new(1.0, part, 1.0));
        // Two fingers bring the camera nearer and move it sideways.
        let back = self.eye - self.camera;
        let far = back.length().max(0.01);
        let right = Vec3::Y.cross(back).normalize_or(Vec3::X);
        let up = back.cross(right).normalize_or(Vec3::Y);
        let across = 2.0 * far * (fov * 0.5).tan() / part;
        let camera = self.camera + (right * view.pinch.x + up * view.pinch.y) * across;
        let eye = camera + back * (1.0 / view.pinch.scale).max((0.5 * s / far).min(1.0));
        let view_proj = lift * proj::perspective(fov, aspect, 0.05, 50.0) * look_at_mat4(eye, camera, Vec3::Y);
        self.room_view = view_proj * Mat4::from_scale(Vec3::splat(s));
        self.size = glam::vec2(w as f32, h as f32);

        let screen = |p: Vec3| {
            let n = view_proj.project_point3(p);
            glam::vec2(0.5 + n.x * 0.5, 0.5 - n.y * 0.5) * self.size
        };
        self.parts.clear();
        let mut put = |part: Part, from: Option<Vec3>, to: Option<Vec3>, around: f32| {
            let (Some(from), Some(to)) = (from, to) else { return };
            // Behind the camera when it is very near.
            if [from, to].iter().any(|p| (*p - eye).dot(-back) <= 0.0) {
                return;
            }
            let wide = screen(from).distance(screen(from + right * around * s));
            self.parts.push((part, [screen(from), screen(to)], wide));
        };
        let joint = |name: &str| bone(name).map(|m| m.w_axis.truncate());
        let on_head = |y: f32| bone("head").map(|m| m.transform_point3(Vec3::new(0.0, y * s, 0.0)));
        // What lies in front comes first.
        put(Part::Face, on_head(0.05), on_head(0.07), 0.06);
        put(Part::Hair, on_head(0.1), on_head(0.17), 0.1);
        for side in ["left", "right"] {
            let of = |name: &str| joint(&format!("{side}{name}"));
            put(Part::Hand, of("Hand"), of("MiddleProximal").or(of("Hand")), 0.055);
        }
        for side in ["left", "right"] {
            let of = |name: &str| joint(&format!("{side}{name}"));
            put(Part::Feet, of("Foot"), of("Toes").or(of("Foot")), 0.06);
            put(Part::Shoulder, of("UpperArm"), of("UpperArm"), 0.07);
            put(Part::Arm, of("UpperArm"), of("LowerArm"), 0.05);
            put(Part::Arm, of("LowerArm"), of("Hand"), 0.05);
            put(Part::Legs, of("LowerLeg"), of("Foot"), 0.06);
        }
        put(Part::Body, joint("neck"), joint("hips"), 0.13);
        for side in ["left", "right"] {
            let of = |name: &str| joint(&format!("{side}{name}"));
            put(Part::Legs, of("UpperLeg"), of("LowerLeg"), 0.09);
        }

        // The painted scenery, with its ground at her feet.
        let scale = h as f32 / POINTS;
        let rect = Rect::from_min_size(pos2(0.0, 0.0), vec2(w as f32, h as f32) / scale);
        let feet = rect.center().y - view_proj.project_point3(Vec3::ZERO).y * rect.height() * 0.5;
        let mut input = egui::RawInput { screen_rect: Some(rect), ..Default::default() };
        input.viewports.entry(egui::ViewportId::ROOT).or_default().native_pixels_per_point = Some(scale);
        let blown = self.blown;
        let mut output = self.egui.run_ui(input, |ui| scene::paint(ui.painter(), rect, feet, time, blown, view.scene));
        let shapes = self.egui.tessellate(output.shapes, scale);
        self.painter.paint_and_update_textures([w, h], scale, &shapes, &mut output.textures_delta);

        let gl = &self.gl;
        unsafe {
            gl.viewport(0, 0, w as i32, h as i32);
            gl.scissor(0, 0, w as i32, h as i32);
            gl.enable(glow::SCISSOR_TEST);
        }
        render::clear_depth(gl);
        let lighting = if study {
            let book = match (bone("leftHand"), bone("rightHand")) {
                (Some(l), Some(r)) if view.posture == "read" && place.distance(spot) < 0.03 => {
                    let yaw = avatar.animator.heading();
                    let ahead = Vec3::new(yaw.sin(), 0.0, yaw.cos()) * 0.07;
                    Some(((l.w_axis.truncate() + r.w_axis.truncate()) * 0.5 / s + ahead + Vec3::Y * 0.07, yaw))
                }
                _ => None,
            };
            let clock = Local::now();
            let state = room::State {
                lamp: self.lamp,
                time,
                curtains: self.curtains,
                hour: clock.hour() as f32 + clock.minute() as f32 / 60.0,
                feet: place / s,
                seat: avatar.seat,
                book,
                desk: false,
                chess: view.chess.clone(),
            };
            self.room.draw(gl, self.room_view, &state);
            let mut light = state.lighting(eye, camera, s);
            light.tint *= INDOOR_LIGHT;
            light
        } else {
            Lighting::daylight(eye, s, time)
        };
        avatar.renderer.draw(gl, view_proj, &avatar.vertices, blush, &lighting);
        if view.glow {
            self.bloom.apply(gl, [0, 0, w as i32, h as i32], if study { INDOOR_GLOW } else { 0.3 });
        }
    }
}

impl Drop for Stage {
    fn drop(&mut self) {
        self.painter.destroy();
    }
}
