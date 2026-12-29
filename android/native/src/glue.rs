//! The functions Java calls (see Native.java). A failure in here must never unwind into Java.

use crate::takeover::{Action, Element, Screen, Shot};
use crate::{App, Stage};
use serde_json::{Value, json};
use eframe::glow;
use jni::JNIEnv;
use jni::objects::{JClass, JShortArray, JString};
use jni::sys::{jboolean, jbyteArray, jfloat, jint, jshortArray, jstring};
use std::cell::RefCell;
use std::ffi::{CStr, CString, c_char, c_int, c_void};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::{Arc, Mutex, MutexGuard};

#[link(name = "EGL")]
unsafe extern "C" {
    fn eglGetProcAddress(name: *const c_char) -> *const c_void;
}
#[link(name = "log")]
unsafe extern "C" {
    fn __android_log_write(priority: c_int, tag: *const c_char, text: *const c_char) -> c_int;
}

unsafe extern "C" {
    fn pipe(ends: *mut c_int) -> c_int;
    fn dup2(from: c_int, to: c_int) -> c_int;
}

/// What the shared code prints with eprintln! goes to Android's log.
fn log_errors() {
    use std::io::{BufRead, BufReader};
    use std::os::fd::FromRawFd;
    let mut ends = [0; 2];
    // SAFETY: `ends` has room for the two ends; the reading one is owned by the file made from it.
    let reader = unsafe {
        if pipe(ends.as_mut_ptr()) != 0 || dup2(ends[1], 2) < 0 {
            return;
        }
        std::fs::File::from_raw_fd(ends[0])
    };
    std::thread::spawn(move || BufReader::new(reader).lines().map_while(Result::ok).for_each(|l| log(&l)));
}

static APP: Mutex<Option<App>> = Mutex::new(None);

thread_local! {
    static STAGE: RefCell<Option<Stage>> = const { RefCell::new(None) };
}

fn log(text: &str) {
    let text = CString::new(text.replace('\0', " ")).unwrap_or_default();
    unsafe { __android_log_write(6, c"Ume".as_ptr(), text.as_ptr()) };
}

fn app() -> MutexGuard<'static, Option<App>> {
    APP.lock().unwrap_or_else(|e| e.into_inner())
}

fn safely<T>(otherwise: T, work: impl FnOnce() -> T) -> T {
    catch_unwind(AssertUnwindSafe(work)).unwrap_or(otherwise)
}

fn text(env: &mut JNIEnv, s: &JString) -> String {
    env.get_string(s).map(Into::into).unwrap_or_default()
}

fn answer(env: &JNIEnv, s: &str) -> jstring {
    env.new_string(s).map_or(std::ptr::null_mut(), |s| s.into_raw())
}

/// Returns what the setup and settings show, as JSON.
#[unsafe(no_mangle)]
pub extern "system" fn Java_app_vrtalk_Native_start(mut env: JNIEnv, _: JClass, folder: JString) -> jstring {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        std::panic::set_hook(Box::new(|info| log(&info.to_string())));
        log_errors();
    });
    let folder = text(&mut env, &folder);
    let about = safely(String::new(), || app().get_or_insert_with(|| App::new(folder.into())).about().to_string());
    answer(&env, &about)
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_app_vrtalk_Native_configure(mut env: JNIEnv, _: JClass, name: JString, language: JString) {
    let (name, language) = (text(&mut env, &name), text(&mut env, &language));
    safely((), || app().iter_mut().for_each(|a| a.configure(&name, &language)));
}

