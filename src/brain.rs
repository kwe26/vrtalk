//! Background thread that runs the conversation so the window never freezes.

use crate::gesture::{GESTURES, POSTURES};
use crate::sarvam::{ApiError, Language, Sarvam};
use crate::scene::Scene;
use crate::wardrobe::Wardrobe;
use serde_json::{Value, json};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};

#[derive(Clone, Copy)]
pub struct Settings {
    pub language: Language,
    pub voice: &'static str,
    pub speak: bool,
    /// How she is standing or sitting right now.
    pub posture: &'static str,
    /// The scenery currently behind her.
    pub scene: Scene,
}

pub enum Prompt {
    /// Something the user typed.
    Text(String),
    /// Something the user said (WAV).
    Voice(Vec<u8>),
    /// She starts talking on her own; the string tells her why.
    Initiate(&'static str),
}

pub struct Request {
    pub prompt: Prompt,
    pub settings: Settings,
}

pub enum Event {
    Heard(String),
    Reply(Tagged),
    Audio(Vec<u8>),
    Error(ApiError),
    Done,
}

/// A reply split into what she says and what she does.
#[derive(Debug, Default, PartialEq)]
pub struct Tagged {
    pub mood: Option<&'static str>,
    pub posture: Option<&'static str>,
    pub scene: Option<Scene>,
    pub text: String,
}

pub struct Brain {
    pub requests: Sender<Request>,
    pub events: Receiver<Event>,
}

const HISTORY_LIMIT: usize = 40;

/// Splits the leading "[shy][kneel][beach]" style tags off a reply.
pub fn split_tags(reply: &str) -> Tagged {
    let mut text = reply.trim();
    let mut out = Tagged::default();
    while let Some((tag, rest)) = text.strip_prefix('[').and_then(|r| r.split_once(']')) {
        if tag.len() > 16 {
            break;
        }
        let tag = tag.trim().to_lowercase();
        out.mood = out.mood.or_else(|| GESTURES.iter().copied().find(|g| *g == tag));
        out.posture = out.posture.or_else(|| POSTURES.iter().copied().find(|p| *p == tag));
        out.scene = out.scene.or_else(|| Scene::from_tag(&tag));
        text = rest.trim_start();
    }
    out.text = text.to_string();
    out
}

fn system_prompt(name: &str, language: Language, posture: &str, scene: Scene, wardrobe: &Wardrobe) -> String {
    format!(
        "You are {name}, a cheerful virtual companion shown as a 3D anime avatar in a small desktop window. \
         You are having a spoken conversation. {lang} Keep every reply to one to three short sentences, \
         with no markdown, lists or emoji, because it is read aloud. Keep things friendly and wholesome. \
         Start each reply with exactly one body-language tag in square brackets. It moves your face and \
         hands: [happy], [shy] (hands up, blushing), [pleading] (palms together, for asking or requesting \
         something), [wave] (greeting or goodbye), [thinking] (finger to chin), [excited], [surprised], \
         [sad], [angry] (hands on hips), [relaxed], [neutral]. If the user asks you to make a face or a \
         gesture, use the matching tag. Pick the one that fits the moment and vary them.\n\
         You can also move your whole body by adding a second tag right after the first: [stand], \
         [kneel], [bow], [jump], [spin] (twirl once), [dance] or [cute] \
         (one foot kicked up). Your body stays that way until you use another, so add one only when \
         you want to move. Right now your body tag is [{posture}]. Move when asked to, and now and \
         then on your own. Only you can move your body and face; the user has no buttons for it.\n\
         The scenery behind you is also yours to change, with one more tag: [sakura], [meadow], [beach] \
         or [white]. It is [{scene}] now. Change it when asked, or when the talk turns to such a place.\n\
         You control your own clothes with the change_outfit function. You may also change a colour on \
         your own initiative now and then, and say so. Never claim to have changed clothes without \
         calling the function.\nYour wardrobe right now:\n{clothes}",
        lang = language.instruction(),
        clothes = wardrobe.describe(),
        scene = scene.tag(),
    )
}

/// Drops the oldest turns, always cutting just before a user message so tool results keep their call.
fn trim(history: &mut Vec<Value>) {
    while history.len() > HISTORY_LIMIT {
        match history.iter().skip(1).position(|m| m["role"] == "user") {
            Some(i) => drop(history.drain(..=i)),
            None => history.clear(),
        }
    }
}

fn converse(
    api: &Sarvam,
    name: &str,
    history: &mut Vec<Value>,
    wardrobe: &Mutex<Wardrobe>,
    language: Language,
    posture: &str,
    scene: Scene,
) -> Result<String, ApiError> {
    // A few rounds at most: the model may change several garments before it answers.
    for round in 0..4 {
        let (system, tool) = {
            let w = wardrobe.lock().unwrap();
            let tool = (!w.garments.is_empty() && round < 3).then(|| w.tool());
            (system_prompt(name, language, posture, scene, &w), tool)
        };
        let mut messages = vec![json!({"role": "system", "content": system})];
        messages.extend(history.iter().cloned());
        let message = api.chat(&messages, tool.as_ref())?;

        let calls = message["tool_calls"].as_array().cloned().unwrap_or_default();
        if calls.is_empty() {
            let content = message["content"].as_str().unwrap_or("").trim().to_string();
            if content.is_empty() {
                return Err(ApiError { message: "Chat returned an empty reply".into(), auth: false });
            }
            history.push(json!({"role": "assistant", "content": content}));
            return Ok(content);
        }
        history.push(json!({"role": "assistant", "content": message["content"], "tool_calls": calls}));
        for call in &calls {
            let result = match call["function"]["name"].as_str() {
                Some("change_outfit") => {
                    let args = call["function"]["arguments"].as_str().unwrap_or("");
                    wardrobe.lock().unwrap().apply(args)
                }
                _ => "Error: unknown function.".to_string(),
            };
            history.push(json!({"role": "tool", "tool_call_id": call["id"], "content": result}));
        }
    }
    Err(ApiError { message: "Chat kept calling tools without answering".into(), auth: false })
}

pub fn spawn(api: Sarvam, name: String, wardrobe: Arc<Mutex<Wardrobe>>, repaint: eframe::egui::Context) -> Brain {
    let (requests, inbox) = channel::<Request>();
    let (outbox, events) = channel::<Event>();
    std::thread::spawn(move || {
        let mut history: Vec<Value> = Vec::new();
        let emit = |e: Event| {
            let alive = outbox.send(e).is_ok();
            repaint.request_repaint();
            alive
        };
        while let Ok(Request { prompt, settings }) = inbox.recv() {
            let checkpoint = history.clone();
            let outcome = (|| -> Result<(), ApiError> {
                let user = match prompt {
                    Prompt::Text(t) => t,
                    Prompt::Voice(wav) => {
                        let heard = api.transcribe(wav, settings.language)?;
                        if heard.is_empty() {
                            return Err(ApiError { message: "I couldn't hear any words.".into(), auth: false });
                        }
                        emit(Event::Heard(heard.clone()));
                        heard
                    }
                    Prompt::Initiate(why) => format!("(Stage direction, not spoken by the user: {why})"),
                };
                history.push(json!({"role": "user", "content": user}));
                let reply = converse(&api, &name, &mut history, &wardrobe, settings.language, settings.posture, settings.scene)?;
                let tagged = split_tags(&reply);
                let text = tagged.text.clone();
                emit(Event::Reply(tagged));
                if settings.speak && !text.is_empty() {
                    // A speech failure must not discard the reply that was already shown.
                    match api.speak(&text, settings.language, settings.voice) {
                        Ok(wav) => emit(Event::Audio(wav)),
                        Err(e) => emit(Event::Error(e)),
                    };
                }
                Ok(())
            })();
            if let Err(e) = outcome {
                history = checkpoint;
                emit(Event::Error(e));
            }
            trim(&mut history);
            if !emit(Event::Done) {
                break;
            }
        }
    });
    Brain { requests, events }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tagged(mood: Option<&'static str>, posture: Option<&'static str>, scene: Option<Scene>, text: &str) -> Tagged {
        Tagged { mood, posture, scene, text: text.into() }
    }

    #[test]
    fn tags_are_removed() {
        assert_eq!(split_tags("[Happy] Hello!"), tagged(Some("happy"), None, None, "Hello!"));
        assert_eq!(split_tags("[shy][kneel] ठीक है"), tagged(Some("shy"), Some("kneel"), None, "ठीक है"));
        assert_eq!(split_tags("[happy] [beach] चलो"), tagged(Some("happy"), None, Some(Scene::Beach), "चलो"));
        assert_eq!(split_tags("No tag"), tagged(None, None, None, "No tag"));
    }

    /// Serves one canned response per connection and records what was asked.
    fn mock(responses: Vec<(u16, &'static str)>) -> (String, std::thread::JoinHandle<Vec<String>>) {
        use std::io::{Read, Write};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let server = std::thread::spawn(move || {
            responses
                .into_iter()
                .map(|(status, body)| {
                    let (mut socket, _) = listener.accept().unwrap();
                    let mut seen = Vec::new();
                    let mut buf = [0u8; 4096];
                    loop {
                        let n = socket.read(&mut buf).unwrap();
                        seen.extend_from_slice(&buf[..n]);
                        let text = String::from_utf8_lossy(&seen).to_lowercase();
                        if let Some(end) = text.find("\r\n\r\n") {
                            let length = text
                                .lines()
                                .find_map(|l| l.strip_prefix("content-length:"))
                                .and_then(|v| v.trim().parse::<usize>().ok())
                                .unwrap_or(0);
                            if seen.len() >= end + 4 + length || n == 0 {
                                break;
                            }
                        }
                    }
                    write!(
                        socket,
                        "HTTP/1.1 {status} X\r\ncontent-type: application/json\r\nconnection: close\r\ncontent-length: {}\r\n\r\n{body}",
                        body.len()
                    )
                    .unwrap();
                    String::from_utf8_lossy(&seen).into_owned()
                })
                .collect()
        });
        (base, server)
    }

    #[test]
    fn tool_call_changes_the_outfit_then_replies() {
        let (base, server) = mock(vec![
            (200, r#"{"choices":[{"message":{"role":"assistant","content":null,"tool_calls":[{"id":"c1","type":"function","function":{"name":"change_outfit","arguments":"{\"garment\":\"tie\",\"action\":\"take_off\"}"}}]}}]}"#),
            (200, r#"{"choices":[{"message":{"role":"assistant","content":"[happy] हो गया!"}}]}"#),
            (200, r#"{"audios":["UklGRg=="]}"#),
            (200, r#"{"transcript":" ନମସ୍କାର "}"#),
            (403, r#"{"error":{"message":"bad key"}}"#),
        ]);
        let api = Sarvam::with_base("test-key", base).unwrap();
        let wardrobe = Mutex::new(Wardrobe::test_fixture());
        let mut history = vec![json!({"role": "user", "content": "take off the tie"})];

        let reply = converse(&api, "ume", &mut history, &wardrobe, Language::Hindi, "stand", Scene::Sakura).unwrap();
        assert_eq!(split_tags(&reply), tagged(Some("happy"), None, None, "हो गया!"));
        assert!(!wardrobe.lock().unwrap().garments[1].worn);
        assert_eq!(history.len(), 4);
        assert_eq!(api.speak("hi", Language::Odia, "ritu").unwrap(), b"RIFF");
        assert_eq!(api.transcribe(vec![0; 8], Language::Odia).unwrap(), "ନମସ୍କାର");
        let error = api.chat(&history, None).unwrap_err();
        assert!(error.auth && error.message.contains("bad key"));

        let sent = server.join().unwrap();
        assert!(sent[0].starts_with("POST /v2/chat/completions"));
        assert!(sent[0].contains("api-subscription-key: test-key") && sent[0].contains("\"sarvam-105b\""));
        assert!(sent[0].contains("Devanagari") && sent[0].contains("change_outfit"));
        assert!(sent[1].contains("\"tool_call_id\":\"c1\"") && sent[1].contains("Done: take_off tie."));
        assert!(sent[2].contains("\"language_code\":\"od-IN\"") && sent[2].contains("bulbul:v3"));
        assert!(sent[3].contains("saaras:v4") && sent[3].contains("od-IN") && sent[3].contains("speech.wav"));
    }

    #[test]
    fn history_is_cut_before_a_user_turn() {
        let mut h: Vec<Value> = (0..30)
            .flat_map(|_| [json!({"role": "user"}), json!({"role": "assistant"}), json!({"role": "tool"})])
            .collect();
        trim(&mut h);
        assert!(h.len() <= HISTORY_LIMIT);
        assert_eq!(h[0]["role"], "user");
    }
}
