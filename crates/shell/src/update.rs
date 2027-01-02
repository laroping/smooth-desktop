//! Updating, without a word. A new version is fetched, checked and tried while the old one goes on. It takes its place
//! once nobody is at the computer. The old file stays next to it, and that old program watches over the first seconds of
//! the new one: if it does not start, everything goes back to how it was.
use crate::jobs::{Link, Msg};
use crate::{guard, win};
use smooth_core::i18n::tr;
use smooth_core::release::{self, Memory, Release, Version, LARGEST, REPO};
use smooth_core::store;
use smooth_platform::util::{sha256, thread};
use smooth_platform::web;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};
use windows::Win32::System::Threading::{CREATE_NEW_PROCESS_GROUP, CREATE_NO_WINDOW, DETACHED_PROCESS};

/// What came of looking for a new version.
pub enum Answer {
    Newest(Release),
    /// There is no release, or none this program could use.
    Nothing,
    Silence,
}

/// How far it is, for the settings.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Stage {
    #[default]
    Idle,
    Looking,
    Newest,
    Silence,
    Fetching(Version),
    /// It lies next to the program, checked and tried.
    Ready(Version),
    /// The files change places right now.
    Swapping,
    Failed(String),
}
impl Stage {
    pub fn busy(&self) -> bool {
        matches!(self, Stage::Looking | Stage::Fetching(_) | Stage::Swapping)
    }
    pub fn text(&self, auto: bool) -> String {
        match self {
            Stage::Idle | Stage::Swapping => String::new(),
            Stage::Looking => tr("Looking for a new version").into(),
            Stage::Newest => tr("This is the newest version").into(),
            Stage::Silence => tr("GitHub does not answer").into(),
            Stage::Fetching(v) => tr("Version {} is on its way").replace("{}", &v.to_string()),
            Stage::Ready(v) if auto && !by_hand() => tr("Version {} takes over once you are away").replace("{}", &v.to_string()),
            Stage::Ready(v) => tr("Version {} is ready").replace("{}", &v.to_string()),
            Stage::Failed(e) => e.clone(),
        }
    }
}

/// What is remembered between two runs.
pub fn memory_file() -> PathBuf {
    crate::app::file("update.json")
}
fn exe() -> PathBuf {
    std::env::current_exe().unwrap_or_default()
}
/// The files next to the program that updating needs: the one to come and the one before.
fn new(exe: &Path) -> PathBuf {
    exe.with_extension("new.exe")
}
fn old(exe: &Path) -> PathBuf {
    exe.with_extension("old.exe")
}
/// Where the one to come waits instead when that folder belongs to administrators, or is guarded.
fn apart() -> PathBuf {
    smooth_platform::util::data_dir().join("update").join("smooth-desktop.exe")
}
/// It waits there: then somebody has to be at the computer and say yes to Windows.
pub fn by_hand() -> bool {
    apart().is_file() && !new(&exe()).is_file()
}
/// Windows of the file manager may still be open from the version before the one before. Their file steps aside.
fn aside(exe: &Path) -> impl Iterator<Item = PathBuf> + use<'_> {
    (2..12).map(|n| exe.with_extension(format!("old{n}.exe")))
}
/// The program under its own name, whichever of the files above this is.
pub fn plain(exe: &str) -> String {
    let e = exe.to_lowercase();
    match e.strip_suffix(".exe").and_then(|s| s.rsplit_once(".old")) {
        Some((name, n)) if n.bytes().all(|b| b.is_ascii_digit()) => format!("{name}.exe"),
        _ => e,
    }
}

/// Once nobody needs them any more. A version that waits to take over stays, unless it is the one that failed.
pub fn clean(all: bool) {
    let exe = exe();
    for f in aside(&exe).chain([old(&exe)]).chain(all.then(|| new(&exe))) {
        let _ = std::fs::remove_file(f);
    }
}

pub fn look(link: &Link) {
    let link = link.clone();
    thread("update", move || {
        link.send(Msg::Release(match web::get(&format!("https://api.github.com/repos/{REPO}/releases/latest")) {
            Ok(t) => release::read(&t).map_or(Answer::Nothing, Answer::Newest),
            Err(e) if web::missing(&e) => Answer::Nothing,
            Err(_) => Answer::Silence,
        }));
    });
}