/// The same, later on.
#[unsafe(no_mangle)]
pub extern "system" fn Java_app_vrtalk_Native_about(env: JNIEnv, _: JClass) -> jstring {
    let about = safely("{}".to_string(), || app().as_ref().map_or("{}".into(), |a| a.about().to_string()));
    answer(&env, &about)
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_app_vrtalk_Native_choose(mut env: JNIEnv, _: JClass, what: JString, value: JString) {
    let (what, value) = (text(&mut env, &what), text(&mut env, &value));
    safely((), || app().iter_mut().for_each(|a| a.choose(&what, &value)));
}

/// A touch during a chess game, as shares of the screen. Only on the drawing thread.
#[unsafe(no_mangle)]
pub extern "system" fn Java_app_vrtalk_Native_touch(_: JNIEnv, _: JClass, x: jfloat, y: jfloat, stroked: jboolean) {
    safely((), || {
        let mut app = app();
        let Some(a) = app.as_mut() else { return };
        let square = a.game().and_then(|g| STAGE.with_borrow(|s| s.as_ref()?.pick(g, x, y)));
        let part = if square.is_none() && a.free_to_touch() { STAGE.with_borrow(|s| s.as_ref()?.touched(x, y)) } else { None };
        match part {
            Some(part) => a.touched(part, stroked != 0),
            None if stroked == 0 => a.touch(square),
            None => {}
        }
    });
}

/// Two fingers on the picture, as shares of the screen; see [`App::pinch`].
#[unsafe(no_mangle)]
pub extern "system" fn Java_app_vrtalk_Native_pinch(
    _: JNIEnv, _: JClass, factor: jfloat, x: jfloat, y: jfloat, dx: jfloat, dy: jfloat, aspect: jfloat,
) {
    safely((), || app().iter_mut().for_each(|a| a.pinch(factor, [x, y], [dx, dy], aspect)));
}

/// 0 while nobody speaks, 1 while somebody does, 2 after a sentence.
#[unsafe(no_mangle)]
pub extern "system" fn Java_app_vrtalk_Native_utterance(env: JNIEnv, _: JClass, sound: JShortArray) -> jint {
    let mut samples = vec![0i16; env.get_array_length(&sound).unwrap_or(0).max(0) as usize];
    if env.get_short_array_region(&sound, 0, &mut samples).is_err() {
        return 0;
    }
    safely(0, || {
        let samples: Vec<f32> = samples.iter().map(|&s| s as f32 / 32768.0).collect();
        crate::listen::utterance(&samples, crate::app::MIC_RATE) as jint
    })
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_app_vrtalk_Native_screenHear(env: JNIEnv, _: JClass, sound: JShortArray) {
    let mut samples = vec![0i16; env.get_array_length(&sound).unwrap_or(0).max(0) as usize];
    if env.get_short_array_region(&sound, 0, &mut samples).is_ok() {
        safely((), || app().iter_mut().for_each(|a| a.hear_live(&samples)));
    }
}

/// The phone's screen, as the Accessibility service in Java sees and touches it.
struct Phone {
    vm: jni::JavaVM,
    service: jni::objects::GlobalRef,
}

impl Phone {
    /// Calls one of the service's static methods that take and return a text.
    fn ask(&self, method: &str, text: &str) -> Result<String, String> {
        let failed = |e: jni::errors::Error| format!("the phone did not answer: {e}");
        let mut env = self.vm.attach_current_thread().map_err(failed)?;
        let class: &JClass = self.service.as_obj().into();
        let result = env.with_local_frame(8, |env| -> jni::errors::Result<String> {
            let text = env.new_string(text)?;
            let answer = env.call_static_method(class, method, "(Ljava/lang/String;)Ljava/lang/String;", &[(&text).into()])?.l()?;
            Ok(env.get_string(&JString::from(answer))?.into())
        });
        if env.exception_check().unwrap_or(false) {
            let _ = env.exception_describe();
            let _ = env.exception_clear();
        }
        result.map_err(failed)
    }
}

impl Screen for Phone {
    fn capture(&self) -> Result<Shot, String> {
        use base64::Engine;
        let seen: Value = serde_json::from_str(&self.ask("look", "")?).map_err(|e| e.to_string())?;
        if let Some(problem) = seen["error"].as_str() {
            return Err(problem.to_string());
        }
        let number = |v: &Value| v.as_u64().unwrap_or(0).min(1000) as u32;
        let elements = seen["elements"].as_array().into_iter().flatten().map(|e| Element {
            kind: match e["kind"].as_str() {
                Some("text box") => "text box",
                Some("password box") => "password box",
                Some("switch") => "switch",
                _ => "button",
            },
            name: e["name"].as_str().unwrap_or("").to_string(),
            x: number(&e["x"]),
            y: number(&e["y"]),
        });
        Ok(Shot {
            jpeg: base64::engine::general_purpose::STANDARD.decode(seen["picture"].as_str().unwrap_or("")).map_err(|e| e.to_string())?,
            width: seen["width"].as_u64().unwrap_or(0) as u32,
            height: seen["height"].as_u64().unwrap_or(0) as u32,
            window: {
                let guarded = if seen["guarded"].as_bool().unwrap_or(true) { crate::takeover::GUARDED } else { "" };
                format!("{}{guarded}", seen["window"].as_str().unwrap_or(""))
            },
            elements: elements.collect(),
        })
    }

    fn point_at(&self, action: &Action) {
        if let Action::Click { x, y, .. } | Action::Scroll { x, y, .. } | Action::Drag { x, y, .. } = action {
            let _ = self.ask("point", &json!({"x": x, "y": y}).to_string());
        }
    }

    fn perform(&self, action: &Action) -> Result<(), String> {
        let step = match action {
            Action::Wait(seconds) => {
                std::thread::sleep(std::time::Duration::from_secs_f32(*seconds));
                return Ok(());
            }
            Action::Click { x, y, right, double } => json!({"do": "tap", "x": x, "y": y, "hold": right, "double": double}),
            Action::Drag { x, y, to_x, to_y } => json!({"do": "swipe", "x": x, "y": y, "to_x": to_x, "to_y": to_y}),
            Action::Scroll { x, y, down, notches } => json!({"do": "scroll", "x": x, "y": y, "down": down, "notches": notches}),
            Action::Type(text) => json!({"do": "type", "text": text}),
            Action::Keys(keys) => json!({"do": "key", "key": keys.first()}),
            Action::Open(url) => json!({"do": "url", "url": url}),
            Action::App(name) => json!({"do": "app", "name": name}),
            Action::Command(_) => return Err("there are no commands on a phone".into()),
        };
        let problem = self.ask("perform", &step.to_string())?;
        if problem.is_empty() { Ok(()) } else { Err(problem) }
    }

    fn command(&self, _: &str, _: &std::sync::atomic::AtomicBool) -> Result<String, String> {
        Err("there are no commands on a phone".into())
    }
}

/// She begins on the screen; `service` is the class whose methods see and touch it.
#[unsafe(no_mangle)]
pub extern "system" fn Java_app_vrtalk_Native_screenStart(env: JNIEnv, _: JClass, service: JClass) -> jboolean {
    let (Ok(vm), Ok(service)) = (env.get_java_vm(), env.new_global_ref(&service)) else { return 0 };
    safely(false, || app().as_mut().is_some_and(|a| a.take_screen(Phone { vm, service }))) as jboolean
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_app_vrtalk_Native_screenPoll(env: JNIEnv, _: JClass) -> jstring {
    let news = safely("[]".to_string(), || app().as_mut().map_or("[]".into(), App::poll_screen));
    answer(&env, &news)
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_app_vrtalk_Native_screenAllow(_: JNIEnv, _: JClass, yes: jboolean) {
    safely((), || app().iter_mut().for_each(|a| a.allow(yes != 0)));
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_app_vrtalk_Native_screenStop(_: JNIEnv, _: JClass) {
    safely((), || app().iter_mut().for_each(App::leave_screen));
}

/// A file Java has put aside for this: a document the user chose, or a photographed page. It is deleted
/// afterwards. Call it on a thread of its own, as a large picture takes a moment.
#[unsafe(no_mangle)]
pub extern "system" fn Java_app_vrtalk_Native_document(mut env: JNIEnv, _: JClass, path: JString, name: JString, photo: jboolean) {
    let (path, name) = (text(&mut env, &path), text(&mut env, &name));
    let failed = || "That document could not be read.".to_string();
    let bytes = std::fs::read(&path).map_err(|e| format!("That document could not be opened: {e}"));
    let _ = std::fs::remove_file(&path);
    // Her picture goes on while this works; only the result needs the app.
    if photo != 0 {
        let page = safely(Err(failed()), || bytes.and_then(|b| crate::documents::page_picture(&b)));
        safely((), || app().iter_mut().for_each(|a| a.got_photo(page.clone())));
    } else {
        let file = safely(Err(failed()), || bytes.and_then(|b| crate::documents::File::open(&name, b)));
        safely((), || app().iter_mut().for_each(|a| a.got_document(file.clone())));
    }
}

/// The whole text of the result, for copying.
#[unsafe(no_mangle)]
pub extern "system" fn Java_app_vrtalk_Native_documentText(env: JNIEnv, _: JClass) -> jstring {
    let all = safely(String::new(), || app().as_ref().map(App::document_text).unwrap_or_default());
    answer(&env, &all)
}

/// The result as the file to save, or null.
#[unsafe(no_mangle)]
pub extern "system" fn Java_app_vrtalk_Native_documentFile(env: JNIEnv, _: JClass) -> jbyteArray {
    let file = safely(None, || app().as_ref().and_then(App::document_file));
    file.and_then(|f| env.byte_array_from_slice(&f).ok()).map_or(std::ptr::null_mut(), |a| a.into_raw())
}

/// Returns what went wrong, or an empty text.
#[unsafe(no_mangle)]
pub extern "system" fn Java_app_vrtalk_Native_connect(mut env: JNIEnv, _: JClass, key: JString) -> jstring {
    let key = text(&mut env, &key);
    let problem = safely("Ume could not start.".to_string(), || app().as_mut().and_then(|a| a.connect(&key).err()).unwrap_or_default());
    answer(&env, &problem)
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_app_vrtalk_Native_say(mut env: JNIEnv, _: JClass, words: JString) {
    let words = text(&mut env, &words);
    safely((), || app().iter_mut().for_each(|a| a.say(&words)));
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_app_vrtalk_Native_hear(env: JNIEnv, _: JClass, sound: JShortArray) {
    let mut samples = vec![0i16; env.get_array_length(&sound).unwrap_or(0).max(0) as usize];
    if env.get_short_array_region(&sound, 0, &mut samples).is_ok() {
        safely((), || app().iter_mut().for_each(|a| a.hear(&samples)));
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_app_vrtalk_Native_forget(_: JNIEnv, _: JClass) {
    safely((), || app().iter_mut().for_each(App::forget));
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_app_vrtalk_Native_poll(env: JNIEnv, _: JClass, head: jint, recording: jboolean, typing: jboolean) -> jstring {
    let news = safely("[]".to_string(), || {
        app().as_mut().map_or("[]".into(), |a| a.poll(usize::try_from(head).ok(), recording != 0, typing != 0))
    });
    answer(&env, &news)
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_app_vrtalk_Native_sound(env: JNIEnv, _: JClass) -> jshortArray {
    let samples = safely(Vec::new(), || app().as_ref().map_or(Vec::new(), |a| a.sound().to_vec()));
    let Ok(out) = env.new_short_array(samples.len() as jint) else { return std::ptr::null_mut() };
    let _ = env.set_short_array_region(&out, 0, &samples);
    out.into_raw()
}

/// A new drawing surface: everything on the graphics chip has to be made again.
#[unsafe(no_mangle)]
pub extern "system" fn Java_app_vrtalk_Native_surface(_: JNIEnv, _: JClass) {
    safely((), || {
        STAGE.with_borrow_mut(|stage| {
            // What the old one owned went with its context; deleting it here could hit the new one.
            std::mem::forget(stage.take());
            let gl = unsafe { glow::Context::from_loader_function_cstr(|name: &CStr| eglGetProcAddress(name.as_ptr())) };
            match Stage::new(Arc::new(gl)) {
                Ok(s) => *stage = Some(s),
                Err(e) => log(&format!("drawing: {e}")),
            }
        });
    });
}

/// Draws a frame. Returns 0 until she is there, 2 while she changes clothes, otherwise 1.
#[unsafe(no_mangle)]
pub extern "system" fn Java_app_vrtalk_Native_draw(_: JNIEnv, _: JClass, width: jint, height: jint) -> jint {
    safely(0, || {
        let Some(view) = app().as_ref().map(App::view) else { return 0 };
        STAGE.with_borrow_mut(|stage| {
            stage.as_mut().map_or(0, |s| {
                s.draw(&view, width.max(1) as u32, height.max(1) as u32);
                if !s.ready() { 0 } else if s.changing() { 2 } else { 1 }
            })
        })
    })
}
