//! Our file manager where a file is to be chosen: for the Run window and the settings, and in the place of the window of
//! Windows that other programs open. That one stays there unseen. It is told what was chosen, and answers its program itself.
use smooth_core::i18n::tr;
use smooth_platform::{util, wins};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, WPARAM};
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::Accessibility::{HWINEVENTHOOK, SetWinEventHook, UnhookWinEvent};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_SHIFT};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{BOOL, HSTRING};

pub struct Ask<'a> {
    pub folder: bool,
    pub many: bool,
    /// A file is to be saved: the name that the program suggests, and which of the kinds it has.
    pub save: Option<(&'a str, usize)>,
    /// `<name>|*.a;*.b|<name>|*.*`
    pub kinds: &'a str,
    pub start: Option<&'a Path>,
    /// The window it is for, or 0.
    pub of: isize,
}

/// Blocks until it was answered. None: the file manager did not start. Nothing in it: it was closed.
pub fn ask(a: &Ask) -> Option<Vec<String>> {
    let mut c = Command::new(std::env::current_exe().ok()?);
    c.arg(crate::parts::FILES);
    if let Some(p) = a.start {
        c.arg(p);
    }
    c.args(["--new-window", if a.folder { "--pick=folder" } else if a.save.is_some() { "--pick=save" } else { "--pick=open" }]);
    if let Some((name, kind)) = a.save {
        c.args([format!("--pick-name={name}"), format!("--pick-kind={kind}")]);
    }
    if a.many {
        c.arg("--pick-many");
    }
    if a.of != 0 {
        c.arg(format!("--pick-of={}", a.of));
    }
    if !a.kinds.is_empty() {
        c.arg(format!("--pick-kinds={}", a.kinds));
    }
    let mut it = c.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().ok()?;
    let mut said = vec![];
    it.stdout.take()?.read_to_end(&mut said).ok()?;
    let _ = it.wait();
    Some(String::from_utf8_lossy(&said).lines().map(str::to_string).filter(|l| !l.is_empty()).collect())
}
/// One file, for ourselves.
pub fn one(kinds: &[(&str, &str)]) -> Option<Option<String>> {
    let kinds = kinds.iter().map(|k| format!("{}|{}", k.0, k.1)).collect::<Vec<_>>().join("|");
    ask(&Ask { folder: false, many: false, save: None, kinds: &kinds, start: None, of: 0 }).map(|all| all.into_iter().next())
}

fn hwnd(h: isize) -> HWND {
    HWND(h as _)
}
fn class(h: HWND) -> String {
    let mut b = [0u16; 64];
    let n = unsafe { GetClassNameW(h, &mut b) }.max(0) as usize;
    String::from_utf16_lossy(&b[..n])
}
/// All that is in a window, however deep.
fn inside(h: HWND) -> Vec<HWND> {
    unsafe extern "system" fn add(h: HWND, l: LPARAM) -> BOOL {
        unsafe { (*(l.0 as *mut Vec<HWND>)).push(h) };
        true.into()
    }
    let mut all = vec![];
    unsafe {
        let _ = EnumChildWindows(Some(h), Some(add), LPARAM(&mut all as *mut _ as isize));
    }
    all
}
/// Windows of other programs may not answer at all.
fn send(h: HWND, m: u32, w: usize, l: isize) -> Option<isize> {
    let mut out = 0usize;
    unsafe { SendMessageTimeoutW(h, m, WPARAM(w), LPARAM(l), SMTO_ABORTIFHUNG, 400, Some(&mut out)) }.0.ne(&0).then_some(out as isize)
}
fn text(h: HWND) -> String {
    let mut b = vec![0u16; 1024];
    let n = send(h, WM_GETTEXT, b.len(), b.as_mut_ptr() as isize).unwrap_or(0).clamp(0, 1023) as usize;
    String::from_utf16_lossy(&b[..n])
}

