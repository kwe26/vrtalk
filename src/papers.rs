//! The document card over the message bar: which tool, camera or upload, the camera itself, and the
//! result.

use crate::app::{ACCENT, DANGER, INK, Icon, MUTED, SOFT, card, chip, paste_menu, round_button};
use crate::camera::{Camera, Picture};
use crate::documents::{Desk, File, Source, Step, Tool};
use crate::sarvam::{ApiError, Language, Sarvam};
use crate::{desktop, files};
use eframe::egui::{self, Color32, CursorIcon, Margin, Rect, RichText, Sense, Shape, Stroke, vec2};
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, TryRecvError};

type Answer<T> = Receiver<Option<Result<T, String>>>;

#[derive(Default)]
pub struct Papers {
    pub desk: Desk,
    camera: Option<Camera>,
    view: Option<egui::TextureHandle>,
    picture: Option<Picture>,
    choosing: Option<Answer<(String, Vec<u8>)>>,
    saving: Option<Answer<PathBuf>>,
    saved: Option<PathBuf>,
    note: Option<String>,
}

/// The answer, once the window it comes from is closed.
fn answer<T>(from: &mut Option<Answer<T>>) -> Option<Option<Result<T, String>>> {
    let got = match from.as_ref()?.try_recv() {
        Ok(got) => got,
        Err(TryRecvError::Empty) => return None,
        Err(TryRecvError::Disconnected) => None,
    };
    *from = None;
    Some(got)
}

fn tint(tool: Tool) -> Color32 {
    match tool {
        Tool::Parse => Color32::from_rgb(255, 241, 233),
        Tool::Extract => Color32::from_rgb(230, 238, 254),
        Tool::Split => Color32::from_rgb(224, 241, 218),
        Tool::Classify => Color32::from_rgb(253, 231, 240),
        Tool::Translate => Color32::from_rgb(254, 245, 222),
    }
}

fn picture_of(ui: &egui::Ui, rect: Rect, tool: Tool) {
    let p = ui.painter();
    p.rect_filled(rect, 9.0, tint(tool));
    let line = Stroke::new(1.6, INK);
    let u = rect.width() / 34.0;
    let at = |x: f32, y: f32| rect.center() + vec2(x, y) * u;
    let draw = |points: &[(f32, f32)]| {
        p.add(Shape::line(points.iter().map(|&(x, y)| at(x, y)).collect(), line));
    };
    match tool {
        Tool::Parse => {
            for (x, y) in [(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
                draw(&[(x * 7.0, y * 3.5), (x * 7.0, y * 7.0), (x * 3.5, y * 7.0)]);
            }
            draw(&[(-4.0, 0.0), (4.0, 0.0)]);
        }
        Tool::Extract => {
            draw(&[(-1.0, 7.0), (-6.0, 7.0), (-6.0, -7.0), (2.0, -7.0), (6.0, -3.0), (6.0, 0.0)]);
            draw(&[(3.0, 3.0), (1.0, 5.5), (3.0, 8.0)]);
            draw(&[(6.0, 3.0), (8.0, 5.5), (6.0, 8.0)]);
        }
        Tool::Split => {
            draw(&[(-7.0, -6.0), (4.0, 4.0)]);
            draw(&[(-7.0, 6.0), (4.0, -4.0)]);
            p.circle_stroke(at(5.5, 5.0), 2.2 * u, line);
            p.circle_stroke(at(5.5, -5.0), 2.2 * u, line);
        }
        Tool::Classify => draw(&[(-7.0, 6.0), (-7.0, -6.0), (-2.0, -6.0), (0.0, -3.5), (7.0, -3.5), (7.0, 6.0), (-7.0, 6.0)]),
        Tool::Translate => {
            p.rect_stroke(Rect::from_min_max(at(-8.0, -8.0), at(1.0, 1.0)), 2.0, line, egui::StrokeKind::Middle);
            p.rect_stroke(Rect::from_min_max(at(-1.0, -1.0), at(8.0, 8.0)), 2.0, line, egui::StrokeKind::Middle);
            draw(&[(1.5, 6.0), (3.5, 1.5), (5.5, 6.0)]);
            draw(&[(2.2, 4.5), (4.8, 4.5)]);
        }
    }
}

/// One of the five tools as a row to press.
fn tool_row(ui: &mut egui::Ui, tool: Tool) -> bool {
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), 42.0), Sense::click());
    let response = response.on_hover_cursor(CursorIcon::PointingHand);
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, tool.label()));
    if response.hovered() || response.has_focus() {
        ui.painter().rect_filled(rect, 10.0, SOFT);
    }
    picture_of(ui, Rect::from_min_size(rect.min + vec2(4.0, 4.0), vec2(34.0, 34.0)), tool);
    let text = rect.min + vec2(48.0, 0.0);
    ui.painter().text(text + vec2(0.0, 13.0), egui::Align2::LEFT_CENTER, tool.label(), egui::FontId::proportional(14.0), INK);
    ui.painter().text(text + vec2(0.0, 30.0), egui::Align2::LEFT_CENTER, tool.about(), egui::FontId::proportional(11.5), MUTED);
    response.clicked()
}

