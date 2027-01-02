//! Everything written outside the data folder: starting with Windows and the installed copy.
//! All of it belongs to the current user and can be undone.
use crate::win::{call, Call};
use smooth_core::i18n::tr;
use smooth_core::{APP, WAS};
use smooth_platform::{apps, task, taskbar, util};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;
use windows::core::{w, Error, HSTRING};
use windows::Win32::Foundation::E_FAIL;
use windows::Win32::System::Com::{CoInitializeEx, COINIT_APARTMENTTHREADED};
use windows::Win32::System::Registry::HKEY_CURRENT_USER;
use windows::Win32::System::Threading::CREATE_NO_WINDOW;
use windows::Win32::UI::WindowsAndMessaging::*;

type Done = windows::core::Result<()>;

/// What the entry in the list of Windows starts us with: the task may have been faster.
pub const STARTUP: &str = "--startup";
/// Where the second entry is, which Windows shows among the startup apps. The task is faster, but not allowed everywhere, and some
/// programs that guard the computer take it away.
const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
/// Task Manager's switch for it.
const APPROVED: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run";
const REMOVE: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\Smooth Desktop";

fn exe() -> PathBuf {
    std::env::current_exe().unwrap_or_default()
}
fn wrong(m: impl std::fmt::Display) -> Error {
    Error::new(E_FAIL, m.to_string())
}

/// It was called Smooth before: the settings and the start with Windows go on under the new name.
/// Call it before anything reads the settings.
pub fn renamed() {
    if std::env::var_os("SMOOTH_HOME").is_none() {
        let (from, to) = (folder("LOCALAPPDATA", WAS), folder("LOCALAPPDATA", APP));
        move_folder(&from, &to);
    }
}
/// All of `from` to `to`, where one of our windows may have been first and left a few files. Settings already there stay.
fn move_folder(from: &std::path::Path, to: &std::path::Path) {
    if !from.is_dir() || to.join("config.toml").exists() || std::fs::rename(from, to).is_ok() {
        return;
    }
    for e in std::fs::read_dir(from).into_iter().flatten().flatten() {
        let _ = std::fs::rename(e.path(), to.join(e.file_name()));
    }
    let _ = std::fs::remove_dir(from); // only when it is empty
}
/// The same for starting with Windows, which may take a moment.
pub fn renamed_autostart() {
    let entry = util::reg_text(HKEY_CURRENT_USER, RUN, WAS).is_some();
    if (task::on(WAS) || entry) && start_with_windows(&exe().to_string_lossy()).is_ok() {
        let _ = task::remove(WAS);
        util::reg_delete(HKEY_CURRENT_USER, RUN, WAS);
        util::reg_delete(HKEY_CURRENT_USER, APPROVED, WAS);
    }
}