/// The window of Windows in which a file or a folder is opened, or a file is saved.
struct Dialog {
    window: HWND,
    field: HWND,
    folder: bool,
    save: bool,
    all: Vec<HWND>,
}
fn read(h: HWND) -> Option<Dialog> {
    let all = inside(h);
    // Both have the view of the file manager of Windows.
    all.iter().find(|c| class(**c) == "DUIViewWndClassName")?;
    let id = |c: &HWND| unsafe { GetDlgCtrlID(*c) };
    let (field, folder, save) = if let Some(c) = all.iter().find(|c| id(c) == NAMES && class(**c) == "ComboBoxEx32") {
        (inside(*c).into_iter().find(|e| class(*e) == "Edit")?, false, false)
    } else if let Some(c) = all.iter().find(|c| id(c) == FOLDER && class(**c) == "Edit") {
        (*c, true, false)
    } else {
        (*all.iter().find(|c| to_save(**c))?, false, true)
    };
    Some(Dialog { window: h, field, folder, save, all })
}
/// The field for the name where a file is saved.
fn to_save(h: HWND) -> bool {
    let up = |h: HWND| unsafe { GetParent(h) }.unwrap_or_default();
    (unsafe { GetDlgCtrlID(h) }) == SAVED && class(h) == "Edit" && class(up(h)) == "ComboBox" && class(up(up(h))) == "FloatNotifySink"
}
impl Dialog {
    /// The folder it shows: a path, or the name of one that everybody has.
    fn place(&self) -> Option<PathBuf> {
        let bar = self.all.iter().find(|c| class(**c) == "Breadcrumb Parent")?;
        let bar = inside(*bar).into_iter().find(|c| class(*c) == "ToolbarWindow32")?;
        place(&text(bar))
    }
    /// The list with the kinds of files.
    fn types(&self) -> Option<HWND> {
        let box_ = |c: &&HWND| class(**c) == "ComboBox";
        if !self.save {
            return self.all.iter().filter(box_).find(|c| unsafe { GetDlgCtrlID(**c) } == 0x470).copied();
        }
        // The one below the name. Others that a program has added are in a frame of another kind.
        let sink = |c: HWND| unsafe { GetParent(c) }.is_ok_and(|p| class(p) == "FloatNotifySink");
        self.all.iter().filter(box_).find(|c| sink(**c) && unsafe { IsWindowVisible(**c) }.as_bool() && !inside(**c).contains(&self.field)).copied()
    }
    /// All kinds, and which one is chosen. Where something is opened that one comes first.
    fn kinds(&self) -> (String, usize) {
        let Some(list) = &self.types() else { return Default::default() };
        let n = send(*list, CB_GETCOUNT, 0, 0).unwrap_or(0).clamp(0, 40) as usize;
        let now = send(*list, CB_GETCURSEL, 0, 0).unwrap_or(0).max(0) as usize;
        let mut names: Vec<String> = (0..n)
            .filter_map(|i| {
                let long = send(*list, CB_GETLBTEXTLEN, i, 0).filter(|l| (0..4000).contains(l))? as usize;
                let mut b = vec![0u16; long + 2];
                let n = send(*list, CB_GETLBTEXT, i, b.as_mut_ptr() as isize)?.clamp(0, long as isize) as usize;
                Some(String::from_utf16_lossy(&b[..n]))
            })
            .collect();
        // The one that is chosen there comes first here.
        if now < names.len() && !self.save {
            names[..=now].rotate_right(1);
        }
        (names.iter().filter_map(|n| kind(n)).collect::<Vec<_>>().join("|"), now)
    }
    /// What it asks before it does as it was told: if a file is to be replaced, or why it will not.
    fn asks(&self) -> Option<HWND> {
        unsafe extern "system" fn find(h: HWND, l: LPARAM) -> BOOL {
            let (of, found) = unsafe { &mut *(l.0 as *mut (HWND, Option<HWND>)) };
            if unsafe { IsWindowVisible(h).as_bool() && GetWindow(h, GW_OWNER).is_ok_and(|o| o == *of) } && class(h) == "#32770" {
                *found = Some(h);
            }
            found.is_none().into()
        }
        let mut f = (self.window, None);
        unsafe {
            let _ = EnumWindows(Some(find), LPARAM(&mut f as *mut _ as isize));
        }
        f.1
    }
    /// Save under this name and as this kind. True: it did, or the program was closed. `replace`: we have asked already if another
    /// file may be replaced.
    fn save(&self, path: &str, kind: usize, replace: bool) -> bool {
        if let Some(list) = self.types().filter(|l| send(*l, CB_GETCURSEL, 0, 0) != Some(kind as isize)) {
            send(list, CB_SETCURSEL, kind, 0);
            let up = unsafe { GetParent(list) }.unwrap_or_default();
            send(up, WM_COMMAND, (CBN_SELCHANGE as usize) << 16 | unsafe { GetDlgCtrlID(list) } as usize & 0xFFFF, list.0 as isize);
            std::thread::sleep(Duration::from_millis(60));
        }
        self.say(path);
        let (mut quiet, mut replace) = (Instant::now(), replace);
        while self.there() && quiet.elapsed() < Duration::from_millis(1500) {
            if let Some(q) = self.asks() {
                // `TDM_CLICK_BUTTON`
                if std::mem::take(&mut replace) {
                    let _ = unsafe { PostMessageW(Some(q), WM_USER + 102, WPARAM(IDYES.0 as usize), LPARAM(0)) };
                }
                quiet = Instant::now();
            }
            std::thread::sleep(Duration::from_millis(40));
        }
        !self.there()
    }
    fn hide(&self, on: bool) -> bool {
        hide(self.window, on)
    }
    fn say(&self, t: &str) {
        let t = HSTRING::from(t);
        send(self.field, WM_SETTEXT, 0, t.as_ptr() as isize);
        self.press(IDOK);
    }
    fn press(&self, button: MESSAGEBOX_RESULT) {
        let b = unsafe { GetDlgItem(Some(self.window), button.0) }.unwrap_or_default();
        let _ = unsafe { PostMessageW(Some(self.window), WM_COMMAND, WPARAM(button.0 as usize), LPARAM(b.0 as isize)) };
    }
    fn there(&self) -> bool {
        unsafe { IsWindow(Some(self.window)).as_bool() && IsWindowVisible(self.window).as_bool() }
    }
    fn answer(&self, all: &[String]) {
        match all {
            [] => self.press(IDCANCEL),
            [one] => {
                self.say(one);
                // The one for folders only goes there, or stays if it is there already. With nothing typed it takes the folder it shows.
                let since = Instant::now();
                while self.folder && self.there() {
                    std::thread::sleep(Duration::from_millis(50));
                    if since.elapsed() > Duration::from_millis(600) {
                        self.say("");
                        break;
                    }
                }
            }
            [first, ..] => {
                // Names are only understood in the folder that is open.
                let dir = Path::new(first).parent().map(|p| p.to_string_lossy().into_owned()).unwrap_or_default();
                self.say(&dir);
                let since = Instant::now();
                while since.elapsed() < Duration::from_secs(2) && !text(self.field).is_empty() {
                    std::thread::sleep(Duration::from_millis(30));
                }
                std::thread::sleep(Duration::from_millis(120));
                self.say(&names(all));
            }
        }
    }
}
/// The path, the kind, and if another file is replaced. None: nothing is to be saved.
fn saved(said: &[String]) -> Option<(String, usize, bool)> {
    let [path, how] = said else { return None };
    let how = how.strip_prefix('|')?;
    Some((path.clone(), how.trim_end_matches('!').parse().ok()?, how.ends_with('!')))
}
fn names(all: &[String]) -> String {
    all.iter().filter_map(|p| Path::new(p).file_name()).map(|n| format!("\"{}\"", n.to_string_lossy())).collect::<Vec<_>>().join(" ")
}
/// `Address: C:\Users`, in whatever language.
fn place(says: &str) -> Option<PathBuf> {
    let t = says.split_once(": ").map_or(says, |p| p.1).trim();
    let p = PathBuf::from(t);
    if p.is_absolute() { Some(p) } else { winrust_picker::named_folder(t) }
}
/// `Pictures (*.png;*.jpg)` as a name and its patterns. A bar would end either.
fn kind(says: &str) -> Option<String> {
    let says = says.replace('|', " ").replace('"', "");
    let open = says.rfind('(').filter(|i| says[*i..].contains('*'));
    let patterns = match open {
        Some(i) => says[i + 1..].split(')').next()?.replace(',', ";").replace(' ', ""),
        None => "*.*".into(),
    };
    let name = open.map_or(says.as_str(), |i| &says[..i]).trim();
    Some(format!("{}|{patterns}", if name.is_empty() { &patterns } else { name }))
}

