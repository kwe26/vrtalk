//! The conversation and what she is doing, without anything on screen. Java asks for news with
//! [`App::poll`]; the drawing thread takes a [`View`] for every frame.

use crate::chess::Game;
use crate::room;
use crate::brain::{self, Brain, Event, Prompt, Request, Settings, Tagged};
use crate::gesture::{HOLD_SECONDS, seated};
use crate::documents::{self, Desk, Source, Tool};
use crate::outfit::Outfit;
use crate::sarvam::{ApiError, Language, Sarvam};
use crate::scene::Scene;
use crate::store::{self, Store};
use crate::takeover::{self, Agent, FromHer, Screen, ToHer};
use chrono::Local;
use serde_json::{Value, json};
use std::io::Cursor;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Instant;

/// How long a silence lasts before she starts a new topic herself.
const IDLE_SECONDS: f32 = 90.0;
/// After this long without the user she settles down on her bed.
const BORED_SECONDS: f32 = 180.0;
const MAX_UNANSWERED: u32 = 2;
/// How long the board stays in view after a move, before the camera turns to her.
const LOOK_AFTER: f32 = 0.7;
/// An alarm this late (in seconds) rang while the app was closed.
const LATE: i64 = 60;
/// What the speech service takes.
/// Seconds before she says something about a touch again.
const TOUCH_REST: f32 = 8.0;
pub const MIC_RATE: u32 = 16_000;

/// How she looks at this moment.
#[derive(Clone)]
pub struct View {
    pub mood: &'static str,
    pub posture: &'static str,
    pub scene: Scene,
    pub outfit: Outfit,
    pub lamp: bool,
    pub curtains_open: bool,
    pub close_up: bool,
    /// Loudness of her voice, for the lips.
    pub voice: f32,
    /// Listening or speaking.
    pub attentive: bool,
    /// Seconds since a gust began.
    pub gust: f32,
    /// The soft glow round bright parts.
    pub glow: bool,
    /// The game on the table.
    pub chess: Option<room::Set>,
    /// During a game: the camera is on her face instead of the board.
    pub on_face: bool,
    pub pinch: Pinch,
}

/// How the user has zoomed in with two fingers.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Pinch {
    pub scale: f32,
    /// Where the middle now looks, in screen heights right and up from where it was.
    pub x: f32,
    pub y: f32,
}

impl Pinch {
    pub const NONE: Pinch = Pinch { scale: 1.0, x: 0.0, y: 0.0 };
    const MOST: f32 = 4.0;

    /// The fingers moved apart by `factor` around a spot and carried it by `dx`, `dy`, all as shares
    /// of the screen from its top left; `aspect` is its width over its height.
    fn moved(self, factor: f32, [x, y]: [f32; 2], [dx, dy]: [f32; 2], aspect: f32) -> Pinch {
        if ![factor, x, y, dx, dy, aspect].iter().all(|n| n.is_finite()) {
            return self;
        }
        let scale = (self.scale * factor).clamp(1.0, Pinch::MOST);
        // The spot under the fingers stays under them.
        let (x, y) = ((x - 0.5) * aspect, crate::stage::PART * 0.5 - y);
        let kept = 1.0 / self.scale - 1.0 / scale;
        // Never further than the edges of the whole picture.
        let room = 0.5 * (1.0 - 1.0 / scale);
        Pinch {
            scale,
            x: (self.x + x * kept - dx * aspect / scale).clamp(-room * aspect, room * aspect),
            y: (self.y + y * kept + dy / scale).clamp(-room, room),
        }
    }
}

/// What the renderer needs to know of a game.
fn set_of(g: &Game) -> room::Set {
    let last = g.moves.last().map_or([None; 2], |m| {
        let square = |b: &[u8]| Some((b[1] - b'1') as usize * 8 + (b[0] - b'a') as usize);
        [square(&m.as_bytes()[0..2]), square(&m.as_bytes()[2..4])]
    });
    room::Set {
        squares: g.position.squares,
        selected: g.selected,
        hover: None,
        targets: g.selected.map_or_else(Vec::new, |from| g.targets(from)),
        last,
        check: g.position.in_check().then(|| g.position.king(g.position.white_to_move)).flatten(),
    }
}

impl View {
    /// For the preview on a PC.
    pub fn sample(mood: &str, posture: &str, scene: &str, close_up: bool) -> View {
        View {
            mood: crate::gesture::GESTURES.into_iter().find(|g| *g == mood).unwrap_or("neutral"),
            posture: crate::gesture::POSTURES.into_iter().find(|p| *p == posture).unwrap_or("stand"),
            scene: Scene::from_tag(scene).unwrap_or(Scene::Study),
            outfit: Outfit::Coat,
            lamp: true,
            curtains_open: true,
            close_up,
            voice: 0.0,
            attentive: false,
            gust: 99.0,
            glow: true,
            chess: None,
            on_face: false,
            pinch: Pinch::NONE,
        }
    }

    /// The same with a game under way and a knight picked up.
    pub fn with_chess(mut self) -> View {
        let mut game = Game::new(1);
        game.play("e2e4");
        game.play("e7e5");
        game.click(6);
        self.chess = Some(set_of(&game));
        self
    }

    pub fn pinched(mut self, scale: f32, x: f32, y: f32) -> View {
        self.pinch = Pinch { scale, x, y };
        self
    }

    pub fn dressed(mut self, outfit: &str) -> View {
        self.outfit = Outfit::from_tag(outfit).unwrap_or(self.outfit);
        self
    }
}

/// Where she was touched.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Part {
    Face,
    Hair,
    Hand,
    Shoulder,
    Arm,
    Body,
    Legs,
    Feet,
}

