//! A copy or move that Windows does (names that are taken, protected folders, phones), in our progress window: Windows
//! tells it how far it is, and asks it whether to pause or stop.
use super::{Progress, walk::{begin_with, complete}};
use std::{path::Path, sync::{Arc, atomic::Ordering::Relaxed}};
use windows::{core::{Ref, Result, implement}, Win32::{Foundation::HWND, System::Com::CoTaskMemFree, UI::Shell::{
    IOperationsProgressDialog, IOperationsProgressDialog_Impl, IShellItem, PropertiesSystem::{PDOPSTATUS, PDOPS_CANCELLED, PDOPS_PAUSED, PDOPS_RUNNING},
    SIGDN_NORMALDISPLAY, SPACTION,
}}};

/// Ends with it, whatever happens in between.
pub(crate) struct ShellJob { p: Arc<Progress>, h: isize, failed: bool }

impl ShellJob {
    /// None while another job has the window.
    pub(crate) fn begin(h: isize, cut: bool) -> Option<Self> {
        if super::busy() { return None; }
        Some(Self { p: begin_with(h, super::moving_label(cut), true)?, h, failed: false })
    }
    /// What Windows talks to.
    pub(crate) fn dialog(&self) -> IOperationsProgressDialog { Dialog { p: self.p.clone(), h: self.h }.into() }
    pub(crate) fn failed(&mut self) { self.failed = true; }
    /// The time a question takes is not that of the job, and the window does not come up behind it.
    pub(crate) fn asking<T>(&self, ask: impl FnOnce() -> T) -> T {
        super::asking(ask)
    }
}
impl Drop for ShellJob {
    fn drop(&mut self) { complete(&self.p, self.failed); }
}

#[implement(IOperationsProgressDialog)]
struct Dialog { p: Arc<Progress>, h: isize }

impl IOperationsProgressDialog_Impl for Dialog_Impl {
    fn StartProgressDialog(&self, _: HWND, _: u32) -> Result<()> { Ok(()) }
    fn StopProgressDialog(&self) -> Result<()> { Ok(()) }
    fn SetOperation(&self, _: SPACTION) -> Result<()> { Ok(()) }
    fn SetMode(&self, _: u32) -> Result<()> { Ok(()) }
    fn UpdateProgress(&self, _: u64, _: u64, size: u64, sizes: u64, item: u64, items: u64) -> Result<()> {
        for (to, v) in [(&self.p.bytes, size), (&self.p.total_bytes, sizes), (&self.p.files, item), (&self.p.total_files, items)] { to.store(v, Relaxed); }
        unsafe { crate::ui::status_dirty(self.h as _) };
        Ok(())
    }
    fn UpdateLocations(&self, _: Ref<IShellItem>, _: Ref<IShellItem>, item: Ref<IShellItem>) -> Result<()> {
        if let Ok(name) = item.ok().and_then(|i| unsafe { i.GetDisplayName(SIGDN_NORMALDISPLAY) }) {
            unsafe {
                if let Ok(s) = name.to_string() { self.p.set_current(Path::new(&s)); }
                CoTaskMemFree(Some(name.0 as _));
            }
        }
        Ok(())
    }
    fn ResetTimer(&self) -> Result<()> { Ok(()) }
    fn PauseTimer(&self) -> Result<()> { Ok(()) }
    fn ResumeTimer(&self) -> Result<()> { Ok(()) }
    fn GetMilliseconds(&self, elapsed: *mut u64, remaining: *mut u64) -> Result<()> {
        unsafe {
            if !elapsed.is_null() { *elapsed = (self.p.active_secs() * 1000.0) as u64; }
            if !remaining.is_null() { *remaining = 0; }
        }
        Ok(())
    }
    fn GetOperationStatus(&self) -> Result<PDOPSTATUS> {
        Ok(if self.p.cancelled() { PDOPS_CANCELLED } else if self.p.is_paused() { PDOPS_PAUSED } else { PDOPS_RUNNING })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sh;
    use std::{fs, path::PathBuf};

    fn job() -> ShellJob { ShellJob { p: Progress::new(String::new()), h: 0, failed: false } }
    fn place(name: &str) -> (PathBuf, PathBuf) {
        let d = std::env::temp_dir().join(format!("rx-shelljob-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(d.join("from/f/sub")).unwrap();
        fs::create_dir_all(d.join("to/f/sub")).unwrap();
        for (f, s) in [("from/a.bin", "new"), ("from/f/sub/b", "new"), ("from/f/only", "new"), ("to/a.bin", "old"), ("to/f/sub/b", "old"), ("to/f/kept", "old")] { fs::write(d.join(f), s.repeat(200_000)).unwrap(); }
        (d.join("from"), d.join("to"))
    }
    fn run(cut: bool, j: &ShellJob, from: &std::path::Path, to: &PathBuf) -> sh::Outcome {
        sh::init();
        let m = crate::copy_conflicts::merge(&[from.join("a.bin"), from.join("f")], to).unwrap();
        assert_eq!(m.steps.iter().filter(|s| s.2).count(), 2);
        let pairs: Vec<_> = m.steps.into_iter().map(|(p, d, _)| (p, d)).collect();
        sh::fileop_with(std::ptr::null_mut(), if cut { sh::Op::Move } else { sh::Op::Copy }, &[], to, None, Some(j), Some(&pairs))
    }
    fn read(p: PathBuf) -> String { fs::read_to_string(p).unwrap().chars().take(3).collect() }

    #[test]
    fn windows_replaces_without_asking_again_and_reports_to_us() {
        let (from, to) = place("replace");
        let j = job();
        assert_eq!(run(false, &j, &from, &to), sh::Outcome::Done);
        assert_eq!([read(to.join("a.bin")), read(to.join("f/sub/b")), read(to.join("f/only")), read(to.join("f/kept"))], ["new", "new", "new", "old"]);
        assert_eq!(read(from.join("a.bin")), "new");
        assert!(j.p.total_bytes.load(Relaxed) >= 1_800_000, "the size: {}", j.p.total_bytes.load(Relaxed));
        let _ = fs::remove_dir_all(from.parent().unwrap());
        std::mem::forget(j);
    }
    #[test]
    fn a_move_takes_the_files_along() {
        let (from, to) = place("move");
        let j = job();
        assert_eq!(run(true, &j, &from, &to), sh::Outcome::Done);
        assert_eq!([read(to.join("a.bin")), read(to.join("f/sub/b")), read(to.join("f/only"))], ["new", "new", "new"]);
        assert!(!from.join("a.bin").exists() && !from.join("f/sub/b").exists() && !from.join("f/only").exists());
        let _ = fs::remove_dir_all(from.parent().unwrap());
        std::mem::forget(j);
    }
    #[test]
    fn cancel_stops_windows_before_anything_is_replaced() {
        let (from, to) = place("cancel");
        let j = job();
        j.p.cancel.store(true, Relaxed);
        assert_eq!(run(false, &j, &from, &to), sh::Outcome::Cancelled);
        assert_eq!(read(to.join("a.bin")), "old");
        let _ = fs::remove_dir_all(from.parent().unwrap());
        std::mem::forget(j);
    }
}
