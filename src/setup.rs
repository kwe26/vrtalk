//! The first-run setup: a wide window in the middle of the screen that asks for a key and a language
//! and gives a few tips, with Ume beside it.

use crate::app::{ACCENT, INK, MUTED};
use crate::sarvam::Language;
use crate::trial;
use eframe::egui::{self, Align2, Color32, FontId, Margin, Rect, RichText, Sense, Stroke, StrokeKind, UiBuilder, pos2, vec2};

pub const SIZE: [f32; 2] = [920.0, 580.0];
/// Width of the part with her picture.
const SIDE: f32 = 400.0;
const LINE: Color32 = Color32::from_rgb(226, 224, 238);
const LAST: usize = 4;
const STEPS: [&str; 5] = ["Welcome", "Keys & Configuration", "About you", "Tips", "Finish"];

const TIPS: [(&str, &str); 5] = [
    ("Let her use your screen", "Ask for something, like \"open Notepad\". She asks \"Can I use your screen?\" and you say yes."),
    ("Stay in control", "A red sign shows while she has your screen. Press Esc to stop her. High-risk steps wait for your OK."),
    ("Talk or type", "Press the mic, speak, then press it again to send. Or just write to her."),
    ("Things to try", "\"Let's play chess\", \"Tell me a secret\", \"What's in the news?\", \"Remind me in 20 minutes\"."),
    ("Settings", "The round button at the top right has your key, language, voice, notes and alarms."),
];

pub enum Outcome {
    /// Use the key typed in, or else the trial.
    Finished { own_key: bool },
    Cancelled,
}

pub struct Setup {
    page: usize,
    own_key: bool,
    /// Opened because nothing was set up yet, so closing it closes the app.
    pub first_run: bool,
    /// The window is following the mouse.
    moving: bool,
    /// Made for this many pixels per point, so that each is drawn pixel for pixel.
    pictures: [Option<(f32, egui::TextureHandle)>; 4],
}

/// Which picture goes with a page, and how tall it is drawn: never above its own size, or it would blur.
fn picture_of(page: usize) -> (usize, f32) {
    match page {
        0 => (0, 440.0),
        1 | 2 => (1, 372.0),
        3 => (2, 460.0),
        _ => (3, 430.0),
    }
}

fn load(ctx: &egui::Context, which: usize, height: f32) -> Option<egui::TextureHandle> {
    let bytes: &[u8] = [
        include_bytes!("../assets/setup/welcome.png").as_slice(),
        include_bytes!("../assets/setup/steps.png").as_slice(),
        include_bytes!("../assets/setup/tips.png").as_slice(),
        include_bytes!("../assets/setup/finish.png").as_slice(),
    ][which];
    let picture = image::load_from_memory(bytes).ok()?.to_rgba32f();
    // Shrunk to its exact size on this screen, and sharpened a little. The colours are weighted by
    // opacity meanwhile, so nothing of the old background shows at her outline.
    let mut picture = picture;
    for p in picture.pixels_mut() {
        let a = p[3];
        (0..3).for_each(|i| p[i] *= a);
    }
    let high = (height * ctx.pixels_per_point()).round() as u32;
    let wide = (picture.width() as f32 * high as f32 / picture.height() as f32).round() as u32;
    let small = image::imageops::resize(&picture, wide, high, image::imageops::FilterType::Lanczos3);
    let soft = image::imageops::blur(&small, 0.8);
    let pixels = small.pixels().zip(soft.pixels()).map(|(p, s)| {
        let a = p[3].clamp(0.0, 1.0);
        let part = |i: usize| ((p[i] + 0.45 * (p[i] - s[i])).clamp(0.0, a) * 255.0).round() as u8;
        Color32::from_rgba_premultiplied(part(0), part(1), part(2), (a * 255.0).round() as u8)
    });
    let pixels = egui::ColorImage::new([wide as usize, high as usize], pixels.collect());
    Some(ctx.load_texture(format!("setup-{which}"), pixels, egui::TextureOptions::LINEAR))
}