impl Part {
    /// Her expression at once, and what is told to her so that she can say something. `times` counts
    /// touches there in a row.
    fn felt(self, stroked: bool, times: u32) -> (&'static str, &'static str) {
        match (self, stroked, times) {
            (Part::Hair, _, 6..) => ("embarrassed", "is patting your head again and again"),
            (Part::Hair, true, _) => ("relaxed", "gently patted your head"),
            (Part::Hair, ..) => ("happy", "tapped the top of your head"),
            (Part::Face, _, 4..) => ("pout", "keeps poking your face"),
            (Part::Face, true, _) => ("shy", "softly patted your cheek"),
            (Part::Face, ..) => ("surprised", "poked your cheek"),
            (Part::Hand, _, 5..) => ("laughing", "keeps giving you high fives"),
            (Part::Hand, ..) => ("excited", "gave you a high five"),
            (Part::Shoulder, ..) => ("curious", "tapped you on the shoulder to get your attention"),
            (Part::Arm, ..) => ("curious", "poked your arm"),
            (Part::Feet, ..) => ("laughing", "tickled your feet"),
            (Part::Body | Part::Legs, _, 3..) => ("angry", "keeps poking you although you do not like it; tell them clearly but kindly to stop"),
            (Part::Body | Part::Legs, ..) => ("pout", "poked you, which you do not care for; ask them lightly not to"),
        }
    }
}

/// What she is saying aloud.
struct Voice {
    samples: Vec<i16>,
    rate: u32,
    /// Where the player was, and when it said so. None until it has started.
    head: Option<(usize, Instant)>,
    told: bool,
}

impl Voice {
    fn position(&self) -> usize {
        self.head.map_or(0, |(at, when)| at + (when.elapsed().as_secs_f32().min(0.2) * self.rate as f32) as usize).min(self.samples.len())
    }

    fn level(&self) -> f32 {
        if self.head.is_none() {
            return 0.0;
        }
        let at = self.position();
        let window = &self.samples[at..(at + self.rate as usize / 40).min(self.samples.len())];
        if window.is_empty() {
            return 0.0;
        }
        (window.iter().map(|&s| (s as f32 / 32768.0).powi(2)).sum::<f32>() / window.len() as f32).sqrt()
    }
}

pub struct App {
    store: Arc<Mutex<Store>>,
    brain: Option<Brain>,
    api: Option<Sarvam>,
    language: Language,
    speak: bool,
    view: View,
    mood_at: Instant,
    gust_at: Option<Instant>,
    cues: Vec<(f32, &'static str)>,
    cue_since: Instant,
    cue_seconds: f32,
    busy: bool,
    /// Her words, shown once she has said them.
    pending: Option<String>,
    voice: Option<Voice>,
    recording: bool,
    last_activity: Instant,
    last_user: Instant,
    unanswered: u32,
    bored: bool,
    announce: Vec<String>,
    chess: Option<Game>,
    games: u32,
    /// The document card, and what of it Java was last told.
    desk: Desk,
    card: String,
    /// She has asked to use the screen and waits for the answer.
    screen_asked: bool,
    /// At work on the screen.
    agent: Option<Agent>,
    /// Ask before every action there, not only the risky ones.
    careful: bool,
    /// What was said and done there, to be remembered.
    talked: Vec<(bool, String)>,
    done: Vec<String>,
    /// Her last words there, as sound.
    screen_voice: Vec<i16>,
    /// When the last chess move was made, until the camera returns to the board.
    watching: Option<Instant>,
    /// Where she was last touched, how often in a row, and when.
    felt: Option<(Part, u32, Instant)>,
    /// When she last said something about it.
    felt_said: Option<Instant>,
    /// She may start talking by herself.
    initiate: bool,
    /// Where the choices made in the settings are kept.
    choices: PathBuf,
    /// The alarms Android was last told about.
    told_alarms: Option<Vec<i64>>,
    /// News for the screen.
    out: Vec<Value>,
}

impl App {
    pub fn new(folder: PathBuf) -> Self {
        store::keep_in(folder.clone());
        let store = Store::open(folder.join("memory.json"));
        let now = Instant::now();
        let choices = folder.join("choices.json");
        let kept: Value = std::fs::read(&choices).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or(Value::Null);
        let on = |what: &str| kept[what].as_bool().unwrap_or(true);
        let mut view = View::sample("neutral", "stand", "study", false).dressed(kept["outfit"].as_str().unwrap_or(""));
        view.glow = on("glow");
        App {
            speak: on("speak"),
            initiate: on("initiate"),
            choices,
            careful: kept["careful"].as_bool().unwrap_or(false),
            screen_asked: false,
            desk: Desk::default(),
            card: "null".into(),
            agent: None,
            talked: Vec::new(),
            done: Vec::new(),
            screen_voice: Vec::new(),
            chess: None,
            games: 0,
            watching: None,
            felt: None,
            felt_said: None,
            told_alarms: None,
            language: Language::from_code(&store.data.language).unwrap_or(Language::English),
            store: Arc::new(Mutex::new(store)),
            brain: None,
            api: None,
            view,
            mood_at: now,
            gust_at: None,
            cues: Vec::new(),
            cue_since: now,
            cue_seconds: 1.0,
            busy: false,
            pending: None,
            voice: None,
            recording: false,
            last_activity: now,
            last_user: now,
            unanswered: 0,
            bored: false,
            announce: Vec::new(),
            out: Vec::new(),
        }
    }

    /// The user touched her. Her face shows it at once; words follow when she is free, and not every time.
    pub fn touched(&mut self, part: Part, stroked: bool) {
        // One finger moves the picture while it is larger.
        if stroked && self.view.pinch.scale > 1.0 {
            return;
        }
        self.attended();
        let again = self.felt.as_ref().filter(|(before, _, at)| *before == part && at.elapsed().as_secs_f32() < 5.0);
        let times = again.map_or(0, |f| f.1) + 1;
        self.felt = Some((part, times, Instant::now()));
        let (mood, what) = part.felt(stroked, times);
        self.out.push(json!({"felt": true}));
        self.set_mood(mood);
        let free = !self.busy && self.voice.is_none() && !self.recording && self.agent.is_none() && self.chess.is_none() && !self.screen_asked;
        let rested = self.felt_said.is_none_or(|at| at.elapsed().as_secs_f32() > TOUCH_REST);
        if free && rested && self.brain.is_some() {
            self.felt_said = Some(Instant::now());
            self.request(Prompt::Initiate(format!(
                "through the phone's screen the user {what}. React in one very short, natural sentence of at most ten words, \
                 innocent and friendly, with the mood [{mood}]. Say nothing else and use no functions"
            )));
        }
    }

