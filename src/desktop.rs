//! The user's screen, mouse and keyboard (Windows). Only used while the user has handed her the
//! screen.

use crate::controls;
use crate::takeover::{Action, Element, Screen, Shot};
use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
use std::thread::sleep;
use std::time::Duration;
use windows_sys::Win32::Foundation::{HWND, LPARAM, POINT, RECT};
use windows_sys::Win32::Graphics::Dwm::{DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND, DwmFlush, DwmSetWindowAttribute};
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

/// The widest screenshot sent to the model.
const SHOT_WIDTH: u32 = 1600;

/// She is pressing Esc herself, which must not count as the user stopping her.
static PRESSING_ESCAPE: AtomicBool = AtomicBool::new(false);

/// Her panel, which her own screenshots leave out. Zero while there is none.
static PANEL: AtomicIsize = AtomicIsize::new(0);

/// Takes a picture with her panel left out of it. Windows can only hide a window from every
/// capture at once, so it is hidden just for this moment: screen recorders see it the rest of the
/// time, and it never leaves the monitor.
fn without_panel<T>(picture: impl FnOnce() -> Result<T, String>) -> Result<T, String> {
    let window = PANEL.load(Ordering::SeqCst) as HWND;
    if window.is_null() {
        return picture();
    }
    unsafe {
        if SetWindowDisplayAffinity(window, WDA_EXCLUDEFROMCAPTURE) == 0 {
            return Err("could not hide her window from her own screenshot".into());
        }
        // Wait for the compositor to have drawn without it.
        DwmFlush();
        DwmFlush();
    }
    let result = picture();
    unsafe { SetWindowDisplayAffinity(window, WDA_NONE) };
    result
}

/// Whether the user is holding Esc, whichever window has the keyboard.
pub fn escape_pressed() -> bool {
    !PRESSING_ESCAPE.load(Ordering::SeqCst) && unsafe { GetAsyncKeyState(VK_ESCAPE as i32) } < 0
}

fn is_ours(window: HWND) -> bool {
    let mut process = 0;
    unsafe { GetWindowThreadProcessId(window, &mut process) };
    !window.is_null() && process == std::process::id()
}

/// The app's own window, found by its title: the windowing library keeps hidden helper windows too.
pub fn own_window() -> Option<HWND> {
    unsafe extern "system" fn found(window: HWND, out: LPARAM) -> i32 {
        unsafe {
            let mut title = [0u16; 64];
            let length = GetWindowTextW(window, title.as_mut_ptr(), title.len() as i32).max(0) as usize;
            if is_ours(window) && String::from_utf16_lossy(&title[..length]) == crate::APP_NAME {
                *(out as *mut *mut c_void) = window;
                return 0;
            }
        }
        1
    }
    let mut window: HWND = std::ptr::null_mut();
    unsafe { EnumWindows(Some(found), (&raw mut window) as LPARAM) };
    (!window.is_null()).then_some(window)
}

/// Rounds the corners of the borderless setup window (Windows 11; older versions keep them square).
pub fn round_corners() {
    if let Some(window) = own_window() {
        let round = DWMWCP_ROUND;
        unsafe { DwmSetWindowAttribute(window, DWMWA_WINDOW_CORNER_PREFERENCE as u32, (&raw const round).cast(), size_of_val(&round) as u32) };
    }
}

/// The app window shrunk into the bottom right corner, left out of her own screenshots. Dropping it puts
/// the window back.
pub struct Corner {
    window: isize,
    before: RECT,
    width: f32,
    height: f32,
    scale: f32,
}

impl Corner {
    pub fn take(width: f32, height: f32, scale: f32) -> Result<Corner, String> {
        let window = own_window().ok_or("could not find the app window")?;
        unsafe {
            // Tried now, so that she never starts where it does not work.
            if SetWindowDisplayAffinity(window, WDA_EXCLUDEFROMCAPTURE) == 0 {
                return Err("this Windows version cannot hide her window from her screenshots".into());
            }
            SetWindowDisplayAffinity(window, WDA_NONE);
            PANEL.store(window as isize, Ordering::SeqCst);
            let mut before: RECT = std::mem::zeroed();
            GetWindowRect(window, &mut before);
            Ok(Corner { window: window as isize, before, width, height, scale })
        }
    }

    /// Moves the window into the corner. Repeated while the title bar is being taken off, which
    /// changes the window's size.
    pub fn place(&self, short: i32) {
        unsafe {
            let mut area: RECT = std::mem::zeroed();
            SystemParametersInfoW(SPI_GETWORKAREA, 0, (&raw mut area).cast(), 0);
            let (w, h) = ((self.width * self.scale) as i32, (self.height * self.scale) as i32 - short);
            let (x, y) = (area.right - w - 12, area.bottom - h - 12);
            SetWindowPos(self.window as HWND, HWND_TOPMOST, x, y, w, h, SWP_FRAMECHANGED);
        }
    }
}