/// A large selectable card.
fn option(ui: &mut egui::Ui, selected: bool, title: &str, text: &str) -> bool {
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), 62.0), Sense::click());
    let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
    response.widget_info(|| egui::WidgetInfo::selected(egui::Role::RadioButton, true, selected, title));
    let (fill, edge) = if selected {
        (Color32::from_rgb(245, 243, 255), Stroke::new(2.0, ACCENT))
    } else if response.hovered() || response.has_focus() {
        (Color32::from_rgb(250, 249, 255), Stroke::new(1.0, ACCENT))
    } else {
        (Color32::WHITE, Stroke::new(1.0, LINE))
    };
    let p = ui.painter();
    p.rect(rect, 14.0, fill, edge, StrokeKind::Inside);
    let dot = pos2(rect.left() + 26.0, rect.center().y);
    p.circle(dot, 8.0, Color32::WHITE, Stroke::new(1.5, if selected { ACCENT } else { MUTED }));
    if selected {
        p.circle_filled(dot, 4.5, ACCENT);
    }
    p.text(pos2(rect.left() + 48.0, rect.center().y - 10.0), Align2::LEFT_CENTER, title, FontId::proportional(16.0), INK);
    p.text(pos2(rect.left() + 48.0, rect.center().y + 12.0), Align2::LEFT_CENTER, text, FontId::proportional(12.5), MUTED);
    response.clicked()
}

fn title(ui: &mut egui::Ui, text: &str, below: &str) {
    ui.label(RichText::new(text).size(29.0).color(INK));
    ui.add_space(4.0);
    ui.label(RichText::new(below).size(14.5).color(MUTED));
    ui.add_space(16.0);
}

impl Setup {
    pub fn new(first_run: bool, own_key: bool) -> Self {
        Setup { page: 0, own_key: own_key || !trial::available(), first_run, moving: false, pictures: Default::default() }
    }

    /// The first run; only development builds start anywhere but at page 0.
    pub fn at(page: usize) -> Self {
        Setup { page: page.min(LAST), ..Setup::new(true, false) }
    }

    pub fn show(&mut self, ui: &mut egui::Ui, key: &mut String, name: &mut String, language: &mut Language) -> Option<Outcome> {
        let ctx = ui.ctx().clone();
        let all = ui.max_rect();
        // Dragging moves the window, as it has no title bar. Only once the mouse really moves: a press
        // on a button reaches this too, and Windows would then keep the click for itself.
        let dragged = ui.interact(all, ui.scope_id().with("move"), Sense::drag()).dragged();
        let dragging = dragged && ui.input(|i| i.pointer.is_decidedly_dragging());
        if dragging && !std::mem::replace(&mut self.moving, dragging) {
            ctx.send_viewport_cmd(egui::ViewportCommand::StartDrag);
        }
        self.moving = dragging;
        let side = Rect::from_min_size(all.min, vec2(SIDE, all.height()));
        self.picture(ui, side);

        let content = Rect::from_min_max(pos2(side.right() + 44.0, all.top() + 34.0), pos2(all.right() - 44.0, all.bottom() - 84.0));
        ui.scope_builder(UiBuilder::new().max_rect(content), |ui| {
            ui.label(RichText::new(format!("{} of {}   {}", self.page + 1, STEPS.len(), STEPS[self.page])).size(12.0).color(ACCENT));
            ui.add_space(if self.page == 0 || self.page == LAST { 92.0 } else { 14.0 });
            match self.page {
                0 => {
                    ui.label(RichText::new("Welcome to VRTalk").size(38.0).color(INK));
                    ui.add_space(8.0);
                    ui.label(RichText::new("Hi, I'm Ume! I can chat with you, play chess, remember things and help on your PC. Let's get everything ready. It only takes a minute.").size(16.0).color(MUTED));
                }
                1 => self.keys(ui, key),
                2 => {
                    title(ui, "About you", "You can change both later in settings.");
                    ui.label(RichText::new("What should Ume call you?").size(15.0).color(INK));
                    ui.add_space(4.0);
                    let field = egui::TextEdit::singleline(name)
                        .hint_text("Your name or nickname (optional)")
                        .char_limit(40)
                        .margin(Margin::symmetric(12, 10))
                        .desired_width(f32::INFINITY);
                    crate::app::paste_menu(&ui.add(field));
                    ui.add_space(12.0);
                    ui.label(RichText::new("Which language do you mainly speak?").size(15.0).color(INK));
                    ui.add_space(4.0);
                    for l in Language::ALL {
                        let hello = match l {
                            Language::English => "Hello! Nice to meet you.",
                            Language::Hindi => "नमस्ते! आपसे मिलकर अच्छा लगा।",
                            Language::Odia => "ନମସ୍କାର! ଆପଣଙ୍କୁ ଭେଟି ଭଲ ଲାଗିଲା।",
                        };
                        if option(ui, *language == l, l.label(), hello) {
                            *language = l;
                        }
                        ui.add_space(4.0);
                    }
                }
                3 => {
                    title(ui, "A few helpful tips", "Good to know before you start.");
                    for (i, (name, text)) in TIPS.iter().enumerate() {
                        ui.horizontal_top(|ui| {
                            let (dot, _) = ui.allocate_exact_size(vec2(24.0, 24.0), Sense::hover());
                            ui.painter().circle_filled(dot.center(), 12.0, Color32::from_rgb(238, 235, 255));
                            ui.painter().text(dot.center(), Align2::CENTER_CENTER, i + 1, FontId::proportional(13.0), ACCENT);
                            ui.add_space(6.0);
                            ui.vertical(|ui| {
                                ui.spacing_mut().item_spacing.y = 2.0;
                                ui.label(RichText::new(*name).size(15.0).color(INK));
                                ui.label(RichText::new(*text).size(12.5).color(MUTED));
                            });
                        });
                        ui.add_space(5.0);
                    }
                }
                _ => {
                    ui.label(RichText::new("All set!").size(38.0).color(INK));
                    ui.add_space(8.0);
                    ui.label(RichText::new("Thank you for setting things up. I'm so happy to meet you. Press Finish and let's talk!").size(16.0).color(MUTED));
                }
            }
        });
        self.controls(ui, all, side, key)
    }

