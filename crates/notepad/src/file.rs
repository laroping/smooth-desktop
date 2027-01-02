//! Files are read whole, and written beside themselves first: whatever goes wrong in between, one of the two is complete.
use crate::text::{self, Text};
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::os::windows::ffi::OsStrExt;
use std::os::windows::fs::{MetadataExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Storage::FileSystem::*;

/// Above this the text field takes too much memory and too long.
pub const MOST: u64 = 200 << 20;

/// By which it is seen that another program has written to a file.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Stamp {
    time: u64,
    size: u64,
}
pub fn stamp(path: &Path) -> Option<Stamp> {
    fs::metadata(path).ok().filter(|m| m.is_file()).map(|m| Stamp { time: m.last_write_time(), size: m.file_size() })
}

pub fn size(path: &Path) -> u64 {
    fs::metadata(path).map_or(0, |m| m.file_size())
}

pub fn read(path: &Path) -> io::Result<(Text, Option<Stamp>)> {
    // a log that is being written may be read
    let mut file = OpenOptions::new().read(true).share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE).open(path)?;
    let about = file.metadata()?;
    let mut bytes = Vec::with_capacity(about.len().min(MOST) as usize);
    (&mut file).take(MOST).read_to_end(&mut bytes)?;
    Ok((text::read(&bytes), Some(Stamp { time: about.last_write_time(), size: about.file_size() })))
}

/// The same file by any of its names.
pub fn same(a: &Path, b: &Path) -> bool {
    let whole = |p: &Path| fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf()).to_string_lossy().to_lowercase();
    a == b || whole(a) == whole(b)
}

fn wide(p: &Path) -> Vec<u16> {
    p.as_os_str().encode_wide().chain([0]).collect()
}

/// Writes it beside the target and lets Windows put it in its place, which keeps the attributes, the rights and the day it was
/// made. Where that cannot be done, as in a folder that takes no new files, it is written in place, with a copy kept until then.
pub fn save(path: &Path, bytes: &[u8]) -> io::Result<Option<Stamp>> {
    // What a link leads to is written, and not the link. The answer has no limit for its length either.
    let path = &fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let was = fs::metadata(path).ok();
    if was.as_ref().is_some_and(|m| m.file_attributes() & FILE_ATTRIBUTE_READONLY != 0) {
        return Err(io::Error::from_raw_os_error(ERROR_FILE_READ_ONLY as i32));
    }
    if was.as_ref().is_some_and(|m| m.is_dir()) {
        return Err(io::Error::from_raw_os_error(ERROR_ACCESS_DENIED as i32));
    }
    let done = match beside(path, bytes) {
        // one with several names would become a file of its own
        Ok(_) if was.is_some() && names(path) > 1 => Err(None),
        Ok(new) => put(&new, path, was.is_some()).map_err(|_| None),
        Err(e) => Err(Some(e)),
    };
    let _ = fs::remove_file(name_beside(path));
    match done {
        Ok(()) => {}
        Err(Some(e)) if was.is_none() => return Err(e),
        Err(_) => in_place(path, bytes)?,
    }
    Ok(stamp(path))
}

fn name_beside(path: &Path) -> PathBuf {
    let mut name = path.file_name().unwrap_or_default().to_os_string();
    name.push(format!(".{}.tmp", std::process::id()));
    path.with_file_name(name)
}
fn beside(path: &Path, bytes: &[u8]) -> io::Result<PathBuf> {
    let new = name_beside(path);
    let mut f = File::create(&new)?;
    f.write_all(bytes)?;
    f.sync_all()?;
    Ok(new)
}
fn names(path: &Path) -> u32 {
    use std::os::windows::io::AsRawHandle;
    let Ok(f) = File::open(path) else { return 1 };
    unsafe {
        let mut i: BY_HANDLE_FILE_INFORMATION = std::mem::zeroed();
        if GetFileInformationByHandle(f.as_raw_handle() as _, &mut i) != 0 { i.nNumberOfLinks } else { 1 }
    }
}
fn put(new: &Path, path: &Path, there: bool) -> io::Result<()> {
    let (new, path) = (wide(new), wide(path));
    let done = unsafe {
        if there {
            ReplaceFileW(path.as_ptr(), new.as_ptr(), std::ptr::null(), REPLACEFILE_IGNORE_MERGE_ERRORS | REPLACEFILE_IGNORE_ACL_ERRORS, std::ptr::null(), std::ptr::null())
        } else {
            MoveFileExW(new.as_ptr(), path.as_ptr(), MOVEFILE_WRITE_THROUGH)
        }
    };
    if done != 0 { Ok(()) } else { Err(io::Error::last_os_error()) }
}
fn in_place(path: &Path, bytes: &[u8]) -> io::Result<()> {
    // opened before anything is copied: most of the time this is where it ends
    let mut f = OpenOptions::new().write(true).create(true).truncate(false).open(path)?;
    let old = fs::read(path)?;
    let kept = std::env::temp_dir().join(name_beside(path).file_name().unwrap_or_default());
    fs::write(&kept, &old)?;
    let mut all = |b: &[u8]| -> io::Result<()> {
        use std::io::Seek;
        f.rewind()?;
        f.write_all(b)?;
        f.set_len(b.len() as u64)?;
        f.sync_all()
    };
    if let Err(e) = all(bytes) {
        if all(&old).is_ok() {
            let _ = fs::remove_file(&kept);
        }
        return Err(e);
    }
    let _ = fs::remove_file(&kept);
    Ok(())
}

