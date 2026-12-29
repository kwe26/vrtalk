//! Windows' own windows for choosing and saving a file. Each runs on a thread of its own, so that
//! she keeps moving behind it.

use std::path::PathBuf;
use std::sync::mpsc::{Receiver, channel};
use windows::Win32::Foundation::HWND;
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize};
use windows::Win32::UI::Shell::Common::COMDLG_FILTERSPEC;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
use windows::core::{HSTRING, Interface, PCWSTR, Result, w};

fn path_of(dialog: &IFileDialog, owner: isize) -> Option<PathBuf> {
    unsafe {
        // Closing it without a choice is an error too.
        dialog.Show(Some(HWND(owner as *mut _))).ok()?;
        let name = dialog.GetResult().ok()?.GetDisplayName(SIGDN_FILESYSPATH).ok()?;
        let path = name.to_string().ok().map(PathBuf::from);
        CoTaskMemFree(Some(name.0 as *const _));
        path
    }
}

fn on_a_thread<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> Receiver<T> {
    let (out, answer) = channel();
    std::thread::spawn(move || {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        }
        let _ = out.send(work());
        unsafe { CoUninitialize() };
    });
    answer
}

/// A document of the user's choice: its name and contents, or what went wrong. None if they changed
/// their mind.
pub fn choose(owner: isize) -> Receiver<Option<std::result::Result<(String, Vec<u8>), String>>> {
    on_a_thread(move || {
        let dialog = || -> Result<IFileDialog> {
            unsafe {
                let dialog: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER)?;
                dialog.SetTitle(w!("Choose a document for Ume"))?;
                dialog.SetFileTypes(&[COMDLG_FILTERSPEC {
                    pszName: w!("Documents and pictures"),
                    pszSpec: w!("*.pdf;*.jpg;*.jpeg;*.png;*.tif;*.tiff;*.docx"),
                }])?;
                dialog.cast()
            }
        };
        let path = match dialog() {
            Ok(dialog) => path_of(&dialog, owner)?,
            Err(e) => return Some(Err(format!("Windows could not show your files: {}", e.message()))),
        };
        let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        Some(std::fs::read(&path).map(|bytes| (name, bytes)).map_err(|e| format!("That file could not be opened: {e}")))
    })
}

/// Asks where to save, and saves. None if they changed their mind.
pub fn save(owner: isize, name: String, bytes: std::sync::Arc<Vec<u8>>) -> Receiver<Option<std::result::Result<PathBuf, String>>> {
    on_a_thread(move || {
        let dialog = || -> Result<IFileDialog> {
            unsafe {
                let dialog: IFileSaveDialog = CoCreateInstance(&FileSaveDialog, None, CLSCTX_INPROC_SERVER)?;
                let ending = name.rsplit('.').next().unwrap_or("").to_string();
                let (kind, pattern) = (HSTRING::from(ending.to_uppercase()), HSTRING::from(format!("*.{ending}")));
                dialog.SetFileTypes(&[COMDLG_FILTERSPEC { pszName: PCWSTR(kind.as_ptr()), pszSpec: PCWSTR(pattern.as_ptr()) }])?;
                dialog.SetDefaultExtension(&HSTRING::from(ending))?;
                dialog.SetFileName(&HSTRING::from(&name))?;
                dialog.cast()
            }
        };
        let path = match dialog() {
            Ok(dialog) => path_of(&dialog, owner)?,
            Err(e) => return Some(Err(format!("Windows could not show where to save: {}", e.message()))),
        };
        Some(std::fs::write(&path, bytes.as_slice()).map(|_| path).map_err(|e| format!("It could not be saved: {e}")))
    })
}

/// Opens a saved file in the app the user has for it.
pub fn show(path: &std::path::Path) {
    unsafe {
        ShellExecuteW(None, w!("open"), &HSTRING::from(path.as_os_str()), None, None, SW_SHOWNORMAL);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;
    use windows::Win32::Foundation::{LPARAM, WPARAM};
    use windows::Win32::UI::WindowsAndMessaging::*;

    /// Types a path into the window with this title, as a user would, and presses its main button.
    fn fill(title: &str, field: i32, path: &std::path::Path) {
        unsafe extern "system" fn look(window: HWND, out: LPARAM) -> windows::core::BOOL {
            unsafe {
                let (field, found) = *(out.0 as *const (i32, *mut HWND));
                let mut class = [0u16; 16];
                let length = GetClassNameW(window, &mut class) as usize;
                if GetDlgCtrlID(window) == field && String::from_utf16_lossy(&class[..length]) == "Edit" {
                    *found = window;
                }
            }
            true.into()
        }
        for _ in 0..100 {
            std::thread::sleep(Duration::from_millis(100));
            unsafe {
                let Ok(dialog) = FindWindowW(w!("#32770"), &HSTRING::from(title)) else { continue };
                let mut edit = HWND::default();
                let wanted = (field, &raw mut edit);
                let _ = EnumChildWindows(Some(dialog), Some(look), LPARAM(&raw const wanted as isize));
                if edit.is_invalid() {
                    continue;
                }
                std::thread::sleep(Duration::from_millis(1500));
                let text = HSTRING::from(path.as_os_str());
                SendMessageW(edit, WM_SETTEXT, None, Some(LPARAM(text.as_ptr() as isize)));
                std::thread::sleep(Duration::from_millis(800));
                let button = GetDlgItem(Some(dialog), 1).unwrap();
                let _ = PostMessageW(Some(button), BM_CLICK, WPARAM(0), LPARAM(0));
                return;
            }
        }
        panic!("no window called {title}");
    }

    #[test]
    #[ignore = "shows two windows for a moment"]
    fn chooses_and_saves() {
        let folder = std::env::temp_dir().join(format!("vrtalk-files-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let (from, to) = (folder.join("a.pdf"), folder.join("saved.pdf"));
        std::fs::write(&from, b"%PDF-1").unwrap();
        let chosen = choose(0);
        fill("Choose a document for Ume", 1148, &from);
        assert_eq!(chosen.recv_timeout(Duration::from_secs(15)).unwrap().unwrap().unwrap(), ("a.pdf".to_string(), b"%PDF-1".to_vec()));
        let saved = save(0, "Bill Odia.pdf".into(), std::sync::Arc::new(b"new".to_vec()));
        fill("Save As", 1001, &to);
        assert_eq!(saved.recv_timeout(Duration::from_secs(15)).unwrap().unwrap().unwrap(), to);
        assert_eq!(std::fs::read(&to).unwrap(), b"new");
        std::fs::remove_dir_all(&folder).unwrap();
    }
}