impl Drop for Corner {
    fn drop(&mut self) {
        let window = self.window as HWND;
        let r = self.before;
        PANEL.store(0, Ordering::SeqCst);
        unsafe {
            SetWindowDisplayAffinity(window, WDA_NONE);
            SetWindowPos(window, HWND_NOTOPMOST, r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_FRAMECHANGED);
        }
    }
}

fn screen_size() -> (i32, i32) {
    unsafe { (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN)) }
}

/// The main monitor as BGRA rows, top first.
fn grab() -> Result<(u32, u32, Vec<u8>), String> {
    let (width, height) = screen_size();
    let mut pixels = vec![0u8; (width.max(0) * height.max(0) * 4) as usize];
    let lines = unsafe {
        let screen = GetDC(std::ptr::null_mut());
        let memory = CreateCompatibleDC(screen);
        let bitmap = CreateCompatibleBitmap(screen, width, height);
        let old = SelectObject(memory, bitmap);
        let copied = BitBlt(memory, 0, 0, width, height, screen, 0, 0, SRCCOPY | CAPTUREBLT);
        SelectObject(memory, old);
        let mut info: BITMAPINFO = std::mem::zeroed();
        info.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
        info.bmiHeader.biWidth = width;
        info.bmiHeader.biHeight = -height;
        info.bmiHeader.biPlanes = 1;
        info.bmiHeader.biBitCount = 32;
        let lines = if copied != 0 {
            GetDIBits(memory, bitmap, 0, height as u32, pixels.as_mut_ptr().cast(), &mut info, DIB_RGB_COLORS)
        } else {
            0
        };
        DeleteObject(bitmap);
        DeleteDC(memory);
        ReleaseDC(std::ptr::null_mut(), screen);
        lines
    };
    if lines == height && height > 0 {
        Ok((width as u32, height as u32, pixels))
    } else {
        Err("Windows would not let the screen be captured".into())
    }
}

fn send(inputs: &[INPUT]) -> Result<(), String> {
    let sent = unsafe { SendInput(inputs.len() as u32, inputs.as_ptr(), size_of::<INPUT>() as i32) };
    if sent as usize == inputs.len() {
        Ok(())
    } else {
        Err("Windows refused the input; the window may be running as administrator".into())
    }
}

fn mouse(flags: u32, data: i32) -> INPUT {
    INPUT {
        r#type: INPUT_MOUSE,
        Anonymous: INPUT_0 { mi: MOUSEINPUT { dx: 0, dy: 0, mouseData: data as u32, dwFlags: flags, time: 0, dwExtraInfo: 0 } },
    }
}

fn keyboard(key: u16, scan: u16, flags: u32) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: key, wScan: scan, dwFlags: flags, time: 0, dwExtraInfo: 0 } },
    }
}

/// The virtual key for a name such as "ctrl", "enter", "f5" or "a".
pub fn key_code(name: &str) -> Option<u16> {
    let name = name.to_ascii_lowercase();
    if let [c] = name.as_bytes() {
        if c.is_ascii_alphanumeric() {
            return Some(c.to_ascii_uppercase() as u16);
        }
    }
    if let Some(n) = name.strip_prefix('f').and_then(|n| n.parse::<u16>().ok()) {
        return (1..=12).contains(&n).then(|| VK_F1 + n - 1);
    }
    Some(match name.as_str() {
        "ctrl" | "control" => VK_CONTROL,
        "shift" => VK_SHIFT,
        "alt" => VK_MENU,
        "win" | "windows" => VK_LWIN,
        "enter" | "return" => VK_RETURN,
        "tab" => VK_TAB,
        "esc" | "escape" => VK_ESCAPE,
        "backspace" => VK_BACK,
        "delete" | "del" => VK_DELETE,
        "space" => VK_SPACE,
        "up" => VK_UP,
        "down" => VK_DOWN,
        "left" => VK_LEFT,
        "right" => VK_RIGHT,
        "home" => VK_HOME,
        "end" => VK_END,
        "pageup" => VK_PRIOR,
        "pagedown" => VK_NEXT,
        _ => return None,
    })
}

fn title(window: HWND) -> String {
    let mut text = [0u16; 120];
    let length = unsafe { GetWindowTextW(window, text.as_mut_ptr(), text.len() as i32) }.max(0) as usize;
    String::from_utf16_lossy(&text[..length])
}

