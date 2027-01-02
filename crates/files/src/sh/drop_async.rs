use std::{cell::RefCell, collections::HashMap, fs, path::{Path, PathBuf}, sync::atomic::{AtomicU64, Ordering}};
use windows::{core::*, Win32::{Foundation::*, System::{Com::*, Ole::*}, UI::Shell::*}};

thread_local! {
    static ASYNC_DROPS: RefCell<HashMap<u64, (IDataObjectAsyncCapability, DROPEFFECT)>> = RefCell::new(HashMap::new());
    static HELD: RefCell<HashMap<u64, PathBuf>> = RefCell::new(HashMap::new());
}
static NEXT_ASYNC_DROP: AtomicU64 = AtomicU64::new(1);

/// Effect returned synchronously from `IDropTarget::Drop` once the transfer has been queued for background execution.
/// Copies report `DROPEFFECT_COPY`; moves report `DROPEFFECT_NONE` (optimized move) so no drag source prematurely deletes
/// source files while the background move is still running or if the user cancels it.
pub(crate) fn drop_return_effect(copy: bool, eff: DROPEFFECT) -> DROPEFFECT {
    if copy { eff } else { DROPEFFECT_NONE }
}

fn begin_async_drop(o: Option<&IDataObject>, eff: DROPEFFECT) -> Option<u64> {
    let cap: IDataObjectAsyncCapability = o?.cast().ok()?;
    let async_mode = unsafe { cap.GetAsyncMode().ok()?.as_bool() };
    if !async_mode { return None; }
    unsafe { cap.StartOperation(None).ok()? };
    let id = NEXT_ASYNC_DROP.fetch_add(1, Ordering::Relaxed);
    ASYNC_DROPS.with_borrow_mut(|m| { m.insert(id, (cap, eff)); });
    Some(id)
}

/// 7-Zip and others unpack into a temporary folder and delete that as soon as `Drop` returns, before the transfer has begun.
/// A source that cannot wait gets its temporary files held by second names for them: that takes no time, no room, and nothing
/// away from the source. `None`, with `paths` as they were, when that is not needed or does not work.
///
/// What is to be moved is only taken for temporary in the folder of this user: elsewhere somebody may keep files of their own.
fn hold(paths: &mut Vec<PathBuf>, temp: &Path, cut: bool) -> Option<u64> {
    let (base, own) = temporary(paths.first()?, temp)?;
    if cut && !own || !paths.iter().all(|p| temporary(p, temp).is_some_and(|t| t.0 == base)) { return None; }
    let temp = base;
    let id = NEXT_ASYNC_DROP.fetch_add(1, Ordering::Relaxed);
    let dir = temp.join(format!("smooth-drop-{}-{id}", std::process::id()));
    fs::create_dir(&dir).ok()?;
    let held: std::io::Result<Vec<PathBuf>> = paths.iter().map(|p| {
        let to = dir.join(p.file_name().ok_or(std::io::ErrorKind::InvalidInput)?);
        link(p, &to).map(|()| to)
    }).collect();
    match held {
        Ok(v) => { *paths = v; HELD.with_borrow_mut(|h| { h.insert(id, dir); }); Some(id) }
        Err(_) => { let _ = fs::remove_dir_all(&dir); None }
    }
}

