//! The free trial in installer builds: a key that comes with the app, and its hourly limit.
//!
//! The key is encrypted so that it cannot be read or searched for in the program. That hides it from
//! a casual look only: the app must be able to open it, so a determined person can too.

use crate::seal::chacha20;
use crate::store::{folder, replace_file};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

/// Messages allowed in any 60 minutes.
pub const PER_HOUR: usize = 100;
/// Pages of documents allowed in any 60 minutes.
pub const PAGES_PER_HOUR: usize = 20;
const HOUR: i64 = 3600;

// `SEALED`: the encrypted key and the two halves of what opens it, or None in ordinary builds.
include!(concat!(env!("OUT_DIR"), "/trial.rs"));

/// One count at a time, so that chatting and screen help cannot both take the last message.
static COUNTING: Mutex<()> = Mutex::new(());

pub fn available() -> bool {
    SEALED.is_some()
}

pub fn key() -> Option<String> {
    let (sealed, one, two) = std::hint::black_box(SEALED)?;
    let opener: [u8; 32] = std::array::from_fn(|i| one[i] ^ two[i]);
    let mut key = sealed.to_vec();
    chacha20(&opener, &[0; 12], 1, &mut key);
    String::from_utf8(key).ok()
}

fn file() -> Option<PathBuf> {
    Some(folder()?.join("trial.json"))
}

/// Whether the trial was chosen before, so that she connects by herself next time.
pub fn started() -> bool {
    available() && file().is_some_and(|f| f.exists())
}

pub fn start() {
    if let Some(file) = file().filter(|f| !f.exists()) {
        let _ = replace_file(&file, b"[]");
    }
}

fn recent(file: &Path, now: i64) -> Vec<i64> {
    let sent: Vec<i64> = std::fs::read(file).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
    // Times ahead of the clock still count, or turning it back would clear the limit.
    sent.into_iter().filter(|t| now - t < HOUR).collect()
}

fn count_in(file: &Path, now: i64) -> Result<(), String> {
    let mut sent = recent(file, now);
    if sent.len() >= PER_HOUR {
        let minutes = ((sent.iter().min().unwrap_or(&now) + HOUR - now).clamp(1, HOUR) + 59) / 60;
        return Err(format!(
            "The free trial allows {PER_HOUR} messages an hour. Try again in {minutes} min, or add your own Sarvam key in settings."
        ));
    }
    sent.push(now);
    let bytes = serde_json::to_vec(&sent).unwrap_or_default();
    // Without a record there would be no limit.
    replace_file(file, &bytes).map_err(|e| format!("The trial could not be counted: {e}"))
}

/// Counts one message the user typed, or says why it cannot be sent. Voice, her own replies and the
/// requests they need are not counted.
pub fn count() -> Result<(), String> {
    let _one_at_a_time = COUNTING.lock().unwrap_or_else(|e| e.into_inner());
    let file = file().ok_or("The trial could not be counted.")?;
    count_in(&file, chrono::Local::now().timestamp())
}

/// Counts the pages of a document, all or none. Pages have a record of their own.
pub fn count_pages(pages: usize) -> Result<(), String> {
    let _one_at_a_time = COUNTING.lock().unwrap_or_else(|e| e.into_inner());
    let file = folder().ok_or("The trial could not be counted.")?.join("trial-pages.json");
    count_pages_in(&file, chrono::Local::now().timestamp(), pages)
}

fn count_pages_in(file: &Path, now: i64, pages: usize) -> Result<(), String> {
    let mut read = recent(file, now);
    if read.len() + pages > PAGES_PER_HOUR {
        return Err(format!(
            "The free trial reads {PAGES_PER_HOUR} pages an hour, and {} are left. This document has {pages}. For more, add your own Sarvam key in settings.",
            PAGES_PER_HOUR.saturating_sub(read.len())
        ));
    }
    read.extend(std::iter::repeat_n(now, pages));
    replace_file(file, &serde_json::to_vec(&read).unwrap_or_default()).map_err(|e| format!("The trial could not be counted: {e}"))
}

/// Messages left at this moment.
pub fn left() -> usize {
    file().map_or(0, |f| PER_HOUR.saturating_sub(recent(&f, chrono::Local::now().timestamp()).len()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chacha20_matches_the_standard() {
        // RFC 8439, section 2.4.2.
        let key: [u8; 32] = std::array::from_fn(|i| i as u8);
        let mut data = *b"Ladies and Gentlemen of the class of '99: If I could offer you only one tip for the future, sunscreen would be it.";
        let plain = data;
        let nonce = [0, 0, 0, 0, 0, 0, 0, 0x4a, 0, 0, 0, 0];
        chacha20(&key, &nonce, 1, &mut data);
        assert_eq!(data[..8], [0x6e, 0x2e, 0x35, 0x9a, 0x25, 0x68, 0xf9, 0x80]);
        assert_eq!(data[data.len() - 4..], [0x5e, 0x42, 0x87, 0x4d]);
        chacha20(&key, &nonce, 1, &mut data);
        assert_eq!(data, plain);
    }

    #[test]
    fn a_hundred_messages_an_hour() {
        let file = std::env::temp_dir().join(format!("vrtalk-trial-{}.json", std::process::id()));
        let _ = std::fs::remove_file(&file);
        for i in 0..PER_HOUR as i64 {
            count_in(&file, 1000 + i).unwrap();
        }
        assert!(count_in(&file, 1200).unwrap_err().contains("57 min"));
        // Turning the clock back does not help; waiting does, one message at a time.
        assert!(count_in(&file, 10).is_err());
        assert!(count_in(&file, 1000 + HOUR).is_ok() && count_in(&file, 1000 + HOUR).is_err());
        std::fs::remove_file(&file).unwrap();
    }

    #[test]
    fn pages_have_their_own_limit() {
        let file = std::env::temp_dir().join(format!("vrtalk-pages-{}.json", std::process::id()));
        let _ = std::fs::remove_file(&file);
        count_pages_in(&file, 1000, 15).unwrap();
        // All or none.
        assert!(count_pages_in(&file, 1001, 6).unwrap_err().contains("5 are left"));
        count_pages_in(&file, 1001, 5).unwrap();
        assert!(count_pages_in(&file, 1002, 1).is_err());
        assert!(count_pages_in(&file, 1000 + HOUR, 15).is_ok());
        std::fs::remove_file(&file).unwrap();
    }

    #[test]
    fn only_installer_builds_have_the_trial_key() {
        match option_env!("VRTALK_TRIAL_KEY_FILE").filter(|p| !p.is_empty()) {
            // Compared without printing either.
            Some(path) => assert!(key().is_some_and(|k| k == std::fs::read_to_string(path).unwrap().trim())),
            None => assert!(!available() && key().is_none() && !started()),
        }
    }
}