fn big_button(ui: &mut egui::Ui, text: &str, width: f32) -> bool {
    let button = egui::Button::new(RichText::new(text).strong().color(Color32::WHITE)).fill(ACCENT).corner_radius(12).min_size(vec2(width, 38.0));
    ui.add(button).clicked()
}

impl Papers {
    /// For checking how the card looks.
    pub fn preview(name: &str) -> Papers {
        let mut papers = Papers::default();
        let (step, tool) = name.split_once(':').unwrap_or((name, ""));
        papers.desk.ask.tool = Tool::from_tag(tool);
        papers.desk.step = match step {
            "what" => Step::What,
            "where" => Step::Where,
            "camera" => Step::Camera,
            "working" => Step::Working("3 of 12 pages read…".into()),
            "failed" => Step::Failed("No text was found in this document.".into()),
            _ => Step::Done(crate::documents::Outcome {
                tool: Tool::Parse,
                title: "Text".into(),
                text: "TAX INVOICE\nSample Traders, Cuttack\nInvoice No: INV-2041\nDate: 12 December 2026\n\n| Item | Qty | Price |\n| --- | --- | --- |\n| Tea | 2 | 300 |".into(),
                file: Some(("Bill.md".into(), "text/markdown", Default::default())),
            }),
        };
        papers
    }

    /// Everything that happens by itself.
    pub fn tick(&mut self, ctx: &egui::Context, api: impl FnOnce() -> Result<Sarvam, ApiError>) {
        self.desk.poll();
        match self.desk.take_opening() {
            Some(Source::Camera) => self.open_camera(ctx),
            Some(Source::Upload) => self.choose_file(),
            _ => {}
        }
        if let Some(chosen) = answer(&mut self.choosing) {
            match chosen {
                Some(file) => self.desk.got(file.and_then(|(name, bytes)| File::open(&name, bytes))),
                None => self.desk.nothing_came(),
            }
        }
        if let Some(saved) = answer(&mut self.saving) {
            match saved {
                Some(Ok(path)) => (self.saved, self.note) = (Some(path), Some("Saved.".into())),
                Some(Err(e)) => self.note = Some(e),
                None => {}
            }
        }
        if !matches!(self.desk.step, Step::Camera) {
            (self.camera, self.picture, self.view) = (None, None, None);
        }
        if !matches!(self.desk.step, Step::Done(_)) {
            (self.saved, self.note) = (None, None);
        }
        if self.desk.take_go() {
            self.begin(ctx, api);
        }
    }

    fn begin(&mut self, ctx: &egui::Context, api: impl FnOnce() -> Result<Sarvam, ApiError>) {
        let ctx = ctx.clone();
        self.desk.begin(api(), move || ctx.request_repaint());
    }