/// Why it did not work, in the words of Windows.
pub fn why(e: &io::Error) -> String {
    let s = e.to_string();
    s.split(" (os error").next().unwrap_or(&s).trim().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Dir(PathBuf);
    impl Dir {
        fn new(name: &str) -> Dir {
            let d = std::env::temp_dir().join(format!("smooth-notepad-{name}-{}", std::process::id()));
            let _ = fs::remove_dir_all(&d);
            fs::create_dir_all(&d).unwrap();
            Dir(d)
        }
        fn left(&self) -> usize {
            fs::read_dir(&self.0).unwrap().count()
        }
    }
    impl Drop for Dir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn a_new_file_and_an_old_one() {
        let d = Dir::new("save");
        let p = d.0.join("ä 日本.txt");
        let first = save(&p, b"one").unwrap();
        assert_eq!((fs::read(&p).unwrap(), d.left()), (b"one".to_vec(), 1));
        assert_eq!(first, stamp(&p));
        save(&p, b"two, and longer").unwrap();
        assert_eq!((fs::read(&p).unwrap(), d.left()), (b"two, and longer".to_vec(), 1));
        assert_ne!(first, stamp(&p));
        let (t, s) = read(&p).unwrap();
        assert_eq!((t.units.len(), s), (15, stamp(&p)));
    }
    #[test]
    fn what_windows_knows_about_a_file_stays() {
        let d = Dir::new("attributes");
        let p = d.0.join("a.txt");
        fs::write(&p, "old").unwrap();
        fs::write(d.0.join("a.txt:note"), "beside it").unwrap();
        let hide = FILE_ATTRIBUTE_HIDDEN | FILE_ATTRIBUTE_ARCHIVE;
        unsafe { SetFileAttributesW(wide(&p).as_ptr(), hide) };
        let made = fs::metadata(&p).unwrap().creation_time();
        save(&p, b"new").unwrap();
        let m = fs::metadata(&p).unwrap();
        assert_eq!((m.file_attributes() & hide, m.creation_time()), (hide, made));
        assert_eq!(fs::read(d.0.join("a.txt:note")).unwrap(), b"beside it");
        assert_eq!(fs::read(&p).unwrap(), b"new");
    }
    #[test]
    fn a_file_that_may_not_be_written_stays_as_it_is() {
        let d = Dir::new("readonly");
        let p = d.0.join("a.txt");
        fs::write(&p, "old").unwrap();
        let set = |on: bool| unsafe { SetFileAttributesW(wide(&p).as_ptr(), if on { FILE_ATTRIBUTE_READONLY } else { FILE_ATTRIBUTE_NORMAL }) };
        set(true);
        let e = save(&p, b"new").unwrap_err();
        assert!(!why(&e).is_empty() && !why(&e).contains("os error"));
        assert_eq!((fs::read(&p).unwrap(), d.left()), (b"old".to_vec(), 1));
        set(false);
        assert!(save(&d.0.join("nowhere").join("a.txt"), b"x").is_err());
        assert!(save(&d.0, b"x").is_err());
        // open in a program that lets nobody else in
        let held = OpenOptions::new().read(true).write(true).share_mode(0).open(&p).unwrap();
        assert!(save(&p, b"new").is_err());
        drop(held);
        assert_eq!((fs::read(&p).unwrap(), d.left()), (b"old".to_vec(), 1));
    }
    #[test]
    fn a_file_with_two_names_keeps_both() {
        let d = Dir::new("links");
        let (a, b) = (d.0.join("a.txt"), d.0.join("b.txt"));
        fs::write(&a, "a long old text").unwrap();
        fs::hard_link(&a, &b).unwrap();
        save(&a, b"new").unwrap();
        assert_eq!((fs::read(&a).unwrap(), fs::read(&b).unwrap(), d.left()), (b"new".to_vec(), b"new".to_vec(), 2));
        assert!(same(&a, &d.0.join("A.TXT")) && !same(&a, &b));
    }
}