/// Fetch it, check it and try it. Nothing is replaced yet.
pub fn fetch(link: &Link, r: Release) {
    let link = link.clone();
    thread("update", move || link.send(Msg::Fetched(put(&exe(), &apart(), &r).map(|()| r.version))));
}
fn put(exe: &Path, apart: &Path, r: &Release) -> Result<(), String> {
    // It may lie there since the last run.
    if waiting(exe, apart, r).is_some() {
        return Ok(());
    }
    let pauses = [2, 6, 15].map(Duration::from_secs);
    let b = again(&pauses, || match web::fetch_large(&r.url, LARGEST as usize, |_| {}) {
        Ok(b) if right(&b, r) => Ok(b),
        Ok(_) => Err(tr("What arrived is not what was published").into()),
        Err(e) => Err(unsaid(&e.message())),
    })?;
    place(exe, apart, &b, r)
}
/// A connection may break: then once more after each of these pauses, before it is given up.
fn again<T>(pauses: &[Duration], mut go: impl FnMut() -> Result<T, String>) -> Result<T, String> {
    for p in pauses {
        if let Ok(t) = go() {
            return Ok(t);
        }
        std::thread::sleep(*p);
    }
    go()
}
/// Windows has no words for most of what goes wrong with a connection.
fn unsaid(e: &str) -> String {
    if e.trim().is_empty() { tr("GitHub does not answer").into() } else { e.trim().into() }
}
/// The new version, where it lies and is what was published.
fn waiting(exe: &Path, apart: &Path, r: &Release) -> Option<PathBuf> {
    [new(exe), apart.into()].into_iter().find(|p| std::fs::read(p).is_ok_and(|b| right(&b, r)))
}
fn right(b: &[u8], r: &Release) -> bool {
    b.len() as u64 == r.size && sha256(b) == r.sum
}
fn place(exe: &Path, apart: &Path, bytes: &[u8], r: &Release) -> Result<(), String> {
    let write = |to: &Path| {
        use std::io::Write;
        let mut f = std::fs::File::create(to)?;
        f.write_all(bytes)?;
        f.sync_all()
    };
    let mut new = new(exe);
    if write(&new).is_err() {
        // A folder that belongs to administrators, or one that a guard against viruses keeps programs out of.
        let _ = std::fs::remove_file(&new);
        new = apart.into();
        let made = apart.parent().map_or(Ok(()), std::fs::create_dir_all).and_then(|()| write(&new));
        made.map_err(|e| format!("{} {e}", tr("Smooth Desktop cannot change its own file:")))?;
    }
    if says(&new).as_deref() != Some(&format!("{} {}", smooth_core::APP, r.version)) {
        let _ = std::fs::remove_file(&new);
        return Err(tr("The new version does not start on this computer").into());
    }
    Ok(())
}

