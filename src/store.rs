//! What she keeps between runs: the API key (encrypted), her memory, notes and alarms.

use chrono::{DateTime, Local, NaiveTime, TimeDelta, TimeZone};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};

const MAX_ITEMS: usize = 50;

#[derive(Serialize, Deserialize, Clone)]
pub struct Note {
    pub text: String,
    pub written: String,
}

#[derive(Serialize, Deserialize, Clone)]
pub struct Alarm {
    /// Seconds since 1970.
    pub at: i64,
    pub label: String,
}

impl Alarm {
    pub fn when(&self) -> String {
        Local.timestamp_opt(self.at, 0).single().map_or_else(String::new, |t| t.format("%a %H:%M").to_string())
    }
}

#[derive(Serialize, Deserialize, Default, Clone)]
#[serde(default)]
pub struct Data {
    /// What the user wants to be called; empty until they say.
    pub user_name: String,
    /// She has asked for the name once, and does not keep asking.
    pub name_asked: bool,
    /// Older conversation, compacted.
    pub summary: String,
    /// Things she was told to remember about the user.
    pub facts: Vec<String>,
    pub notes: Vec<Note>,
    pub alarms: Vec<Alarm>,
    /// The code of the language chosen for talking; empty until one is.
    pub language: String,
    /// The trial was chosen even though a key may be saved.
    pub use_trial: bool,
    /// The latest turns, so a restart does not lose the thread.
    pub recent: Vec<Value>,
}

/// Where Android lets the app keep its files.
static FOLDER: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();

#[allow(dead_code, reason = "for the Android app")]
pub fn keep_in(folder: PathBuf) {
    let _ = FOLDER.set(folder);
}

/// `%APPDATA%\vrtalk`, unless `VRTALK_DATA` says otherwise.
pub fn folder() -> Option<PathBuf> {
    if let Some(folder) = FOLDER.get() {
        return Some(folder.clone());
    }
    std::env::var_os("VRTALK_DATA")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("APPDATA").map(|a| Path::new(&a).join("vrtalk")))
}

#[derive(Default)]
pub struct Store {
    pub data: Data,
    /// None keeps everything in memory (tests).
    file: Option<PathBuf>,
}

pub fn replace_file(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    // Written aside first, so a crash cannot leave half a file.
    let partial = path.with_extension("partial");
    std::fs::write(&partial, bytes)?;
    std::fs::rename(partial, path)
}

/// A name as typed or heard, fit to be used in a sentence.
pub fn clean_name(name: &str) -> String {
    let name: String = name.chars().filter(|c| c.is_alphanumeric() || c.is_whitespace() || !c.is_ascii() || ".'-".contains(*c)).collect();
    name.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(40).collect::<String>().trim().to_string()
}

impl Store {
    pub fn open(file: PathBuf) -> Self {
        let data = match std::fs::read(&file) {
            Ok(bytes) => serde_json::from_slice(&bytes).unwrap_or_else(|_| {
                // Keep a damaged file for the user rather than writing over it.
                let _ = std::fs::rename(&file, file.with_extension("damaged"));
                Data::default()
            }),
            Err(_) => Data::default(),
        };
        Store { data, file: Some(file) }
    }

    pub fn save(&self) {
        if let Some(file) = &self.file {
            let bytes = serde_json::to_vec_pretty(&self.data).unwrap_or_default();
            if let Err(e) = replace_file(file, &bytes) {
                eprintln!("could not save memory: {e}");
            }
        }
    }

    /// Drops the conversation and what she learned from it; notes and alarms stay.
    pub fn forget_conversations(&mut self) {
        self.data.summary.clear();
        self.data.facts.clear();
        self.data.recent.clear();
        self.save();
    }

    /// Removes and returns the alarms that are due.
    pub fn take_due(&mut self, now: i64) -> Vec<Alarm> {
        let (due, later): (Vec<_>, Vec<_>) = std::mem::take(&mut self.data.alarms).into_iter().partition(|a| a.at <= now);
        self.data.alarms = later;
        if !due.is_empty() {
            self.save();
        }
        due
    }

    pub fn set_name(&mut self, name: &str) {
        self.data.user_name = clean_name(name);
        self.save();
    }

    /// Whether anything at all is known from before.
    pub fn remembers(&self) -> bool {
        let d = &self.data;
        // What the app told her, in brackets, and her own greetings are no memory of the user.
        let talked = d.recent.iter().any(|m| m["role"] == "user" && m["content"].as_str().is_some_and(|c| !c.starts_with('(')));
        !d.facts.is_empty() || !d.summary.is_empty() || talked
    }