    /// Everything the setup and the settings show.
    pub fn about(&self) -> Value {
        let data = self.store.lock().unwrap().data.clone();
        json!({
            "name": data.user_name,
            "language": self.language.code(),
            "speak": self.speak,
            "initiate": self.initiate,
            "outfit": self.view.outfit.tag(),
            "outfits": Outfit::all().map(|o| json!([o.tag(), o.label()])).collect::<Vec<_>>(),
            "lamp": self.view.lamp,
            "curtains": self.view.curtains_open,
            "glow": self.view.glow,
            "careful": self.careful,
            "chess": self.chess.is_some(),
            "alarms": data.alarms.iter().map(|a| format!("{}  {}", a.when(), a.label)).collect::<Vec<_>>(),
            "notes": data.notes.iter().map(|n| &n.text).collect::<Vec<_>>(),
            "facts": data.facts,
        })
    }

    /// Something chosen in the settings.
    pub fn choose(&mut self, what: &str, value: &str) {
        if let Some(what) = what.strip_prefix("doc-") {
            self.document(what, value);
            return;
        }
        let on = value == "true";
        match what {
            "speak" => {
                self.speak = on;
                if !on {
                    self.hush();
                }
            }
            "initiate" => self.initiate = on,
            "careful" => {
                self.careful = on;
                if let Some(agent) = &self.agent {
                    agent.careful.store(on, std::sync::atomic::Ordering::SeqCst);
                }
            }
            // The buttons under her question.
            "screen" => {
                if std::mem::take(&mut self.screen_asked) && on {
                    self.give_screen();
                }
            }
            "glow" => self.view.glow = on,
            "lamp" => self.view.lamp = on,
            "curtains" => self.view.curtains_open = on,
            "outfit" => self.view.outfit = Outfit::from_tag(value).unwrap_or(self.view.outfit),
            "chess" if on => self.start_chess(),
            "chess" => self.chess = None,
            "ask-move" => self.her_turn(),
            "language" => {
                let before = self.language;
                self.language = Language::from_code(value).unwrap_or(before);
                let mut store = self.store.lock().unwrap();
                store.data.language = self.language.code().into();
                store.save();
                drop(store);
                if self.language != before && !self.busy {
                    self.request(Prompt::Initiate("the user just switched language; say one short line in the new language".into()));
                }
            }
            "name" => self.store.lock().unwrap().set_name(value),
            // Deleted by its text, as she may have changed the list in the meantime.
            "delete-alarm" | "delete-note" | "delete-fact" => {
                let mut store = self.store.lock().unwrap();
                let data = &mut store.data;
                match what {
                    "delete-alarm" => {
                        if let Some(i) = data.alarms.iter().position(|a| format!("{}  {}", a.when(), a.label) == value) {
                            data.alarms.remove(i);
                        }
                    }
                    "delete-note" => {
                        if let Some(i) = data.notes.iter().position(|n| n.text == value) {
                            data.notes.remove(i);
                        }
                    }
                    _ => data.facts.retain(|f| f != value),
                }
                store.save();
            }
            _ => {}
        }
        let kept = json!({"speak": self.speak, "initiate": self.initiate, "glow": self.view.glow, "careful": self.careful, "outfit": self.view.outfit.tag()});
        let _ = store::replace_file(&self.choices, kept.to_string().as_bytes());
    }

    /// Something pressed on the document card.
    fn document(&mut self, what: &str, value: &str) {
        self.attended();
        match what {
            "tool" => {
                if let Some(tool) = Tool::from_tag(value) {
                    self.desk.choose(tool);
                }
            }
            "language" => {
                if let Some(language) = Language::from_code(value) {
                    self.desk.language(language);
                }
            }
            "details" => {
                self.desk.details = value.into();
                // Java wrote it itself; showing the card anew would close the keyboard.
                self.card = self.desk.card().to_string();
            }
            "camera" => {
                self.desk.camera();
                self.out.push(json!({"open": "camera"}));
            }
            "upload" => self.out.push(json!({"open": "upload"})),
            "nothing" if self.desk.photos.is_empty() => self.desk.nothing_came(),
            "done" => self.desk.photos_done(),
            "back" => self.desk.back(),
            "close" => self.desk.close(),
            "another" => self.desk.another(),
            "again" => self.desk.again(),
            "more" => self.desk.more(),
            "start" => self.work_on_document(),
            _ => {}
        }
    }

    fn work_on_document(&mut self) {
        let api = self.api.clone().ok_or_else(|| ApiError { message: "Add your Sarvam key first.".into(), auth: false });
        self.desk.begin(api, || {});
    }

    /// The document the user chose.
    pub fn got_document(&mut self, file: Result<documents::File, String>) {
        self.attended();
        self.desk.got(file);
    }

    /// A photographed page, already made fit to be sent.
    pub fn got_photo(&mut self, page: Result<Vec<u8>, String>) {
        self.attended();
        match page {
            Ok(page) => self.desk.keep_photo(page),
            Err(e) => self.desk.got(Err(e)),
        }
    }

    /// The result as text, and as the file to save.
    pub fn document_text(&self) -> String {
        self.desk.outcome().map(|o| o.text.clone()).unwrap_or_default()
    }

    pub fn document_file(&self) -> Option<Arc<Vec<u8>>> {
        Some(self.desk.outcome()?.file.as_ref()?.2.clone())
    }

    /// The document card's own work, on every poll.
    fn documents(&mut self) {
        self.desk.poll();
        match self.desk.take_opening() {
            Some(Source::Camera) => self.document("camera", ""),
            Some(Source::Upload) => self.document("upload", ""),
            _ => {}
        }
        if self.desk.take_go() {
            self.work_on_document();
        }
        let card = self.desk.card();
        let now = card.to_string();
        if now != self.card {
            self.card = now;
            self.out.push(json!({"card": card}));
        }
    }

    fn start_chess(&mut self) {
        if self.chess.as_ref().is_some_and(|g| g.result.is_none()) {
            return;
        }
        self.games += 1;
        self.chess = Some(Game::new(self.games));
        self.watching = None;
        // She gets up and stands behind the table.
        (self.view.scene, self.view.posture, self.view.close_up) = (Scene::Study, "stand", false);
    }

    fn her_turn(&mut self) {
        let Some(game) = self.chess.as_ref().filter(|g| !g.position.white_to_move && g.result.is_none()) else { return };
        let turn = game.turn();
        if self.brain.is_some() && !self.busy {
            self.set_mood("thinking");
            self.request(Prompt::Chess(turn));
        }
    }

