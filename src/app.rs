//! The window: she and her surroundings fill it, with a floating message bar at the bottom and a
//! round button top right that opens the API key and settings card. Only she moves herself, the
//! room and the camera.

use crate::audio::{MAX_RECORD_SECONDS, Playback, Recorder, chime};
use crate::avatar::{Animator, Vertex};
use crate::brain::{self, Brain, Event, Prompt, Request, Settings, Tagged};
use crate::gesture::{GESTURES, HOLD_SECONDS, POSTURES, seated, SETUP};
use crate::render::{self, Blush, Lighting, Renderer};
use crate::room::{self, Room};
use crate::store::{self, Store};
use crate::trial;
use chrono::{Local, Timelike};
use crate::sarvam::{ApiError, Language, Sarvam};
use crate::chess;
use crate::scene::{self, Scene};
use crate::outfit::Outfit;
use crate::bloom::Bloom;
use crate::panel::{Look, Panel};
use crate::papers::Papers;
use crate::setup::{self, Outcome, Setup};
use crate::vrm::Model;
use eframe::egui::{self, Align2, Color32, CornerRadius, Frame, Margin, RichText, Shadow, Stroke, vec2};
use eframe::glow;
use glam::{Mat4, Vec3};
use glam::camera::rh::proj::opengl as proj;
use glam::camera::rh::view::look_at_mat4;
use std::path::{Path, PathBuf};

use std::sync::{Arc, Mutex};
use std::time::Instant;

/// How long a silence lasts before she starts a new topic herself.
const IDLE_SECONDS: f32 = 90.0;
/// After this long without the user she settles down on her bed.
const BORED_SECONDS: f32 = 180.0;
/// She stops after this many unanswered openers, so an unattended window costs nothing more.
const MAX_UNANSWERED: u32 = 2;
/// Speech bubbles fade away after this much quiet.
const BUBBLE_SECONDS: f32 = 25.0;
/// During chess the bottom of the window belongs to the chat, so nothing covers the board.
const CHAT_STRIP: f32 = 150.0;
/// How long the board stays in view after a move, before the camera turns to her.
const LOOK_AFTER: f32 = 0.7;

pub(crate) const ACCENT: Color32 = Color32::from_rgb(108, 92, 231);
pub(crate) const INK: Color32 = Color32::from_rgb(32, 33, 40);
pub(crate) const MUTED: Color32 = Color32::from_rgb(122, 124, 138);
pub(crate) const SOFT: Color32 = Color32::from_rgb(243, 243, 247);
const EDGE: Color32 = Color32::from_rgb(228, 228, 235);
pub(crate) const DANGER: Color32 = Color32::from_rgb(214, 64, 69);

pub const SIZE: [f32; 2] = [400.0, 680.0];

/// No key and no trial yet, so the setup comes first.
pub fn nothing_set_up() -> bool {
    std::env::var("SARVAM_API_KEY").unwrap_or_default().is_empty() && store::key::load().is_none() && !trial::started()
}

pub struct Options {
    /// Open the first-run setup at this page.
    pub setup: Option<usize>,
    /// Save one frame to this PNG and quit (used to check rendering).
    pub snapshot: Option<PathBuf>,
    pub outfit: Option<String>,
    pub zoom: Option<f32>,
    pub gesture: Option<String>,
    pub panel: bool,
    /// Show her asking for the screen.
    pub ask_screen: bool,
    /// Show the document card at a step such as "where:extract".
    pub document: Option<String>,
    /// Show the screen-help panel, without giving her the screen.
    pub takeover: bool,
    /// Begin with a gust of wind.
    pub wind: bool,
    /// Camera at her face.
    pub close: bool,
    /// The wide picture for the installer: no controls, and her on the left from the waist up.
    pub art: bool,
    /// The same in the shape of a video thumbnail.
    pub wide: bool,
    /// Time of day in hours.
    pub hour: Option<f32>,
    /// Lamp off and curtains drawn.
    pub dark: bool,
    /// Moves to lay out on the chess board, e.g. "e2e4,e7e5"; a lone square picks that piece up.
    pub chess: Option<String>,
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
    /// Mattress height that suits her legs, in the room's own metres.
    seat: f32,
}

struct Line {
    mine: bool,
    text: String,
}