    /// What the chat model is told about notes, alarms and memory.
    pub fn briefing(&self, now: DateTime<Local>) -> String {
        let numbered = |items: Vec<String>| {
            if items.is_empty() {
                return "none".to_string();
            }
            items.iter().enumerate().map(|(i, t)| format!("{}. {t}", i + 1)).collect::<Vec<_>>().join(" | ")
        };
        let d = &self.data;
        format!(
            "It is now {}.\nThis is everything you know about the user; whatever is not here or in the messages below, \
             you do not know.\nTheir name: {}\nRemembered facts: {}\nNotes: {}\nAlarms: {}\nEarlier conversation: {}",
            now.format("%A %e %B %Y, %H:%M"),
            if d.user_name.is_empty() { "not known (never guess one)" } else { &d.user_name },
            numbered(d.facts.clone()),
            numbered(d.notes.iter().map(|n| format!("{} ({})", n.text, n.written)).collect()),
            numbered(d.alarms.iter().map(|a| format!("{} at {}", a.label, a.when())).collect()),
            if d.summary.is_empty() { "nothing yet" } else { &d.summary },
        )
    }

    /// Runs one of the functions from [`tools`]; None if the name is not one of them.
    pub fn run(&mut self, name: &str, arguments: &str, now: DateTime<Local>) -> Option<String> {
        let args: Value = serde_json::from_str(arguments).unwrap_or(Value::Null);
        let text = |key: &str| args[key].as_str().map(str::trim).filter(|s| !s.is_empty()).map(|s| s.chars().take(500).collect::<String>());
        let number = |len: usize| {
            let n = args["number"].as_u64().or_else(|| args["number"].as_str()?.parse().ok())? as usize;
            (1..=len).contains(&n).then(|| n - 1)
        };
        let full = "Error: that list is full; delete something first.";
        let missing = "Error: there is no item with that number.";
        let reply = match name {
            "save_note" => match text("text") {
                None => "Error: the note is empty.".into(),
                Some(_) if self.data.notes.len() >= MAX_ITEMS => full.into(),
                Some(t) => {
                    self.data.notes.push(Note { text: t, written: now.format("%e %b %H:%M").to_string().trim().into() });
                    "Note saved.".into()
                }
            },
            "delete_note" => match number(self.data.notes.len()) {
                Some(i) => format!("Deleted the note: {}", self.data.notes.remove(i).text),
                None => missing.into(),
            },
            "set_alarm" => {
                let minutes = args["in_minutes"].as_f64().or_else(|| args["in_minutes"].as_str()?.parse().ok());
                let at = match (minutes, text("time")) {
                    (Some(m), _) if (0.1..=525_600.0).contains(&m) => Some(now + TimeDelta::seconds((m * 60.0) as i64)),
                    (None, Some(t)) => NaiveTime::parse_from_str(&t, "%H:%M").ok().and_then(|t| {
                        let today = now.date_naive().and_time(t);
                        let next = if today > now.naive_local() { today } else { today + TimeDelta::days(1) };
                        Local.from_local_datetime(&next).earliest()
                    }),
                    _ => None,
                };
                match at {
                    None => "Error: give time as 24-hour HH:MM, or in_minutes.".into(),
                    Some(_) if self.data.alarms.len() >= MAX_ITEMS => full.into(),
                    Some(at) => {
                        let label = text("label").unwrap_or_else(|| "Alarm".into());
                        self.data.alarms.push(Alarm { at: at.timestamp(), label });
                        self.data.alarms.sort_by_key(|a| a.at);
                        let note = if crate::ON_COMPUTER { " It rings only while this app is open." } else { "" };
                        format!("Alarm set for {}.{note}", at.format("%A %H:%M"))
                    }
                }
            }
            "cancel_alarm" => match number(self.data.alarms.len()) {
                Some(i) => format!("Cancelled the alarm: {}", self.data.alarms.remove(i).label),
                None => missing.into(),
            },
            "set_name" => match text("name").map(|n| clean_name(&n)).filter(|n| !n.is_empty()) {
                None => "Error: that is not a name.".into(),
                Some(n) => {
                    self.data.user_name = n;
                    format!("You will call them {}.", self.data.user_name)
                }
            },
            "remember" => match text("fact") {
                None => "Error: nothing to remember.".into(),
                Some(f) => {
                    if !self.data.facts.contains(&f) {
                        self.data.facts.push(f);
                    }
                    // Compaction normally keeps this short; this is the hard limit.
                    let extra = self.data.facts.len().saturating_sub(MAX_ITEMS);
                    self.data.facts.drain(..extra);
                    "Remembered.".into()
                }
            },
            "forget" => match number(self.data.facts.len()) {
                Some(i) => format!("Forgotten: {}", self.data.facts.remove(i)),
                None => missing.into(),
            },
            _ => return None,
        };
        self.save();
        Some(reply)
    }
}

