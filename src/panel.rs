//! What is left of the app while she has the screen: a small card in the corner that says so, shows
//! what she is doing, asks before she does it, and lets the user talk to her or stop her.

use crate::app::{ACCENT, DANGER, INK, MUTED, card, chip, paste_menu, switch};
use crate::audio::{MAX_RECORD_SECONDS, Playback, Recorder, Utterance};
use crate::desktop::{self, Corner, Desktop};
use crate::sarvam::{Language, Sarvam};
use crate::store::Store;
use crate::takeover::{self, Agent, FromHer, ToHer};
use eframe::egui::{self, Color32, Frame, Margin, RichText, vec2};
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex};

const SIZE: [f32; 2] = [340.0, 600.0];
/// Height of the view of her at her computer.
const SCENE: f32 = 200.0;

/// What she is doing at her desk.
pub struct Look {
    /// A posture of the animator: "type" or "desk".
    pub posture: &'static str,
    /// Loudness of her voice, for her mouth.
    pub voice: f32,
    /// Looking up at the user, waiting or listening.
    pub curious: bool,
}

fn capitalised(name: &str) -> String {
    let mut letters = name.chars();
    letters.next().map_or_else(String::new, |first| first.to_uppercase().chain(letters).collect())
}

pub struct Panel {
    agent: Option<Agent>,
    corner: Option<Corner>,
    name: String,
    draft: String,
    /// On the free trial, where typed messages are limited.
    trial: bool,
    /// The conversation: who (true for the user) and what. Carried on from the main window.
    lines: Vec<(bool, String)>,
    /// Where this session's talk begins.
    from: usize,
    /// What she did on the screen.
    done: Vec<String>,
    /// What she says, shown once her voice has finished.
    pending: Option<String>,
    status: &'static str,
    ask: Option<String>,
    error: Option<String>,
    playback: Option<Playback>,
    recorder: Option<Recorder>,
    /// Listen all the time, and send each sentence after a pause.
    live: bool,
    /// Frames drawn, and frames left before the window is given back.
    frames: u32,
    closing: Option<u8>,
}

impl Panel {
    fn empty(name: String) -> Panel {
        let name = capitalised(&name);
        Panel {
            agent: None,
            corner: None,
            name,
            draft: String::new(),
            trial: false,
            lines: Vec::new(),
            from: 0,
            done: Vec::new(),
            pending: None,
            status: "",
            ask: None,
            error: None,
            playback: None,
            recorder: None,
            live: true,
            frames: 0,
            closing: None,
        }
    }

    /// For development snapshots: nothing is captured or controlled.
    pub fn preview() -> Panel {
        let lines = vec![(true, "Can you save my notes?".into()), (false, "Sure, I'll save them now.".into())];
        Panel { ask: Some("Click \"Save\": keep your notes".into()), live: false, lines, ..Panel::empty("ume".into()) }
    }

    /// Takes the screen, carrying on from `lines`, and starts on what the user asked for.
    pub fn open(
        ctx: &egui::Context,
        api: Sarvam,
        name: String,
        language: Language,
        speak: bool,
        store: Arc<Mutex<Store>>,
        lines: Vec<(bool, String)>,
    ) -> Result<Panel, String> {
        let corner = Corner::take(SIZE[0], SIZE[1], ctx.pixels_per_point())?;
        ctx.send_viewport_cmd(egui::ViewportCommand::Title(format!("{} is using your screen", capitalised(&name))));
        let trial = api.trial;
        let wake = ctx.clone();
        let agent = takeover::start(api, Desktop::default(), name.clone(), language, speak, store, move || wake.request_repaint());
        let go = "Yes, you can use my screen now. Please do what I just asked.";
        let _ = agent.tell.send(ToHer::Text(go.into()));
        let from = lines.len();
        Ok(Panel { trial, agent: Some(agent), corner: Some(corner), lines, from, ..Panel::empty(name) })
    }

    /// What was said while she had the screen, and what she did there.
    pub fn talk(&mut self) -> (Vec<(bool, String)>, Vec<String>) {
        self.lines.extend(self.pending.take().map(|text| (false, text)));
        (self.lines.split_off(self.from), std::mem::take(&mut self.done))
    }