const NAMES: i32 = 0x47C;
const FOLDER: i32 = 0x480;
const SAVED: i32 = 0x3E9;
/// Fields that say so are made before their window is shown: then it can go out of sight without ever having been seen.
unsafe extern "system" fn hook(_: HWINEVENTHOOK, ev: u32, h: HWND, obj: i32, child: i32, _: u32, _: u32) {
    if obj != OBJID_WINDOW.0 || child != 0 || h.is_invalid() {
        return;
    }
    if ev == EVENT_OBJECT_SHOW {
        if class(h) == "#32770" {
            instead(h);
        }
        return;
    }
    let what = (unsafe { GetDlgCtrlID(h) }, class(h));
    if what == (NAMES, "ComboBoxEx32".to_string()) || what == (FOLDER, "Edit".to_string()) || what.0 == SAVED && to_save(h) {
        let root = unsafe { GetAncestor(h, GA_ROOT) };
        if class(root) == "#32770" && !unsafe { IsWindowVisible(root) }.as_bool() && !kept() && !HIDDEN.lock().unwrap().contains(&(root.0 as isize)) && hide(root, true) {
            HIDDEN.lock().unwrap().push(root.0 as isize);
            // Whatever goes wrong: a window that nobody has taken over is seen again. Its program waits for an answer to it.
            let h = root.0 as isize;
            util::thread("unhide", move || {
                std::thread::sleep(PATIENCE + Duration::from_secs(1));
                back(h);
            });
        }
    }
}
/// Those that are out of sight and not yet taken over.
static HIDDEN: Mutex<Vec<isize>> = Mutex::new(vec![]);
/// So long what is in a window may take to come, on a PC that is busy.
const PATIENCE: Duration = Duration::from_secs(4);
/// It is taken off the list. True: it was on it.
fn taken(h: isize) -> bool {
    let mut all = HIDDEN.lock().unwrap();
    let n = all.len();
    all.retain(|x| *x != h);
    all.len() != n
}
/// Seen again, if it was us who hid it and ours has not come in its place.
fn back(h: isize) {
    if taken(h) {
        hide(hwnd(h), false);
    }
}
/// If the bar ended while ours was open, the window of Windows is still there, unseen, and its program waits for ever.
fn orphans() {
    unsafe extern "system" fn look(h: HWND, _: LPARAM) -> BOOL {
        let (bits, mut alpha, mut how) = ((WS_EX_LAYERED | WS_EX_TRANSPARENT).0, 255u8, LAYERED_WINDOW_ATTRIBUTES_FLAGS(0));
        unsafe {
            if IsWindowVisible(h).as_bool() && GetWindowLongW(h, GWL_EXSTYLE) as u32 & bits == bits && class(h) == "#32770"
                && GetLayeredWindowAttributes(h, None, Some(&mut alpha), Some(&mut how)).is_ok() && how.contains(LWA_ALPHA) && alpha == 0 && read(h).is_some() {
                hide(h, false);
            }
        }
        true.into()
    }
    let _ = unsafe { EnumWindows(Some(look), LPARAM(0)) };
}
/// With Shift held the one of Windows is wanted.
fn kept() -> bool {
    unsafe { GetAsyncKeyState(VK_SHIFT.0 as i32) < 0 }
}
/// Look out for such windows of other programs, or not any more.
pub fn watch(on: bool) {
    static THREAD: Mutex<Option<u32>> = Mutex::new(None);
    let mut thread = THREAD.lock().unwrap();
    if on == thread.is_some() {
        return;
    }
    if let Some(t) = thread.take() {
        let _ = unsafe { PostThreadMessageW(t, WM_QUIT, WPARAM(0), LPARAM(0)) };
        return;
    }
    let (say, hear) = std::sync::mpsc::channel();
    util::thread("dialogs", move || unsafe {
        orphans();
        let hooks = [EVENT_OBJECT_CREATE, EVENT_OBJECT_SHOW].map(|e| SetWinEventHook(e, e, None, Some(hook), 0, 0, WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS));
        let _ = say.send(GetCurrentThreadId());
        let mut m = MSG::default();
        while GetMessageW(&mut m, None, 0, 0).as_bool() {
            DispatchMessageW(&m);
        }
        hooks.into_iter().for_each(|h| _ = UnhookWinEvent(h));
    });
    *thread = hear.recv().ok();
}
fn hide(h: HWND, on: bool) -> bool {
    unsafe {
        let bits = (WS_EX_LAYERED | WS_EX_TRANSPARENT).0 as i32;
        let ex = GetWindowLongW(h, GWL_EXSTYLE);
        SetWindowLongW(h, GWL_EXSTYLE, if on { ex | bits } else { ex & !bits });
        // Of a program with more rights than ours nothing can be changed.
        !on || SetLayeredWindowAttributes(h, COLORREF(0), 0, LWA_ALPHA).is_ok()
    }
}