pub fn autostart() -> bool {
    task::on(APP) || listed()
}
fn listed() -> bool {
    let off = util::reg_bytes(HKEY_CURRENT_USER, APPROVED, APP).is_some_and(|b| b.first().is_some_and(|b| b & 1 != 0));
    !off && util::reg_text(HKEY_CURRENT_USER, RUN, APP).is_some()
}
pub fn set_autostart(on: bool) -> Done {
    if on {
        start_with_windows(&exe().to_string_lossy())
    } else {
        util::reg_delete(HKEY_CURRENT_USER, OURS, WISH);
        unlist();
        task::remove(APP)
    }
}
/// That it was wanted is kept in a place of its own: so an entry that somebody else has taken away is known to be missing.
const OURS: &str = r"Software\Smooth Desktop";
const WISH: &str = "StartWithWindows";
/// What to do when we start, by what is there: the wish, the task, the entry, and if that was switched off in Windows.
#[derive(Debug, PartialEq)]
enum Mend {
    Nothing,
    Write,
    End,
}
fn mend(wish: bool, task: bool, entry: bool, off: bool) -> Mend {
    match (wish || task || entry, off) {
        (false, _) => Mend::Nothing,
        // Whoever switches it off in the Task Manager means all of it.
        (true, true) => Mend::End,
        _ if wish && task && entry => Mend::Nothing,
        _ => Mend::Write,
    }
}
/// The same with the rights of an administrator, after a question of Windows. A task that was made with them, as when
/// Permanent mode ended or the program was once started that way, does not let its own user take it away.
pub fn end_autostart_as_admin() -> bool {
    let Some(name) = task::full_name(APP) else { return false };
    let _ = crate::permanent::elevated(&folder("SystemRoot", r"System32\schtasks.exe"), &format!("/Delete /TN \"{name}\" /F"));
    !autostart()
}
fn unlist() {
    util::reg_delete(HKEY_CURRENT_USER, APPROVED, APP);
    util::reg_delete(HKEY_CURRENT_USER, RUN, APP);
}
/// In both places: one of them is enough.
pub fn start_with_windows(path: &str) -> Done {
    let task = task::add(APP, path);
    util::reg_delete(HKEY_CURRENT_USER, APPROVED, APP);
    let entry = util::reg_set_text(HKEY_CURRENT_USER, RUN, APP, &format!("\"{path}\" {STARTUP}"));
    let _ = util::reg_set_u32(HKEY_CURRENT_USER, OURS, WISH, 1);
    task.or(entry)
}
/// The file that an entry starts.
fn started(line: &str) -> Option<&str> {
    let l = line.trim();
    l.strip_prefix('"').map_or(Some(l), |r| r.split('"').next()).filter(|p| !p.is_empty())
}
/// What is missing of it is put back.
pub fn mend_autostart() {
    let entry = util::reg_text(HKEY_CURRENT_USER, RUN, APP);
    let (wish, off) = (util::reg_u32(HKEY_CURRENT_USER, OURS, WISH) == Some(1), entry.is_some() && !listed());
    match mend(wish, task::on(APP), entry.as_deref().is_some_and(|l| l.contains(STARTUP)), off) {
        Mend::Nothing => {}
        Mend::End => drop(set_autostart(false)),
        // For the same file, if that is still there.
        Mend::Write => {
            let file = entry.as_deref().and_then(started).filter(|p| Path::new(p).is_file()).map_or_else(|| exe().to_string_lossy().into_owned(), str::to_string);
            let _ = start_with_windows(&file);
        }
    }
}

// The helper for keys over programs that run as administrator. It has their rights, so its file lies where
// only an administrator can change it.

const KEYS: &str = "Smooth keys";
/// A file that only an administrator can change.
pub fn protected(name: &str) -> PathBuf {
    folder("ProgramFiles", "Smooth").join(name)
}
fn keys_file() -> PathBuf {
    protected("smooth-keys.exe")
}
/// Put a program where another one may be running: that one steps aside.
pub fn put(from: &Path, to: &Path) -> Done {
    let same = || Some(std::fs::read(from).ok()? == std::fs::read(to).ok()?);
    if same() == Some(true) {
        return Ok(());
    }
    let old = to.with_extension("old.exe");
    let _ = std::fs::remove_file(&old);
    if to.exists() && std::fs::remove_file(to).is_err() {
        std::fs::rename(to, &old).map_err(wrong)?;
    }
    std::fs::copy(from, to).map(drop).map_err(wrong)
}
/// The helper, where there is one, is of this version from now on.
pub fn keys_renew() {
    if keys_file().exists() {
        let _ = keys_install();
    }
}
/// Start it, where it has been set up.
pub fn keys_run() {
    if keys_file().exists() {
        util::thread("keys above", || {
            let _ = task::run(KEYS);
        });
    }
}
/// Both of these need an administrator.
pub fn keys_install() -> Done {
    let to = keys_file();
    keys_end();
    std::fs::create_dir_all(to.parent().unwrap_or(&to)).map_err(wrong)?;
    std::fs::copy(exe(), &to).map_err(wrong)?;
    task::add_high(KEYS, &to.to_string_lossy(), "--keys")?;
    task::run(KEYS)
}
pub fn keys_remove() -> Done {
    keys_end();
    crate::instead::give();
    task::remove(KEYS)?;
    let to = keys_file();
    if to.exists() {
        std::fs::remove_file(&to).map_err(wrong)?;
    }
    crate::permanent::clean();
    let _ = std::fs::remove_dir(to.parent().unwrap_or(&to));
    Ok(())
}
pub(crate) fn keys_end() {
    let _ = Command::new("taskkill.exe").args(["/F", "/IM", "smooth-keys.exe"]).creation_flags(CREATE_NO_WINDOW.0).status();
    std::thread::sleep(Duration::from_millis(300));
}

