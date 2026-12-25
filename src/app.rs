//! The window: the avatar fills it, with a floating message bar at the bottom and a round button
//! top right that opens the API key and settings card.

use crate::audio::{MAX_RECORD_SECONDS, Playback, Recorder};
use crate::avatar::{Animator, Vertex};
use crate::brain::{self, Brain, Event, Prompt, Request, Settings, Tagged};
use crate::gesture::{GESTURES, HOLD_SECONDS, POSTURES};
use crate::render::{Blush, Renderer};
use crate::sarvam::{Language, Sarvam, VOICES};
use crate::scene::{self, Scene};
use crate::vrm::Model;
use crate::wardrobe::{COLORS, Wardrobe};
use eframe::egui::{self, Align2, Color32, CornerRadius, Frame, Margin, RichText, Shadow, Stroke, vec2};
use eframe::glow;
use glam::Vec3;
use glam::camera::rh::proj::opengl as proj;
use glam::camera::rh::view::look_at_mat4;
use std::path::{Path, PathBuf};

/// The one avatar, built into the program.
const MODEL: &[u8] = include_bytes!("../ume.vrm");
use std::sync::{Arc, Mutex};
use std::time::Instant;

/// How long a silence lasts before she starts a new topic herself.
const IDLE_SECONDS: f32 = 90.0;
/// She stops after this many unanswered openers, so an unattended window costs nothing more.
const MAX_UNANSWERED: u32 = 2;
/// Speech bubbles fade away after this much quiet.
const BUBBLE_SECONDS: f32 = 25.0;

const ACCENT: Color32 = Color32::from_rgb(108, 92, 231);
const INK: Color32 = Color32::from_rgb(32, 33, 40);
const MUTED: Color32 = Color32::from_rgb(122, 124, 138);
const SOFT: Color32 = Color32::from_rgb(243, 243, 247);
const EDGE: Color32 = Color32::from_rgb(228, 228, 235);
const DANGER: Color32 = Color32::from_rgb(214, 64, 69);

pub struct Options {
    /// Save one frame to this PNG and quit (used to check rendering).
    pub snapshot: Option<PathBuf>,
    pub outfit: Vec<String>,
    pub zoom: Option<f32>,
    pub gesture: Option<String>,
    pub panel: bool,
    /// Sample speech bubbles for snapshots, alternating user and avatar.
    pub say: Vec<String>,
    pub posture: Option<String>,
    pub scene: Option<String>,
    pub yaw: f32,
    /// Which frame a snapshot captures.
    pub frames: u32,
}

struct Avatar {
    model: Model,
    animator: Animator,
    renderer: Arc<Mutex<Renderer>>,
    vertices: Arc<Mutex<Vec<Vec<Vertex>>>>,
    height: f32,
}

struct Line {
    mine: bool,
    text: String,
}

pub struct App {
    gl: Arc<glow::Context>,
    avatar: Option<Avatar>,
    wardrobe: Arc<Mutex<Wardrobe>>,
    brain: Option<Brain>,
    key: String,
    show_key: bool,
    draft: String,
    chat: Vec<Line>,
    error: Option<String>,
    language: Language,
    voice: &'static str,
    speak: bool,
    initiate: bool,
    busy: bool,
    recorder: Option<Recorder>,
    playback: Option<Playback>,
    mood: &'static str,
    mood_at: Instant,
    posture: &'static str,
    scene: Scene,
    panel_open: bool,
    last_activity: Instant,
    unanswered: u32,
    yaw: f32,
    zoom: f32,
    started: Instant,
    last_frame: Instant,
    snapshot: Option<PathBuf>,
    frames: u32,
    capture_at: u32,
}

fn install_fonts(ctx: &egui::Context) {
    // Nirmala UI ships with Windows and covers both Devanagari and Odia.
    let windir = std::env::var("WINDIR").unwrap_or_else(|_| "C:\\Windows".into());
    let Some(bytes) = ["Nirmala.ttc", "Nirmala.ttf"]
        .iter()
        .find_map(|f| std::fs::read(Path::new(&windir).join("Fonts").join(f)).ok())
    else {
        return;
    };
    let mut fonts = egui::FontDefinitions::default();
    fonts.font_data.insert("nirmala".into(), Arc::new(egui::FontData::from_owned(bytes)));
    for family in [egui::FontFamily::Proportional, egui::FontFamily::Monospace] {
        fonts.families.entry(family).or_default().push("nirmala".into());
    }
    ctx.set_fonts(fonts);
}

