//! Blocking client for the three Sarvam endpoints the app uses.

use base64::Engine;
use reqwest::blocking::{Client, RequestBuilder, multipart};
use serde_json::{Value, json};
use std::time::Duration;

const BASE: &str = "https://api.sarvam.ai";
pub const CHAT_MODEL: &str = "sarvam-105b";
/// Reads screenshots; the cheapest DeepSeek on Sarvam that takes images.
pub const VISION_MODEL: &str = "deepseekv4.1-flash-1214";
/// The voice is always Ritu. She has personas for only some languages, but her English one speaks all
/// of these (each was tried out).
fn voice(language: Language) -> (&'static str, &'static str) {
    match language {
        Language::Hindi => ("bulbul:v4-flash", "ritu_hi_conversation"),
        _ => ("bulbul:v4-flash", "ritu_en_edtech"),
    }
}
pub const STT_MODEL: &str = "saaras:v4";

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Language {
    English,
    Hindi,
    Bengali,
    Gujarati,
    Kannada,
    Malayalam,
    Marathi,
    Odia,
    Punjabi,
    Tamil,
    Telugu,
}

impl Language {
    /// All that her voice can speak.
    pub const ALL: [Language; 11] = [
        Language::English,
        Language::Hindi,
        Language::Bengali,
        Language::Gujarati,
        Language::Kannada,
        Language::Malayalam,
        Language::Marathi,
        Language::Odia,
        Language::Punjabi,
        Language::Tamil,
        Language::Telugu,
    ];

    pub fn code(self) -> &'static str {
        match self {
            Language::English => "en-IN",
            Language::Hindi => "hi-IN",
            Language::Bengali => "bn-IN",
            Language::Gujarati => "gu-IN",
            Language::Kannada => "kn-IN",
            Language::Malayalam => "ml-IN",
            Language::Marathi => "mr-IN",
            Language::Odia => "od-IN",
            Language::Punjabi => "pa-IN",
            Language::Tamil => "ta-IN",
            Language::Telugu => "te-IN",
        }
    }

    pub fn from_code(code: &str) -> Option<Language> {
        Self::ALL.into_iter().find(|l| l.code() == code)
    }

    /// Its own name.
    pub fn label(self) -> &'static str {
        match self {
            Language::English => "English",
            Language::Hindi => "हिन्दी",
            Language::Bengali => "বাংলা",
            Language::Gujarati => "ગુજરાતી",
            Language::Kannada => "ಕನ್ನಡ",
            Language::Malayalam => "മലയാളം",
            Language::Marathi => "मराठी",
            Language::Odia => "ଓଡ଼ିଆ",
            Language::Punjabi => "ਪੰਜਾਬੀ",
            Language::Tamil => "தமிழ்",
            Language::Telugu => "తెలుగు",
        }
    }

    pub fn instruction(self) -> &'static str {
        match self {
            Language::English => "Speak only in English.",
            Language::Hindi => "Speak only in Hindi, written in Devanagari script. Use feminine forms for yourself, and forms that do not assume the user\'s gender.",
            Language::Bengali => "Speak only in Bengali, written in Bengali script. Use feminine forms for yourself, and forms that do not assume the user\'s gender.",
            Language::Gujarati => "Speak only in Gujarati, written in Gujarati script. Use feminine forms for yourself, and forms that do not assume the user\'s gender.",
            Language::Kannada => "Speak only in Kannada, written in Kannada script. Use feminine forms for yourself, and forms that do not assume the user\'s gender.",
            Language::Malayalam => "Speak only in Malayalam, written in Malayalam script. Use feminine forms for yourself, and forms that do not assume the user\'s gender.",
            Language::Marathi => "Speak only in Marathi, written in Devanagari script. Use feminine forms for yourself, and forms that do not assume the user\'s gender.",
            Language::Odia => "Speak only in Odia, written in Odia script. Use feminine forms for yourself, and forms that do not assume the user\'s gender.",
            Language::Punjabi => "Speak only in Punjabi, written in Gurmukhi script. Use feminine forms for yourself, and forms that do not assume the user\'s gender.",
            Language::Tamil => "Speak only in Tamil, written in Tamil script. Use feminine forms for yourself, and forms that do not assume the user\'s gender.",
            Language::Telugu => "Speak only in Telugu, written in Telugu script. Use feminine forms for yourself, and forms that do not assume the user\'s gender.",
        }
    }

    /// A greeting, for choosing the language.
    pub fn hello(self) -> &'static str {
        match self {
            Language::English => "Hello! Nice to meet you.",
            Language::Hindi => "नमस्ते! आपसे मिलकर अच्छा लगा।",
            Language::Bengali => "নমস্কার! আপনার সাথে দেখা হয়ে ভালো লাগল।",
            Language::Gujarati => "નમસ્તે! તમને મળીને આનંદ થયો.",
            Language::Kannada => "ನಮಸ್ಕಾರ! ನಿಮ್ಮನ್ನು ಭೇಟಿಯಾಗಿ ಸಂತೋಷವಾಯಿತು.",
            Language::Malayalam => "നമസ്കാരം! കണ്ടതിൽ സന്തോഷം.",
            Language::Marathi => "नमस्कार! तुम्हाला भेटून आनंद झाला.",
            Language::Odia => "ନମସ୍କାର! ଆପଣଙ୍କୁ ଭେଟି ଭଲ ଲାଗିଲା।",
            Language::Punjabi => "ਸਤ ਸ੍ਰੀ ਅਕਾਲ! ਤੁਹਾਨੂੰ ਮਿਲ ਕੇ ਖੁਸ਼ੀ ਹੋਈ।",
            Language::Tamil => "வணக்கம்! உங்களைச் சந்தித்ததில் மகிழ்ச்சி.",
            Language::Telugu => "నమస్కారం! మిమ్మల్ని కలవడం సంతోషంగా ఉంది.",
        }
    }
}