    /// Stops her at once. The window follows a few frames later, once it has its title bar back.
    fn look(&self) -> Look {
        let voice = self.playback.as_ref().map_or(0.0, Playback::level);
        let hearing = self.recorder.as_ref().is_some_and(|r| r.utterance() == Utterance::Speaking);
        let curious = self.ask.is_some() || self.playback.is_some() || hearing;
        let busy = !curious && !self.status.is_empty();
        Look { posture: if busy { "type" } else { "desk" }, voice, curious }
    }

    fn close(&mut self, ctx: &egui::Context) {
        // Dropping the agent stops it.
        self.agent = None;
        self.recorder = None;
        self.playback = None;
        self.closing = Some(3);
        ctx.send_viewport_cmd(egui::ViewportCommand::Decorations(true));
        ctx.send_viewport_cmd(egui::ViewportCommand::Title(crate::APP_NAME.into()));
    }

    fn tell(&mut self, message: ToHer) {
        if let Some(agent) = &self.agent {
            self.error = None;
            let _ = agent.tell.send(message);
        }
    }

    fn send_draft(&mut self) {
        let text = self.draft.trim().to_string();
        if !text.is_empty() {
            if self.trial {
                if let Err(full) = crate::trial::count() {
                    self.error = Some(full);
                    return;
                }
            }
            self.draft.clear();
            self.lines.push((true, text.clone()));
            // Saying something answers a waiting question with "no".
            self.ask = None;
            self.tell(ToHer::Text(text));
        }
    }

    fn poll(&mut self) {
        let events: Vec<FromHer> = self.agent.as_ref().map_or_else(Vec::new, |a| a.events.try_iter().collect());
        for event in events {
            match event {
                FromHer::Status(status) => self.status = status,
                FromHer::Heard(text) => {
                    self.lines.push((true, text));
                    self.ask = None;
                }
                FromHer::Ask(what) => {
                    self.ask = Some(what);
                    self.status = "";
                }
                FromHer::Did(what) => self.done.push(what),
                // Her voice follows, so the words wait for it.
                FromHer::Says(text) => self.pending = Some(text),
                FromHer::Audio(wav) => {
                    // Her own voice must not be taken for the user's.
                    self.recorder = None;
                    match Playback::start(&wav) {
                        Ok(p) => self.playback = Some(p),
                        Err(e) => self.error = Some(format!("Speaker: {e:#}")),
                    }
                }
                FromHer::Error(e) => {
                    self.error = Some(e);
                    self.status = "";
                }
            }
        }
        if self.playback.as_ref().is_some_and(Playback::finished) {
            self.playback = None;
        }
        // With no voice on the way, her words can be shown at once.
        if self.playback.is_none() && self.status.is_empty() {
            if let Some(text) = self.pending.take() {
                self.lines.push((false, text));
            }
        }
        self.listen();
    }

    fn listen(&mut self) {
        if !self.live || self.playback.is_some() || self.agent.is_none() {
            self.recorder = None;
            return;
        }
        let Some(recorder) = &self.recorder else {
            match Recorder::start() {
                Ok(r) => self.recorder = Some(r),
                Err(e) => {
                    self.live = false;
                    self.error = Some(format!("Microphone: {e:#}"));
                }
            }
            return;
        };
        let age = recorder.started.elapsed().as_secs_f32();
        match recorder.utterance() {
            Utterance::Finished => self.send_recording(),
            Utterance::Speaking if age >= MAX_RECORD_SECONDS => self.send_recording(),
            // Start afresh so that a long quiet does not fill the recording.
            Utterance::Silence if age > 8.0 => self.recorder = None,
            _ => {}
        }
    }

    fn send_recording(&mut self) {
        match self.recorder.take().map(Recorder::finish) {
            Some(Ok(wav)) => self.tell(ToHer::Voice(wav)),
            Some(Err(e)) => self.error = Some(format!("Microphone: {e:#}")),
            None => {}
        }
    }

