//! What only an administrator may do. It is found out before Windows is asked to do it: then one window of ours says so, or the one that
//! asked already, and after it there is nothing but the question of Windows for the administrator. Else its copying would put up a window
//! of its own first, beside ours.
use std::{collections::HashSet, ffi::c_void, path::{Component, Path, PathBuf, Prefix}};
use windows::Win32::UI::Shell::{FILEOPERATION_FLAGS, FOFX_REQUIREELEVATION};
use windows_sys::Win32::{Foundation::{CloseHandle, ERROR_ACCESS_DENIED, GetLastError, INVALID_HANDLE_VALUE}, Storage::FileSystem::*};
use winrust_common::t;

/// Something new in a folder: another folder, or a file.
pub(super) struct Into<'a>(pub &'a Path, pub bool);

/// A disk of this computer. What another one forbids, an administrator of this one cannot do either.
fn here(p: &Path) -> bool {
    let Some(Component::Prefix(k)) = p.components().next() else { return false };
    let (Prefix::Disk(d) | Prefix::VerbatimDisk(d)) = k.kind() else { return false };
    unsafe { GetDriveTypeW([u16::from(d), 58, 92, 0].as_ptr()) != 4 } // DRIVE_REMOTE
}
fn denied(p: &Path, access: u32, flags: u32) -> bool {
    if !here(p) { return false; }
    unsafe {
        let f = CreateFileW(crate::jobs::long_path(p).as_ptr(), access, FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE, std::ptr::null(), OPEN_EXISTING, FILE_FLAG_BACKUP_SEMANTICS | flags, std::ptr::null_mut());
        if f == INVALID_HANDLE_VALUE { return GetLastError() == ERROR_ACCESS_DENIED; }
        CloseHandle(f);
        false
    }
}
/// `p` can be neither deleted nor moved nor renamed by this program, but perhaps by an administrator.
pub(crate) fn guarded(p: &Path) -> bool {
    !winrust_common::proc::elevated() && denied(p, DELETE, FILE_FLAG_OPEN_REPARSE_POINT)
}
fn closed(i: &Into) -> bool {
    !winrust_common::proc::elevated() && denied(i.0, if i.1 { FILE_ADD_SUBDIRECTORY } else { FILE_ADD_FILE }, 0)
}
pub(crate) fn needed() -> &'static str {
    t!("Нужны права администратора", "Administrator permission needed", ar: "يلزم إذن المسؤول", ja: "管理者のアクセス許可が必要です", pt: "Permissão de administrador necessária", zh: "需要管理员权限", cs: "Je potřeba oprávnění správce", es: "Se necesita permiso de administrador", de: "Administratorrechte erforderlich", fr: "Autorisation d'administrateur requise", tr: "Yönetici izni gerekiyor", tw: "需要系統管理員權限", ko: "관리자 권한이 필요합니다", uk: "Потрібні права адміністратора", pl: "Potrzebne są uprawnienia administratora")
}
/// Our question, where nothing was asked before. `p`: what it is about.
pub(crate) fn agreed(h: *mut c_void, p: &Path) -> bool {
    use crate::ask_box::{Ask, cancel_label, show};
    let go = t!("Продолжить", "Continue", ar: "متابعة", ja: "続行", pt: "Continuar", zh: "继续", cs: "Pokračovat", es: "Continuar", de: "Fortsetzen", fr: "Continuer", tr: "Devam", tw: "繼續", ko: "계속", uk: "Продовжити", pl: "Kontynuuj");
    let ask = Ask { title: "Smooth Desktop", heading: needed(), lines: &[p.display().to_string()], check: None, buttons: &[go, cancel_label()], first: 0 };
    show(h as _, &ask).0 == Some(0)
}
/// What to tell Windows before it puts something into these folders and takes these away. None: the user does not want it. `mine`: our
/// progress window belongs to this, and waits meanwhile.
pub(super) fn way<'a>(h: *mut c_void, mine: bool, into: impl IntoIterator<Item = Into<'a>>, gone: impl IntoIterator<Item = &'a PathBuf>) -> Option<FILEOPERATION_FLAGS> {
    let usual = Some(FILEOPERATION_FLAGS(0));
    if winrust_common::proc::elevated() { return usual; }
    let mut seen = HashSet::new();
    let first = into.into_iter().find(|i| seen.insert((i.0, i.1)) && closed(i)).map(|i| i.0.to_path_buf()).or_else(|| gone.into_iter().find(|p| guarded(p)).cloned());
    let Some(p) = first else { return usual };
    let ask = || agreed(h, &p);
    (if mine { crate::jobs::asking(ask) } else { ask() }).then_some(FOFX_REQUIREELEVATION)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn what_is_forbidden_is_known_before() {
        let d = std::env::temp_dir().join(format!("rx-guarded-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join("a"), "").unwrap();
        assert!(!guarded(&d) && !guarded(&d.join("a")) && !guarded(&d.join("none")) && !closed(&Into(&d, true)) && !closed(&Into(&d, false)));
        assert!(way(std::ptr::null_mut(), false, [Into(&d, false)], [&d.join("a")]) == Some(FILEOPERATION_FLAGS(0)));
        assert!(!here(Path::new(r"\\server\share\a")) && !here(Path::new("a")));
        assert!(d.join("a").exists());
        std::fs::remove_dir_all(d).unwrap();
        if winrust_common::proc::elevated() { return; }
        let win = PathBuf::from(std::env::var_os("SystemRoot").unwrap());
        assert!(closed(&Into(&win, false)) && closed(&Into(&win, true)) && guarded(&win.join("explorer.exe")));
    }
    #[test]
    #[ignore = "shows a window for a moment"]
    fn copying_to_where_it_is_forbidden_asks_once_and_no_is_no() {
        use windows_sys::Win32::UI::WindowsAndMessaging::*;
        if winrust_common::proc::elevated() { return; }
        let (f, root) = (std::env::temp_dir().join(format!("rx-never-{}.txt", std::process::id())), PathBuf::from(r"C:\"));
        std::fs::write(&f, "x").unwrap();
        let no = std::thread::spawn(|| (0..100).find_map(|_| unsafe {
            std::thread::sleep(std::time::Duration::from_millis(50));
            let h = FindWindowW(crate::w("RxAskBox").as_ptr(), std::ptr::null());
            (!h.is_null()).then(|| { std::thread::sleep(std::time::Duration::from_millis(600)); PostMessageW(h, WM_CLOSE, 0, 0) })
        }));
        crate::sh::init();
        let said = crate::sh::fileop(std::ptr::null_mut(), crate::sh::Op::Copy, &[f.clone()], &root);
        assert!(no.join().unwrap().is_some(), "our window came");
        assert!(said == crate::sh::Outcome::Cancelled && !root.join(f.file_name().unwrap()).exists());
        std::fs::remove_file(f).unwrap();
    }
}