    fn picture(&mut self, ui: &mut egui::Ui, side: Rect) {
        let (which, height) = picture_of(self.page);
        let scale = ui.ctx().pixels_per_point();
        if self.pictures[which].as_ref().is_none_or(|(made_for, _)| *made_for != scale) {
            self.pictures[which] = load(ui.ctx(), which, height).map(|picture| (scale, picture));
        }
        let p = ui.painter().with_clip_rect(side);
        let mut back = egui::Mesh::default();
        for (at, color) in [
            (side.left_top(), Color32::from_rgb(226, 220, 255)),
            (side.right_top(), Color32::from_rgb(236, 228, 255)),
            (side.left_bottom(), Color32::from_rgb(255, 216, 231)),
            (side.right_bottom(), Color32::from_rgb(255, 228, 238)),
        ] {
            back.colored_vertex(at, color);
        }
        back.add_triangle(0, 1, 2);
        back.add_triangle(1, 2, 3);
        p.add(back);
        // Soft rings behind her; she stands on the lower edge of the window, so nothing looks cut off.
        let middle = pos2(side.center().x, side.bottom() - 190.0);
        for radius in [190.0, 145.0] {
            p.circle_filled(middle, radius, Color32::from_rgba_unmultiplied(255, 255, 255, 80));
        }
        if let Some((_, picture)) = &self.pictures[which] {
            let size = picture.size_vec2() / scale;
            let left = ((side.center().x - size.x / 2.0) * scale).round() / scale;
            let at = Rect::from_min_size(pos2(left, side.bottom() - size.y), size);
            p.image(picture.id(), at, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
        }
    }

    fn keys(&mut self, ui: &mut egui::Ui, key: &mut String) {
        title(ui, "Keys & Configuration", "Ume thinks and speaks with Sarvam AI. How would you like to connect?");
        if trial::available() {
            let text = format!("{} typed messages an hour. Talking by voice is not limited.", trial::PER_HOUR);
            if option(ui, !self.own_key, &format!("Use the trial of {} messages", trial::PER_HOUR), &text) {
                self.own_key = false;
            }
            ui.add_space(4.0);
        }
        if option(ui, self.own_key, "Use your own Sarvam API key", "No limit from the app. Billed to your Sarvam account.") {
            self.own_key = true;
        }
        if self.own_key {
            ui.add_space(8.0);
            let field = egui::TextEdit::singleline(key)
                .password(true)
                .hint_text("Paste your key")
                .margin(Margin::symmetric(12, 10))
                .desired_width(f32::INFINITY);
            let response = ui.add(field);
            crate::app::paste_menu(&response);
            ui.hyperlink_to(RichText::new("Get a key from Sarvam").size(12.5), "https://dashboard.sarvam.ai");
        }
    }

    fn controls(&mut self, ui: &mut egui::Ui, all: Rect, side: Rect, key: &str) -> Option<Outcome> {
        let mut outcome = None;
        let close = Rect::from_center_size(pos2(all.right() - 26.0, all.top() + 26.0), vec2(30.0, 30.0));
        let response = ui.interact(close, ui.scope_id().with("close"), Sense::click()).on_hover_text("Close");
        response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, "Close"));
        if response.hovered() || response.has_focus() {
            ui.painter().circle_filled(close.center(), 15.0, Color32::from_rgb(242, 241, 248));
        }
        for turn in [1.0, -1.0] {
            let arm = vec2(5.0, 5.0 * turn);
            ui.painter().line_segment([close.center() - arm, close.center() + arm], Stroke::new(1.6, MUTED));
        }
        if response.clicked() {
            outcome = Some(Outcome::Cancelled);
        }

