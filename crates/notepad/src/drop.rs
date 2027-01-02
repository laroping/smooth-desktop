//! What is dropped on the text or pasted into it: files open in tabs, and of everything else only the text is taken.
use std::path::PathBuf;
use windows::Win32::Foundation::{E_NOTIMPL, HGLOBAL, S_FALSE};
use windows::Win32::System::Com::StructuredStorage::IStorage;
use windows::Win32::System::Com::{IDataObject, DVASPECT_CONTENT, FORMATETC, TYMED_HGLOBAL};
use windows::Win32::System::Ole::*;
use windows::Win32::System::SystemServices::{MODIFIERKEYS_FLAGS, RECO_FLAGS};
use windows::Win32::UI::Controls::RichEdit::*;
use windows::Win32::UI::WindowsAndMessaging::HMENU;
use windows_core::{implement, OutRef, Ref, Result, BOOL, GUID};
use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::UI::Shell::{DragQueryFileW, HDROP};
use windows_sys::Win32::UI::WindowsAndMessaging::{PostMessageW, WM_APP};

/// To the window: a `Vec<PathBuf>` in a box.
pub const WM_FILES: u32 = WM_APP + 4;

pub unsafe fn paths(drop: HDROP) -> Vec<PathBuf> {
    unsafe {
        let n = DragQueryFileW(drop, u32::MAX, std::ptr::null_mut(), 0);
        (0..n).map(|i| {
            let mut name = vec![0u16; DragQueryFileW(drop, i, std::ptr::null_mut(), 0) as usize + 1];
            let n = DragQueryFileW(drop, i, name.as_mut_ptr(), name.len() as u32) as usize;
            PathBuf::from(String::from_utf16_lossy(&name[..n]))
        }).collect()
    }
}
pub unsafe fn post(h: HWND, files: Vec<PathBuf>) {
    let b = Box::into_raw(Box::new(files));
    unsafe {
        if PostMessageW(h, WM_FILES, b as usize, 0) == 0 {
            drop(Box::from_raw(b));
        }
    }
}

fn format(what: CLIPBOARD_FORMAT) -> FORMATETC {
    FORMATETC { cfFormat: what.0, ptd: std::ptr::null_mut(), dwAspect: DVASPECT_CONTENT.0, lindex: -1, tymed: TYMED_HGLOBAL.0 as u32 }
}

/// What the text field asks, with the window it belongs to.
#[implement(IRichEditOleCallback)]
pub struct Callback(pub isize);

#[allow(non_snake_case)]
impl IRichEditOleCallback_Impl for Callback_Impl {
    fn QueryAcceptData(&self, data: Ref<IDataObject>, as_what: *mut u16, _: RECO_FLAGS, really: BOOL, _: HGLOBAL) -> Result<()> {
        let data = data.ok()?;
        unsafe {
            let files = format(CF_HDROP);
            if data.QueryGetData(&files).is_ok() {
                if !really.as_bool() {
                    return Ok(());
                }
                let mut got = data.GetData(&files)?;
                post(self.0 as HWND, paths(got.u.hGlobal.0 as HDROP));
                ReleaseStgMedium(&mut got);
                return Err(S_FALSE.into()); // the field itself has nothing to do with it
            }
            data.QueryGetData(&format(CF_UNICODETEXT)).ok()?;
            if !as_what.is_null() {
                *as_what = CF_UNICODETEXT.0;
            }
        }
        Ok(())
    }
    fn GetNewStorage(&self) -> Result<IStorage> {
        Err(E_NOTIMPL.into())
    }
    fn GetInPlaceContext(&self, _: OutRef<IOleInPlaceFrame>, _: OutRef<IOleInPlaceUIWindow>, _: *mut OLEINPLACEFRAMEINFO) -> Result<()> {
        Err(E_NOTIMPL.into())
    }
    fn ShowContainerUI(&self, _: BOOL) -> Result<()> {
        Err(E_NOTIMPL.into())
    }
    fn QueryInsertObject(&self, _: *mut GUID, _: Ref<IStorage>, _: i32) -> Result<()> {
        Err(E_NOTIMPL.into())
    }
    fn DeleteObject(&self, _: Ref<IOleObject>) -> Result<()> {
        Ok(())
    }
    fn ContextSensitiveHelp(&self, _: BOOL) -> Result<()> {
        Err(E_NOTIMPL.into())
    }
    fn GetClipboardData(&self, _: *mut CHARRANGE, _: u32, _: OutRef<IDataObject>) -> Result<()> {
        Err(E_NOTIMPL.into())
    }
    fn GetDragDropEffect(&self, _: BOOL, _: MODIFIERKEYS_FLAGS, _: *mut DROPEFFECT) -> Result<()> {
        Err(E_NOTIMPL.into())
    }
    fn GetContextMenu(&self, _: RICH_EDIT_GET_CONTEXT_MENU_SEL_TYPE, _: Ref<IOleObject>, _: *mut CHARRANGE, _: *mut HMENU) -> Result<()> {
        Err(E_NOTIMPL.into())
    }
}