/// A window of that class came up in another program. If it is for opening or saving files, ours takes its place.
fn instead(h: HWND) {
    let (h, shift) = (h.0 as isize, kept());
    util::thread("choose", move || {
        // What is in it may come a moment after the window itself.
        let since = Instant::now();
        let d = loop {
            if shift {
                return back(h);
            }
            if let Some(d) = read(hwnd(h)) {
                break d;
            }
            // One that is seen is something else if it does not say by now what it is. One that we have hidden has such a field.
            let hidden = HIDDEN.lock().unwrap().contains(&h);
            if since.elapsed() > if hidden { PATIENCE } else { Duration::from_millis(600) } || !unsafe { IsWindow(Some(hwnd(h))) }.as_bool() {
                return back(h);
            }
            std::thread::sleep(Duration::from_millis(10));
        };
        // From here on it is up to what is chosen.
        taken(h);
        if !d.hide(true) {
            return;
        }
        let owner = unsafe { GetWindow(d.window, GW_OWNER) }.unwrap_or_default();
        let mut start = d.place();
        while start.is_none() && since.elapsed() < Duration::from_millis(500) {
            std::thread::sleep(Duration::from_millis(30));
            start = d.place();
        }
        let (kinds, kind) = if d.folder { Default::default() } else { d.kinds() };
        if d.save {
            let (mut name, mut kind) = (text(d.field), kind);
            loop {
                let Some(said) = ask(&Ask { folder: false, many: false, save: Some((&name, kind)), kinds: &kinds, start: start.as_deref(), of: h }) else {
                    d.hide(false);
                    return;
                };
                let Some((path, as_kind, replace)) = saved(&said) else {
                    d.press(IDCANCEL);
                    break;
                };
                if d.save(&path, as_kind, replace) {
                    break;
                }
                // It was not to be replaced after all, or cannot be there: once more, with the same name.
                let p = PathBuf::from(&path);
                (name, kind) = (p.file_name().unwrap_or_default().to_string_lossy().into_owned(), as_kind);
                start = p.parent().map(Path::to_path_buf).filter(|p| p.is_dir()).or(start);
            }
            if !owner.is_invalid() {
                wins::activate(owner.0 as isize);
            }
            return;
        }
        match ask(&Ask { folder: d.folder, many: !d.folder, save: None, kinds: &kinds, start: start.as_deref(), of: h }) {
            Some(all) => d.answer(&all),
            None => {
                d.hide(false);
                return;
            }
        }
        let said = Instant::now();
        while d.there() && said.elapsed() < Duration::from_millis(2500) {
            std::thread::sleep(Duration::from_millis(40));
        }
        // It did not take that: whoever sits there is to see why.
        if d.there() {
            d.hide(false);
        } else if !owner.is_invalid() {
            wins::activate(owner.0 as isize);
        }
    });
}