/// The functions the chat model can call for notes, alarms and memory.
pub fn tools() -> Vec<Value> {
    let f = |name: &str, description: &str, properties: Value, required: &[&str]| {
        json!({"type": "function", "function": {
            "name": name,
            "description": description,
            "parameters": {"type": "object", "properties": properties, "required": required},
        }})
    };
    let number = json!({"number": {"type": "integer", "description": "Its number in the list"}});
    vec![
        f("save_note", "Write down a note for the user.", json!({"text": {"type": "string"}}), &["text"]),
        f("delete_note", "Delete a note the user no longer wants.", number.clone(), &["number"]),
        f(
            "set_alarm",
            "Set an alarm or reminder. Give either time or in_minutes.",
            json!({"label": {"type": "string"}, "time": {"type": "string", "description": "24-hour HH:MM"}, "in_minutes": {"type": "number"}}),
            &["label"],
        ),
        f("cancel_alarm", "Cancel an alarm.", number.clone(), &["number"]),
        f(
            "remember",
            "Keep a lasting fact that the user has just told you: likes, plans, people. Only what they really said, never a \
             guess. Never passwords or other secrets.",
            json!({"fact": {"type": "string"}}),
            &["fact"],
        ),
        f(
            "set_name",
            "Save what the user wants to be called, when they tell you their name or correct it.",
            json!({"name": {"type": "string"}}),
            &["name"],
        ),
        f("forget", "Remove a remembered fact.", number, &["number"]),
    ]
}

/// The API key, encrypted by Windows so that only this user account can read it.
#[cfg(windows)]
pub mod key {
    use super::{folder, replace_file};
    use windows_sys::Win32::Foundation::LocalFree;
    use windows_sys::Win32::Security::Cryptography::{CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN, CryptProtectData, CryptUnprotectData};

    fn crypt(input: &[u8], protect: bool) -> Option<Vec<u8>> {
        let source = CRYPT_INTEGER_BLOB { cbData: input.len().try_into().ok()?, pbData: input.as_ptr() as *mut u8 };
        let mut out = CRYPT_INTEGER_BLOB { cbData: 0, pbData: std::ptr::null_mut() };
        // SAFETY: `source` points at `input` for the whole call and is only read; `out` is
        // filled by Windows, copied, and then released with LocalFree as documented.
        unsafe {
            let ok = if protect {
                CryptProtectData(&source, std::ptr::null(), std::ptr::null(), std::ptr::null(), std::ptr::null(), CRYPTPROTECT_UI_FORBIDDEN, &mut out)
            } else {
                CryptUnprotectData(&source, std::ptr::null_mut(), std::ptr::null(), std::ptr::null(), std::ptr::null(), CRYPTPROTECT_UI_FORBIDDEN, &mut out)
            };
            if ok == 0 {
                return None;
            }
            let bytes = std::slice::from_raw_parts(out.pbData, out.cbData as usize).to_vec();
            LocalFree(out.pbData.cast());
            Some(bytes)
        }
    }

    pub fn save(key: &str) -> bool {
        let (Some(folder), Some(sealed)) = (folder(), crypt(key.trim().as_bytes(), true)) else { return false };
        replace_file(&folder.join("key.bin"), &sealed).is_ok()
    }

    pub fn load() -> Option<String> {
        let sealed = std::fs::read(folder()?.join("key.bin")).ok()?;
        String::from_utf8(crypt(&sealed, false)?).ok()
    }

    pub fn delete() {
        if let Some(folder) = folder() {
            let _ = std::fs::remove_file(folder.join("key.bin"));
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn sealed_keys_open_again_and_are_not_readable() {
            let sealed = crypt(b"sk-test-123", true).unwrap();
            assert!(!sealed.windows(7).any(|w| w == b"sk-test"));
            assert_eq!(crypt(&sealed, false).unwrap(), b"sk-test-123");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn notes_alarms_and_facts_survive_a_restart() {
        let file = std::env::temp_dir().join(format!("vrtalk-test-{}.json", std::process::id()));
        let _ = std::fs::remove_file(&file);
        let now = Local::now();
        let mut store = Store::open(file.clone());
        store.run("save_note", r#"{"text":"buy milk"}"#, now).unwrap();
        store.run("remember", r#"{"fact":"likes tea"}"#, now).unwrap();
        store.run("set_alarm", r#"{"label":"tea","in_minutes":5}"#, now).unwrap();
        // A clock time already past today means tomorrow.
        let earlier = (now - TimeDelta::minutes(2)).format("%H:%M").to_string();
        store.run("set_alarm", &format!(r#"{{"label":"wake","time":"{earlier}"}}"#), now).unwrap();
        assert!(store.run("set_alarm", r#"{"label":"x","time":"25:99"}"#, now).unwrap().starts_with("Error"));
        assert!(store.run("delete_note", r#"{"number":7}"#, now).unwrap().starts_with("Error"));
        assert!(store.run("get_weather", "{}", now).is_none());

        let mut again = Store::open(file.clone());
        assert_eq!((again.data.notes.len(), again.data.facts.len(), again.data.alarms.len()), (1, 1, 2));
        assert!(again.data.alarms[1].at > now.timestamp() + 23 * 3600);
        assert!(again.briefing(now).contains("buy milk"));
        assert!(again.take_due(now.timestamp()).is_empty());
        assert_eq!(again.take_due(now.timestamp() + 301)[0].label, "tea");
        assert_eq!(again.data.alarms.len(), 1);
        std::fs::remove_file(file).unwrap();
    }
}