fn apply_style(ctx: &egui::Context) {
    // Light no matter what Windows is set to, title bar included.
    ctx.set_theme(egui::Theme::Light);
    ctx.send_viewport_cmd(egui::ViewportCommand::SetTheme(egui::SystemTheme::Light));
    ctx.all_styles_mut(|style| {
        style.spacing.item_spacing = vec2(8.0, 8.0);
        style.spacing.button_padding = vec2(12.0, 6.0);
        style.spacing.interact_size.y = 28.0;
        let v = &mut style.visuals;
        v.override_text_color = Some(INK);
        v.panel_fill = Color32::WHITE;
        v.window_fill = Color32::WHITE;
        v.extreme_bg_color = SOFT;
        v.selection.bg_fill = Color32::from_rgb(222, 218, 252);
        v.selection.stroke = Stroke::new(1.0, ACCENT);
        v.text_cursor.stroke = Stroke::new(1.5, ACCENT);
        for w in [&mut v.widgets.inactive, &mut v.widgets.hovered, &mut v.widgets.active, &mut v.widgets.open] {
            w.corner_radius = CornerRadius::same(10);
        }
        v.widgets.inactive.weak_bg_fill = SOFT;
        v.widgets.inactive.bg_fill = SOFT;
        v.widgets.hovered.weak_bg_fill = Color32::from_rgb(234, 232, 252);
        v.widgets.hovered.bg_stroke = Stroke::new(1.0, Color32::from_rgb(196, 189, 245));
    });
}

/// A floating white surface.
fn card(radius: u8) -> Frame {
    Frame::new()
        .fill(Color32::WHITE)
        .stroke(Stroke::new(1.0, EDGE))
        .corner_radius(CornerRadius::same(radius))
        .shadow(Shadow { offset: [0, 6], blur: 24, spread: 0, color: Color32::from_black_alpha(28) })
}

#[derive(Clone, Copy)]
enum Icon {
    Menu,
    Close,
    Mic,
    Stop,
    Send,
}

/// A round button with a hand-drawn icon, so it looks the same on every system.
fn round_button(ui: &mut egui::Ui, icon: Icon, size: f32, fill: Color32, ink: Color32, tip: &str) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(vec2(size, size), egui::Sense::click());
    let response = response.on_hover_text(tip).on_hover_cursor(egui::CursorIcon::PointingHand);
    let enabled = ui.is_enabled();
    let hover = ui.ctx().animate_bool(response.id, response.hovered() && enabled);
    let fade = |c: Color32| if enabled { c } else { c.gamma_multiply(0.4) };
    let p = ui.painter();
    let c = rect.center();
    let u = size / 36.0;
    p.circle_filled(c, size / 2.0 + hover, fade(fill));
    let line = Stroke::new(2.0 * u, fade(ink));
    let at = |x: f32, y: f32| c + vec2(x, y) * u;
    match icon {
        Icon::Menu => {
            for (y, knob) in [(-5.0, 3.0), (5.0, -3.0)] {
                p.line_segment([at(-8.0, y), at(8.0, y)], line);
                p.circle(at(knob, y), 2.8 * u, fade(fill), line);
            }
        }
        Icon::Close => {
            p.line_segment([at(-5.0, -5.0), at(5.0, 5.0)], line);
            p.line_segment([at(-5.0, 5.0), at(5.0, -5.0)], line);
        }
        Icon::Mic => {
            p.rect_filled(egui::Rect::from_center_size(at(0.0, -3.0), vec2(6.0, 11.0) * u), 3.0 * u, fade(ink));
            let cup = [(-6.0, -1.0), (-5.0, 3.0), (-3.0, 5.0), (0.0, 6.0), (3.0, 5.0), (5.0, 3.0), (6.0, -1.0)];
            p.add(egui::Shape::line(cup.iter().map(|&(x, y)| at(x, y)).collect(), line));
            p.line_segment([at(0.0, 6.0), at(0.0, 9.0)], line);
        }
        Icon::Stop => {
            p.rect_filled(egui::Rect::from_center_size(c, vec2(11.0, 11.0) * u), 2.5 * u, fade(ink));
        }
        Icon::Send => {
            p.line_segment([at(0.0, 7.0), at(0.0, -6.0)], line);
            p.add(egui::Shape::line(vec![at(-6.0, 0.0), at(0.0, -6.5), at(6.0, 0.0)], line));
        }
    }
    response
}