    pub fn game(&self) -> Option<&Game> {
        self.chess.as_ref()
    }

    fn on_face(&self) -> bool {
        self.chess.is_some()
            && (self.view.close_up || self.view.mood == "whisper" || self.watching.is_some_and(|at| at.elapsed().as_secs_f32() > LOOK_AFTER))
    }

    /// Two fingers on the picture, or one finger once it is larger. A factor of 0 shows all of it again.
    pub fn pinch(&mut self, factor: f32, at: [f32; 2], by: [f32; 2], aspect: f32) {
        self.view.pinch = if factor <= 0.0 { Pinch::NONE } else { self.view.pinch.moved(factor, at, by, aspect) };
    }

    /// What live voice heard while she works on the screen.
    pub fn hear_live(&mut self, samples: &[i16]) {
        if let (Some(agent), Ok(wav)) = (&self.agent, recording(samples)) {
            let _ = agent.tell.send(ToHer::Voice(wav));
        }
    }

    /// Whether a touch beside the pieces is for her: with none picked up, and the board in view.
    pub fn free_to_touch(&self) -> bool {
        self.chess.as_ref().is_none_or(|g| g.selected.is_none() && !self.on_face())
    }

    /// A touch during a game, on this square or beside the pieces.
    pub fn touch(&mut self, square: Option<usize>) {
        self.attended();
        if self.on_face() {
            (self.watching, self.view.close_up) = (None, false);
            return;
        }
        let Some(game) = &mut self.chess else { return };
        // A touch on nothing puts the piece down.
        let square = square.or(game.selected).unwrap_or(0);
        // While she is still busy a piece may be picked up, but not yet moved.
        if self.busy && game.selected.is_some_and(|from| game.targets(from).contains(&square)) {
            return;
        }
        if game.click(square).is_none() {
            return;
        }
        self.watching = Some(Instant::now());
        match game.result {
            Some(result) => self.request(Prompt::Initiate(format!("the chess game just ended: {result}; react to it"))),
            None => self.her_turn(),
        }
    }

    fn chess_status(&self) -> Value {
        let Some(game) = &self.chess else { return Value::Null };
        let hers = !game.position.white_to_move;
        let status = match game.result {
            Some(result) => result,
            None if hers && self.busy => "She is thinking…",
            None if hers => "Her turn",
            None if self.busy => "Your turn, one moment…",
            None if game.position.in_check() => "Check! Your turn",
            None => "Your turn (white)",
        };
        json!({"status": status, "over": game.result.is_some(), "waiting": hers && game.result.is_none() && !self.busy})
    }

    pub fn configure(&mut self, name: &str, language: &str) {
        self.language = Language::from_code(language).unwrap_or(self.language);
        let mut store = self.store.lock().unwrap();
        store.data.language = self.language.code().into();
        store.set_name(name);
    }

    pub fn connect(&mut self, key: &str) -> Result<(), String> {
        let api = Sarvam::new(key).map_err(|e| e.message)?;
        self.api = Some(api.clone());
        self.brain = Some(brain::spawn(api, "Ume".into(), self.store.clone(), eframe::egui::Context::default()));
        self.busy = false;
        let why = self.opening();
        self.request(Prompt::Initiate(why));
        Ok(())
    }