    /// Draws the panel; false once the screen has been handed back.
    pub fn show(&mut self, ui: &mut egui::Ui, scene: impl FnOnce(&mut egui::Ui, egui::Rect, Look)) -> bool {
        let ctx = ui.ctx().clone();
        if let Some(left) = &mut self.closing {
            *left -= 1;
            if *left > 0 {
                return true;
            }
            // Dropping the corner restores the window.
            self.corner = None;
            return false;
        }
        if self.frames == 0 {
            ctx.send_viewport_cmd(egui::ViewportCommand::Decorations(false));
        }
        // Snapshots have no agent; they are only shown in the corner.
        if self.frames < 6 && self.agent.is_none() && self.corner.is_none() {
            self.corner = Corner::take(SIZE[0], SIZE[1], ctx.pixels_per_point()).ok();
        }
        // Only once the title bar is gone. The first size is one pixel short so that the next is a
        // real change, which makes the drawing surface follow.
        if self.frames < 12 {
            self.frames += 1;
            if let Some(corner) = self.corner.as_ref().filter(|_| self.frames > 3) {
                corner.place(if self.frames < 7 { 1 } else { 0 });
            }
        }
        self.poll();
        let mut stop = desktop::escape_pressed() && self.agent.is_some();
        egui::CentralPanel::default()
            .frame(Frame::new().fill(Color32::WHITE).inner_margin(Margin::same(14)).stroke(egui::Stroke::new(2.0, DANGER)))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    let pulse = 0.65 + 0.35 * (ui.input(|i| i.time) * 4.0).sin() as f32;
                    let (dot, _) = ui.allocate_exact_size(vec2(16.0, 16.0), egui::Sense::hover());
                    ui.painter().circle_filled(dot.center(), 7.0, DANGER.gamma_multiply(pulse));
                    ui.label(RichText::new(format!("{} is using your screen", self.name)).strong().color(DANGER));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let button = egui::Button::new(RichText::new("Stop (Esc)").color(Color32::WHITE)).fill(DANGER);
                        stop |= ui.add(button).clicked();
                    });
                });
                let (view, _) = ui.allocate_exact_size(vec2(ui.available_width(), SCENE), egui::Sense::hover());
                scene(ui, view, self.look());

                egui::ScrollArea::vertical().max_height(190.0).auto_shrink([false, false]).stick_to_bottom(true).show(ui, |ui| {
                    for (mine, text) in &self.lines {
                        let (who, ink) = if *mine { ("You", MUTED) } else { (self.name.as_str(), ACCENT) };
                        ui.label(RichText::new(format!("{who}: {text}")).size(13.0).color(ink));
                    }
                    if let Some(what) = self.done.last() {
                        ui.label(RichText::new(format!("✔ {what}")).size(11.0).color(MUTED));
                    }
                    if let Some(what) = self.ask.clone() {
                        card(12).inner_margin(Margin::same(10)).show(ui, |ui| {
                            let command = what.starts_with("Run this command");
                            let text = RichText::new(&what).color(INK).strong();
                            egui::ScrollArea::vertical().id_salt("ask").max_height(90.0).show(ui, |ui| {
                                ui.add(egui::Label::new(if command { text.monospace().size(12.0) } else { text }).wrap());
                            });
                            let hint = if command { "Read it all before you allow it." } else { "The pointer shows where." };
                            ui.label(RichText::new(hint).size(11.0).color(MUTED));
                            ui.horizontal(|ui| {
                                let answer = if chip(ui, true, "Allow") {
                                    Some(true)
                                } else {
                                    chip(ui, false, "Don't").then_some(false)
                                };
                                if let (Some(answer), Some(agent)) = (answer, &self.agent) {
                                    let _ = agent.allow.send(answer);
                                    self.ask = None;
                                }
                            });
                        });
                    }
                    if !self.status.is_empty() {
                        ui.label(RichText::new(self.status).size(12.0).color(MUTED));
                    }
                    if let Some(error) = &self.error {
                        ui.label(RichText::new(error).size(12.0).color(DANGER));
                    }
                });

                if let Some(agent) = &self.agent {
                    let mut careful = agent.careful.load(Ordering::SeqCst);
                    switch(ui, &mut careful, "Ask before every action");
                    agent.careful.store(careful, Ordering::SeqCst);
                }
                switch(ui, &mut self.live, if self.recorder.is_some() { "Live voice (listening)" } else { "Live voice" });
                let field = egui::TextEdit::singleline(&mut self.draft)
                    .hint_text("Or type, then press Enter")
                    .desired_width(f32::INFINITY);
                let response = ui.add(field);
                paste_menu(&response);
                if response.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                    self.send_draft();
                    response.request_focus();
                }
            });
        if stop {
            self.close(&ctx);
        }
        true
    }
}