/// Right-click a text field to paste (Ctrl+V works too).
fn paste_menu(field: &egui::Response) {
    field.context_menu(|ui| {
        if ui.button("Paste").clicked() {
            field.request_focus();
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::RequestPaste);
            ui.close();
        }
    });
}

/// An on/off switch with its label.
fn switch(ui: &mut egui::Ui, on: &mut bool, label: &str) {
    ui.horizontal(|ui| {
        ui.label(label);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let (rect, mut response) = ui.allocate_exact_size(vec2(36.0, 20.0), egui::Sense::click());
            if response.clicked() {
                *on = !*on;
                response.mark_changed();
            }
            let t = ui.ctx().animate_bool(response.id, *on);
            let off = Color32::from_rgb(205, 206, 214);
            ui.painter().rect_filled(rect, 10.0, off.lerp_to_gamma(ACCENT, t));
            let x = egui::lerp(rect.left() + 10.0..=rect.right() - 10.0, t);
            ui.painter().circle_filled(egui::pos2(x, rect.center().y), 8.0, Color32::WHITE);
        });
    });
}

/// A selectable rounded chip.
fn chip(ui: &mut egui::Ui, selected: bool, text: &str) -> bool {
    let (fill, ink) = if selected { (ACCENT, Color32::WHITE) } else { (SOFT, INK) };
    let button = egui::Button::new(RichText::new(text).color(ink)).fill(fill).corner_radius(14);
    ui.add(button).clicked()
}