/// The new version takes the place of this one. When that has worked, this program only has to end.
pub fn swap(link: &Link, r: Release, trial: bool, asked: bool) {
    let link = link.clone();
    thread("update", move || {
        let exe = exe();
        let done = exchange(&exe, &apart(), &r, asked).and_then(|()| {
            let mut c = Command::new(old(&exe));
            c.args(["--handover", &std::process::id().to_string(), &r.version.to_string()]).args(trial.then_some("--try"));
            c.creation_flags(CREATE_NEW_PROCESS_GROUP.0 | DETACHED_PROCESS.0).spawn().map(drop).map_err(|e| {
                let _ = std::fs::rename(&exe, new(&exe));
                let _ = std::fs::rename(old(&exe), &exe);
                e.to_string()
            })
        });
        link.send(Msg::Swapped(done));
    });
}
fn exchange(exe: &Path, apart: &Path, r: &Release, asked: bool) -> Result<(), String> {
    // It may have waited for days, so it is looked at once more.
    let Some(from) = waiting(exe, apart, r) else { return Err(tr("What arrived is not what was published").into()) };
    let swapped = take_place(exe, &from).or_else(|e| {
        if !asked || e.kind() != std::io::ErrorKind::PermissionDenied {
            return Err(e);
        }
        // The new one does it itself, with the rights of an administrator. Windows asks.
        match crate::permanent::elevated(&from, &format!("--place \"{}\"", exe.display())) {
            Ok(0) => Ok(()),
            _ => Err(e),
        }
    });
    // Whoever has said no may ask again.
    if swapped.is_ok() {
        let _ = std::fs::remove_file(apart);
    }
    swapped.map_err(|e| format!("{} {e}", tr("Smooth Desktop cannot change its own file:")))
}
fn take_place(exe: &Path, from: &Path) -> std::io::Result<()> {
    let (new, old) = (new(exe), old(exe));
    if from != new {
        std::fs::copy(from, &new)?;
    }
    make_room(exe);
    // Windows lets a program that is running be renamed, but not overwritten.
    std::fs::rename(exe, &old).and_then(|()| std::fs::rename(&new, exe).inspect_err(|_| drop(std::fs::rename(&old, exe))))
}
/// Started as administrator by the version before: take its place. Only ever that of another copy of us.
pub fn place_me(target: &str) -> bool {
    let (me, exe) = (exe(), Path::new(target));
    me != exe && exe.is_absolute() && works(exe) && take_place(exe, &me).is_ok()
}
/// The name of the one before must be free.
fn make_room(exe: &Path) {
    let old = old(exe);
    if std::fs::remove_file(&old).is_err() && old.exists() {
        let _ = aside(exe).find(|f| (!f.exists() || std::fs::remove_file(f).is_ok()) && std::fs::rename(&old, f).is_ok());
    }
}
/// Does this copy of us start?
pub fn works(exe: &Path) -> bool {
    says(exe).is_some_and(|s| s.starts_with(smooth_core::APP))
}
/// What a program answers to `--version`, if it does so within a moment.
fn says(exe: &Path) -> Option<String> {
    let mut p = Command::new(exe).arg("--version").stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).creation_flags(CREATE_NO_WINDOW.0).spawn().ok()?;
    // Whoever looks for viruses wants to see a new program first, and may take a while.
    let end = wait(&mut p, Duration::from_secs(20));
    if end.is_none() {
        let _ = p.kill();
    }
    let out = p.wait_with_output().ok()?;
    end.filter(|ok| *ok).map(|_| String::from_utf8_lossy(&out.stdout).trim().to_string())
}
/// `Some(true)`: it has ended well. `None`: it is still running after that time.
fn wait(p: &mut Child, time: Duration) -> Option<bool> {
    let since = Instant::now();
    loop {
        if let Ok(Some(s)) = p.try_wait() {
            return Some(s.success());
        }
        if since.elapsed() > time {
            return None;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// The old program, started under its new name: wait for the running copy to end, start the new one,
/// and take its place again if it ends badly or never gets anywhere.
pub fn hand_over(pid: u32, version: &str, args: &[String]) {
    if !guard::ended(pid, Duration::from_secs(20)) {
        smooth_platform::wins::end(pid);
    }
    let me = exe();
    // smooth-desktop.old.exe → smooth-desktop.exe
    let exe = me.with_extension("").with_extension("exe");
    if exe == me {
        return;
    }
    let start = || Command::new(&exe).args(args).creation_flags(CREATE_NEW_PROCESS_GROUP.0 | DETACHED_PROCESS.0).spawn();
    let ok = start().is_ok_and(|mut p| match wait(&mut p, Duration::from_secs(20)) {
        // Somebody may have closed it already.
        Some(ok) => ok,
        None if win::there() => true,
        None => {
            let _ = p.kill();
            false
        }
    });
    if ok {
        return;
    }
    // Its guard may still be busy with the taskbar, so the file can be renamed but not deleted.
    let _ = std::fs::remove_file(new(&exe));
    if std::fs::rename(&exe, new(&exe)).and_then(|()| std::fs::rename(&me, &exe)).is_ok() {
        let mut m: Memory = store::load(&memory_file());
        m.failed = version.into();
        let _ = store::save(&memory_file(), &m);
        let _ = start();
    } else {
        // Without the rights to put it back, this one goes on as it is.
        let _ = Command::new(&me).args(args).creation_flags(CREATE_NEW_PROCESS_GROUP.0 | DETACHED_PROCESS.0).spawn();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn dir(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("smooth-update-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }
    fn release(b: &[u8]) -> Release {
        Release { version: Version(9, 9, 9), url: String::new(), size: b.len() as u64, sum: sha256(b) }
    }
    #[test]
    fn a_connection_that_breaks_is_tried_again_and_never_passed_over_in_silence() {
        let mut n = 0;
        assert_eq!(again(&[Duration::ZERO; 3], || { n += 1; if n == 3 { Ok(n) } else { Err("x".into()) } }), Ok(3));
        n = 0;
        assert_eq!((again::<()>(&[Duration::ZERO; 3], || { n += 1; Err(unsaid("")) }), n), (Err(tr("GitHub does not answer").into()), 4));
        // The error of a connection that took too long.
        let e = windows::core::Error::from_hresult(windows::core::HRESULT::from_win32(12002));
        assert!(!Stage::Failed(unsaid(&e.message())).text(true).is_empty());
    }
    #[test]
    fn names_of_the_files() {
        let exe = Path::new(r"C:\Some.folder\smooth-desktop.exe");
        assert_eq!(new(exe), Path::new(r"C:\Some.folder\smooth-desktop.new.exe"));
        assert_eq!(old(exe).with_extension("").with_extension("exe"), exe);
        for f in aside(exe).chain([old(exe), exe.into()]) {
            assert_eq!(plain(&f.to_string_lossy()), r"c:\some.folder\smooth-desktop.exe");
        }
        // Also when somebody has given the program a name with dots.
        let own = Path::new(r"C:\smooth-desktop-1.0.0.exe");
        assert_eq!(old(own).with_extension("").with_extension("exe"), own);
        assert_eq!(plain(r"C:\Old\my.older.exe"), r"c:\old\my.older.exe");
    }
    /// The two change places, also while a window of an older version keeps its file in use.
    #[test]
    fn files_change_places() {
        use std::os::windows::fs::OpenOptionsExt;
        let d = dir("swap");
        let exe = d.join("smooth-desktop.exe");
        std::fs::write(&exe, "one").unwrap();
        std::fs::write(new(&exe), "two").unwrap();
        std::fs::write(old(&exe), "zero").unwrap();
        // Like a program that runs: it can be renamed, but its name cannot be taken.
        let held = std::fs::OpenOptions::new().read(true).share_mode(1 | 4).open(old(&exe)).unwrap();
        exchange(&exe, &d.join("none"), &release(b"two"), false).unwrap();
        assert_eq!(std::fs::read_to_string(&exe).unwrap(), "two");
        assert_eq!(std::fs::read_to_string(old(&exe)).unwrap(), "one");
        assert!(!new(&exe).exists());
        drop(held);
        std::fs::remove_dir_all(d).unwrap();
    }
    /// Where the folder of the program takes nothing in, the new version waits somewhere else and comes from there.
    #[test]
    fn a_closed_folder_is_no_obstacle() {
        let d = dir("closed");
        let (exe, apart) = (d.join("smooth-desktop.exe"), d.join("update").join("smooth-desktop.exe"));
        std::fs::write(&exe, "one").unwrap();
        // Nothing can be written under that name.
        std::fs::create_dir(new(&exe)).unwrap();
        // It is no program, so it is thrown away again: but it was written there.
        assert!(place(&exe, &apart, b"two", &release(b"two")).is_err());
        assert!(apart.parent().unwrap().is_dir() && !apart.exists());
        std::fs::remove_dir(new(&exe)).unwrap();
        std::fs::write(&apart, "two").unwrap();
        assert_eq!(waiting(&exe, &apart, &release(b"two")), Some(apart.clone()));
        exchange(&exe, &apart, &release(b"two"), false).unwrap();
        assert_eq!((std::fs::read_to_string(&exe).unwrap(), std::fs::read_to_string(old(&exe)).unwrap()), ("two".into(), "one".into()));
        assert!(!apart.exists() && !new(&exe).exists());
        std::fs::remove_dir_all(d).unwrap();
    }
    /// Something that is not the program must leave the running one alone.
    #[test]
    fn a_wrong_file_changes_nothing() {
        let d = dir("wrong");
        let exe = d.join("smooth-desktop.exe");
        std::fs::write(&exe, "the old one").unwrap();
        assert!(place(&exe, &d.join("apart.exe"), b"not a program", &release(b"not a program")).is_err());
        assert_eq!(std::fs::read_dir(&d).unwrap().count(), 1);
        // One that changed while it waited.
        std::fs::write(new(&exe), "changed").unwrap();
        assert!(exchange(&exe, &d.join("none"), &release(b"as it was"), false).is_err());
        assert_eq!(std::fs::read_to_string(&exe).unwrap(), "the old one");
        std::fs::remove_dir_all(d).unwrap();
    }
}