/// How a line is delivered.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Style {
    /// 1.0 is normal speed.
    pub pace: f32,
    /// Higher is more lively and varied.
    pub temperature: f32,
    /// 0.0 is her natural pitch.
    pub pitch: f32,
}

impl Style {
    /// Chosen from her emotion; weather reports get a clear presenter's delivery.
    pub fn of(mood: &str, report: bool) -> Style {
        let (pace, temperature) = match mood {
            _ if report => (0.95, 0.4),
            "excited" | "laughing" => (1.12, 0.9),
            "happy" | "wave" | "proud" | "wink" => (1.05, 0.75),
            "surprised" | "scared" => (1.1, 0.8),
            "sad" | "crying" => (0.86, 0.5),
            "sleepy" => (0.8, 0.4),
            "whisper" => (0.86, 0.35),
            "shy" | "love" | "embarrassed" | "pleading" => (0.92, 0.65),
            "angry" | "pout" | "determined" => (1.02, 0.7),
            "thinking" | "confused" | "relaxed" => (0.92, 0.5),
            _ => (1.0, 0.6),
        };
        let pitch = match mood {
            _ if report => 0.0,
            "excited" | "laughing" | "surprised" | "scared" => 0.08,
            "happy" | "wave" | "wink" | "curious" => 0.04,
            "sad" | "crying" | "sleepy" | "whisper" => -0.08,
            _ => 0.0,
        };
        Style { pace, temperature, pitch }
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
    /// Using the key that came with the app, with which typed messages are limited.
    pub trial: bool,
}

impl Sarvam {
    pub fn new(key: &str) -> Result<Self, ApiError> {
        let http = crate::net::client()
            .timeout(Duration::from_secs(90))
            // Plain HTTP is only for the local mock server in the tests.
            .https_only(!cfg!(test))
            .build()
            .map_err(|e| ApiError::new(e.to_string()))?;
        Ok(Sarvam { http, key: key.trim().to_string(), base: BASE.to_string(), trial: false })
    }