/// The folder for temporary things that `p` is in: that of this user however it is written, or any that is called so, for a program can
/// have one of its own, on another disk even. What is there may be gone at any moment. And whether it is that of this user.
fn temporary(p: &Path, temp: &Path) -> Option<(PathBuf, bool)> {
    // The shell does not know paths that begin like these.
    let real = |p: &Path| fs::canonicalize(p).ok().map(|p| p.to_str().and_then(|s| s.strip_prefix(r"\\?\")).filter(|s| s.as_bytes().get(1) == Some(&b':')).map_or(p.clone(), PathBuf::from));
    let p = real(p)?;
    if let Some(t) = real(temp).filter(|t| p.starts_with(t) && p != *t) { return Some((t, true)); }
    let called = |a: &&Path| a.file_name().is_some_and(|n| n.eq_ignore_ascii_case("temp") || n.eq_ignore_ascii_case("tmp"));
    p.ancestors().skip(1).find(called).map(|a| (a.to_path_buf(), false))
}

/// FileZilla and WinSCP do not have the files yet: they let an empty folder be dropped, and a part of theirs that the shell asks before
/// it copies a folder tells them where that was. Then they bring the files there themselves. `true`: so it is, and there is nothing to copy.
fn taken_over(owner: isize, paths: &[PathBuf], dir: &Path, cut: bool) -> bool {
    let [p] = paths else { return false };
    let empty = || fs::read_dir(p).is_ok_and(|mut d| d.next().is_none());
    p.is_dir() && temporary(p, &std::env::temp_dir()).is_some() && empty() && asked(owner, p, &dir.join(p.file_name().unwrap_or_default()), cut)
}
/// Asks those parts of other programs whether the folder may be copied. Those of Windows itself have nothing to say about it.
fn asked(owner: isize, from: &Path, to: &Path, cut: bool) -> bool {
    const HOOKS: &str = r"HKCR\Directory\shellex\CopyHookHandlers";
    const YES: u32 = 6;
    const COPY: u32 = 2;
    const MOVE: u32 = 1;
    let (from, to) = (HSTRING::from(from.as_os_str()), HSTRING::from(to.as_os_str()));
    let ask = |name: &String| unsafe {
        if name.eq_ignore_ascii_case("FileSystem") || name.eq_ignore_ascii_case("Sharing") { return None; }
        let id = CLSIDFromString(&HSTRING::from(winrust_common::reg::get_text(&format!(r"{HOOKS}\{name}"), "")?)).ok()?;
        let hook: ICopyHookW = CoCreateInstance(&id, None, CLSCTX_INPROC_SERVER).ok()?;
        Some(hook.CopyCallback(Some(HWND(owner as _)), if cut { MOVE } else { COPY }, 0, &from, 0x10, &to, 0))
    };
    winrust_common::reg::subkeys(HOOKS).iter().filter_map(ask).any(|said| said != YES)
}

/// `from` under another name, a folder with all that is in it. Where a disk knows no second names, a copy.
fn link(from: &Path, to: &Path) -> std::io::Result<()> {
    let kind = fs::symlink_metadata(from)?.file_type();
    if kind.is_symlink() { return Err(std::io::ErrorKind::Unsupported.into()); }
    if !kind.is_dir() { return fs::hard_link(from, to).or_else(|_| fs::copy(from, to).map(drop)); }
    fs::create_dir(to)?;
    for e in fs::read_dir(from)? { let e = e?; link(&e.path(), &to.join(e.file_name()))?; }
    Ok(())
}

/// Completes a drag source's `IDataObjectAsyncCapability` on the UI thread once the background transfer ends.
pub fn end_async_drop(id: Option<u64>, ok: bool) {
    let Some(id) = id else { return };
    if let Some(dir) = HELD.with_borrow_mut(|h| h.remove(&id)) {
        std::thread::spawn(move || drop(fs::remove_dir_all(dir)));
        return;
    }
    let Some((cap, eff)) = ASYNC_DROPS.with_borrow_mut(|m| m.remove(&id)) else { return };
    let (hr, done_eff) = if ok { (S_OK, eff.0) } else { (E_FAIL, DROPEFFECT_NONE.0) };
    unsafe { let _ = cap.EndOperation(hr, None, done_eff); }
}

/// Hands a dropped file transfer to `target`'s UI loop and returns immediately so neither the drag source (`SHDoDragDrop`)
/// nor the drop target (`IDropTarget::Drop`) blocks on file I/O.
pub(crate) fn dispatch_drop(
    target: isize,
    o: Option<&IDataObject>,
    mut paths: Vec<PathBuf>,
    dir: PathBuf,
    cut: bool,
    eff: DROPEFFECT,
    after: crate::actions::AfterTransfer,
) -> DROPEFFECT {
    if taken_over(target, &paths, &dir, cut) { return DROPEFFECT_COPY; }
    let waits = begin_async_drop(o, eff);
    // Also what is to be moved: the source deletes it all the same, as soon as it hears that it was let go.
    let held = if waits.is_none() { hold(&mut paths, &std::env::temp_dir(), cut) } else { None };
    let async_drop = waits.or(held);
    let transfer = crate::actions::DropTransfer { paths, dir, cut, async_drop, after };
    if crate::wm::DROP_TRANSFER.post(target, transfer).is_ok() {
        if held.is_some() { DROPEFFECT_COPY } else { drop_return_effect(!cut, eff) }
    } else {
        end_async_drop(async_drop, false);
        DROPEFFECT_NONE
    }
}

#[cfg(test)]
mod async_drop_tests {
    use super::*;
    use std::sync::{Arc, Mutex};

    #[implement(IDataObject, IDataObjectAsyncCapability)]
    struct MockAsyncData {
        async_mode: bool,
        started: Arc<Mutex<u32>>,
        ended: Arc<Mutex<Vec<(HRESULT, u32)>>>,
    }

    impl IDataObject_Impl for MockAsyncData_Impl {
        fn GetData(&self, _: *const FORMATETC) -> Result<STGMEDIUM> { Err(E_NOTIMPL.into()) }
        fn GetDataHere(&self, _: *const FORMATETC, _: *mut STGMEDIUM) -> Result<()> { Err(E_NOTIMPL.into()) }
        fn QueryGetData(&self, _: *const FORMATETC) -> HRESULT { DV_E_FORMATETC }
        fn GetCanonicalFormatEtc(&self, _: *const FORMATETC, _: *mut FORMATETC) -> HRESULT { E_NOTIMPL }
        fn SetData(&self, _: *const FORMATETC, _: *const STGMEDIUM, _: BOOL) -> Result<()> { Err(E_NOTIMPL.into()) }
        fn EnumFormatEtc(&self, _: u32) -> Result<IEnumFORMATETC> { Err(E_NOTIMPL.into()) }
        fn DAdvise(&self, _: *const FORMATETC, _: u32, _: Ref<'_, IAdviseSink>) -> Result<u32> { Err(OLE_E_ADVISENOTSUPPORTED.into()) }
        fn DUnadvise(&self, _: u32) -> Result<()> { Err(OLE_E_ADVISENOTSUPPORTED.into()) }
        fn EnumDAdvise(&self) -> Result<IEnumSTATDATA> { Err(OLE_E_ADVISENOTSUPPORTED.into()) }
    }

    impl IDataObjectAsyncCapability_Impl for MockAsyncData_Impl {
        fn SetAsyncMode(&self, _: BOOL) -> Result<()> { Ok(()) }
        fn GetAsyncMode(&self) -> Result<BOOL> { Ok(BOOL::from(self.async_mode)) }
        fn StartOperation(&self, _: Ref<'_, IBindCtx>) -> Result<()> {
            *self.started.lock().unwrap() += 1;
            Ok(())
        }
        fn InOperation(&self) -> Result<BOOL> { Ok(BOOL::from(true)) }
        fn EndOperation(&self, hresult: HRESULT, _: Ref<'_, IBindCtx>, dweffects: u32) -> Result<()> {
            self.ended.lock().unwrap().push((hresult, dweffects));
            Ok(())
        }
    }

    #[test]
    fn temporary_files_outlive_their_source() {
        let temp = std::env::temp_dir().join(format!("smooth-hold-{}", std::process::id()));
        let _ = fs::remove_dir_all(&temp);
        let source = temp.join("7zE1");
        fs::create_dir_all(source.join("a folder").join("deep")).unwrap();
        fs::write(source.join("one.txt"), "one").unwrap();
        fs::write(source.join("a folder").join("deep").join("two.txt"), "two").unwrap();
        let mut paths = vec![source.join("one.txt"), source.join("a folder")];
        let id = hold(&mut paths, &temp, false).unwrap();
        fs::remove_dir_all(&source).unwrap(); // as 7-Zip does
        assert_eq!(fs::read_to_string(&paths[0]).unwrap(), "one");
        assert_eq!(fs::read_to_string(paths[1].join("deep").join("two.txt")).unwrap(), "two");
        let dir = paths[0].parent().unwrap().to_path_buf();
        end_async_drop(Some(id), true);
        for _ in 0..100 { if dir.exists() { std::thread::sleep(std::time::Duration::from_millis(10)); } }
        assert!(!dir.exists());
        // What lies elsewhere stays as it is.
        let mut other = vec![PathBuf::from(r"C:\Windows\win.ini")];
        assert_eq!((hold(&mut other, &temp, false), other), (None, vec![PathBuf::from(r"C:\Windows\win.ini")]));
        // Written in another way it is the same folder, and what is to be moved goes the same way.
        fs::create_dir_all(&source).unwrap();
        fs::write(source.join("three.txt"), "three").unwrap();
        let mut paths = vec![PathBuf::from(source.join("three.txt").to_string_lossy().to_uppercase())];
        let id = hold(&mut paths, &temp, true).unwrap();
        assert!(!paths[0].to_string_lossy().starts_with(r"\\?"), "the shell has to know the path");
        fs::remove_dir_all(&source).unwrap();
        assert_eq!(fs::read_to_string(&paths[0]).unwrap(), "three");
        end_async_drop(Some(id), true);
        // A folder somebody has called so is not that of the user: nothing is moved out of it in this way.
        let theirs = temp.join("Temp");
        fs::create_dir_all(&theirs).unwrap();
        fs::write(theirs.join("mine.txt"), "mine").unwrap();
        let elsewhere = temp.join("other");
        fs::create_dir_all(&elsewhere).unwrap();
        let mut own = vec![theirs.join("mine.txt")];
        assert_eq!(hold(&mut own, &elsewhere, true), None);
        let id = hold(&mut own, &elsewhere, false).expect("but copied");
        end_async_drop(Some(id), true);
        std::thread::sleep(std::time::Duration::from_millis(100));
        fs::remove_dir_all(&temp).unwrap();
    }

    /// With the real parts of FileZilla and WinSCP, where they are installed: what FileZilla does when it lets something be dragged.
    #[test]
    #[ignore]
    fn filezilla_hears_where_it_was_dropped() {
        use windows_sys::Win32::System::Memory::*;
        unsafe { OleInitialize(None).unwrap(); }
        let base = std::env::temp_dir();
        let (from, to) = (base.join("fz3-77"), base.join("smooth-fz-target"));
        for d in [&from, &to] { let _ = fs::remove_dir_all(d); fs::create_dir_all(d).unwrap(); }
        let name = crate::w("Local\\FileZilla3DragDropExtMapping");
        let size = 0x10000;
        unsafe {
            let map = CreateFileMappingW(-1isize as _, std::ptr::null(), PAGE_READWRITE, 0, size, name.as_ptr());
            let view = MapViewOfFile(map, FILE_MAP_ALL_ACCESS, 0, 0, 0);
            let data = std::slice::from_raw_parts_mut(view.Value as *mut u8, size as usize);
            (data[0], data[1]) = (2, 1); // its version, and that it waits for an answer
            for (i, c) in crate::w(&from.to_string_lossy()).into_iter().enumerate() { data[2 + i * 2..4 + i * 2].copy_from_slice(&c.to_le_bytes()); }
            let taken = taken_over(0, &[from.clone()], &to, false);
            let said: Vec<u16> = data[2..].chunks_exact(2).map(|b| u16::from_le_bytes([b[0], b[1]])).take_while(|c| *c != 0).collect();
            println!("taken {taken} state {} target {}", data[1], String::from_utf16_lossy(&said));
            assert!(taken && data[1] == 2);
            assert!(PathBuf::from(String::from_utf16_lossy(&said)).starts_with(&to));
            let plain = base.join("smooth-plain-folder");
            fs::create_dir_all(&plain).unwrap();
            assert!(!taken_over(0, &[plain.clone()], &to, false), "an empty folder of anybody else is copied");
            fs::remove_dir_all(plain).unwrap();
        }
        for d in [from, to] { let _ = fs::remove_dir_all(d); }
    }

    #[test]
    fn drop_return_effect_uses_optimized_move_and_preserves_copy() {
        assert_eq!(drop_return_effect(true, DROPEFFECT_COPY), DROPEFFECT_COPY);
        assert_eq!(drop_return_effect(false, DROPEFFECT_MOVE), DROPEFFECT_NONE);
    }

    #[test]
    fn dispatch_drop_starts_and_finishes_async_capability_without_blocking() {
        use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
        use windows_sys::Win32::UI::WindowsAndMessaging::*;

        let started = Arc::new(Mutex::new(0u32));
        let ended = Arc::new(Mutex::new(Vec::new()));
        let obj: IDataObject = MockAsyncData { async_mode: true, started: started.clone(), ended: ended.clone() }.into();

        // Failed post (null HWND) immediately ends the async operation with E_FAIL and returns NONE.
        let eff = dispatch_drop(0, Some(&obj), vec![PathBuf::from(r"C:\a.txt")], PathBuf::from(r"C:\dst"), false, DROPEFFECT_COPY, crate::actions::AfterTransfer::Refresh);
        assert_eq!(eff, DROPEFFECT_NONE);
        assert_eq!(*started.lock().unwrap(), 1);
        assert_eq!(*ended.lock().unwrap(), vec![(E_FAIL, DROPEFFECT_NONE.0)]);

        // Valid HWND posts WM_DROP_TRANSFER immediately and defers EndOperation until transfer completion.
        let cls = crate::w("RxDispatchDropTestWnd");
        let inst = unsafe { GetModuleHandleW(std::ptr::null()) };
        unsafe {
            RegisterClassW(&WNDCLASSW {
                lpfnWndProc: Some(DefWindowProcW),
                hInstance: inst,
                lpszClassName: cls.as_ptr(),
                ..std::mem::zeroed()
            });
        }
        let hwnd = unsafe {
            CreateWindowExW(0, cls.as_ptr(), std::ptr::null(), 0, 0, 0, 0, 0, HWND_MESSAGE, std::ptr::null_mut(), inst, std::ptr::null())
        };
        assert!(!hwnd.is_null());

        let eff = dispatch_drop(hwnd as isize, Some(&obj), vec![PathBuf::from(r"C:\a.txt")], PathBuf::from(r"C:\dst"), true, DROPEFFECT_MOVE, crate::actions::AfterTransfer::Refresh);
        assert_eq!(eff, DROPEFFECT_NONE, "move drop reports NONE (optimized move)");
        assert_eq!(*started.lock().unwrap(), 2);
        assert_eq!(ended.lock().unwrap().len(), 1, "EndOperation waits for background transfer completion");

        let mut msg: MSG = unsafe { std::mem::zeroed() };
        assert_ne!(unsafe { PeekMessageW(&mut msg, hwnd, crate::wm::WM_DROP_TRANSFER, crate::wm::WM_DROP_TRANSFER, PM_REMOVE) }, 0);
        let drop_req = unsafe { crate::wm::DROP_TRANSFER.take(msg.wParam) };
        assert!(drop_req.cut);
        assert!(drop_req.async_drop.is_some());
        end_async_drop(drop_req.async_drop, true);
        assert_eq!(ended.lock().unwrap().last().copied(), Some((S_OK, DROPEFFECT_MOVE.0)));
        unsafe { DestroyWindow(hwnd) };
    }
}