    /// Why she speaks first. She is told plainly when there is nothing to remember.
    fn opening(&self) -> String {
        let mut store = self.store.lock().unwrap();
        let mut why = String::from("the app just opened; ");
        why += if store.remembers() {
            "greet the user warmly. You may mention one thing that is really in your memory if it fits, or just greet them"
        } else {
            "this is your first meeting. You know nothing about them and have no shared past, so do not pretend to. Say hello and tell them who you are"
        };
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

    fn settings(&self) -> Settings {
        Settings {
            language: self.language,
            speak: self.speak,
            posture: self.view.posture,
            scene: self.view.scene,
            outfit: self.view.outfit,
            lamp: self.view.lamp,
            curtains_open: self.view.curtains_open,
            close_up: self.view.close_up,
            chess: self.chess.as_ref().map(|g| g.result.map_or_else(|| g.turn().description, |r| format!("It is over: {r}."))),
            screen_asked: self.screen_asked,
            document: self.desk.brief(),
        }
    }

    fn request(&mut self, prompt: Prompt) {
        self.reveal();
        let settings = self.settings();
        if let Some(brain) = &self.brain {
            if brain.requests.send(Request { prompt, settings }).is_ok() {
                self.busy = true;
                self.hush();
                self.last_activity = Instant::now();
            }
        }
    }

    fn hush(&mut self) {
        if self.voice.take().is_some() {
            self.out.push(json!({"hush": true}));
        }
    }

    fn attended(&mut self) {
        self.unanswered = 0;
        self.last_user = Instant::now();
        self.bored = false;
    }

    pub fn say(&mut self, text: &str) {
        let text = text.trim();
        if text.is_empty() || self.brain.is_none() {
            return;
        }
        self.attended();
        self.reveal();
        self.out.push(json!({"me": text}));
        if let Some(agent) = &self.agent {
            let _ = agent.tell.send(ToHer::Text(text.into()));
            self.talked.push((true, text.into()));
            self.out.push(json!({"screen": "away"}));
            return;
        }
        self.request(Prompt::Text(text.into()));
        self.answered(text);
    }

    /// The user's words while she waits to hear whether she may use the screen. Anything but a yes
    /// leaves it refused.
    fn answered(&mut self, text: &str) {
        if std::mem::take(&mut self.screen_asked) && brain::is_yes(text) {
            self.give_screen();
        }
    }

    /// Tells Java that she may have the screen; it comes back with [`App::take_screen`] when the
    /// service is ready.
    fn give_screen(&mut self) {
        self.hush();
        self.out.push(json!({"screen": "give"}));
    }

    /// She starts on what the user asked for. False if she cannot.
    pub fn take_screen(&mut self, screen: impl Screen + 'static) -> bool {
        let Some(api) = self.api.clone().filter(|_| self.brain.is_some() && self.agent.is_none()) else { return false };
        self.reveal();
        self.hush();
        self.chess = None;
        let agent = takeover::start(api, screen, "Ume".into(), self.language, self.speak, self.store.clone(), || {});
        agent.careful.store(self.careful, std::sync::atomic::Ordering::SeqCst);
        let _ = agent.tell.send(ToHer::Text("Yes, you can use my screen now. Please do what I just asked.".into()));
        (self.agent, self.talked, self.done) = (Some(agent), Vec::new(), Vec::new());
        true
    }

    /// The answer to a question about one risky step.
    pub fn allow(&mut self, yes: bool) {
        if let Some(agent) = &self.agent {
            let _ = agent.allow.send(yes);
        }
    }

    /// She stops at once, and remembers what happened.
    pub fn leave_screen(&mut self) {
        if self.agent.take().is_none() {
            return;
        }
        self.screen_voice.clear();
        self.last_activity = Instant::now();
        let mut turns: Vec<Value> = self
            .talked
            .drain(..)
            .map(|(mine, text)| json!({"role": if mine { "user" } else { "assistant" }, "content": text}))
            .collect();
        let did = if self.done.is_empty() { "you did nothing on it".to_string() } else { format!("you did: {}", self.done.join("; ")) };
        self.done.clear();
        turns.push(json!({"role": "user", "content":
            format!("(App note: you had the user's screen for a while and {did}. That has ended; you no longer have it.)")}));
        let settings = self.settings();
        if let Some(brain) = &self.brain {
            let _ = brain.requests.send(Request { prompt: Prompt::Remember(turns), settings });
        }
    }

    /// News from her work on the screen, as a JSON list for the bar shown there.
    pub fn poll_screen(&mut self) -> String {
        let events: Vec<FromHer> = self.agent.as_ref().map_or_else(Vec::new, |a| a.events.try_iter().collect());
        let mut news = Vec::new();
        for event in events {
            news.push(match event {
                FromHer::Status(status) => json!({"status": status}),
                FromHer::Heard(text) => {
                    self.out.push(json!({"me": text}));
                    self.talked.push((true, text.clone()));
                    json!({"heard": text})
                }
                FromHer::Ask(what) => json!({"ask": what}),
                FromHer::Did(what) => {
                    self.done.push(what.clone());
                    json!({"did": what})
                }
                FromHer::Says(text) => {
                    self.out.push(json!({"ume": text}));
                    self.talked.push((false, text.clone()));
                    json!({"says": text})
                }
                FromHer::Audio(wav) => match decode(&wav) {
                    Ok((samples, rate)) => {
                        self.screen_voice = samples;
                        json!({"voice": rate})
                    }
                    Err(_) => continue,
                },
                FromHer::Error(e) => json!({"error": e}),
            });
        }
        Value::Array(news).to_string()
    }

    /// What the microphone heard, at [`MIC_RATE`].
    pub fn hear(&mut self, samples: &[i16]) {
        if self.brain.is_none() {
            return;
        }
        self.attended();
        match recording(samples) {
            Ok(wav) => match &self.agent {
                Some(agent) => {
                    let _ = agent.tell.send(ToHer::Voice(wav));
                    self.out.push(json!({"screen": "away"}));
                }
                None => self.request(Prompt::Voice(wav)),
            },
            Err(e) => self.out.push(json!({"error": e})),
        }
    }

    pub fn forget(&mut self) {
        self.desk.forget();
        self.request(Prompt::Forget);
    }

    fn reveal(&mut self) {
        if let Some(text) = self.pending.take().filter(|t| !t.is_empty()) {
            self.out.push(json!({"ume": text}));
        }
    }

    fn set_mood(&mut self, mood: &'static str) {
        self.view.mood = mood;
        self.mood_at = Instant::now();
    }

    /// Sitting needs the bed, so it brings the study with it.
    fn move_to(&mut self, posture: Option<&'static str>, scene: Option<Scene>) {
        self.view.posture = posture.unwrap_or(self.view.posture);
        self.view.scene = scene.unwrap_or(self.view.scene);
        // At the chess table she stays on her feet, in the study.
        if self.chess.is_some() {
            (self.view.posture, self.view.scene) = ("stand", Scene::Study);
            return;
        }
        if seated(self.view.posture) && self.view.scene != Scene::Study {
            if posture.is_some_and(seated) {
                self.view.scene = Scene::Study;
            } else {
                self.view.posture = "stand";
            }
        }
    }

    fn reply(&mut self, reply: Tagged) {
        if reply.wind {
            self.gust_at = Some(Instant::now());
        }
        let v = &mut self.view;
        v.outfit = reply.outfit.unwrap_or(v.outfit);
        v.lamp = reply.lamp.unwrap_or(v.lamp);
        v.curtains_open = reply.curtains_open.unwrap_or(v.curtains_open);
        v.close_up = reply.close_up.unwrap_or(v.close_up);
        self.move_to(reply.posture, reply.scene);
        self.screen_asked |= reply.screen && self.agent.is_none();
        if let Some(ask) = reply.document {
            self.desk.asked(ask);
        }
        match reply.chess {
            Some(true) => self.start_chess(),
            Some(false) => self.chess = None,
            None => {}
        }
        self.set_mood(reply.mood.unwrap_or("neutral"));
        self.cues = reply.cues;
        self.cue_since = Instant::now();
        // Without a voice, pace the later emotions at reading speed.
        self.cue_seconds = (reply.text.chars().count() as f32 / 14.0).max(1.0);
        self.reveal();
        self.pending = Some(reply.text);
        if !self.speak {
            self.reveal();
        }
    }

    fn events(&mut self) {
        let Some(brain) = &self.brain else { return };
        let events: Vec<Event> = brain.events.try_iter().collect();
        for event in events {
            match event {
                Event::Heard(text) => {
                    self.out.push(json!({"me": text}));
                    self.answered(&text);
                }
                Event::Reply(reply) => self.reply(reply),
                Event::Audio(_) if self.recording => {}
                Event::Audio(wav) => match decode(&wav) {
                    Ok((samples, rate)) => self.voice = Some(Voice { samples, rate, head: None, told: false }),
                    Err(e) => self.out.push(json!({"error": format!("Her voice could not be played: {e}")})),
                },
                Event::ChessMove { game, uci } => {
                    // An answer for a game since put away is ignored.
                    if let Some(g) = self.chess.as_mut().filter(|g| g.id == game) {
                        g.play(&uci);
                    }
                }
                Event::Error(e) => {
                    self.out.push(json!({"error": e.message, "key": e.auth}));
                    if e.auth {
                        self.brain = None;
                        self.busy = false;
                        return;
                    }
                }
                Event::Done => {
                    self.busy = false;
                    self.last_activity = Instant::now();
                }
            }
        }
    }

    /// Called many times a second. `head` is the sample her voice has reached, if it is playing.
    /// The answer is a JSON list of what happened.
    pub fn poll(&mut self, head: Option<usize>, recording: bool, typing: bool) -> String {
        self.recording = recording;
        if recording {
            self.hush();
        }
        if let Some(voice) = self.voice.as_mut().filter(|v| v.told) {
            match head {
                Some(at) => voice.head = Some((at, Instant::now())),
                None => {
                    self.voice = None;
                    self.last_activity = Instant::now();
                }
            }
        }
        self.events();
        self.documents();
        self.alarms();

        let quiet = !self.busy && self.voice.is_none();
        if quiet {
            self.reveal();
            // She has answered: back to the board.
            if self.watching.is_some_and(|at| at.elapsed().as_secs_f32() > LOOK_AFTER) {
                self.watching = None;
            }
        }
        let progress = match &self.voice {
            Some(v) => v.position() as f32 / v.samples.len().max(1) as f32,
            None if self.busy && self.speak => 0.0,
            None => self.cue_since.elapsed().as_secs_f32() / self.cue_seconds,
        };
        while self.cues.first().is_some_and(|c| progress >= c.0) {
            let (_, mood) = self.cues.remove(0);
            self.set_mood(mood);
        }
        let held = self.mood_at.elapsed().as_secs_f32();
        // A long think at the chess board keeps its expression.
        if self.voice.is_none() && held > HOLD_SECONDS && !(self.busy && self.chess.is_some()) {
            self.view.mood = "neutral";
        }
        if self.view.posture == "spin" && held > 1.5 {
            self.view.posture = "stand";
        }

        let idle = quiet && !recording && !typing && self.brain.is_some() && self.agent.is_none();
        if idle && !self.announce.is_empty() {
            let labels = std::mem::take(&mut self.announce).join(", ");
            self.request(Prompt::Initiate(format!("the alarm '{labels}' just went off; tell the user now")));
        } else if let Some(result) = if idle { self.desk.tell() } else { None } {
            self.request(Prompt::Document(result));
        } else if idle && !self.desk.engaged() && !self.bored && self.chess.is_none() && self.last_user.elapsed().as_secs_f32() > BORED_SECONDS {
            self.bored = true;
            self.move_to(Some("sit"), Some(Scene::Study));
            self.view.close_up = false;
            self.set_mood("sleepy");
        } else if idle && !self.desk.engaged() && self.initiate && self.chess.is_none() && self.unanswered < MAX_UNANSWERED && self.last_activity.elapsed().as_secs_f32() > IDLE_SECONDS {
            self.unanswered += 1;
            self.request(Prompt::Initiate(
                "the user has been quiet for a while; gently start a new topic, or say what you are doing. Do not ask about anything they never mentioned".into(),
            ));
        }

        if let Some(voice) = self.voice.as_mut().filter(|v| !v.told) {
            voice.told = true;
            self.out.push(json!({"voice": voice.rate, "volume": if self.view.mood == "whisper" { 0.45 } else { 1.0 }}));
        }
        let mut out = std::mem::take(&mut self.out);
        out.push(json!({"busy": self.busy, "chess": self.chess_status(),
            "asking": self.screen_asked && quiet, "working": self.agent.is_some()}));
        let alarms: Vec<(i64, String)> = self.store.lock().unwrap().data.alarms.iter().map(|a| (a.at, a.label.clone())).collect();
        let times: Vec<i64> = alarms.iter().map(|a| a.0).collect();
        if self.told_alarms.as_ref() != Some(&times) {
            self.told_alarms = Some(times);
            out.push(json!({"alarms": alarms}));
        }
        Value::Array(out).to_string()
    }

    fn alarms(&mut self) {
        let now = Local::now().timestamp();
        let due = self.store.lock().unwrap().take_due(now);
        for alarm in due {
            let late = now - alarm.at > LATE;
            self.out.push(json!({"alarm": format!("Alarm ({}): {}", alarm.when(), alarm.label), "ring": !late}));
            if late {
                continue;
            }
            self.set_mood("excited");
            self.announce.push(alarm.label);
        }
    }

    /// The sound a "voice" message was about.
    pub fn sound(&self) -> &[i16] {
        if self.agent.is_some() { &self.screen_voice } else { self.voice.as_ref().map_or(&[], |v| &v.samples) }
    }

    pub fn view(&self) -> View {
        View {
            voice: self.voice.as_ref().map_or(0.0, Voice::level),
            attentive: self.recording || self.voice.is_some(),
            gust: self.gust_at.map_or(99.0, |at| at.elapsed().as_secs_f32()),
            chess: self.chess.as_ref().map(set_of),
            on_face: self.on_face(),
            ..self.view.clone()
        }
    }
}

/// Samples of the whole sound, mixed to one channel.
fn decode(wav: &[u8]) -> Result<(Vec<i16>, u32), String> {
    let mut reader = hound::WavReader::new(Cursor::new(wav)).map_err(|e| e.to_string())?;
    let spec = reader.spec();
    if spec.sample_format != hound::SampleFormat::Int || spec.bits_per_sample != 16 {
        return Err("unexpected sound format".into());
    }
    let all: Vec<i16> = reader.samples::<i16>().collect::<Result<_, _>>().map_err(|e| e.to_string())?;
    let channels = spec.channels.max(1) as usize;
    let mono = all.chunks(channels).map(|c| (c.iter().map(|&s| s as i32).sum::<i32>() / c.len() as i32) as i16).collect();
    Ok((mono, spec.sample_rate))
}

/// A recording made loud enough and packed for the speech service.
fn recording(samples: &[i16]) -> Result<Vec<u8>, String> {
    if samples.len() < MIC_RATE as usize / 3 {
        return Err("That recording was too short.".into());
    }
    let peak = samples.iter().map(|s| s.unsigned_abs()).max().unwrap_or(0) as f32 / 32768.0;
    if peak < 0.004 {
        return Err("Only silence was recorded. Is the microphone free?".into());
    }
    let gain = (0.9 / peak).clamp(1.0, 12.0);
    let spec = hound::WavSpec { channels: 1, sample_rate: MIC_RATE, bits_per_sample: 16, sample_format: hound::SampleFormat::Int };
    let mut bytes = Cursor::new(Vec::new());
    let mut writer = hound::WavWriter::new(&mut bytes, spec).map_err(|e| e.to_string())?;
    for &s in samples {
        writer.write_sample((s as f32 * gain).clamp(-32768.0, 32767.0) as i16).map_err(|e| e.to_string())?;
    }
    writer.finalize().map_err(|e| e.to_string())?;
    Ok(bytes.into_inner())
}

#[cfg(test)]
mod phone_tests {
    use super::*;