/// Programs first, and everything else on request.
pub fn anything() -> Option<Option<String>> {
    one(&[(tr("Apps"), "*.exe;*.com;*.bat;*.cmd;*.msc;*.cpl;*.lnk"), (tr("Files"), "*.*")])
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn what_the_window_of_windows_says_is_understood() {
        assert_eq!(kind("Pictures (*.png;*.jpg)").as_deref(), Some("Pictures|*.png;*.jpg"));
        assert_eq!(kind("Web (new) (*.htm, *.html)").as_deref(), Some("Web (new)|*.htm;*.html"));
        assert_eq!((kind("All files").as_deref(), kind("(*.txt)").as_deref()), (Some("All files|*.*"), Some("*.txt|*.txt")));
        let said = |a: &[&str]| saved(&a.iter().map(|s| s.to_string()).collect::<Vec<_>>());
        assert_eq!(said(&["C:\\a!.txt", "|2!"]), Some(("C:\\a!.txt".into(), 2, true)));
        assert_eq!((said(&["C:\\a", "|0"]).map(|s| s.2), said(&[]), said(&["C:\\a"])), (Some(false), None, None));
        assert_eq!(place("Address: C:\\Windows"), Some(PathBuf::from("C:\\Windows")));
        assert_eq!(place("Adres: D:\\a b"), Some(PathBuf::from("D:\\a b")));
        assert_eq!(names(&["C:\\x\\a b.txt".into(), "C:\\x\\c.txt".into()]), "\"a b.txt\" \"c.txt\"");
    }
}