    fn open_camera(&mut self, ctx: &egui::Context) {
        let ctx = ctx.clone();
        self.desk.camera();
        self.camera = Some(Camera::open(move || ctx.request_repaint()));
    }

    fn choose_file(&mut self) {
        if self.choosing.is_none() {
            self.choosing = Some(files::choose(desktop::own_window().map_or(0, |w| w as isize)));
        }
    }

    /// Draws the card. `api` is what a document would be sent with.
    pub fn show(&mut self, ui: &mut egui::Ui, api: impl FnOnce() -> Result<Sarvam, ApiError>) {
        if !self.desk.open() {
            return;
        }
        let ctx = ui.ctx().clone();
        let (mut close, mut back, mut start) = (false, false, false);
        card(16).inner_margin(Margin::symmetric(14, 12)).show(ui, |ui| {
            let width = ui.available_width();
            ui.set_width(width);
            ui.horizontal(|ui| {
                if let Some(tool) = self.desk.ask.tool.filter(|_| !matches!(self.desk.step, Step::What)) {
                    let (rect, _) = ui.allocate_exact_size(vec2(26.0, 26.0), Sense::hover());
                    picture_of(ui, rect, tool);
                }
                ui.label(RichText::new(self.desk.heading()).size(15.0).strong());
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let tip = if matches!(self.desk.step, Step::Working(_)) { "Stop" } else { "Close" };
                    close = round_button(ui, Icon::Close, 24.0, SOFT, MUTED, tip).clicked();
                    if matches!(self.desk.step, Step::Where) && ui.link(RichText::new("Change").size(12.0)).clicked() {
                        back = true;
                    }
                });
            });
            match &self.desk.step {
                Step::Closed => {}
                Step::What => {
                    ui.spacing_mut().item_spacing.y = 2.0;
                    if let Some(tool) = Tool::ALL.into_iter().filter(|&t| tool_row(ui, t)).last() {
                        self.desk.choose(tool);
                    }
                }
                Step::Where => start = self.whereabouts(ui, &ctx, width),
                Step::Camera => self.viewfinder(ui, &ctx, width),
                Step::Working(status) => {
                    ui.horizontal(|ui| {
                        ui.add(egui::Spinner::new().size(16.0).color(ACCENT));
                        ui.label(RichText::new(status).color(MUTED));
                    });
                }
                Step::Failed(e) => {
                    ui.add(egui::Label::new(RichText::new(e).color(DANGER)).wrap());
                    if chip(ui, true, "Try again") {
                        self.desk.again();
                    }
                }
                Step::Done(_) => self.result(ui),
            }
        });
        if close {
            self.desk.close();
        } else if back {
            self.desk.back();
        } else if start {
            self.begin(&ctx, api);
        }
    }

    /// Camera or upload, and whatever else the tool needs. True to begin with the document at hand.
    fn whereabouts(&mut self, ui: &mut egui::Ui, ctx: &egui::Context, width: f32) -> bool {
        if let Some(hint) = self.desk.hint() {
            let field = egui::TextEdit::singleline(&mut self.desk.details)
                .hint_text(RichText::new(hint).size(11.5).color(MUTED))
                .margin(Margin::symmetric(10, 8))
                .desired_width(f32::INFINITY);
            let field = ui.add(field);
            paste_menu(&field);
        }
        if self.desk.ask.tool == Some(Tool::Translate) {
            ui.label(RichText::new("Translate into").size(11.5).color(MUTED));
            ui.scope(|ui| {
                ui.spacing_mut().item_spacing = vec2(5.0, 5.0);
                ui.spacing_mut().button_padding = vec2(9.0, 3.0);
                ui.horizontal_wrapped(|ui| {
                    for language in Language::ALL {
                        if chip(ui, self.desk.ask.language == Some(language), language.label()) {
                            self.desk.language(language);
                        }
                    }
                });
            });
        }
        let mut start = false;
        if self.desk.has_file() {
            if self.desk.ready() {
                start = big_button(ui, "Start", width);
            }
            if ui.link(RichText::new("Use another document").size(12.0)).clicked() {
                self.desk.another();
            }
        } else {
            ui.horizontal(|ui| {
                let half = (width - ui.spacing().item_spacing.x) / 2.0;
                if big_button(ui, "Camera", half) {
                    self.open_camera(ctx);
                }
                if ui.add_enabled_ui(self.choosing.is_none(), |ui| big_button(ui, "Upload", half)).inner {
                    self.choose_file();
                }
            });
            ui.label(RichText::new("PDF, JPG, PNG, TIFF or Word. It is sent to Sarvam.").size(11.0).color(MUTED));
        }
        start
    }

    fn viewfinder(&mut self, ui: &mut egui::Ui, ctx: &egui::Context, width: f32) {
        if let Some(new) = self.camera.as_ref().and_then(Camera::take) {
            let image = egui::ColorImage::from_rgba_unmultiplied([new.width, new.height], &new.rgba);
            match &mut self.view {
                Some(view) => view.set(image, egui::TextureOptions::LINEAR),
                None => self.view = Some(ctx.load_texture("camera", image, egui::TextureOptions::LINEAR)),
            }
            self.picture = Some(new);
        }
        if let Some(problem) = self.camera.as_ref().and_then(Camera::problem) {
            ui.add(egui::Label::new(RichText::new(problem).color(DANGER)).wrap());
        } else if let Some(view) = &self.view {
            ui.vertical_centered(|ui| ui.add(egui::Image::new(view).max_size(vec2(width, 230.0)).corner_radius(10)));
        } else {
            ui.horizontal(|ui| {
                ui.add(egui::Spinner::new().size(16.0).color(ACCENT));
                ui.label(RichText::new("Opening the camera…").color(MUTED));
            });
        }
        ui.horizontal(|ui| {
            let taken = !self.desk.photos.is_empty();
            if let Some(picture) = &self.picture {
                if chip(ui, !taken, if taken { "Add a page" } else { "Take photo" }) {
                    if let Err(e) = picture.jpeg().and_then(|bytes| self.desk.photo(&bytes)) {
                        self.desk.step = Step::Failed(e);
                        return;
                    }
                }
            }
            if taken && chip(ui, true, "Done") {
                self.desk.photos_done();
            } else if chip(ui, false, "Back") {
                self.desk.nothing_came();
            }
        });
    }

    fn result(&mut self, ui: &mut egui::Ui) {
        let Some(outcome) = self.desk.outcome().cloned() else { return };
        egui::ScrollArea::vertical().id_salt("result").max_height(170.0).show(ui, |ui| {
            ui.set_width(ui.available_width());
            // A long text is saved or copied whole; only its beginning is laid out on each frame.
            let mut shown: String = outcome.text.chars().take(6000).collect();
            if shown.len() < outcome.text.len() {
                shown.push_str("\n…");
            }
            ui.add(egui::Label::new(RichText::new(shown).size(13.0)).wrap().selectable(true));
        });
        ui.horizontal_wrapped(|ui| {
            if let Some((name, _, bytes)) = &outcome.file {
                if let Some(path) = &self.saved {
                    if chip(ui, true, "Open") {
                        files::show(path);
                    }
                } else if chip(ui, true, "Save") && self.saving.is_none() {
                    self.saving = Some(files::save(desktop::own_window().map_or(0, |w| w as isize), name.clone(), bytes.clone()));
                }
            }
            if chip(ui, false, "Copy") {
                ui.ctx().copy_text(outcome.text.clone());
                self.note = Some("Copied.".into());
            }
            if chip(ui, false, "Do more with it") {
                self.desk.more();
            }
            if let Some(note) = &self.note {
                ui.label(RichText::new(note).size(12.0).color(MUTED));
            }
        });
    }
}