pub struct App {
    gl: Arc<glow::Context>,
    avatar: Option<Avatar>,
    outfit: Outfit,
    /// An outfit change waiting for the start of the next frame.
    changing_into: Option<Outfit>,
    brain: Option<Brain>,
    key: String,
    /// What the user wants to be called, as shown in the setup and the settings.
    user_name: String,
    show_key: bool,
    /// Talking on the free trial rather than the user's own key.
    trial: bool,
    /// The setup, while it is open in place of everything else.
    setup: Option<Setup>,
    /// Frames left in which the window is put back to its usual shape.
    reshape: u32,
    draft: String,
    chat: Vec<Line>,
    error: Option<String>,
    language: Language,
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
    store: Arc<Mutex<Store>>,
    room: Option<Arc<Room>>,
    bloom: Arc<Mutex<Bloom>>,
    lamp: bool,
    /// The lamp fading up or down, 0..1.
    lamp_glow: f32,
    /// Only set by development snapshots: draw the installer's picture.
    art: bool,
    /// Only set by development snapshots: the time of day to show.
    forced_hour: Option<f32>,
    curtains_open: bool,
    /// How far the curtains have slid, 0..1.
    curtains: f32,
    close_up: bool,
    /// Seconds since a gust of wind began.
    gust: f32,
    /// How far the wind has carried the petals, in points.
    blown: f32,
    camera: Vec3,
    zoom: f32,
    /// Emotions still to come in the current reply, and when the reply arrived.
    cues: Vec<(f32, &'static str)>,
    cue_since: Instant,
    cue_seconds: f32,
    alarm_sound: Option<Playback>,
    alarm_checked: Instant,
    /// Alarms she still has to mention.
    to_announce: Vec<String>,
    last_user: Instant,
    bored: bool,
    /// Only used by development snapshots.
    yaw: f32,
    forced_zoom: Option<f32>,
    eye: Vec3,
    chess: Option<chess::Game>,
    /// Set while she has the screen; the window is then only her control panel.
    panel: Option<Panel>,
    /// The document card.
    papers: Papers,
    /// She has asked to use the screen and not yet had an answer.
    screen_asked: bool,
    /// The user agreed; the panel opens on this frame.
    screen_granted: bool,
    games: u32,
    /// The square a click would choose.
    hover: Option<usize>,
    /// Set by a chess move: the camera watches her face until she has answered.
    watching: Option<Instant>,
    /// What she is saying, held back until her voice has finished.
    pending_text: Option<String>,
    started: Instant,
    last_frame: Instant,
    snapshot: Option<PathBuf>,
    frames: u32,
    capture_at: u32,
}

fn install_fonts(ctx: &egui::Context) {
    // Nirmala UI ships with Windows and covers the scripts of all her Indian languages.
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
pub(crate) fn card(radius: u8) -> Frame {
    Frame::new()
        .fill(Color32::WHITE)
        .stroke(Stroke::new(1.0, EDGE))
        .corner_radius(CornerRadius::same(radius))
        .shadow(Shadow { offset: [0, 6], blur: 24, spread: 0, color: Color32::from_black_alpha(28) })
}

#[derive(Clone, Copy)]
pub(crate) enum Icon {
    Menu,
    Close,
    Mic,
    Stop,
    Send,
}

/// A round button with a hand-drawn icon, so it looks the same on every system.
pub(crate) fn round_button(ui: &mut egui::Ui, icon: Icon, size: f32, fill: Color32, ink: Color32, tip: &str) -> egui::Response {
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
pub(crate) fn paste_menu(field: &egui::Response) {
    field.context_menu(|ui| {
        if ui.button("Paste").clicked() {
            field.request_focus();
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::RequestPaste);
            ui.close();
        }
    });
}

/// An on/off switch with its label.
pub(crate) fn switch(ui: &mut egui::Ui, on: &mut bool, label: &str) {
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
pub(crate) fn chip(ui: &mut egui::Ui, selected: bool, text: &str) -> bool {
    let (fill, ink) = if selected { (ACCENT, Color32::WHITE) } else { (SOFT, INK) };
    let button = egui::Button::new(RichText::new(text).color(ink)).fill(fill).corner_radius(14);
    ui.add(button).clicked()
}

fn heading(ui: &mut egui::Ui, text: &str) {
    ui.add_space(6.0);
    ui.label(RichText::new(text).size(11.0).strong().color(MUTED));
}

/// Where a drawing is in the window: left, bottom, width, height.
fn pixels(info: &egui::PaintCallbackInfo) -> [i32; 4] {
    let p = info.viewport_in_pixels();
    [p.left_px, p.from_bottom_px, p.width_px, p.height_px]
}

/// How long a gust lasts.
const GUST_SECONDS: f32 = 8.0;

/// A gust builds up, blows in a few surges and dies down.
fn gust(since: f32) -> f32 {
    if !(0.0..GUST_SECONDS).contains(&since) {
        return 0.0;
    }
    let ease = |x: f32| {
        let x = x.clamp(0.0, 1.0);
        x * x * (3.0 - 2.0 * x)
    };
    ease(since / 1.4) * ease((GUST_SECONDS - since) / 3.0) * (0.85 + 0.15 * (since * 2.1).sin())
}

/// The breeze that is always there: light, with a stronger breath now and then.
fn breeze(scene: Scene, curtains: f32, time: f32) -> f32 {
    let breath = ((time * 0.31).sin() * (time * 0.13 + 1.0).sin()).max(0.0);
    match scene {
        // Through the window, while the curtains are open.
        Scene::Study => 0.05 * curtains * (0.4 + breath),
        Scene::Plain => 0.04,
        _ => 0.12 + 0.3 * breath,
    }
}

/// Gives the window another size, in the middle of the screen.
fn shape(ctx: &egui::Context, size: [f32; 2], title_bar: bool) {
    ctx.send_viewport_cmd(egui::ViewportCommand::Decorations(title_bar));
    ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(size.into()));
    if let Some(at) = egui::ViewportCommand::center_on_screen(ctx) {
        ctx.send_viewport_cmd(at);
    }
}

fn api(trial: bool, key: &str) -> Result<Sarvam, ApiError> {
    if trial { Sarvam::trial() } else { Sarvam::new(key) }
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>, options: Options) -> Self {
        install_fonts(&cc.egui_ctx);
        apply_style(&cc.egui_ctx);
        let gl = cc.gl.clone().expect("the glow renderer provides a GL context");
        let now = Instant::now();
        // Snapshots are for development, and must not touch the real memory.
        let store = match store::folder() {
            Some(folder) if options.snapshot.is_none() => Store::open(folder.join("data.json")),
            _ => Store::default(),
        };
        let room = Room::new(&gl);
        let mut app = App {
            gl,
            avatar: None,
            outfit: options.outfit.as_deref().and_then(Outfit::from_tag).unwrap_or(Outfit::Coat),
            changing_into: None,
            brain: None,
            key: std::env::var("SARVAM_API_KEY").unwrap_or_default(),
            user_name: String::new(),
            show_key: false,
            trial: false,
            setup: None,
            reshape: 0,
            draft: String::new(),
            chat: Vec::new(),
            error: None,
            language: Language::English,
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
                .unwrap_or(Scene::Study),
            panel_open: options.panel,
            last_activity: now,
            unanswered: 0,
            store: Arc::new(Mutex::new(store)),
            room: None,
            bloom: Arc::default(),
            lamp: !options.dark,
            lamp_glow: if options.dark { 0.0 } else { 1.0 },
            art: options.art,
            forced_hour: options.hour,
            curtains_open: !options.dark,
            curtains: if options.dark { 0.0 } else { 1.0 },
            close_up: options.close,
            gust: if options.wind { 0.0 } else { f32::INFINITY },
            blown: 0.0,
            camera: Vec3::new(0.0, 0.7, 0.0),
            zoom: options.zoom.unwrap_or(0.74),
            cues: Vec::new(),
            cue_since: now,
            cue_seconds: 1.0,
            alarm_sound: None,
            alarm_checked: now,
            to_announce: Vec::new(),
            last_user: now,
            bored: false,
            yaw: options.yaw,
            forced_zoom: options.zoom,
            eye: Vec3::new(0.0, 0.9, 4.0),
            chess: None,
            panel: None,
            papers: options.document.as_deref().map(Papers::preview).unwrap_or_default(),
            screen_asked: false,
            screen_granted: false,
            games: 0,
            hover: None,
            watching: None,
            pending_text: None,
            started: now,
            last_frame: now,
            snapshot: options.snapshot,
            frames: 0,
            capture_at: options.frames.max(2),
        };
        match room {
            Ok(room) => app.room = Some(Arc::new(room)),
            Err(e) => app.error = Some(format!("Could not build the room: {e}")),
        }
        app.load_model();
        if let Some(moves) = &options.chess {
            app.start_chess();
            if let Some(game) = &mut app.chess {
                for m in moves.split(',') {
                    if !game.play(m) {
                        let square = m.as_bytes();
                        if square.len() == 2 {
                            game.selected = Some((square[1] - b'1') as usize * 8 + (square[0] - b'a') as usize);
                        }
                    }
                }
            }
        }
        // Starting a game resets the camera; a snapshot may still ask for her face.
        app.close_up = options.close;
        if let Some(name) = &options.gesture {
            app.set_mood(GESTURES.iter().copied().chain([SETUP]).find(|g| g == name).unwrap_or("neutral"));
        }
        app.user_name = app.store.lock().unwrap().data.user_name.clone();
        // Connect straight away with the saved key; without one there is nothing to do but add it.
        if app.snapshot.is_none() {
            if app.key.is_empty() {
                app.key = store::key::load().unwrap_or_default();
            }
            app.trial = trial::started() && (app.key.is_empty() || app.store.lock().unwrap().data.use_trial);
            app.language = Language::from_code(&app.store.lock().unwrap().data.language).unwrap_or(app.language);
            if let Some(page) = options.setup {
                app.setup = Some(Setup::at(page));
            } else if app.key.is_empty() && !app.trial {
                app.panel_open = true;
            } else {
                app.connect(&cc.egui_ctx);
            }
        } else if let Some(page) = options.setup {
            app.setup = Some(Setup::at(page));
        }
        if let Some(name) = &options.posture {
            app.posture = POSTURES.iter().copied().find(|p| p == name).unwrap_or("stand");
        }
        if options.takeover {
            app.panel = Some(Panel::preview());
        }
        app.screen_asked = options.ask_screen;
        for (i, text) in options.say.into_iter().enumerate() {
            app.chat.push(Line { mine: i % 2 == 0, text });
        }
        app
    }

    /// Loads the current outfit's model in place of the one shown.
    fn load_model(&mut self) {
        let loaded = self.outfit.load().map_err(|e| format!("{e:#}")).and_then(|mut model| {
            let renderer = Renderer::new(&self.gl, &model)?;
            // The textures live on the graphics card now.
            model.images = Vec::new();
            Ok((model, renderer))
        });
        match loaded {
            Ok((model, renderer)) => {
                if let Some(old) = self.avatar.take() {
                    old.renderer.lock().unwrap().destroy(&self.gl);
                }
                let height = model
                    .primitives
                    .iter()
                    .flat_map(|p| p.positions.iter().map(|v| v.y))
                    .fold(0.5, f32::max);
                let s = height / 1.6;
                let knee = model.bones.get("leftLowerLeg").map_or(0.45 * s, |&n| model.rest_position(n).y);
                let mut animator = Animator::new(&model);
                if seated(self.posture) && self.scene == Scene::Study {
                    animator.place_at(room::SIT_SPOT * s);
                }
                self.avatar = Some(Avatar {
                    seat: knee / s - 0.055,
                    animator,
                    renderer: Arc::new(Mutex::new(renderer)),
                    vertices: Arc::default(),
                    height,
                    model,
                });
            }
            Err(e) => self.error = Some(format!("Could not load the outfit: {e}")),
        }
    }

    /// The switch waits for the next frame: this one may already hold a draw of the old model.
    fn wear(&mut self, outfit: Outfit) {
        self.changing_into = Some(outfit);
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

    fn api(&self) -> Result<Sarvam, ApiError> {
        api(self.trial, &self.key)
    }

    fn connect(&mut self, ctx: &egui::Context) {
        match self.api() {
            Ok(api) => {
                self.brain = Some(brain::spawn(api, self.name(), self.store.clone(), ctx.clone()));
                self.panel_open = false;
                self.error = None;
                self.busy = false;
                let why = self.opening();
                self.initiate_with(&why);
            }
            Err(e) => self.error = Some(e.message),
        }
    }

    /// Everything the setup was asked to change happens here, at its end.
    fn end_setup(&mut self, setup: Setup, outcome: Outcome, ctx: &egui::Context) {
        match outcome {
            Outcome::Cancelled if setup.first_run => {
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                return;
            }
            Outcome::Cancelled => {
                // Whatever was typed and not confirmed is dropped.
                self.user_name = self.store.lock().unwrap().data.user_name.clone();
                self.key = store::key::load().unwrap_or_default();
                self.language = Language::from_code(&self.store.lock().unwrap().data.language).unwrap_or(self.language);
            }
            Outcome::Finished { own_key } => {
                self.keep_language();
                self.store.lock().unwrap().set_name(&self.user_name);
                // A key saved earlier is kept, for going back to it.
                self.use_trial(!own_key);
                if own_key && !store::key::save(&self.key) {
                    eprintln!("the API key could not be saved");
                }
                self.connect(ctx);
            }
        }
        self.reshape = 3;
    }

    fn use_trial(&mut self, trial: bool) {
        self.trial = trial;
        if trial {
            trial::start();
        }
        let mut store = self.store.lock().unwrap();
        store.data.use_trial = trial;
        store.save();
    }

    fn keep_language(&self) {
        let mut store = self.store.lock().unwrap();
        store.data.language = self.language.code().into();
        store.save();
    }

    fn open_setup(&mut self, ctx: &egui::Context) {
        (self.playback, self.recorder, self.panel_open) = (None, None, false);
        self.setup = Some(Setup::new(false, !self.trial));
        self.reshape = 3;
        ctx.request_repaint();
    }

    /// Why she speaks first when the app opens. She is told plainly when there is nothing to remember,
    /// or she would make something up.
    fn opening(&self) -> String {
        let mut store = self.store.lock().unwrap();
        let mut why = String::from("the app just opened; ");
        if store.remembers() {
            why += "greet the user warmly. You may mention one thing that is really in your memory if it fits, or just greet them";
        } else {
            why += "this is your first meeting. You know nothing about them and have no shared past, so do not pretend to. \
                    Say hello and tell them who you are";
        }
        if !store.data.user_name.is_empty() {
            why += &format!(". Their name is {}", store.data.user_name);
        } else if !store.data.name_asked {
            why += ". You do not know their name: ask what you may call them";
            store.data.name_asked = true;
            store.save();
        } else {
            why += ". You do not know their name; do not use one";
        }
        why
    }

    fn settings_now(&self) -> Settings {
        Settings {
            language: self.language,
            speak: self.speak,
            posture: self.posture,
            scene: self.scene,
            outfit: self.outfit,
            lamp: self.lamp,
            curtains_open: self.curtains_open,
            close_up: self.close_up,
            screen_asked: self.screen_asked,
            document: self.papers.desk.brief(),
            chess: self.chess.as_ref().map(|g| g.result.map_or_else(|| g.turn().description, |r| format!("It is over: {r}."))),
        }
    }

    fn request(&mut self, prompt: Prompt) {
        let settings = self.settings_now();
        self.reveal();
        if let Some(brain) = &self.brain {
            if brain.requests.send(Request { prompt, settings }).is_ok() {
                self.busy = true;
                self.playback = None;
                self.last_activity = Instant::now();
            }
        }
    }

    fn initiate_with(&mut self, why: &str) {
        self.request(Prompt::Initiate(why.to_string()));
    }

    /// The user did something: she is no longer alone.
    fn attended(&mut self) {
        self.unanswered = 0;
        self.last_user = Instant::now();
        self.bored = false;
    }

    /// Puts her words on screen.
    fn reveal(&mut self) {
        if let Some(text) = self.pending_text.take() {
            self.chat.push(Line { mine: false, text });
        }
    }

    fn start_chess(&mut self) {
        if self.chess.as_ref().is_some_and(|g| g.result.is_none()) {
            return;
        }
        self.games += 1;
        self.chess = Some(chess::Game::new(self.games));
        // She gets up and stands behind the table.
        (self.scene, self.posture, self.close_up) = (Scene::Study, "stand", false);
    }

    fn her_turn(&mut self) {
        let Some(game) = self.chess.as_ref().filter(|g| !g.position.white_to_move && g.result.is_none()) else { return };
        let turn = game.turn();
        if self.brain.is_none() {
            self.error = Some("Add your API key so that she can make her move.".into());
            return;
        }
        self.set_mood("thinking");
        self.request(Prompt::Chess(turn));
    }

    /// The user's words while she is waiting to hear whether she may use the screen; true if
    /// they agreed. Anything else leaves it refused.
    fn answered_screen(&mut self, text: &str) -> bool {
        let agreed = std::mem::take(&mut self.screen_asked) && brain::is_yes(text);
        self.screen_granted |= agreed;
        agreed
    }

    /// Hands her the screen. Only the user can do this.
    fn give_screen(&mut self, ctx: &egui::Context) {
        let api = match self.api() {
            Ok(api) if self.brain.is_some() => api,
            _ => {
                self.error = Some("Add your API key first; she needs it to see the screen.".into());
                return;
            }
        };
        self.reveal();
        let from = self.chat.len().saturating_sub(8);
        let lines = self.chat[from..].iter().map(|l| (l.mine, l.text.clone())).collect();
        match Panel::open(ctx, api, self.name(), self.language, self.speak, self.store.clone(), lines) {
            Ok(panel) => {
                (self.panel, self.panel_open, self.chess, self.playback, self.recorder) = (Some(panel), false, None, None, None);
            }
            Err(e) => self.error = Some(format!("Screen help: {e}")),
        }
    }

    /// The user touched a square.
    fn chess_click(&mut self, square: usize) {
        self.attended();
        let Some(game) = &mut self.chess else { return };
        // While she is still busy a piece may be picked up, but not yet moved.
        if self.busy && game.selected.is_some_and(|from| game.targets(from).contains(&square)) {
            return;
        }
        if game.click(square).is_none() {
            return;
        }
        self.error = None;
        self.watching = Some(Instant::now());
        match game.result {
            Some(result) => self.initiate_with(&format!("the chess game just ended: {result}; react to it")),
            None => self.her_turn(),
        }
    }

    fn send_draft(&mut self) {
        let text = self.draft.trim().to_string();
        if text.is_empty() || self.busy {
            return;
        }
        // Answering her question about the screen is not a message to her.
        if self.trial && !(self.screen_asked && brain::is_yes(&text)) {
            if let Err(full) = trial::count() {
                self.error = Some(full);
                return;
            }
        }
        self.draft.clear();
        self.error = None;
        self.attended();
        self.reveal();
        self.chat.push(Line { mine: true, text: text.clone() });
        if self.answered_screen(&text) {
            return;
        }
        self.request(Prompt::Text(text));
    }

    fn toggle_recording(&mut self) {
        match self.recorder.take() {
            Some(recorder) => {
                self.attended();
                match recorder.finish() {
                    Ok(wav) => self.request(Prompt::Voice(wav)),
                    Err(e) => self.error = Some(format!("Microphone: {e:#}")),
                }
            }
            None => {
                // Stop her talking so the microphone does not pick her up.
                self.playback = None;
                self.reveal();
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
                Event::Heard(text) => {
                    self.answered_screen(&text);
                    self.chat.push(Line { mine: true, text });
                }
                Event::ChessMove { game, uci } => {
                    // An answer for a game since put away is ignored.
                    if let Some(g) = self.chess.as_mut().filter(|g| g.id == game) {
                        g.play(&uci);
                        self.error = None;
                    }
                }
                Event::Reply(Tagged { mood, posture, scene, outfit, lamp, curtains_open, close_up, wind, chess, screen, document, cues, text }) => {
                    if wind {
                        self.gust = 0.0;
                    }
                    self.screen_asked |= screen && self.panel.is_none() && !self.screen_granted;
                    if let Some(ask) = document {
                        self.papers.desk.asked(ask);
                    }
                    if let Some(outfit) = outfit {
                        self.wear(outfit);
                    }
                    self.move_to(posture, scene);
                    self.lamp = lamp.unwrap_or(self.lamp);
                    self.curtains_open = curtains_open.unwrap_or(self.curtains_open);
                    self.close_up = close_up.unwrap_or(self.close_up);
                    match chess {
                        Some(true) => self.start_chess(),
                        Some(false) => self.chess = None,
                        None => {}
                    }
                    self.set_mood(mood.unwrap_or("neutral"));
                    self.cues = cues;
                    self.cue_since = Instant::now();
                    // Without a voice, pace the later emotions at reading speed.
                    self.cue_seconds = (text.chars().count() as f32 / 14.0).max(1.0);
                    self.reveal();
                    // With a voice, the words appear only once she has said them.
                    if self.speak {
                        self.pending_text = Some(text);
                    } else {
                        self.chat.push(Line { mine: false, text });
                    }
                }
                Event::Audio(wav) => {
                    // Never talk over the user while the microphone is open.
                    if self.recorder.is_none() && self.panel.is_none() {
                        match Playback::start_at(&wav, if self.mood == "whisper" { 0.45 } else { 1.0 }) {
                            Ok(p) => self.playback = Some(p),
                            Err(e) => self.error = Some(format!("Speaker: {e:#}")),
                        }
                    }
                }
                Event::Error(e) => {
                    let rejected = self.trial && e.auth;
                    self.error = Some(if rejected { "The free trial has ended. Add your own Sarvam key to go on.".into() } else { e.message });
                    if e.auth {
                        // A key the user saved is theirs; the trial has none to delete.
                        if !std::mem::take(&mut self.trial) {
                            store::key::delete();
                        }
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

    /// Her choice of posture and scenery. Sitting needs the bed, so it brings the study with it.
    fn move_to(&mut self, posture: Option<&'static str>, scene: Option<Scene>) {
        self.posture = posture.unwrap_or(self.posture);
        self.scene = scene.unwrap_or(self.scene);
        // At the chess table she stays on her feet, in the study.
        if self.chess.is_some() {
            (self.posture, self.scene) = ("stand", Scene::Study);
            return;
        }
        if seated(self.posture) && self.scene != Scene::Study {
            if posture.is_some_and(seated) {
                self.scene = Scene::Study;
            } else {
                self.posture = "stand";
            }
        }
    }

    fn ring_alarms(&mut self) {
        if self.alarm_checked.elapsed().as_secs_f32() < 1.0 || self.recorder.is_some() {
            return;
        }
        self.alarm_checked = Instant::now();
        let due = self.store.lock().unwrap().take_due(Local::now().timestamp());
        for alarm in due {
            self.chat.push(Line { mine: false, text: format!("Alarm ({}): {}", alarm.when(), alarm.label) });
            self.last_activity = Instant::now();
            self.set_mood("excited");
            self.close_up = true;
            match chime().and_then(|wav| Playback::start(&wav)) {
                Ok(p) => {
                    self.playback = None;
                    self.alarm_sound = Some(p);
                }
                Err(e) => self.error = Some(format!("Speaker: {e:#}")),
            }
            self.to_announce.push(alarm.label);
        }
    }

    fn tick(&mut self) {
        self.ring_alarms();
        // She has answered: back to the board.
        let answered = !self.busy && self.playback.is_none();
        if self.watching.is_some_and(|at| self.chess.is_none() || (answered && at.elapsed().as_secs_f32() > LOOK_AFTER)) {
            self.watching = None;
        }
        // Nothing more on the way and nothing playing: she has finished, or there is no voice.
        if !self.busy && self.playback.is_none() {
            self.reveal();
        }
        if self.alarm_sound.as_ref().is_some_and(Playback::finished) {
            self.alarm_sound = None;
        }
        if !self.to_announce.is_empty() && self.panel.is_none() && self.alarm_sound.is_none() && !self.busy && self.brain.is_some() && self.recorder.is_none() {
            let labels = std::mem::take(&mut self.to_announce).join(", ");
            self.initiate_with(&format!("the alarm '{labels}' just went off; tell the user now"));
        }

        if !self.busy && self.playback.is_none() && self.brain.is_some() && self.panel.is_none() && self.recorder.is_none() {
            if let Some(result) = self.papers.desk.tell() {
                self.request(Prompt::Document(result));
            }
        }

        // Later emotions in a reply arrive as she gets to them.
        let progress = match &self.playback {
            Some(p) => p.progress(),
            None if self.busy && self.speak => 0.0,
            None => self.cue_since.elapsed().as_secs_f32() / self.cue_seconds,
        };
        while self.cues.first().is_some_and(|c| progress >= c.0) {
            let (_, mood) = self.cues.remove(0);
            self.set_mood(mood);
        }

        // Left alone for a few minutes, she goes to sit on her bed. This costs no requests.
        let idle = !self.busy && self.playback.is_none() && self.recorder.is_none() && self.draft.is_empty();
        if !self.bored && idle && !self.papers.desk.engaged() && self.panel.is_none() && self.chess.is_none() && self.snapshot.is_none() && self.last_user.elapsed().as_secs_f32() > BORED_SECONDS {
            self.bored = true;
            let pastime = if Local::now().second() % 2 == 0 { "read" } else { "sit" };
            self.move_to(Some(pastime), Some(Scene::Study));
            self.close_up = false;
            self.set_mood("sleepy");
        }

        if self.playback.as_ref().is_some_and(Playback::finished) {
            self.playback = None;
            self.last_activity = Instant::now();
        }
        if self.recorder.as_ref().is_some_and(|r| r.started.elapsed().as_secs_f32() >= MAX_RECORD_SECONDS) {
            self.toggle_recording();
        }
        if self.playback.is_none() && self.mood_at.elapsed().as_secs_f32() > HOLD_SECONDS && self.snapshot.is_none()
            // A long think at the chess board keeps its expression.
            && !(self.busy && self.chess.is_some())
        {
            self.mood = "neutral";
        }
        // A twirl is over quickly; afterwards she is simply standing again.
        if self.posture == "spin" && self.mood_at.elapsed().as_secs_f32() > 1.5 && self.snapshot.is_none() {
            self.posture = "stand";
        }
        let quiet = !self.busy && self.playback.is_none() && self.recorder.is_none() && self.draft.is_empty();
        if self.initiate
            && self.panel.is_none()
            && self.brain.is_some()
            && quiet
            && !self.papers.desk.engaged()
            && self.chess.is_none()
            && self.unanswered < MAX_UNANSWERED
            && self.last_activity.elapsed().as_secs_f32() > IDLE_SECONDS
        {
            self.unanswered += 1;
            self.initiate_with("the user has been quiet for a while; gently start a new topic, or say what you are doing. Do not ask about anything they never mentioned");
        }
    }

    fn hour(&self) -> f32 {
        let now = Local::now();
        self.forced_hour.unwrap_or(now.hour() as f32 + now.minute() as f32 / 60.0)
    }

    fn draw_avatar(&mut self, ui: &mut egui::Ui) {
        // Only the chess board reacts to the mouse.
        let sense = if self.chess.is_some() { egui::Sense::click() } else { egui::Sense::hover() };
        let (rect, response) = ui.allocate_exact_size(ui.available_size(), sense);
        // At the chess table the view is composed above the chat; the room carries on below it.
        let below = if self.chess.is_some() { CHAT_STRIP } else { 0.0 };
        let composed = (rect.height() - below).max(1.0);
        let now = Instant::now();
        // Snapshots step in big strides so the pose has settled by the captured frame.
        let dt = if self.snapshot.is_some() { 0.1 } else { now.duration_since(self.last_frame).as_secs_f32().min(0.1) };
        self.last_frame = now;
        let time = now.duration_since(self.started).as_secs_f32();
        let voice = self.playback.as_ref().map_or(0.0, Playback::level);
        self.curtains += ((if self.curtains_open { 1.0 } else { 0.0 }) - self.curtains) * (dt * 2.5).min(1.0);
        self.lamp_glow += ((if self.lamp { 1.0 } else { 0.0 }) - self.lamp_glow) * (dt * 3.0).min(1.0);
        let hour = self.hour();
        let study = self.scene == Scene::Study;
        // A secret is told close up.
        let near = self.close_up || self.mood == "whisper";
        let listening = self.recorder.is_some();
        let speaking = self.playback.is_some();
        let playing = self.chess.is_some();
        // At the table the camera is on her face after a move, or when she brings it closer.
        let on_face = playing && (near || self.watching.is_some_and(|at| at.elapsed().as_secs_f32() > LOOK_AFTER));
        let Some(avatar) = &mut self.avatar else { return };

        let h = avatar.height;
        let s = h / 1.6;
        let spot = if study && seated(self.posture) { room::SIT_SPOT * s } else { Vec3::ZERO };
        if study {
            avatar.animator.go_to(spot);
        } else {
            avatar.animator.place_at(spot);
        }
        avatar.animator.update(time, dt, self.mood, self.posture, voice, listening || speaking);
        self.gust += dt;
        let wind = breeze(self.scene, self.curtains, time).max(gust(self.gust));
        self.blown += gust(self.gust) * dt * 120.0;
        avatar.animator.set_wind(wind);
        let world = avatar.animator.pose(&avatar.model, time, dt);
        avatar.animator.skin(&avatar.model, &world, &mut avatar.vertices.lock().unwrap());
        let bone = |name: &str| avatar.model.bones.get(name).map(|&n| world[n]);

        // Cheek positions follow the head.
        let mut blush = Blush { amount: avatar.animator.blush(), ..Blush::default() };
        let mut face = Vec3::new(0.0, h * 0.86, 0.0);
        if let Some(head) = bone("head") {
            let forward = if avatar.model.faces_back { -0.07 } else { 0.07 };
            for (cheek, x) in blush.cheeks.iter_mut().zip([-0.043, 0.043]) {
                *cheek = head.transform_point3(Vec3::new(x * s, 0.035 * s, forward * s)).into();
            }
            face = head.transform_point3(Vec3::ZERO) + Vec3::Y * 0.01 * s;
        }

        // The camera glides between her whole figure and her face, as she chooses.
        let place = avatar.animator.place;
        let (target, zoom) = if near || on_face {
            (face, if playing { 2.3 } else { 2.1 })
        } else {
            let middle = if seated(self.posture) && study { 0.41 } else { 0.44 };
            (Vec3::new(place.x * 0.6, h * middle, place.z * 0.6), if study { 0.74 } else { 0.82 })
        };
        let (target, zoom) = if self.art { (Vec3::new(0.0, h * 0.83, 0.0), 1.62) } else { (target, zoom) };
        let ease = if self.snapshot.is_some() { 0.5 } else { (dt * 2.5).min(1.0) };
        self.zoom += (self.forced_zoom.unwrap_or(zoom) - self.zoom) * ease;
        let fov = 30f32.to_radians();
        let (target, eye) = if playing && !on_face {
            // Looking down over the table, with her face and the whole board in view.
            let (target, eye) = chess::camera();
            (target * s, eye * s)
        } else {
            let distance = h * 0.56 / (fov * 0.5).tan() / self.zoom;
            // In the study she is seen from a little above, which shows the depth of the room.
            let raise = if study && !near && !on_face { 0.13 } else { 0.0 };
            (target, target + Vec3::new(self.yaw.sin(), raise, self.yaw.cos()).normalize() * distance)
        };
        self.camera = self.camera.lerp(target, ease);
        self.eye = self.eye.lerp(eye, ease);
        let aspect = (rect.width() / composed).max(0.1);
        // Squeeze that picture into the upper part of the window, which shows more floor beneath.
        let part = composed / rect.height().max(1.0);
        let aside = if self.art { -0.61 } else { 0.0 };
        let lift = Mat4::from_translation(Vec3::new(aside, 1.0 - part, 0.0)) * Mat4::from_scale(Vec3::new(1.0, part, 1.0));
        let view_proj = lift * proj::perspective(fov, aspect, 0.05, 50.0) * look_at_mat4(self.eye, self.camera, Vec3::Y);
        let room_view = view_proj * Mat4::from_scale(Vec3::splat(s));

        // Which square the pointer means, both to mark it and to act on a click.
        let mut clicked = None;
        self.hover = None;
        if on_face {
            // The board is out of view; a click brings it back.
            if response.clicked() {
                (self.watching, self.close_up) = (None, false);
            }
        } else if let (Some(game), Some(at)) = (&self.chess, response.hover_pos().filter(|p| rect.contains(*p))) {
            let screen = |p: Vec3| {
                let n = room_view.project_point3(p);
                glam::vec2(rect.center().x + n.x * rect.width() * 0.5, rect.center().y - n.y * rect.height() * 0.5)
            };
            let size = screen(chess::square_centre(27)).distance(screen(chess::square_centre(28)));
            self.hover = game.pick(glam::vec2(at.x, at.y), screen, size);
            if self.hover.is_some() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                clicked = self.hover.filter(|_| response.clicked());
            } else if response.clicked() {
                // A click on nothing puts the piece down.
                clicked = Some(game.selected.unwrap_or(0));
            }
        }

        // Put the scenery's ground where her feet are on screen.
        let floor = view_proj.project_point3(Vec3::ZERO);
        let feet = if self.art { rect.bottom() } else { rect.center().y - floor.y * rect.height() * 0.5 };
        scene::paint(ui.painter(), rect, feet, time, self.blown, self.scene);

        let book = match (bone("leftHand"), bone("rightHand")) {
            (Some(l), Some(r)) if study && self.posture == "read" && place.distance(spot) < 0.03 => {
                let yaw = avatar.animator.heading();
                let ahead = Vec3::new(yaw.sin(), 0.0, yaw.cos()) * 0.07;
                Some(((l.w_axis.truncate() + r.w_axis.truncate()) * 0.5 / s + ahead + Vec3::Y * 0.07, yaw))
            }
            _ => None,
        };
        let state = room::State {
            lamp: self.lamp_glow,
            time,
            curtains: self.curtains,
            feet: place / s,
            hour,
            seat: avatar.seat,
            book,
            desk: false,
            chess: self.chess.as_ref().map(|g| {
                let last = g.moves.last().map_or([None; 2], |m| {
                    let square = |b: &[u8]| Some((b[1] - b'1') as usize * 8 + (b[0] - b'a') as usize);
                    [square(&m.as_bytes()[0..2]), square(&m.as_bytes()[2..4])]
                });
                room::Set {
                    squares: g.position.squares,
                    selected: g.selected,
                    hover: self.hover,
                    targets: g.selected.map_or_else(Vec::new, |from| g.targets(from)),
                    last,
                    check: g.position.in_check().then(|| g.position.king(g.position.white_to_move)).flatten(),
                }
            }),
        };
        let lighting = if study { state.lighting(self.eye, self.camera, s) } else { Lighting::daylight(self.eye, s, time) };

        let room = self.room.clone().filter(|_| study);
        let renderer = avatar.renderer.clone();
        let vertices = avatar.vertices.clone();
        let bloom = self.bloom.clone();
        // Outdoors nearly everything is bright, and a full glow would only haze her over.
        let glow = if study { 1.0 } else { 0.3 };
        let callback = eframe::egui_glow::CallbackFn::new(move |info, painter| {
            // egui has already set the viewport and scissor to `rect`.
            let gl = painter.gl();
            render::clear_depth(gl);
            if let Some(room) = &room {
                room.draw(gl, room_view, &state);
            }
            renderer.lock().unwrap().draw(gl, view_proj, &vertices.lock().unwrap(), blush, &lighting);
            bloom.lock().unwrap().apply(gl, pixels(&info), glow);
        });
        ui.painter().add(egui::PaintCallback { rect, callback: Arc::new(callback) });
        if let Some(square) = clicked {
            self.chess_click(square);
        }
    }

    /// Her at her computer, inside the screen-help panel.
    fn draw_desk(&mut self, ui: &mut egui::Ui, rect: egui::Rect, look: Look) {
        let now = Instant::now();
        let dt = if self.snapshot.is_some() { 0.1 } else { now.duration_since(self.last_frame).as_secs_f32().min(0.1) };
        self.last_frame = now;
        let time = now.duration_since(self.started).as_secs_f32();
        let hour = self.hour();
        let Some(avatar) = &mut self.avatar else { return };
        let s = avatar.height / 1.6;
        avatar.animator.place_at(Vec3::ZERO);
        avatar.animator.update(time, dt, "neutral", look.posture, look.voice, look.curious);
        avatar.animator.set_wind(0.0);
        let world = avatar.animator.pose(&avatar.model, time, dt);
        avatar.animator.skin(&avatar.model, &world, &mut avatar.vertices.lock().unwrap());

        let target = Vec3::new(0.0, 0.93, 0.12) * s;
        let eye = target + Vec3::new(0.42, 0.22, 1.0).normalize() * 2.15 * s;
        let aspect = rect.width() / rect.height().max(1.0);
        let view_proj = proj::perspective(30f32.to_radians(), aspect, 0.05, 50.0) * look_at_mat4(eye, target, Vec3::Y);
        let room_view = view_proj * Mat4::from_scale(Vec3::splat(s));
        let state = room::State {
            lamp: self.lamp_glow,
            time,
            curtains: self.curtains,
            feet: Vec3::ZERO,
            hour,
            seat: avatar.seat,
            book: None,
            desk: true,
            chess: None,
        };
        let lighting = state.lighting(eye, target, s);
        let (room, renderer, vertices) = (self.room.clone(), avatar.renderer.clone(), avatar.vertices.clone());
        let bloom = self.bloom.clone();
        let callback = eframe::egui_glow::CallbackFn::new(move |info, painter| {
            let gl = painter.gl();
            render::clear_depth(gl);
            if let Some(room) = &room {
                room.draw(gl, room_view, &state);
            }
            renderer.lock().unwrap().draw(gl, view_proj, &vertices.lock().unwrap(), Blush::default(), &lighting);
            bloom.lock().unwrap().apply(gl, pixels(&info), 1.0);
        });
        ui.painter().add(egui::PaintCallback { rect, callback: Arc::new(callback) });
    }

    /// Back from the screen: what happened there joins the conversation and her memory.
    fn take_back(&mut self, mut panel: Panel) {
        let (lines, done) = panel.talk();
        let mut turns: Vec<serde_json::Value> = lines
            .iter()
            .map(|(mine, text)| serde_json::json!({"role": if *mine { "user" } else { "assistant" }, "content": text}))
            .collect();
        // Said by the app, not by her, so that she neither copies it nor believes she still has it.
        if !turns.is_empty() || !done.is_empty() {
            let did = if done.is_empty() { "you did nothing on it".to_string() } else { format!("you did: {}", done.join("; ")) };
            let content = format!("(App note: you had the user's screen for a while and {did}. That has ended; you no longer have it.)");
            turns.push(serde_json::json!({"role": "user", "content": content}));
        }
        self.chat.extend(lines.into_iter().map(|(mine, text)| Line { mine, text }));
        let settings = self.settings_now();
        if let Some(brain) = self.brain.as_ref().filter(|_| !turns.is_empty()) {
            let _ = brain.requests.send(Request { prompt: Prompt::Remember(turns), settings });
        }
    }

    /// Whose turn it is, and the buttons for the game, top left.
    fn chess_bar(&mut self, ctx: &egui::Context) {
        let Some(game) = &self.chess else { return };
        let (over, hers) = (game.result.is_some(), !game.position.white_to_move);
        let status = match game.result {
            Some(result) => result,
            None if hers && self.busy => "She is thinking…",
            None if hers => "Her turn",
            None if self.busy => "Your turn, one moment…",
            None if game.position.in_check() => "Check! Your turn",
            None => "Your turn (white)",
        };
        let waiting = hers && !over && !self.busy;
        let (mut again, mut ask, mut stop) = (false, false, false);
        egui::Area::new(egui::Id::unique("chessbar"))
            .anchor(Align2::LEFT_TOP, vec2(14.0, 14.0))
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                card(18).inner_margin(Margin::symmetric(12, 7)).show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(status).strong());
                        if waiting {
                            ask = chip(ui, true, "Ask her to move");
                        }
                        if over {
                            again = chip(ui, true, "New game");
                        }
                        stop = chip(ui, false, "End");
                    });
                });
            });
        if again {
            self.start_chess();
        }
        if ask {
            self.her_turn();
        }
        if stop {
            self.chess = None;
        }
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
                ui.label(RichText::new(if self.trial { "● Free trial" } else { "● Connected" }).color(Color32::from_rgb(34, 150, 92)));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button(if self.trial { "Use my own key" } else { "Change key" }).clicked() {
                        self.brain = None;
                        self.busy = false;
                        self.playback = None;
                        self.key.clear();
                        if std::mem::take(&mut self.trial) {
                            // Their own saved key, if there is one, to be confirmed.
                            self.key = store::key::load().unwrap_or_default();
                        } else {
                            store::key::delete();
                        }
                    }
                });
            });
            if self.trial {
                let left = format!("{} of {} typed messages left this hour. Voice is not limited.", trial::left(), trial::PER_HOUR);
                ui.label(RichText::new(left).size(11.0).color(MUTED));
            }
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
                if !store::key::save(&self.key) {
                    eprintln!("the API key could not be saved");
                }
                self.use_trial(false);
                self.connect(ui.ctx());
            }
            if trial::available() {
                let button = egui::Button::new("Try free without a key").min_size(vec2(ui.available_width(), 30.0));
                if ui.add(button).clicked() {
                    self.use_trial(true);
                    self.connect(ui.ctx());
                }
                ui.label(
                    RichText::new(format!("{} typed messages an hour. Voice is not limited.", trial::PER_HOUR))
                        .size(11.0)
                        .color(MUTED),
                );
            }
        }

        heading(ui, "YOUR NAME");
        let field = egui::TextEdit::singleline(&mut self.user_name)
            .hint_text("What Ume calls you")
            .char_limit(40)
            .margin(Margin::symmetric(10, 8))
            .desired_width(f32::INFINITY);
        let response = ui.add(field);
        paste_menu(&response);
        if response.changed() {
            self.store.lock().unwrap().set_name(&self.user_name);
        } else if !response.has_focus() {
            // She may have learned it in the conversation.
            self.user_name.clone_from(&self.store.lock().unwrap().data.user_name);
        }

        heading(ui, "LANGUAGE");
        ui.horizontal_wrapped(|ui| {
            for l in Language::ALL {
                if chip(ui, self.language == l, l.label()) && self.language != l {
                    self.language = l;
                    self.keep_language();
                    if self.brain.is_some() && !self.busy {
                        self.initiate_with(
                            "the user just switched language; say one short line in the new language",
                        );
                    }
                }
            }
        });

        heading(ui, "VOICE: RITU");
        switch(ui, &mut self.speak, "Speak replies");
        switch(ui, &mut self.initiate, "Let her start chats");

        heading(ui, "OUTFIT");
        ui.horizontal_wrapped(|ui| {
            for o in Outfit::all() {
                if chip(ui, self.changing_into.unwrap_or(self.outfit) == o, o.label()) {
                    self.wear(o);
                }
            }
        });

        heading(ui, "CHESS");
        let on = self.chess.is_some();
        if chip(ui, on, if on { "Put the board away" } else { "Play chess" }) {
            if on {
                self.chess = None;
            } else {
                self.start_chess();
                self.panel_open = false;
            }
        }

        self.memory_rows(ui);

        heading(ui, "SETUP");
        if chip(ui, false, "Open setup again") {
            self.open_setup(ui.ctx());
        }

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

    /// Her notes, alarms and remembered facts, each of which the user may delete.
    fn memory_rows(&mut self, ui: &mut egui::Ui) {
        fn row(ui: &mut egui::Ui, text: &str) -> bool {
            ui.horizontal(|ui| {
                let delete = round_button(ui, Icon::Close, 18.0, SOFT, MUTED, "Delete").clicked();
                ui.add(egui::Label::new(text).wrap());
                delete
            })
            .inner
        }
        let mut forget_all = false;
        {
            let mut store = self.store.lock().unwrap();
            let mut changed = false;
            if !store.data.alarms.is_empty() {
                heading(ui, "ALARMS (ring while the app is open)");
                let gone = store.data.alarms.iter().position(|a| row(ui, &format!("{}  {}", a.when(), a.label)));
                if let Some(i) = gone {
                    store.data.alarms.remove(i);
                    changed = true;
                }
            }
            if !store.data.notes.is_empty() {
                heading(ui, "NOTES");
                let gone = store.data.notes.iter().position(|n| row(ui, &n.text));
                if let Some(i) = gone {
                    store.data.notes.remove(i);
                    changed = true;
                }
            }
            heading(ui, "MEMORY");
            if !store.data.facts.is_empty() {
                let gone = store.data.facts.iter().position(|f| row(ui, f));
                if let Some(i) = gone {
                    store.data.facts.remove(i);
                    changed = true;
                }
            }
            if ui.add_enabled(!self.busy, egui::Button::new("Forget our conversations")).clicked() {
                forget_all = true;
            }
            if changed {
                store.save();
            }
        }
        if forget_all {
            self.papers.desk.forget();
            self.chat.clear();
            self.cues.clear();
            if self.brain.is_some() {
                // The chat thread holds the history, so it does the forgetting.
                self.request(Prompt::Forget);
            } else {
                let mut store = self.store.lock().unwrap();
                store.forget_conversations();
            }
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
                // Over the chess board only her latest words are shown, and briefly.
                let (shown, tallest) = if self.chess.is_some() { (1, CHAT_STRIP - 92.0) } else { (2, 150.0) };
                let visibility = if self.chess.is_some() && !talking { (8.0 - quiet).clamp(0.0, 1.0) } else { visibility };
                // The strip has room for one card: a problem takes the place of her words.
                let visibility = if self.chess.is_some() && self.error.is_some() { 0.0 } else { visibility };
                if visibility > 0.0 && !self.panel_open {
                    ui.scope(|ui| {
                        ui.set_opacity(visibility);
                        egui::ScrollArea::vertical()
                            .id_salt("bubbles")
                            .max_height(tallest)
                            .stick_to_bottom(true)
                            .show(ui, |ui| {
                                ui.set_width(width);
                                let from = self.chat.len().saturating_sub(shown);
                                for line in &self.chat[from..] {
                                    Self::bubble(ui, &line.text, line.mine, width);
                                }
                                if self.busy || self.pending_text.is_some() {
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
                // Asked once she has finished saying so.
                if self.screen_asked && self.pending_text.is_none() && !self.panel_open {
                    card(14).inner_margin(Margin::symmetric(12, 8)).show(ui, |ui| {
                        ui.label(RichText::new("Can I use your screen?").strong());
                        ui.label(
                            RichText::new("I can click, type and run commands; screenshots go to Sarvam. Esc stops me.")
                                .size(11.0)
                                .color(MUTED),
                        );
                        ui.horizontal(|ui| {
                            if chip(ui, true, "Yes, go ahead") {
                                (self.screen_asked, self.screen_granted) = (false, true);
                            }
                            if chip(ui, false, "Not now") {
                                self.screen_asked = false;
                            }
                        });
                    });
                }
                if !self.panel_open {
                    let (trial, key) = (self.trial, self.key.clone());
                    self.papers.show(ui, move || api(trial, &key));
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
        if let Some(outfit) = self.changing_into.take() {
            if outfit != self.outfit {
                self.outfit = outfit;
                self.load_model();
            }
        }
        if let Some(mut setup) = self.setup.take() {
            let ctx = ui.ctx().clone();
            if self.reshape > 0 {
                self.reshape -= 1;
                shape(&ctx, setup::SIZE, false);
            }
            crate::desktop::round_corners();
            let outcome = egui::CentralPanel::default()
                .frame(Frame::new().fill(Color32::WHITE))
                .show(ui, |ui| setup.show(ui, &mut self.key, &mut self.user_name, &mut self.language))
                .inner;
            match outcome {
                Some(outcome) => self.end_setup(setup, outcome, &ctx),
                None => self.setup = Some(setup),
            }
            self.handle_snapshot(&ctx);
            ctx.request_repaint_after(std::time::Duration::from_millis(if self.snapshot.is_some() { 1 } else { 50 }));
            return;
        }
        // Taking the title bar back changes the size, so the shape is asked for more than once.
        if self.reshape > 0 {
            self.reshape -= 1;
            shape(ui.ctx(), SIZE, true);
        }
        self.poll();
        let (trial, key) = (self.trial, self.key.clone());
        self.papers.tick(ui.ctx(), move || api(trial, &key));
        self.tick();
        if std::mem::take(&mut self.screen_granted) {
            self.give_screen(&ui.ctx().clone());
        }
        if self.panel.is_some() {
            let mut panel_is = self.panel.take().expect("checked above");
            if panel_is.show(ui, |ui, rect, look| self.draw_desk(ui, rect, look)) {
                self.panel = Some(panel_is);
            } else {
                self.take_back(panel_is);
                (self.last_activity, self.last_user) = (Instant::now(), Instant::now());
            }
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(33));
            self.handle_snapshot(&ui.ctx().clone());
            return;
        }

        egui::CentralPanel::default()
            .frame(Frame::new().fill(Color32::WHITE))
            .show(ui, |ui| self.draw_avatar(ui));
        let ctx = ui.ctx().clone();
        if !self.art {
            self.floating_chat(&ctx);
            self.chess_bar(&ctx);
            self.settings_card(&ctx);
            self.toggle_button(&ctx);
        }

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