    /// With the key that comes with installer builds.
    pub fn trial() -> Result<Self, ApiError> {
        let key = crate::trial::key().ok_or_else(|| ApiError::new("This build has no free trial."))?;
        Ok(Sarvam { trial: true, ..Self::new(&key)? })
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
    pub fn chat(&self, messages: &[Value], tools: &[Value]) -> Result<Value, ApiError> {
        self.chat_with(messages, tools, true)
    }

    /// Thinking counts against the reply's length limit and can use all of it, leaving no
    /// answer; `think: false` turns it off.
    pub fn chat_with(&self, messages: &[Value], tools: &[Value], think: bool) -> Result<Value, ApiError> {
        let mut body = json!({
            "model": CHAT_MODEL,
            "messages": messages,
            "temperature": 0.7,
            // The most the starter plan allows.
            "max_tokens": 4096,
            "reasoning_effort": if think { json!("low") } else { Value::Null },
        });
        if !tools.is_empty() {
            body["tools"] = json!(tools);
            body["tool_choice"] = json!("auto");
        }
        let mut value = self.send("Chat", self.http.post(format!("{}/v2/chat/completions", self.base)).json(&body))?;
        let message = value["choices"][0]["message"].take();
        if message.is_object() { Ok(message) } else { Err(ApiError::new("Chat returned no message")) }
    }

    /// One step of using the screen: the model must answer with a tool call. It thinks hard
    /// first; if that used up the whole reply, it is asked again with less thought.
    pub fn act(&self, messages: &[Value], tools: &[Value]) -> Result<Value, ApiError> {
        let message = self.act_with(messages, tools, "high")?;
        let empty = message["tool_calls"].as_array().is_none_or(Vec::is_empty)
            && message["content"].as_str().is_none_or(|c| c.trim().is_empty());
        if empty { self.act_with(messages, tools, "low") } else { Ok(message) }
    }

    fn act_with(&self, messages: &[Value], tools: &[Value], effort: &str) -> Result<Value, ApiError> {
        let body = json!({
            "model": VISION_MODEL,
            "messages": messages,
            "temperature": 0.2,
            "max_tokens": 8192,
            "reasoning_effort": effort,
            "tools": tools,
            "tool_choice": "required",
        });
        let mut value = self.send("Screen help", self.http.post(format!("{}/v2/chat/completions", self.base)).json(&body))?;
        let message = value["choices"][0]["message"].take();
        if message.is_object() { Ok(message) } else { Err(ApiError::new("Screen help returned no message")) }
    }

    /// Returns WAV bytes.
    pub fn speak(&self, text: &str, language: Language, style: Style) -> Result<Vec<u8>, ApiError> {
        let text: String = text.chars().take(2500).collect();
        match self.speak_as(&text, language, style, voice(language)) {
            // Should that pairing ever be refused, her older voice keeps her from falling silent.
            Err(e) if !matches!(language, Language::English | Language::Hindi) && !e.auth => self.speak_as(&text, language, style, ("bulbul:v3", "ritu")),
            result => result,
        }
    }

    fn speak_as(&self, text: &str, language: Language, style: Style, (model, speaker): (&str, &str)) -> Result<Vec<u8>, ApiError> {
        let mut body = json!({
            "text": text,
            "language_code": language.code(),
            "speaker": speaker,
            "model": model,
            "speech_sample_rate": 24000,
            "pace": style.pace,
            "temperature": style.temperature,
        });
        if model == "bulbul:v4-flash" {
            body["pitch"] = json!(style.pitch);
        }
        let value = self.send("Text to speech", self.http.post(format!("{}/text-to-speech", self.base)).json(&body))?;
        let encoded = value["audios"][0].as_str().ok_or_else(|| ApiError::new("Text to speech returned no audio"))?;
        base64::engine::general_purpose::STANDARD
            .decode(encoded)
            .map_err(|e| ApiError::new(format!("Bad audio data: {e}")))
    }

    /// The language is detected from the audio, so speaking one language while another
    /// is selected is still understood.
    pub fn transcribe(&self, wav: Vec<u8>) -> Result<String, ApiError> {
        let file = multipart::Part::bytes(wav)
            .file_name("speech.wav")
            .mime_str("audio/wav")
            .map_err(|e| ApiError::new(e.to_string()))?;
        let form = multipart::Form::new()
            .part("file", file)
            .text("model", STT_MODEL)
            .text("mode", "transcribe")
            .text("language_code", "unknown");
        let value = self.send("Speech to text", self.http.post(format!("{}/speech-to-text", self.base)).multipart(form))?;
        Ok(value["transcript"].as_str().unwrap_or("").trim().to_string())
    }
}
