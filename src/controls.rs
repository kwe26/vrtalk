//! The buttons, fields and links on screen, as Windows describes them to screen readers. Picking
//! one of these is far more accurate than guessing a position from a picture.

// The names are Windows' own.
#![allow(non_upper_case_globals)]

use windows::Win32::Foundation::HWND;
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx};
use windows::Win32::UI::Accessibility::*;

/// Enough for a busy window without swamping the model.
const MOST: usize = 150;

pub struct Control {
    pub kind: &'static str,
    pub name: String,
    /// Centre, in physical pixels.
    pub x: i32,
    pub y: i32,
}

fn kind(id: UIA_CONTROLTYPE_ID) -> Option<&'static str> {
    Some(match id {
        UIA_ButtonControlTypeId | UIA_SplitButtonControlTypeId => "button",
        UIA_EditControlTypeId => "text box",
        UIA_DocumentControlTypeId => "document",
        UIA_HyperlinkControlTypeId => "link",
        UIA_ListItemControlTypeId => "item",
        UIA_MenuItemControlTypeId => "menu item",
        UIA_TabItemControlTypeId => "tab",
        UIA_CheckBoxControlTypeId => "checkbox",
        UIA_RadioButtonControlTypeId => "option",
        UIA_ComboBoxControlTypeId => "drop-down",
        UIA_TreeItemControlTypeId => "tree item",
        _ => return None,
    })
}

fn collect(windows: &[isize], out: &mut Vec<Control>) -> windows::core::Result<()> {
    unsafe {
        let automation: IUIAutomation = CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER)?;
        // Everything wanted is fetched in one go; asking one by one is far too slow.
        let cache = automation.CreateCacheRequest()?;
        for property in [
            UIA_NamePropertyId,
            UIA_ControlTypePropertyId,
            UIA_BoundingRectanglePropertyId,
            UIA_IsOffscreenPropertyId,
            UIA_IsEnabledPropertyId,
        ] {
            cache.AddProperty(property)?;
        }
        let wanted = automation.ControlViewCondition()?;
        for &window in windows {
            let Ok(root) = automation.ElementFromHandle(HWND(window as *mut _)) else { continue };
            let Ok(found) = root.FindAllBuildCache(TreeScope_Descendants, &wanted, &cache) else { continue };
            for i in 0..found.Length()? {
                if out.len() >= MOST {
                    return Ok(());
                }
                let element = found.GetElement(i)?;
                let Some(kind) = kind(element.CachedControlType()?) else { continue };
                if element.CachedIsOffscreen()?.as_bool() || !element.CachedIsEnabled()?.as_bool() {
                    continue;
                }
                let r = element.CachedBoundingRectangle()?;
                let name: String = element.CachedName()?.to_string().chars().take(60).collect();
                let unnamed = name.trim().is_empty() && !matches!(kind, "text box" | "document");
                if unnamed || r.right - r.left < 4 || r.bottom - r.top < 4 {
                    continue;
                }
                out.push(Control { kind, name: name.trim().replace('\n', " "), x: (r.left + r.right) / 2, y: (r.top + r.bottom) / 2 });
            }
        }
    }
    Ok(())
}

/// The controls of these windows, the first given first. Empty if Windows will not say.
pub fn of(windows: &[isize]) -> Vec<Control> {
    let mut out = Vec::new();
    // Harmless if this thread has done it already.
    let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
    let _ = collect(windows, &mut out);
    out
}