fn folder(var: &str, rest: &str) -> PathBuf {
    PathBuf::from(std::env::var_os(var).unwrap_or_default()).join(rest)
}
const FILE: &str = "smooth-desktop.exe";
/// Where the installed copy is, or will be: what Installed apps says, as long as there is one, so that it never is there twice.
pub fn home() -> PathBuf {
    let known = util::reg_text(HKEY_CURRENT_USER, REMOVE, "InstallLocation").map(PathBuf::from);
    known.filter(|d| d.is_absolute() && d.join(FILE).is_file()).unwrap_or_else(|| folder("LOCALAPPDATA", r"Programs\Smooth Desktop"))
}
/// Windows does not care about capital letters in paths.
fn same(a: &Path, b: &Path) -> bool {
    a.to_string_lossy().eq_ignore_ascii_case(&b.to_string_lossy())
}
fn shortcut() -> PathBuf {
    folder("APPDATA", r"Microsoft\Windows\Start Menu\Programs\Smooth Desktop.lnk")
}

/// Ask the running copy to leave, and wait until its file is free.
fn stop(file: &Path) -> Done {
    call(Call::Quit);
    for _ in 0..60 {
        if !file.exists() || std::fs::OpenOptions::new().write(true).open(file).is_ok() {
            return Ok(());
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    Err(wrong(tr("Smooth Desktop is still running")))
}

/// Whether this is the installed copy, and not one that runs from where it was downloaded to.
pub fn installed() -> bool {
    same(&exe(), &home().join(FILE)) && util::reg_text(HKEY_CURRENT_USER, REMOVE, "UninstallString").is_some()
}
/// Install from inside the running program, or remove it, which asks first. A second process does it, as this one has to leave.
pub fn begin(install: bool) -> Done {
    Command::new(exe()).arg(if install { "--install" } else { "--uninstall" }).spawn().map(drop).map_err(wrong)
}
/// Copy this program to the user's programs, with a shortcut and an entry in Installed apps.
pub fn install() -> Done {
    // Shortcuts are written by a COM object.
    unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()? };
    let (from, to) = (exe(), home().join(FILE));
    let moves = !same(&from, &to);
    if moves {
        stop(&to)?;
        std::fs::create_dir_all(home()).map_err(wrong)?;
        std::fs::copy(&from, &to).map_err(wrong)?;
    }
    let path = to.to_string_lossy();
    apps::write_link(&shortcut(), &path, "", tr("A shell for Windows 11"))?;
    let size = to.metadata().map(|m| m.len() / 1024).unwrap_or(0) as u32;
    for (k, v) in [
        ("DisplayName", APP),
        ("DisplayVersion", env!("CARGO_PKG_VERSION")),
        ("Publisher", env!("CARGO_PKG_AUTHORS")),
        ("DisplayIcon", &path),
        ("InstallLocation", &home().to_string_lossy()),
        ("UninstallString", &format!("\"{path}\" --uninstall")),
    ] {
        util::reg_set_text(HKEY_CURRENT_USER, REMOVE, k, v)?;
    }
    for (k, v) in [("EstimatedSize", size), ("NoModify", 1), ("NoRepair", 1)] {
        util::reg_set_u32(HKEY_CURRENT_USER, REMOVE, k, v)?;
    }
    if moves {
        // From now on Windows starts the installed copy, not the downloaded one.
        if autostart() {
            start_with_windows(&path)?;
        }
        Command::new(&to).spawn().map_err(wrong)?;
    }
    Ok(())
}

/// Another version runs from the same file now: Installed apps should say so.
pub fn updated() {
    if same(&exe(), &home().join(FILE)) && util::reg_text(HKEY_CURRENT_USER, REMOVE, "DisplayVersion").is_some() {
        let _ = util::reg_set_text(HKEY_CURRENT_USER, REMOVE, "DisplayVersion", env!("CARGO_PKG_VERSION"));
    }
}

/// The part of it that needs an administrator.
pub const RIGHTS: &str = "--uninstall-rights";
/// Only an administrator can change what is in this folder.
fn closed(dir: &Path) -> bool {
    let probe = dir.join(format!("smooth-{}.tmp", std::process::id()));
    let no = std::fs::File::create(&probe).is_err_and(|e| e.kind() == std::io::ErrorKind::PermissionDenied);
    let _ = std::fs::remove_file(probe);
    no
}
/// With these rights: Windows starts Explorer again, and the tasks and the files go that this user cannot take away. True: Windows
/// knows nothing of us any more.
pub fn uninstall_rights() -> bool {
    if !winrust_common::proc::elevated() {
        return false;
    }
    if crate::permanent::taken() && crate::permanent::turn_off() != crate::permanent::Outcome::Done {
        return false;
    }
    // To end Permanent mode brings the start with Windows back.
    let _ = set_autostart(false);
    let _ = keys_remove();
    let _ = task::remove(KEYS);
    let (folder, mut files) = (protected(""), ["smooth-shell.exe", "smooth-shell.old.exe", "smooth-keys.exe", "rollback.bat", "permanent-install.log"].map(protected).to_vec());
    let mut folders = vec![folder];
    let me = exe();
    if let Some(dir) = me.parent().filter(|d| d.starts_with(std::env::var_os("ProgramFiles").unwrap_or_default())) {
        files.push(me.clone());
        folders.push(dir.to_path_buf());
    }
    let _ = Command::new("cmd.exe").raw_arg(later(&files, &folders)).current_dir(std::env::temp_dir()).creation_flags(CREATE_NO_WINDOW.0).spawn();
    true
}
/// A line for a console that deletes files as soon as no program runs from them, for some minutes, and then the folders, if they are empty.
fn later(files: &[PathBuf], folders: &[PathBuf]) -> String {
    let each = |all: &[PathBuf], f: &dyn Fn(String) -> String| all.iter().map(|p| f(p.display().to_string().trim_end_matches('\\').to_string())).collect::<String>();
    let del = each(files, &|p| format!("del /f /q \"{p}\" >nul 2>&1 & "));
    let gone = each(files, &|p| format!("if not exist \"{p}\" "));
    let dirs = each(folders, &|p| format!("rmdir \"{p}\" >nul 2>&1 & "));
    format!("/D /C for /L %i in (1,1,150) do @({del}{gone}({dirs}exit)) & ping -n 3 127.0.0.1 >nul")
}

/// Undo all of it. Settings and lists are deleted only when the user says so.
pub fn uninstall() -> Done {
    let ask = |text: &str, kind| unsafe { MessageBoxW(None, &HSTRING::from(text), &HSTRING::from(APP), kind | MB_SETFOREGROUND) };
    if ask(tr("Remove Smooth Desktop from this computer?"), MB_YESNO | MB_ICONQUESTION) != IDYES {
        return Ok(());
    }
    let place = home();
    let to = place.join(FILE);
    // First what only an administrator may take away, all of it with one question. If the answer is no, everything stays as it is.
    let (was, high) = (autostart(), crate::permanent::taken() || keys_file().exists() || closed(&place));
    if high || set_autostart(false).is_err() {
        let refused = crate::permanent::elevated(&exe(), RIGHTS).is_err();
        if refused && was {
            let _ = start_with_windows(&to.to_string_lossy());
        }
        if refused {
            return Err(wrong(crate::permanent::Outcome::Refused.text()));
        }
        // Whoever gave the permission may be somebody else, and what belongs to this user is still there.
        if crate::permanent::taken() && !crate::permanent::back() {
            // Without our file there would be no desktop at the next sign-in.
            return Err(wrong(tr("That did not work")));
        }
    }
    if !crate::wrapper::leave() {
        call(Call::Quit);
        std::thread::sleep(Duration::from_millis(1500));
    }
    crate::parts::give_folders();
    taskbar::restore();
    let _ = set_autostart(false);
    if autostart() {
        end_autostart_as_admin();
    }
    let _ = std::fs::remove_file(shortcut());
    util::reg_delete_tree(HKEY_CURRENT_USER, REMOVE);
    // A folder chosen by a variable may hold more than our files.
    let ours = std::env::var_os("SMOOTH_HOME").is_none() && util::data_dir().exists();
    if ours && ask(tr("Delete your settings, notes and lists too?"), MB_YESNO | MB_ICONQUESTION | MB_DEFBUTTON2) == IDYES {
        let _ = std::fs::remove_dir_all(util::data_dir());
    } else if ours {
        smooth_core::store::forget(&util::data_dir());
    }
    ask(tr("Smooth Desktop has been removed."), MB_OK | MB_ICONINFORMATION);
    if same(&exe(), &to) {
        // A running program cannot delete itself, so a command does it a moment later:
        // this one file, and its folder if nothing else is in it.
        let line = format!("/C ping -n 4 127.0.0.1 >nul & del /q \"{}\" & rmdir \"{}\"", to.display(), place.display());
        Command::new("cmd.exe").raw_arg(line).current_dir(std::env::temp_dir()).creation_flags(CREATE_NO_WINDOW.0).spawn().map_err(wrong)?;
    } else {
        let _ = std::fs::remove_file(&to);
        let _ = std::fs::remove_dir(place);
    }
    Ok(())
}

pub fn failed(e: &Error) {
    if std::env::var_os("SMOOTH_TEST").is_some() {
        return eprintln!("{e}");
    }
    unsafe {
        MessageBoxW(None, &HSTRING::from(e.message()), w!("Smooth Desktop"), MB_OK | MB_ICONERROR);
    }
}

#[cfg(test)]
mod startup {
    use super::*;
    #[test]
    fn what_was_taken_away_comes_back_and_what_was_switched_off_does_not() {
        // wish, task, entry, switched off in the Task Manager
        assert_eq!(mend(true, false, false, false), Mend::Write, "both are gone");
        assert_eq!(mend(true, false, true, false), Mend::Write, "the task is gone");
        assert_eq!(mend(false, true, false, false), Mend::Write, "from a version before this one");
        assert_eq!(mend(true, true, true, false), Mend::Nothing);
        assert_eq!(mend(true, true, true, true), Mend::End);
        assert_eq!(mend(false, false, false, false), Mend::Nothing, "never wanted");
    }
    #[test]
    fn what_still_runs_is_deleted_as_soon_as_it_ends() {
        let d = std::env::temp_dir().join(format!("smooth (later) {}", std::process::id()));
        let (one, two) = (d.join("one dir"), d.join("two"));
        for f in [&one, &two] { std::fs::create_dir_all(f).unwrap(); }
        for f in [one.join("a.exe"), one.join("b.bat"), two.join("me.exe"), two.join("of somebody")] { std::fs::write(f, "x").unwrap(); }
        // Like a program that runs: nobody may delete it.
        let held = std::os::windows::fs::OpenOptionsExt::share_mode(std::fs::OpenOptions::new().read(true), 1).open(two.join("me.exe")).unwrap();
        let line = later(&[one.join("a.exe"), one.join("b.bat"), one.join("none"), two.join("me.exe")], &[one.join(""), two.clone()]);
        let mut c = Command::new("cmd.exe").raw_arg(&line).creation_flags(CREATE_NO_WINDOW.0).spawn().unwrap();
        std::thread::sleep(Duration::from_millis(900));
        assert!(two.join("me.exe").exists() && !one.join("a.exe").exists() && c.try_wait().unwrap().is_none(), "{line}");
        drop(held);
        for _ in 0..60 {
            if c.try_wait().unwrap().is_some() { break; }
            std::thread::sleep(Duration::from_millis(100));
        }
        assert!(c.try_wait().unwrap().is_some(), "it ends by itself");
        assert!(!one.exists() && !two.join("me.exe").exists() && two.join("of somebody").exists(), "a folder with something else in it stays");
        assert!(!closed(&d) && closed(&PathBuf::from(std::env::var_os("SystemRoot").unwrap())) == !winrust_common::proc::elevated());
        std::fs::remove_dir_all(d).unwrap();
    }
    #[test]
    fn the_file_of_an_entry() {
        assert_eq!(started(r#""C:\a b\smooth-desktop.exe" --startup"#), Some(r"C:\a b\smooth-desktop.exe"));
        assert_eq!(started(r"C:\a b\smooth-desktop.exe"), Some(r"C:\a b\smooth-desktop.exe"));
        assert_eq!(started("  "), None);
    }
}