fn heading(ui: &mut egui::Ui, text: &str) {
    ui.add_space(6.0);
    ui.label(RichText::new(text).size(11.0).strong().color(MUTED));
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>, options: Options) -> Self {
        install_fonts(&cc.egui_ctx);
        apply_style(&cc.egui_ctx);
        let gl = cc.gl.clone().expect("the glow renderer provides a GL context");
        let now = Instant::now();
        let mut app = App {
            gl,
            avatar: None,
            wardrobe: Arc::default(),
            brain: None,
            key: std::env::var("SARVAM_API_KEY").unwrap_or_default(),
            show_key: false,
            draft: String::new(),
            chat: Vec::new(),
            error: None,
            language: Language::English,
            voice: VOICES[0],
            speak: true,
            initiate: true,
            busy: false,
            recorder: None,
            playback: None,
            mood: "neutral",
            mood_at: now,
            posture: "stand",
            scene: Scene::ALL
                .into_iter()
                .find(|s| options.scene.as_deref() == Some(s.tag()))
                .unwrap_or(Scene::Sakura),
            panel_open: options.panel,
            last_activity: now,
            unanswered: 0,
            yaw: options.yaw,
            zoom: options.zoom.unwrap_or(0.82),
            started: now,
            last_frame: now,
            snapshot: options.snapshot,
            frames: 0,
            capture_at: options.frames.max(2),
        };
        app.load_model();
        let mut wardrobe = app.wardrobe.lock().unwrap();
        for change in &options.outfit {
            if let Some((garment, what)) = change.split_once('=') {
                let args = if what == "off" {
                    serde_json::json!({"garment": garment, "action": "take_off"})
                } else {
                    serde_json::json!({"garment": garment, "action": "recolor", "color": what})
                };
                println!("{}", wardrobe.apply(&args.to_string()));
            }
        }
        if app.snapshot.is_some() {
            println!("{}", wardrobe.describe());
        }
        drop(wardrobe);
        if let Some(name) = &options.gesture {
            app.set_mood(GESTURES.iter().copied().find(|g| g == name).unwrap_or("neutral"));
        }
        // Without a key there is nothing to do but add one.
        if app.snapshot.is_none() {
            app.panel_open = true;
        }
        if let Some(name) = &options.posture {
            app.posture = POSTURES.iter().copied().find(|p| p == name).unwrap_or("stand");
        }
        for (i, text) in options.say.into_iter().enumerate() {
            app.chat.push(Line { mine: i % 2 == 0, text });
        }
        app
    }

    fn load_model(&mut self) {
        let loaded = Model::parse(MODEL).map_err(|e| format!("{e:#}")).and_then(|model| {
            let renderer = Renderer::new(&self.gl, &model)?;
            Ok((model, renderer))
        });
        match loaded {
            Ok((model, renderer)) => {
                let height = model
                    .primitives
                    .iter()
                    .flat_map(|p| p.positions.iter().map(|v| v.y))
                    .fold(0.5, f32::max);
                *self.wardrobe.lock().unwrap() = Wardrobe::from_model(&model);
                self.avatar = Some(Avatar {
                    animator: Animator::new(&model),
                    renderer: Arc::new(Mutex::new(renderer)),
                    vertices: Arc::default(),
                    height,
                    model,
                });
                self.error = None;
            }
            Err(e) => self.error = Some(format!("Could not load the model: {e}")),
        }
    }

    fn name(&self) -> String {
        match &self.avatar {
            Some(a) if !a.model.name.trim().is_empty() => a.model.name.trim().to_string(),
            _ => "Aria".into(),
        }
    }

    fn set_mood(&mut self, mood: &'static str) {
        self.mood = mood;
        self.mood_at = Instant::now();
    }

    fn connect(&mut self, ctx: &egui::Context) {
        match Sarvam::new(&self.key) {
            Ok(api) => {
                self.brain = Some(brain::spawn(api, self.name(), self.wardrobe.clone(), ctx.clone()));
                self.panel_open = false;
                self.error = None;
                self.busy = false;
                self.request(Prompt::Initiate("the app just opened; greet the user and start a conversation"));
            }
            Err(e) => self.error = Some(e.message),
        }
    }

    fn request(&mut self, prompt: Prompt) {
        let settings = Settings { language: self.language, voice: self.voice, speak: self.speak, posture: self.posture, scene: self.scene };
        if let Some(brain) = &self.brain {
            if brain.requests.send(Request { prompt, settings }).is_ok() {
                self.busy = true;
                self.playback = None;
                self.last_activity = Instant::now();
            }
        }
    }

    fn send_draft(&mut self) {
        let text = self.draft.trim().to_string();
        if text.is_empty() || self.busy {
            return;
        }
        self.draft.clear();
        self.error = None;
        self.unanswered = 0;
        self.chat.push(Line { mine: true, text: text.clone() });
        self.request(Prompt::Text(text));
    }

    fn toggle_recording(&mut self) {
        match self.recorder.take() {
            Some(recorder) => {
                self.unanswered = 0;
                match recorder.finish() {
                    Ok(wav) => self.request(Prompt::Voice(wav)),
                    Err(e) => self.error = Some(format!("Microphone: {e:#}")),
                }
            }
            None => {
                // Stop her talking so the microphone does not pick her up.
                self.playback = None;
                match Recorder::start() {
                    Ok(r) => {
                        self.recorder = Some(r);
                        self.error = None;
                    }
                    Err(e) => self.error = Some(format!("Microphone: {e:#}")),
                }
            }
        }
    }

    fn poll(&mut self) {
        let Some(brain) = &self.brain else { return };
        let events: Vec<Event> = brain.events.try_iter().collect();
        for event in events {
            match event {
                Event::Heard(text) => self.chat.push(Line { mine: true, text }),
                Event::Reply(Tagged { mood, posture, scene, text }) => {
                    self.posture = posture.unwrap_or(self.posture);
                    self.scene = scene.unwrap_or(self.scene);
                    self.set_mood(mood.unwrap_or("neutral"));
                    self.chat.push(Line { mine: false, text });
                }
                Event::Audio(wav) => {
                    // Never talk over the user while the microphone is open.
                    if self.recorder.is_none() {
                        match Playback::start(&wav) {
                            Ok(p) => self.playback = Some(p),
                            Err(e) => self.error = Some(format!("Speaker: {e:#}")),
                        }
                    }
                }
                Event::Error(e) => {
                    self.error = Some(e.message);
                    if e.auth {
                        self.panel_open = true;
                        self.brain = None;
                        self.busy = false;
                    }
                }
                Event::Done => {
                    self.busy = false;
                    self.last_activity = Instant::now();
                }
            }
        }
    }

    fn tick(&mut self) {
        if self.playback.as_ref().is_some_and(Playback::finished) {
            self.playback = None;
            self.last_activity = Instant::now();
        }
        if self.recorder.as_ref().is_some_and(|r| r.started.elapsed().as_secs_f32() >= MAX_RECORD_SECONDS) {
            self.toggle_recording();
        }
        if self.playback.is_none() && self.mood_at.elapsed().as_secs_f32() > HOLD_SECONDS && self.snapshot.is_none() {
            self.mood = "neutral";
        }
        // A twirl is over quickly; afterwards she is simply standing again.
        if self.posture == "spin" && self.mood_at.elapsed().as_secs_f32() > 1.5 && self.snapshot.is_none() {
            self.posture = "stand";
        }
        let quiet = !self.busy && self.playback.is_none() && self.recorder.is_none() && self.draft.is_empty();
        if self.initiate
            && self.brain.is_some()
            && quiet
            && self.unanswered < MAX_UNANSWERED
            && self.last_activity.elapsed().as_secs_f32() > IDLE_SECONDS
        {
            self.unanswered += 1;
            self.request(Prompt::Initiate(
                "the user has been quiet for a while; gently start a new topic or ask them something",
            ));
        }
    }

    fn draw_avatar(&mut self, ui: &mut egui::Ui) {
        let (rect, response) = ui.allocate_exact_size(ui.available_size(), egui::Sense::drag());
        if response.dragged() {
            self.yaw += response.drag_delta().x * 0.01;
        }
        if response.hovered() {
            let scroll = ui.input(|i| i.smooth_scroll_delta.y);
            self.zoom = (self.zoom * (1.0 + scroll * 0.002)).clamp(0.6, 4.0);
        }
        let now = Instant::now();
        // Snapshots step in big strides so the pose has settled by the captured frame.
        let dt = if self.snapshot.is_some() { 0.1 } else { now.duration_since(self.last_frame).as_secs_f32().min(0.1) };
        self.last_frame = now;
        let time = now.duration_since(self.started).as_secs_f32();
        let voice = self.playback.as_ref().map_or(0.0, Playback::level);
        let Some(avatar) = &mut self.avatar else { return };

        avatar.animator.update(time, dt, self.mood, self.posture, voice);
        let world = avatar.animator.pose(&avatar.model, time, dt);
        avatar.animator.skin(&avatar.model, &world, &mut avatar.vertices.lock().unwrap());

        // Cheek positions follow the head.
        let mut blush = Blush { amount: avatar.animator.blush(), ..Blush::default() };
        if let Some(&head) = avatar.model.bones.get("head") {
            let s = avatar.height / 1.6;
            let forward = if avatar.model.faces_back { -0.07 } else { 0.07 };
            for (cheek, x) in blush.cheeks.iter_mut().zip([-0.043, 0.043]) {
                *cheek = world[head].transform_point3(Vec3::new(x * s, 0.035 * s, forward * s)).into();
            }
        }

        // By default the whole body floats above the message bar; zooming in moves up to the face.
        let h = avatar.height;
        let fov = 30f32.to_radians();
        let focus = h * (0.44 + 0.42 * ((self.zoom - 0.82) / 1.9).clamp(0.0, 1.0));
        let distance = h * 0.56 / (fov * 0.5).tan() / self.zoom;
        let target = Vec3::new(0.0, focus, 0.0);
        let eye = target + Vec3::new(self.yaw.sin(), 0.0, self.yaw.cos()) * distance;
        let aspect = (rect.width() / rect.height().max(1.0)).max(0.1);
        let view_proj = proj::perspective(fov, aspect, 0.05, 50.0) * look_at_mat4(eye, target, Vec3::Y);

        // Put the scenery's ground where her feet are on screen.
        let floor = view_proj.project_point3(Vec3::ZERO);
        let feet = rect.center().y - floor.y * rect.height() * 0.5;
        scene::paint(ui.painter(), rect, feet, time, self.scene);

        let renderer = avatar.renderer.clone();
        let vertices = avatar.vertices.clone();
        let looks = self.wardrobe.lock().unwrap().looks();
        let callback = eframe::egui_glow::CallbackFn::new(move |_info, painter| {
            // egui has already set the viewport and scissor to `rect`.
            renderer.lock().unwrap().draw(painter.gl(), view_proj, &vertices.lock().unwrap(), &looks, blush);
        });
        ui.painter().add(egui::PaintCallback { rect, callback: Arc::new(callback) });
    }

    fn toggle_button(&mut self, ctx: &egui::Context) {
        egui::Area::new(egui::Id::unique("toggle"))
            .anchor(Align2::RIGHT_TOP, vec2(-14.0, 14.0))
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                card(21).show(ui, |ui| {
                    let (icon, tip) = if self.panel_open { (Icon::Close, "Close") } else { (Icon::Menu, "API key and settings") };
                    if round_button(ui, icon, 40.0, Color32::WHITE, INK, tip).clicked() {
                        self.panel_open = !self.panel_open;
                    }
                });
                // A dot says whether she is connected.
                let dot = if self.brain.is_some() { Color32::from_rgb(46, 184, 114) } else { DANGER };
                let corner = ui.min_rect().right_top() + vec2(-6.0, 6.0);
                ui.painter().circle(corner, 5.0, dot, Stroke::new(2.0, Color32::WHITE));
            });
    }

    fn settings_card(&mut self, ctx: &egui::Context) {
        let shown = ctx.animate_bool_with_time(egui::Id::unique("card"), self.panel_open, 0.18);
        if shown == 0.0 {
            return;
        }
        let height = ctx.content_rect().height() - 170.0;
        egui::Area::new(egui::Id::unique("settings"))
            .anchor(Align2::RIGHT_TOP, vec2(-14.0, 64.0 - (1.0 - shown) * 10.0))
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                ui.set_opacity(shown);
                card(18).inner_margin(Margin::same(16)).show(ui, |ui| {
                    ui.set_width(280.0);
                    egui::ScrollArea::vertical().max_height(height).min_scrolled_height(height).show(ui, |ui| {
                        ui.set_width(280.0);
                        self.settings(ui);
                    });
                });
            });
    }

    fn settings(&mut self, ui: &mut egui::Ui) {
        heading(ui, "SARVAM API KEY");
        if self.brain.is_some() {
            ui.horizontal(|ui| {
                ui.label(RichText::new("● Connected").color(Color32::from_rgb(34, 150, 92)));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button("Change key").clicked() {
                        self.brain = None;
                        self.busy = false;
                        self.playback = None;
                        self.key.clear();
                    }
                });
            });
        } else {
            let field = egui::TextEdit::singleline(&mut self.key)
                .password(!self.show_key)
                .hint_text("Paste your key")
                .margin(Margin::symmetric(10, 8))
                .desired_width(f32::INFINITY);
            let response = ui.add(field);
            paste_menu(&response);
            switch(ui, &mut self.show_key, "Show key");
            let ready = !self.key.trim().is_empty();
            let button = egui::Button::new(RichText::new("Start talking").strong().color(Color32::WHITE))
                .fill(ACCENT)
                .min_size(vec2(ui.available_width(), 34.0));
            let clicked = ui.add_enabled(ready, button).clicked();
            let enter = response.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            if ready && (clicked || enter) {
                self.connect(ui.ctx());
            }
            ui.label(
                RichText::new("Kept in memory only and sent only to api.sarvam.ai. Get one at dashboard.sarvam.ai.")
                    .size(11.0)
                    .color(MUTED),
            );
        }

        heading(ui, "LANGUAGE");
        ui.horizontal(|ui| {
            for l in Language::ALL {
                if chip(ui, self.language == l, l.label()) && self.language != l {
                    self.language = l;
                    if self.brain.is_some() && !self.busy {
                        self.request(Prompt::Initiate(
                            "the user just switched language; say one short line in the new language",
                        ));
                    }
                }
            }
        });

        heading(ui, "VOICE");
        egui::ComboBox::from_id_salt("voice").selected_text(self.voice).width(ui.available_width()).show_ui(ui, |ui| {
            for v in VOICES {
                ui.selectable_value(&mut self.voice, v, v);
            }
        });
        switch(ui, &mut self.speak, "Speak replies");
        switch(ui, &mut self.initiate, "Let her start chats");

        heading(ui, "WARDROBE");
        self.wardrobe_rows(ui);

        if !self.chat.is_empty() {
            heading(ui, "HISTORY");
            let name = self.name();
            ui.collapsing("Conversation", |ui| {
                for line in &self.chat {
                    let who = if line.mine { "You" } else { name.as_str() };
                    ui.label(RichText::new(who).size(11.0).color(if line.mine { MUTED } else { ACCENT }));
                    ui.add(egui::Label::new(&line.text).wrap());
                }
            });
        }

    }

    fn wardrobe_rows(&mut self, ui: &mut egui::Ui) {
        let mut wardrobe = self.wardrobe.lock().unwrap();
        if wardrobe.garments.is_empty() {
            ui.label("This model has no separate clothes.");
        }
        for g in &mut wardrobe.garments {
            ui.horizontal(|ui| {
                let label = format!("{} · {}", g.id, g.area);
                ui.add_enabled(g.removable, egui::Checkbox::new(&mut g.worn, label))
                    .on_disabled_hover_text("Main garments always stay on");
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let current = g.color.as_ref().map_or_else(|| "original".to_string(), |c| c.0.clone());
                    ui.menu_button(current, |ui| {
                        if ui.button("original").clicked() {
                            g.color = None;
                            ui.close();
                        }
                        for (name, [r, gr, b]) in COLORS {
                            ui.horizontal(|ui| {
                                let (dot, _) = ui.allocate_exact_size(vec2(14.0, 14.0), egui::Sense::hover());
                                ui.painter().circle(
                                    dot.center(),
                                    6.0,
                                    Color32::from_rgb(r, gr, b),
                                    Stroke::new(1.0, EDGE),
                                );
                                if ui.button(name).clicked() {
                                    g.color = crate::wardrobe::parse_color(name).map(|c| (name.to_string(), c));
                                    ui.close();
                                }
                            });
                        }
                    });
                });
            });
        }
    }

    fn bubble(ui: &mut egui::Ui, text: &str, mine: bool, width: f32) {
        let layout = if mine { egui::Align::Max } else { egui::Align::Min };
        ui.with_layout(egui::Layout::top_down(layout), |ui| {
            let frame = if mine { card(16).fill(ACCENT).stroke(Stroke::NONE) } else { card(16) };
            frame.inner_margin(Margin::symmetric(12, 8)).show(ui, |ui| {
                ui.set_max_width(width * 0.82);
                let ink = if mine { Color32::WHITE } else { INK };
                ui.add(egui::Label::new(RichText::new(text).color(ink)).wrap());
            });
        });
    }

    /// The latest exchange, the typing indicator and any error, then the message bar.
    fn floating_chat(&mut self, ctx: &egui::Context) {
        let width = ctx.content_rect().width() - 28.0;
        egui::Area::new(egui::Id::unique("chat"))
            .anchor(Align2::CENTER_BOTTOM, vec2(0.0, -14.0))
            .order(egui::Order::Middle)
            .show(ctx, |ui| {
                ui.set_width(width);
                let quiet = self.last_activity.elapsed().as_secs_f32();
                let talking = self.busy || self.playback.is_some();
                let visibility = if talking { 1.0 } else { (BUBBLE_SECONDS - quiet).clamp(0.0, 1.0) };
                if visibility > 0.0 && !self.panel_open {
                    ui.scope(|ui| {
                        ui.set_opacity(visibility);
                        egui::ScrollArea::vertical()
                            .id_salt("bubbles")
                            .max_height(150.0)
                            .stick_to_bottom(true)
                            .show(ui, |ui| {
                                ui.set_width(width);
                                let from = self.chat.len().saturating_sub(2);
                                for line in &self.chat[from..] {
                                    Self::bubble(ui, &line.text, line.mine, width);
                                }
                                if self.busy {
                                    Self::bubble(ui, "•••", false, width);
                                }
                            });
                    });
                }
                if let Some(error) = self.error.clone() {
                    card(14).inner_margin(Margin::symmetric(12, 8)).show(ui, |ui| {
                        ui.horizontal(|ui| {
                            if round_button(ui, Icon::Close, 20.0, SOFT, DANGER, "Dismiss").clicked() {
                                self.error = None;
                            }
                            ui.add(egui::Label::new(RichText::new(error).color(DANGER)).wrap());
                        });
                    });
                }
                self.message_bar(ui, width);
            });
    }

    fn message_bar(&mut self, ui: &mut egui::Ui, width: f32) {
        card(27).inner_margin(Margin::symmetric(8, 8)).show(ui, |ui| {
            ui.set_width(width - 18.0);
            ui.horizontal(|ui| {
                let connected = self.brain.is_some();
                let seconds = self.recorder.as_ref().map(|r| r.started.elapsed().as_secs());
                let (icon, fill, ink, tip) = match seconds {
                    Some(_) => (Icon::Stop, DANGER, Color32::WHITE, "Stop and send"),
                    None => (Icon::Mic, SOFT, INK, "Speak"),
                };
                let can_record = connected && (seconds.is_some() || !self.busy);
                let mic = ui.add_enabled_ui(can_record, |ui| round_button(ui, icon, 36.0, fill, ink, tip)).inner;
                if mic.clicked() {
                    self.toggle_recording();
                }
                let hint = match seconds {
                    Some(s) => format!("Listening… {s}s"),
                    None if connected => "Type a message…".to_string(),
                    None => "Add your API key, top right".to_string(),
                };
                let field = egui::TextEdit::singleline(&mut self.draft)
                    .hint_text(RichText::new(hint).color(MUTED))
                    .frame(Frame::NONE)
                    .margin(Margin::symmetric(4, 8))
                    .desired_width(ui.available_width() - 44.0);
                let response = ui.add_enabled(connected, field);
                paste_menu(&response);
                let enter = response.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                let can_send = connected && !self.busy && !self.draft.trim().is_empty();
                let send = ui
                    .add_enabled_ui(can_send, |ui| round_button(ui, Icon::Send, 36.0, ACCENT, Color32::WHITE, "Send"))
                    .inner;
                if send.clicked() || enter {
                    self.send_draft();
                    response.request_focus();
                }
            });
        });
    }

    fn handle_snapshot(&mut self, ctx: &egui::Context) {
        let Some(path) = self.snapshot.clone() else { return };
        self.frames += 1;
        if self.frames == self.capture_at {
            let close = ctx.clone();
            ctx.request_screenshot(move |image: Arc<egui::ColorImage>| {
                let [w, h] = image.size;
                let bytes: Vec<u8> = image.pixels.iter().flat_map(|p| p.to_array()).collect();
                if let Err(e) = image::save_buffer(&path, &bytes, w as u32, h as u32, image::ExtendedColorType::Rgba8) {
                    eprintln!("snapshot failed: {e}");
                }
                close.send_viewport_cmd(egui::ViewportCommand::Close);
                close.request_repaint();
            });
        }
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.poll();
        self.tick();

        egui::CentralPanel::default()
            .frame(Frame::new().fill(Color32::WHITE))
            .show(ui, |ui| self.draw_avatar(ui));
        let ctx = ui.ctx().clone();
        self.floating_chat(&ctx);
        self.settings_card(&ctx);
        self.toggle_button(&ctx);

        self.handle_snapshot(&ctx);
        // About 30 fps is plenty for idle animation and lip sync.
        let wait = if self.snapshot.is_some() { 1 } else { 33 };
        ctx.request_repaint_after(std::time::Duration::from_millis(wait));
    }

    fn on_exit(&mut self, gl: Option<&glow::Context>) {
        if let (Some(gl), Some(avatar)) = (gl, &self.avatar) {
            avatar.renderer.lock().unwrap().destroy(gl);
        }
    }
}