/// The front-most ordinary window that is not hers: the one the user was working in.
fn front_window() -> Option<HWND> {
    unsafe {
        let mut window = GetForegroundWindow();
        if !window.is_null() && !is_ours(window) {
            return Some(window);
        }
        window = GetTopWindow(std::ptr::null_mut());
        while !window.is_null() {
            let tool = GetWindowLongW(window, GWL_EXSTYLE) as u32 & WS_EX_TOOLWINDOW != 0;
            if !is_ours(window) && !tool && IsWindowVisible(window) != 0 && IsIconic(window) == 0 && !title(window).is_empty() {
                return Some(window);
            }
            window = GetWindow(window, GW_HWNDNEXT);
        }
    }
    None
}

/// Moves the pointer along a short eased path, as a hand would, so menus notice it and the user
/// can follow.
fn glide(x: i32, y: i32) {
    let mut from = POINT { x, y };
    unsafe { GetCursorPos(&mut from) };
    let distance = (((x - from.x).pow(2) + (y - from.y).pow(2)) as f32).sqrt();
    let steps = (distance / 25.0).clamp(8.0, 36.0) as i32;
    for step in 1..=steps {
        let t = step as f32 / steps as f32;
        let t = t * t * (3.0 - 2.0 * t);
        let at = |a: i32, b: i32| a + ((b - a) as f32 * t).round() as i32;
        unsafe { SetCursorPos(at(from.x, x), at(from.y, y)) };
        sleep(Duration::from_millis(12));
    }
}

/// The real screen.
#[derive(Default)]
pub struct Desktop {
    /// The window she was last working in, so typing goes back to it after a click on her panel.
    target: AtomicIsize,
}

impl Desktop {
    fn remember_target(&self) {
        if let Some(window) = front_window() {
            self.target.store(window as isize, Ordering::SeqCst);
        }
    }

    /// Gives the keyboard back to the window she is working in; never to her own.
    fn focus_target(&self) -> Result<(), String> {
        let target = self.target.load(Ordering::SeqCst) as HWND;
        unsafe {
            if !target.is_null() {
                SetForegroundWindow(target);
                sleep(Duration::from_millis(120));
            }
            let now = GetForegroundWindow();
            if now.is_null() || is_ours(now) {
                return Err("No other window has the keyboard. Click in the window to type into first.".into());
            }
        }
        Ok(())
    }

    fn move_to(&self, x: u32, y: u32) -> Result<(), String> {
        let (width, height) = screen_size();
        let point = POINT {
            x: (x as i64 * (width - 1) as i64 / 1000) as i32,
            y: (y as i64 * (height - 1) as i64 / 1000) as i32,
        };
        unsafe {
            // Her panel is not in the screenshots, so it gets out of the way of what she wants.
            let over = WindowFromPoint(point);
            if is_ours(over) {
                let panel = GetAncestor(over, GA_ROOT);
                let mut r: RECT = std::mem::zeroed();
                GetWindowRect(panel, &mut r);
                let side = if point.x > width / 2 { 12 } else { width - (r.right - r.left) - 12 };
                SetWindowPos(panel, HWND_TOPMOST, side, r.top, 0, 0, SWP_NOSIZE);
                sleep(Duration::from_millis(120));
                if is_ours(WindowFromPoint(point)) {
                    return Err("That spot is covered by your own panel. Ask the user to do it.".into());
                }
            }
        }
        glide(point.x, point.y);
        // A moment of hovering before anything is pressed.
        sleep(Duration::from_millis(120));
        Ok(())
    }
}

impl Screen for Desktop {
    fn command(&self, command: &str, stop: &AtomicBool) -> Result<String, String> {
        crate::shell::run(command, stop)
    }