    fn wav() -> Vec<u8> {
        recording(&(0..MIC_RATE as i32).map(|i| if i / 40 % 2 == 0 { 3000 } else { -3000 }).collect::<Vec<i16>>()).unwrap()
    }

    #[test]
    fn she_speaks_then_shows_her_words() {
        let mut app = App::new(std::env::temp_dir().join(format!("ume-test-{}", std::process::id())));
        let (requests, _inbox) = std::sync::mpsc::channel();
        let (outbox, events) = std::sync::mpsc::channel();
        app.brain = Some(Brain { requests, events });
        app.busy = true;
        outbox.send(Event::Reply(brain::split_tags("[happy] [sit] [wind] Hello! [shy] Hi."))).unwrap();
        outbox.send(Event::Audio(wav())).unwrap();
        outbox.send(Event::Done).unwrap();
        let first = app.poll(None, false, false);
        assert!(first.contains("\"voice\":16000") && !first.contains("Hello"), "{first}");
        assert_eq!((app.view().posture, app.view().mood, app.sound().len()), ("sit", "happy", 16000));
        assert!(app.view().gust < 1.0);
        app.poll(Some(100), false, false);
        assert!(app.view().voice > 0.3);
        app.poll(Some(14000), false, false);
        assert_eq!(app.view().mood, "shy");
        let last = app.poll(None, false, false);
        assert!(last.contains("Hello! Hi.") && last.contains("\"busy\":false"), "{last}");
    }