        // Dots for the steps, then the buttons.
        let y = all.bottom() - 46.0;
        for i in 0..STEPS.len() {
            let at = pos2(side.right() + 48.0 + i as f32 * 16.0, y);
            ui.painter().circle_filled(at, if i == self.page { 5.0 } else { 3.5 }, if i == self.page { ACCENT } else { LINE });
        }
        let ready = self.page != 1 || !self.own_key || !key.trim().is_empty();
        let row = Rect::from_min_max(pos2(side.right() + 150.0, y - 20.0), pos2(all.right() - 44.0, y + 20.0));
        ui.scope_builder(UiBuilder::new().max_rect(row).layout(egui::Layout::right_to_left(egui::Align::Center)), |ui| {
            let word = match self.page {
                0 => "Get started",
                LAST => "Finish",
                _ => "Next",
            };
            let next = egui::Button::new(RichText::new(word).size(15.0).color(Color32::WHITE)).fill(ACCENT).corner_radius(20).min_size(vec2(124.0, 40.0));
            if ui.add_enabled(ready, next).clicked() {
                if self.page == LAST {
                    outcome = Some(Outcome::Finished { own_key: self.own_key });
                } else {
                    self.page += 1;
                }
            }
            if self.page > 0 {
                let back = egui::Button::new(RichText::new("Back").size(15.0).color(INK)).corner_radius(20).min_size(vec2(84.0, 40.0));
                if ui.add(back).clicked() {
                    self.page -= 1;
                }
            }
        });
        outcome
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Shows one frame with these events; returns the outcome and whether the window began to move.
    fn frame(ctx: &egui::Context, setup: &mut Setup, language: &mut Language, events: Vec<egui::Event>) -> (Option<Outcome>, bool) {
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), SIZE.into())),
            events,
            ..Default::default()
        };
        let mut outcome = None;
        let (mut key, mut name) = (String::new(), String::new());
        let mut output = ctx.run_ui(input, |ui| outcome = setup.show(ui, &mut key, &mut name, language).or(outcome.take()));
        output.textures_delta.clear();
        let moved = output.viewport_output.values().any(|v| v.commands.contains(&egui::ViewportCommand::StartDrag));
        (outcome, moved)
    }

    fn click(ctx: &egui::Context, setup: &mut Setup, language: &mut Language, at: egui::Pos2) -> (Option<Outcome>, bool) {
        let button = |pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
        frame(ctx, setup, language, vec![egui::Event::PointerMoved(at)]);
        let down = frame(ctx, setup, language, vec![button(true)]);
        let up = frame(ctx, setup, language, vec![button(false)]);
        frame(ctx, setup, language, Vec::new());
        (up.0, down.1 || up.1)
    }

    #[test]
    fn next_leads_through_every_page_to_the_end() {
        let ctx = egui::Context::default();
        let mut setup = Setup { page: 0, own_key: false, first_run: true, moving: false, pictures: Default::default() };
        let mut language = Language::English;
        let next = pos2(814.0, 533.0);
        frame(&ctx, &mut setup, &mut language, Vec::new());
        for page in 1..=LAST {
            let (outcome, moved) = click(&ctx, &mut setup, &mut language, next);
            assert!(outcome.is_none() && !moved, "pressing the button on page {} must not move the window", page - 1);
            assert_eq!(setup.page, page);
        }
        assert!(matches!(click(&ctx, &mut setup, &mut language, next).0, Some(Outcome::Finished { own_key: false })));
        // Empty space moves the window.
        let (from, to) = (pos2(600.0, 440.0), pos2(640.0, 440.0));
        let press = egui::Event::PointerButton { pos: from, button: egui::PointerButton::Primary, pressed: true, modifiers: Default::default() };
        frame(&ctx, &mut setup, &mut language, vec![egui::Event::PointerMoved(from)]);
        assert!(!frame(&ctx, &mut setup, &mut language, vec![press]).1);
        assert!(frame(&ctx, &mut setup, &mut language, vec![egui::Event::PointerMoved(to)]).1);
        let release = egui::Event::PointerButton { pos: to, button: egui::PointerButton::Primary, pressed: false, modifiers: Default::default() };
        frame(&ctx, &mut setup, &mut language, vec![release]);
        // Without a key, choosing one's own key goes no further.
        (setup.page, setup.own_key) = (1, true);
        frame(&ctx, &mut setup, &mut language, Vec::new());
        click(&ctx, &mut setup, &mut language, next);
        assert_eq!(setup.page, 1);
    }
}
