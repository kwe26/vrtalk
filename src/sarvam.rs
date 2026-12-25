//! Blocking client for the three Sarvam endpoints the app uses.

use base64::Engine;
use reqwest::blocking::{Client, RequestBuilder, multipart};
use serde_json::{Value, json};
use std::time::Duration;

const BASE: &str = "https://api.sarvam.ai";
pub const CHAT_MODEL: &str = "sarvam-105b";
pub const TTS_MODEL: &str = "bulbul:v3";
pub const STT_MODEL: &str = "saaras:v4";
/// Female bulbul:v3 voices.
pub const VOICES: [&str; 8] = ["ritu", "priya", "neha", "pooja", "simran", "kavya", "shreya", "ishita"];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Language {
    English,
    Hindi,
    Odia,
}

impl Language {
    pub const ALL: [Language; 3] = [Language::English, Language::Hindi, Language::Odia];

    pub fn code(self) -> &'static str {
        match self {
            Language::English => "en-IN",
            Language::Hindi => "hi-IN",
            Language::Odia => "od-IN",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Language::English => "English",
            Language::Hindi => "हिन्दी",
            Language::Odia => "ଓଡ଼ିଆ",
        }
    }

    pub fn instruction(self) -> &'static str {
        match self {
            Language::English => "Speak only in English.",
            Language::Hindi => "Speak only in Hindi, written in Devanagari script.",
            Language::Odia => "Speak only in Odia, written in Odia script.",
        }
    }
}

#[derive(Debug)]
pub struct ApiError {
    pub message: String,
    /// The key was rejected, so the app should ask for it again.
    pub auth: bool,
}

impl ApiError {
    fn new(message: impl Into<String>) -> Self {
        ApiError { message: message.into(), auth: false }
    }
}

#[derive(Clone)]
pub struct Sarvam {
    http: Client,
    key: String,
    base: String,
}

impl Sarvam {
    pub fn new(key: &str) -> Result<Self, ApiError> {
        let http = Client::builder()
            .timeout(Duration::from_secs(90))
            // Plain HTTP is only for the local mock server in the tests.
            .https_only(!cfg!(test))
            .build()
            .map_err(|e| ApiError::new(e.to_string()))?;
        Ok(Sarvam { http, key: key.trim().to_string(), base: BASE.to_string() })
    }

    #[cfg(test)]
    pub fn with_base(key: &str, base: String) -> Result<Self, ApiError> {
        Ok(Sarvam { base, ..Self::new(key)? })
    }

    fn send(&self, what: &str, request: RequestBuilder) -> Result<Value, ApiError> {
        let response = request
            .header("api-subscription-key", &self.key)
            .send()
            .map_err(|e| ApiError::new(format!("{what}: network error: {e}")))?;
        let status = response.status();
        let body = response.text().map_err(|e| ApiError::new(format!("{what}: {e}")))?;
        let value: Value = serde_json::from_str(&body).unwrap_or(Value::Null);
        if !status.is_success() {
            let detail = value["error"]["message"]
                .as_str()
                .or_else(|| value["message"].as_str())
                .map(str::to_string)
                .unwrap_or_else(|| body.chars().take(200).collect());
            return Err(ApiError {
                message: format!("{what} failed ({status}): {detail}"),
                auth: matches!(status.as_u16(), 401 | 403),
            });
        }
        Ok(value)
    }

    /// Returns the assistant message object (which may contain tool calls).
    pub fn chat(&self, messages: &[Value], tools: Option<&Value>) -> Result<Value, ApiError> {
        let mut body = json!({
            "model": CHAT_MODEL,
            "messages": messages,
            "temperature": 0.7,
            "max_tokens": 2048,
            "reasoning_effort": "low",
        });
        if let Some(tool) = tools {
            body["tools"] = json!([tool]);
            body["tool_choice"] = json!("auto");
        }
        let mut value = self.send("Chat", self.http.post(format!("{}/v2/chat/completions", self.base)).json(&body))?;
        let message = value["choices"][0]["message"].take();
        if message.is_object() { Ok(message) } else { Err(ApiError::new("Chat returned no message")) }
    }

    /// Returns WAV bytes.
    pub fn speak(&self, text: &str, language: Language, voice: &str) -> Result<Vec<u8>, ApiError> {
        let text: String = text.chars().take(2500).collect();
        let body = json!({
            "text": text,
            "language_code": language.code(),
            "speaker": voice,
            "model": TTS_MODEL,
            "speech_sample_rate": 24000,
        });
        let value = self.send("Text to speech", self.http.post(format!("{}/text-to-speech", self.base)).json(&body))?;
        let encoded = value["audios"][0].as_str().ok_or_else(|| ApiError::new("Text to speech returned no audio"))?;
        base64::engine::general_purpose::STANDARD
            .decode(encoded)
            .map_err(|e| ApiError::new(format!("Bad audio data: {e}")))
    }

    pub fn transcribe(&self, wav: Vec<u8>, language: Language) -> Result<String, ApiError> {
        let file = multipart::Part::bytes(wav)
            .file_name("speech.wav")
            .mime_str("audio/wav")
            .map_err(|e| ApiError::new(e.to_string()))?;
        let form = multipart::Form::new()
            .part("file", file)
            .text("model", STT_MODEL)
            .text("mode", "transcribe")
            .text("language_code", language.code());
        let value = self.send("Speech to text", self.http.post(format!("{}/speech-to-text", self.base)).multipart(form))?;
        Ok(value["transcript"].as_str().unwrap_or("").trim().to_string())
    }
}
