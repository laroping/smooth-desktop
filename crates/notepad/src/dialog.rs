//! Choosing a file with the window of Windows. Where Smooth Desktop has its own in that place, it is that one.
use std::path::{Path, PathBuf};
use windows::Win32::Foundation::HWND;
use windows::Win32::System::Com::{CoCreateInstance, CoTaskMemFree, CLSCTX_INPROC_SERVER};
use windows::Win32::UI::Shell::Common::COMDLG_FILTERSPEC;
use windows::Win32::UI::Shell::*;
use windows_core::{Interface, HSTRING, PCWSTR};

unsafe fn path(item: &IShellItem) -> Option<PathBuf> {
    unsafe {
        let p = item.GetDisplayName(SIGDN_FILESYSPATH).ok()?;
        let s = p.to_string().ok();
        CoTaskMemFree(Some(p.0 as _));
        s.map(PathBuf::from)
    }
}
unsafe fn types(d: &IFileDialog, text: &str, all: &str) {
    let (text, txt, all, any) = (HSTRING::from(text), HSTRING::from("*.txt"), HSTRING::from(all), HSTRING::from("*.*"));
    let one = |name: &HSTRING, spec: &HSTRING| COMDLG_FILTERSPEC { pszName: PCWSTR(name.as_ptr()), pszSpec: PCWSTR(spec.as_ptr()) };
    let _ = unsafe { d.SetFileTypes(&[one(&text, &txt), one(&all, &any)]) };
}
unsafe fn begin_in(d: &IFileDialog, folder: Option<&Path>) {
    unsafe {
        if let Some(f) = folder.and_then(|f| SHCreateItemFromParsingName::<_, _, IShellItem>(&HSTRING::from(f.as_os_str()), None).ok()) {
            let _ = d.SetFolder(&f);
        }
    }
}

/// `text` and `all`: what text files and all files are called in the list of types.
pub unsafe fn open(h: isize, folder: Option<&Path>, text: &str, all: &str) -> Vec<PathBuf> {
    unsafe {
        let Ok(d) = CoCreateInstance::<_, IFileOpenDialog>(&FileOpenDialog, None, CLSCTX_INPROC_SERVER) else { return vec![] };
        if let Ok(d) = d.cast::<IFileDialog>() {
            types(&d, text, all);
            begin_in(&d, folder);
        }
        let _ = d.SetFileTypeIndex(2); // a text may have any ending
        let _ = d.GetOptions().and_then(|o| d.SetOptions(o | FOS_ALLOWMULTISELECT | FOS_FORCEFILESYSTEM | FOS_FILEMUSTEXIST));
        if d.Show(Some(HWND(h as _))).is_err() {
            return vec![];
        }
        let Ok(all) = d.GetResults() else { return vec![] };
        (0..all.GetCount().unwrap_or(0)).filter_map(|i| path(&all.GetItemAt(i).ok()?)).collect()
    }
}

/// Asks by itself before a file is written over.
pub unsafe fn save(h: isize, name: &str, folder: Option<&Path>, text: &str, all: &str) -> Option<PathBuf> {
    unsafe {
        let d = CoCreateInstance::<_, IFileSaveDialog>(&FileSaveDialog, None, CLSCTX_INPROC_SERVER).ok()?;
        if let Ok(d) = d.cast::<IFileDialog>() {
            types(&d, text, all);
            begin_in(&d, folder);
        }
        let txt = name.to_lowercase().ends_with(".txt");
        let _ = d.SetFileTypeIndex(if txt { 1 } else { 2 });
        let _ = d.SetFileName(&HSTRING::from(name));
        if txt {
            let _ = d.SetDefaultExtension(&HSTRING::from("txt"));
        }
        let _ = d.GetOptions().and_then(|o| d.SetOptions(o | FOS_OVERWRITEPROMPT | FOS_FORCEFILESYSTEM | FOS_PATHMUSTEXIST));
        d.Show(Some(HWND(h as _))).ok()?;
        path(&d.GetResult().ok()?)
    }
}