    fn capture(&self) -> Result<Shot, String> {
        self.remember_target();
        let (width, height, mut pixels) = without_panel(grab)?;
        pixels.chunks_exact_mut(4).for_each(|p| p.swap(0, 2));
        let full = image::RgbaImage::from_raw(width, height, pixels).ok_or("bad screenshot")?;
        let full = image::DynamicImage::ImageRgba8(full);
        let shown = if width > SHOT_WIDTH {
            full.resize(SHOT_WIDTH, height, image::imageops::FilterType::Triangle)
        } else {
            full
        };
        let mut jpeg = Vec::new();
        image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpeg, 85)
            .encode_image(&shown.to_rgb8())
            .map_err(|e| e.to_string())?;
        let target = self.target.load(Ordering::SeqCst);
        let taskbar: Vec<u16> = "Shell_TrayWnd\0".encode_utf16().collect();
        let taskbar = unsafe { FindWindowW(taskbar.as_ptr(), std::ptr::null()) } as isize;
        let windows: Vec<isize> = [target, taskbar].into_iter().filter(|&w| w != 0).collect();
        let (w, h) = (width as i32, height as i32);
        let elements = controls::of(&windows)
            .into_iter()
            .filter(|c| (0..w).contains(&c.x) && (0..h).contains(&c.y))
            .map(|c| Element {
                kind: c.kind,
                name: c.name,
                x: (c.x as i64 * 1000 / (w - 1).max(1) as i64) as u32,
                y: (c.y as i64 * 1000 / (h - 1).max(1) as i64) as u32,
            })
            .collect();
        let window = if target == 0 { String::new() } else { title(target as HWND) };
        Ok(Shot { jpeg, width: shown.width(), height: shown.height(), elements, window })
    }

    fn point_at(&self, action: &Action) {
        if let Action::Click { x, y, .. } | Action::Scroll { x, y, .. } | Action::Drag { x, y, .. } = action {
            let _ = self.move_to(*x, *y);
        }
    }

    fn perform(&self, action: &Action) -> Result<(), String> {
        match action {
            Action::Click { x, y, right, double } => {
                self.move_to(*x, *y)?;
                let (down, up) = if *right {
                    (MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP)
                } else {
                    (MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP)
                };
                for _ in 0..if *double { 2 } else { 1 } {
                    send(&[mouse(down, 0), mouse(up, 0)])?;
                    sleep(Duration::from_millis(60));
                }
            }
            Action::Drag { x, y, to_x, to_y } => {
                self.move_to(*x, *y)?;
                send(&[mouse(MOUSEEVENTF_LEFTDOWN, 0)])?;
                sleep(Duration::from_millis(120));
                let moved = self.move_to(*to_x, *to_y);
                // The button must come up whatever happened.
                send(&[mouse(MOUSEEVENTF_MOVE, 0), mouse(MOUSEEVENTF_LEFTUP, 0)])?;
                moved?;
            }
            Action::Scroll { x, y, down, notches } => {
                self.move_to(*x, *y)?;
                let step = if *down { -120 } else { 120 };
                send(&[mouse(MOUSEEVENTF_WHEEL, step * *notches as i32)])?;
            }
            Action::App(_) => return Err("press win and type its name instead".into()),
            Action::Type(text) => {
                self.focus_target()?;
                for unit in text.encode_utf16() {
                    // The user may stop her, or click elsewhere, half way through.
                    if escape_pressed() {
                        return Err("The user pressed Esc.".into());
                    }
                    if is_ours(unsafe { GetForegroundWindow() }) {
                        return Err("The user took the keyboard.".into());
                    }
                    match unit {
                        10 => send(&[keyboard(VK_RETURN, 0, 0), keyboard(VK_RETURN, 0, KEYEVENTF_KEYUP)])?,
                        13 => {}
                        _ => send(&[
                            keyboard(0, unit, KEYEVENTF_UNICODE),
                            keyboard(0, unit, KEYEVENTF_UNICODE | KEYEVENTF_KEYUP),
                        ])?,
                    }
                    sleep(Duration::from_millis(6));
                }
            }
            Action::Keys(keys) => {
                let codes: Vec<u16> = keys
                    .iter()
                    .map(|k| key_code(k).ok_or_else(|| format!("unknown key {k}")))
                    .collect::<Result<_, _>>()?;
                // The Windows key alone opens Start whichever window has the keyboard.
                if !codes.contains(&VK_LWIN) {
                    self.focus_target()?;
                }
                PRESSING_ESCAPE.store(codes.contains(&VK_ESCAPE), Ordering::SeqCst);
                let down: Vec<INPUT> = codes.iter().map(|&c| keyboard(c, 0, 0)).collect();
                let up: Vec<INPUT> = codes.iter().rev().map(|&c| keyboard(c, 0, KEYEVENTF_KEYUP)).collect();
                let result = send(&down).and(send(&up));
                sleep(Duration::from_millis(150));
                PRESSING_ESCAPE.store(false, Ordering::SeqCst);
                result?;
            }
            Action::Wait(seconds) => sleep(Duration::from_secs_f32(*seconds)),
            Action::Open(url) => {
                // Handed to Windows as one argument, so nothing in the address is run.
                std::process::Command::new("rundll32.exe")
                    .args(["url.dll,FileProtocolHandler", url])
                    .spawn()
                    .map_err(|e| format!("could not open it: {e}"))?;
                sleep(Duration::from_secs(2));
            }
            Action::Command(_) => return Err("commands are run separately".into()),
        }
        // Let the screen catch up before the next look.
        sleep(Duration::from_millis(600));
        self.remember_target();
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "captures the real screen; only its size is checked, nothing is saved"]
    fn the_screen_can_be_captured() {
        let shot = Desktop::default().capture().unwrap();
        assert!(shot.width > 0 && shot.width <= 1600 && shot.height > 0 && shot.jpeg.len() > 1000);
        println!("{}x{}, {} KB, {} controls", shot.width, shot.height, shot.jpeg.len() / 1024, shot.elements.len());
        let mut kinds = std::collections::BTreeMap::new();
        shot.elements.iter().for_each(|e| *kinds.entry(e.kind).or_insert(0) += 1);
        println!("{kinds:?}");
    }
}