    #[test]
    fn a_game_choices_and_alarms() {
        let folder = std::env::temp_dir().join(format!("ume-test-choices-{}", std::process::id()));
        let mut app = App::new(folder.clone());
        let (requests, inbox) = std::sync::mpsc::channel();
        let (outbox, events) = std::sync::mpsc::channel();
        app.brain = Some(Brain { requests, events });
        app.choose("outfit", "tracksuit");
        app.choose("speak", "false");
        app.choose("chess", "true");
        assert!(app.poll(None, false, false).contains("Your turn (white)"));
        app.touch(Some(12));
        app.touch(Some(28));
        let Ok(Request { prompt: Prompt::Chess(turn), .. }) = inbox.try_recv() else { panic!("she was not asked") };
        assert!(app.poll(None, false, false).contains("She is thinking"));
        outbox.send(Event::ChessMove { game: turn.game, uci: "e7e5".into() }).unwrap();
        outbox.send(Event::Done).unwrap();
        assert!(app.poll(None, false, false).contains("Your turn (white)"));
        assert_eq!(app.game().unwrap().moves, ["e2e4", "e7e5"]);

        app.store.lock().unwrap().run("set_alarm", r#"{"label":"tea","in_minutes":5}"#, Local::now()).unwrap();
        assert!(app.poll(None, false, false).contains("\"alarms\":[["));
        assert!(!app.poll(None, false, false).contains("\"alarms\""));
        let shown = app.about()["alarms"][0].as_str().unwrap().to_string();
        app.choose("delete-alarm", &shown);
        assert!(app.poll(None, false, false).contains("\"alarms\":[]"));
        let again = App::new(folder.clone());
        assert_eq!((again.view.outfit, again.speak, again.initiate), (Outfit::Tracksuit, false, true));
        std::fs::remove_dir_all(folder).unwrap();
    }

    /// Stays busy looking until it is stopped.
    struct Slow;
    impl Screen for Slow {
        fn capture(&self) -> Result<takeover::Shot, String> {
            std::thread::sleep(std::time::Duration::from_millis(300));
            Err("nothing to see".into())
        }
        fn point_at(&self, _: &takeover::Action) {}
        fn perform(&self, _: &takeover::Action) -> Result<(), String> {
            Ok(())
        }
        fn command(&self, _: &str, _: &std::sync::atomic::AtomicBool) -> Result<String, String> {
            Err("none".into())
        }
    }

    #[test]
    fn the_screen_is_hers_only_after_a_yes() {
        let folder = std::env::temp_dir().join(format!("ume-test-screen-{}", std::process::id()));
        let mut app = App::new(folder.clone());
        let (requests, inbox) = std::sync::mpsc::channel();
        let (outbox, events) = std::sync::mpsc::channel();
        app.brain = Some(Brain { requests, events });
        app.api = Some(Sarvam::new("k").unwrap());
        app.speak = false;
        let ask = |app: &mut App| {
            outbox.send(Event::Reply(brain::split_tags("[pleading] Can I use your screen? [use-screen]"))).unwrap();
            outbox.send(Event::Done).unwrap();
            app.poll(None, false, false)
        };
        assert!(!app.poll(None, false, false).contains("\"asking\":true"));
        for answer in ["no", "what for?", "yes but only if it is safe"] {
            assert!(ask(&mut app).contains("\"asking\":true"));
            app.say(answer);
            assert!(!app.poll(None, false, false).contains("\"give\""), "{answer}");
        }
        ask(&mut app);
        app.choose("screen", "false");
        assert!(!app.poll(None, false, false).contains("\"give\""));
        ask(&mut app);
        app.say("yes please");
        assert!(app.poll(None, false, false).contains("\"give\""));

        assert!(app.take_screen(Slow));
        assert!(!app.take_screen(Slow), "only once");
        std::thread::sleep(std::time::Duration::from_millis(600));
        let news = app.poll_screen();
        assert!(news.contains("Looking at the screen") && news.contains("nothing to see"), "{news}");
        let _ = inbox.try_iter().count();
        app.leave_screen();
        assert!(app.poll(None, false, false).contains("\"working\":false"));
        assert!(matches!(inbox.try_recv().unwrap().prompt, Prompt::Remember(_)));
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn risky_steps_on_a_phone_are_asked_about() {
        use crate::takeover::{Action, Element, action_of};
        let named = |name: &str| [Element { kind: "button", name: name.into(), x: 5, y: 5 }];
        let tap = |name: &str| action_of("click", &json!({"element": 1, "risk": "low", "why": "x"}), &named(name)).unwrap().2;
        for risky in ["Send", "Call Mum", "Pay now", "Delete chat", "Install", "₹199", "While using the app", "Voice call", "भेजें", "ପଠାନ୍ତୁ", "Allow",
            "পাঠান", "મોકલો", "ಕಳುಹಿಸಿ", "ഇൻസ്റ്റാൾ", "पाठवा", "ਭੇਜੋ", "அனுப்பு", "ఇన్\u{200c}స్టాల్ చేయండి"] {
            assert!(tap(risky), "{risky}");
        }
        for simple in [
            "Search", "Next song", "Calls", "Share", "Posts", "Order history", "Settings", "Dark mode (off)", "Allowed apps",
            "Mum: call me later, I will send the photos", "Install Linux in 10 minutes - full guide, 2M views",
        ] {
            assert!(!tap(simple), "{simple}");
        }
        // Opening, drafting and going back never ask; Enter may.
        let asks = |name: &str, args: Value| action_of(name, &args, &[]).unwrap().2;
        assert!(!asks("open_app", json!({"name": "WhatsApp"})) && !asks("press_keys", json!({"keys": "back"})));
        assert!(!asks("type_text", json!({"text": "hello", "risk": "high"})) && asks("type_text", json!({"text": "hello\n", "risk": "high"})));
        // A bare position beside a risky button counts as that button.
        let at = |x: u32| action_of("click", &json!({"x": x, "y": 10, "risk": "low"}), &named("Send")).unwrap().2;
        assert!(at(20) && !at(500));
        let (action, what, risky) = action_of("open_app", &json!({"name": "YouTube", "why": "music", "risk": "low"}), &[]).unwrap();
        assert_eq!((action, what.as_str(), risky), (Action::App("YouTube".into()), "Open YouTube: music", false));
        assert!(action_of("press_keys", &json!({"keys": "home", "risk": "low"}), &[]).is_ok());
        assert!(action_of("press_keys", &json!({"keys": "ctrl+s"}), &[]).is_err());
        assert!(action_of("run_command", &json!({"command": "ls"}), &[]).is_err());
    }

    #[test]
    fn a_pinch_keeps_the_spot_under_the_fingers() {
        let aspect = 0.45;
        // Where a spot of the whole picture is seen, as shares of the screen.
        let seen = |p: Pinch, x: f32, y: f32| ((x - p.x) * p.scale / aspect + 0.5, crate::stage::PART * 0.5 - (y - p.y) * p.scale);
        let p = Pinch::NONE.moved(2.0, [0.6, 0.3], [0.0, 0.0], aspect);
        let (x, y) = seen(p, 0.1 * aspect, crate::stage::PART * 0.5 - 0.3);
        assert!((x - 0.6).abs() < 1e-4 && (y - 0.3).abs() < 1e-4, "{x} {y}");
        let dragged = p.moved(1.0, [0.6, 0.3], [0.05, 0.1], aspect);
        let (x, y) = seen(dragged, 0.1 * aspect, crate::stage::PART * 0.5 - 0.3);
        assert!((x - 0.65).abs() < 1e-4 && (y - 0.4).abs() < 1e-4, "{x} {y}");
        // Back out, and nothing is left over; and there is an end to it.
        assert_eq!(p.moved(0.1, [0.1, 0.9], [0.3, 0.3], aspect), Pinch::NONE);
        assert_eq!(p.moved(100.0, [0.5, 0.5], [9.0, 9.0], aspect).scale, 4.0);
        assert_eq!(p.moved(f32::NAN, [0.5, 0.5], [0.0, 0.0], aspect), p);
    }

    #[test]
    fn she_reacts_to_touch_but_does_not_talk_every_time() {
        let folder = std::env::temp_dir().join(format!("ume-test-touch-{}", std::process::id()));
        let mut app = App::new(folder.clone());
        let (requests, inbox) = std::sync::mpsc::channel();
        let (outbox, events) = std::sync::mpsc::channel();
        app.brain = Some(Brain { requests, events });
        app.touched(Part::Hair, true);
        assert_eq!(app.view().mood, "relaxed");
        assert!(matches!(inbox.try_recv().unwrap().prompt, Prompt::Initiate(why) if why.contains("patted your head")));
        assert!(app.poll(None, false, false).contains("\"felt\":true"));
        outbox.send(Event::Done).unwrap();
        app.poll(None, false, false);
        for _ in 0..3 {
            app.touched(Part::Body, false);
        }
        assert_eq!(app.view().mood, "angry", "enough is enough");
        assert!(inbox.try_recv().is_err(), "too soon to speak again");
        app.touched(Part::Feet, false);
        assert_eq!(app.view().mood, "laughing");
        // Zoomed in, a moving finger moves the picture.
        app.pinch(2.0, [0.5, 0.5], [0.0, 0.0], 0.45);
        app.touched(Part::Face, true);
        assert_eq!(app.view().mood, "laughing");
        // Every expression is one she has.
        for part in [Part::Face, Part::Hair, Part::Hand, Part::Shoulder, Part::Arm, Part::Body, Part::Legs, Part::Feet] {
            for times in 1..8 {
                assert!([true, false].iter().all(|&s| crate::gesture::GESTURES.contains(&part.felt(s, times).0)));
            }
        }
        let _ = std::fs::remove_dir_all(folder);
    }

    #[test]
    fn recordings_are_checked() {
        assert!(recording(&[0; 100]).is_err());
        assert!(recording(&[0; 16000]).is_err());
        let (samples, rate) = decode(&wav()).unwrap();
        assert_eq!((samples.len(), rate), (16000, MIC_RATE));
        assert!(samples[0] > 20000);
    }

    #[test]
    #[ignore = "opens a real secure connection"]
    fn secure_connections_work() {
        let status = crate::net::client().build().unwrap().get("https://api.sarvam.ai/").send().unwrap().status();
        println!("{status}");
    }
}
