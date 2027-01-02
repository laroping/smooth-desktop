//! What the keys, the menus and the buttons do. Whatever opens a window of its own is done without holding on to the state.
use crate::keys::*;
use crate::marks::Mark;
use crate::paint::Hot;
use crate::text::{Encoding, Ends, Kind};
use crate::*;
use rust_explorer::shared_menu::{self, Row};
use windows_sys::Win32::Globalization::{GetDateFormatEx, GetTimeFormatEx, DATE_SHORTDATE, TIME_NOSECONDS};
use windows_sys::Win32::System::DataExchange::IsClipboardFormatAvailable;

/// The text as it was searched last, and where the word is in it.
pub(crate) struct Sought {
    folded: Vec<u16>,
    case: bool,
    what: Vec<u16>,
    places: Vec<usize>,
}
/// In the place of the number of the one that is marked: so many were replaced.
pub const DONE: usize = usize::MAX;

unsafe fn edit_now() -> Option<Edit> {
    with(|a| a.edit()).flatten()
}
/// May the text be changed?
unsafe fn free() -> bool {
    with(|a| a.pages.now().is_some_and(|p| !p.binary && p.rest.is_none())) == Some(true)
}

pub(crate) unsafe fn command(h: HWND, c: usize) {
    if ASKING.get() {
        return;
    }
    match c {
        NEW => {
            with(|a| a.add(h));
            shown(h);
        }
        OPEN => {
            let folder = with(|a| a.pages.now().and_then(|p| p.path.as_ref()?.parent().map(Path::to_path_buf))).flatten();
            let files = dialog::open(h as isize, folder.as_deref(), &kind(tr("Text"), "*.txt"), &kind(tr("All files"), "*.*"));
            open(h, files);
        }
        SAVE | SAVE_AS => {
            if let Some(i) = with(|a| a.pages.at()) {
                save(h, i, c == SAVE_AS);
            }
        }
        CLOSE => {
            if let Some(i) = with(|a| a.pages.at()) {
                close(h, i);
            }
        }
        NEXT_TAB | TAB_BEFORE => {
            if let Some(i) = with(|a| a.pages.step(c == TAB_BEFORE)) {
                go(h, i);
            }
        }
        FIND => strip(h, Strip::Find),
        REPLACE => strip(h, Strip::Replace),
        LINE => strip(h, Strip::Line),
        keys::NEXT | BEFORE => {
            if with(|a| a.fields[0]).is_some_and(|f| said(f).is_empty()) || with(|a| a.strip) == Some(Strip::Line) {
                strip(h, Strip::Find);
            } else {
                seek(h, Some(c == BEFORE));
            }
        }
        WRAP => wrap(h),
        LARGER | SMALLER => {
            if let Some(z) = with(|a| a.kept.zoom) {
                zoom(h, keys::zoom(z, c == LARGER));
            }
        }
        MENU => menu(h, Hot::File),
        BOLD => sign(h, Mark::Bold),
        ITALIC => sign(h, Mark::Italic),
        STRUCK => sign(h, Mark::Struck),
        LINK => sign(h, Mark::Link),
        PLAIN => sign(h, Mark::Plain),
        BULLETS => sign(h, Mark::Bullets),
        NUMBERS => sign(h, Mark::Numbers),
        _ if (HEADING..=HEADING + 3).contains(&c) => sign(h, Mark::Heading(c - HEADING)),
        _ if (TABLE + 2..=TABLE + 6).contains(&c) => sign(h, Mark::Table(c - TABLE)),
        _ if (SIZE + 8..=SIZE + 72).contains(&c) => size(h, (c - SIZE) as i32),
        _ if (TAB + 1..=TAB + 9).contains(&c) => {
            if let Some(i) = with(|a| a.pages.digit(c - TAB)) {
                go(h, i);
            }
        }
        _ if (ENCODING..ENCODING + 5).contains(&c) => change(h, |p| {
            let new = Encoding::all()[c - ENCODING];
            let other = new != p.encoding;
            p.encoding = new;
            other
        }),
        _ if (ENDS..ENDS + 3).contains(&c) => change(h, |p| {
            let new = Ends::ALL[c - ENDS];
            let other = new != p.ends || p.mixed.is_some();
            (p.ends, p.mixed) = (new, None);
            other
        }),
        _ if (ZOOM + 50..=ZOOM + 500).contains(&c) => zoom(h, (c - ZOOM) as i32),
        _ => written(h, c),
    }
}

/// What is done to the text itself.
unsafe fn written(h: HWND, c: usize) {
    let (Some(e), free) = (edit_now(), free()) else { return };
    edit::stop(e.0);
    match c {
        COPY => e.copy(),
        ALL => e.mark(0, e.len()),
        _ if !free => {}
        UNDO | REDO => {
            e.undo(c == REDO);
            // back at what is in the file there is nothing to save
            with(|a| {
                if let Some(p) = a.pages.now_mut() {
                    p.anchors = Default::default();
                    if p.known.as_ref().is_some_and(|k| k.len() == e.len() && *k == e.text()) {
                        e.set_changed(false);
                    }
                }
            });
        }
        CUT => e.cut(),
        PASTE => e.paste(),
        DELETE => {
            let (from, to) = e.marked();
            e.put(from, to, &[]);
        }
        DATE => {
            let (from, to) = e.marked();
            e.put(from, to, &now());
        }
        _ => {}
    }
    look_soon(h);
}

/// The time and the day, as this user writes them.
fn now() -> Vec<u16> {
    let (mut time, mut day) = ([0u16; 80], [0u16; 80]);
    unsafe {
        let t = GetTimeFormatEx(null(), TIME_NOSECONDS, null(), null(), time.as_mut_ptr(), 80).max(1) as usize;
        let d = GetDateFormatEx(null(), DATE_SHORTDATE, null(), null(), day.as_mut_ptr(), 80, null()).max(1) as usize;
        [&time[..t - 1], &[32], &day[..d - 1]].concat()
    }
}

/// An encoding or the ends of lines: `f` says whether it is another one now.
unsafe fn change(h: HWND, f: impl FnOnce(&mut Page) -> bool) {
    with(|a| {
        let p = a.pages.now_mut().filter(|p| !p.binary && p.rest.is_none())?;
        // a new file only remembers how it is to be written
        p.turned |= f(p) && p.path.is_some();
        Some(())
    });
    look_now(h, false);
    around(h, true, true);
}

unsafe fn wrap(h: HWND) {
    let Some(now) = edit_now() else { return };
    edit::stop(now.0);
    // the same line stays at the top
    let first = now.first();
    with(|a| {
        a.kept.wrap ^= true;
        for p in a.pages.iter_mut() {
            p.edit.wrap(a.kept.wrap);
            p.anchors = Default::default();
        }
    });
    now.to_top(first);
    look_now(h, false);
    all_again(h);
}
unsafe fn zoom(h: HWND, to: i32) {
    let Some(now) = edit_now() else { return };
    edit::stop(now.0);
    let first = now.first();
    with(|a| {
        a.kept.zoom = to;
        a.pages.all().iter().for_each(|p| p.edit.zoom(to));
    });
    now.to_top(first);
    around(h, false, true);
}

/// The size of the letters, in every tab.
unsafe fn size(h: HWND, to: i32) {
    with(|a| {
        a.kept.size = to;
        for e in a.pages.all().iter().map(|p| p.edit).collect::<Vec<_>>() {
            a.dress_page(e);
        }
    });
    all_again(h);
}

/// Puts the signs of Markdown into the lines that are marked, or takes them out, in one step that can be taken back.
unsafe fn sign(h: HWND, mark: Mark) {
    let (Some(e), true) = (edit_now(), free()) else { return };
    edit::stop(e.0);
    let (from, to) = e.marked();
    // the whole lines; one that is longer than that is no line anybody gives a heading
    const FAR: usize = 20_000;
    let start = from.saturating_sub(FAR);
    let before = e.slice(start, from);
    let first = before.iter().rposition(|c| *c == 13).map_or(start, |i| start + i + 1);
    let after = e.slice(to, to + FAR);
    let last = to + after.iter().position(|c| *c == 13).unwrap_or(after.len());
    let old = e.slice(first, last);
    let new = marks::change(&old, (from - first, to - first), mark);
    if new.new != old {
        e.put(first, last, &new.new);
    }
    e.mark(first + new.from, first + new.to);
    look_soon(h);
}

pub(crate) unsafe fn go(h: HWND, i: usize) {
    if with(|a| i < a.pages.len() && a.pages.at() != i) == Some(true) {
        with(|a| a.pages.go(i));
        shown(h);
        if with(|a| a.strip) != Some(Strip::None) {
            strip(h, Strip::None);
        }
    }
}

/// Which tab has this file.
pub(crate) fn open_at(a: &mut App, path: &Path) -> Option<usize> {
    a.pages.all().iter().position(|p| p.path.as_ref().is_some_and(|o| file::same(o, path)))
}

/// What could not be opened, and why.
pub(crate) type Late = Vec<(PathBuf, String)>;

/// The files it was started with, before the window is shown.
pub(crate) unsafe fn open_first(h: HWND, files: Vec<PathBuf>) -> Late {
    files.into_iter().filter_map(|f| load(h, &f).err().map(|e| (f, e))).collect()
}
pub(crate) unsafe fn complain(h: HWND, late: Late) {
    for (f, why) in late {
        let name = f.file_name().unwrap_or(f.as_os_str()).to_string_lossy().into_owned();
        ask(h, &tr("{} could not be opened").replace("{}", &name), &[f.to_string_lossy().into_owned(), why], &["OK"]);
    }
}
pub(crate) unsafe fn open(h: HWND, files: Vec<PathBuf>) {
    let mut late = vec![];
    for f in files {
        if let Some(i) = with(|a| open_at(a, &f)).flatten() {
            go(h, i);
        } else if !elsewhere(h, &f) {
            match load(h, &f) {
                Ok(()) => shown(h),
                Err(why) => late.push((f, why)),
            }
        }
    }
    complain(h, late);
}

/// A file in a tab of its own, or in the one that is empty. A large one comes later.
unsafe fn load(h: HWND, path: &Path) -> Result<(), String> {
    let size = file::size(path);
    if size > file::MOST {
        return Err(tr("It is larger than {} MB").replace("{}", &(file::MOST >> 20).to_string()));
    }
    let ready = if size <= SMALL { Some(file::read(path).map_err(|e| file::why(&e))?) } else { None };
    let id = with(|a| match a.pages.now().filter(|p| p.untouched()) {
        Some(p) => Some(p.id),
        None => a.add(h),
    }).flatten().ok_or_else(String::new)?;
    with(|a| {
        if let Some(p) = a.page(id) {
            p.path = Some(path.to_path_buf());
        }
        if let Some((t, stamp)) = ready {
            a.fill(h, id, t, stamp);
        } else if let Some(p) = a.page(id) {
            p.rest = Some((vec![], 0));
            p.edit.locked(true);
            let (path, h) = (path.to_path_buf(), h as isize);
            std::thread::spawn(move || {
                let came = Box::into_raw(Box::new(Came { id, what: file::read(&path) }));
                if PostMessageW(h as HWND, WM_CAME, came as usize, 0) == 0 {
                    drop(Box::from_raw(came));
                }
            });
        }
    });
    Ok(())
}
pub(crate) unsafe fn came(h: HWND, c: Came) {
    match c.what {
        Ok((t, stamp)) => {
            with(|a| a.fill(h, c.id, t, stamp));
            look_now(h, true);
            all_again(h);
        }
        Err(e) => {
            let Some((i, path)) = with(|a| {
                let i = a.pages.all().iter().position(|p| p.id == c.id)?;
                let p = a.pages.iter_mut().nth(i)?;
                p.rest = None;
                Some((i, p.path.take()?))
            }).flatten() else { return };
            if with(|a| a.pages.len()) == Some(1) {
                if let Some(e) = edit_now() {
                    e.locked(false);
                }
                shown(h);
            } else {
                close(h, i);
            }
            complain(h, vec![(path, file::why(&e))]);
        }
    }
}

/// Closes a tab, after a question where something in it is not saved. The last one takes the window with it.
pub(crate) unsafe fn close(h: HWND, i: usize) {
    if ASKING.get() || !settled(h, i) {
        return;
    }
    if with(|a| a.pages.len()) == Some(1) {
        with(|a| a.pages.now_mut().map(|p| {
            p.edit.set_changed(false);
            (p.turned, p.dirty) = (false, false);
        }));
        PostMessageW(h, WM_CLOSE, 0, 0);
        return;
    }
    let gone = with(|a| {
        let gone = a.pages.close(i)?;
        a.moves.forget(gone.id);
        a.hot = Hot::None;
        Some(gone)
    }).flatten();
    shown(h);
    if let Some(p) = gone {
        DestroyWindow(p.edit.0);
    }
}
/// Nothing in this tab is lost when it goes: it is saved, or the user does not want it.
unsafe fn settled(h: HWND, i: usize) -> bool {
    look_now(h, false);
    let Some(Some((dirty, name, path))) = with(|a| a.pages.all().get(i).map(|p| (p.dirty, p.name(), p.path.clone()))) else { return false };
    if !dirty {
        return true;
    }
    go(h, i);
    let lines: Vec<String> = path.iter().map(|p| p.to_string_lossy().into_owned()).collect();
    match ask(h, &tr("Save the changes to {}?").replace("{}", &name), &lines, &[tr("Save"), tr("Don't save"), tr("Cancel")]) {
        Some(0) => save(h, i, false),
        Some(1) => true,
        _ => false,
    }
}
pub(crate) unsafe fn may_end(h: HWND) -> bool {
    !ASKING.get() && (0..with(|a| a.pages.len()).unwrap_or(0)).all(|i| settled(h, i))
}

fn kind(name: &str, ending: &str) -> String {
    format!("{name} ({ending})")
}
/// Says whether the file is written. If not, everything is as it was, and the user knows why.
pub(crate) unsafe fn save(h: HWND, i: usize, other: bool) -> bool {
    let Some(Some((id, old, name, binary, coming, was))) = with(|a| a.pages.all().get(i).map(|p| (p.id, p.path.clone(), p.name(), p.binary, p.rest.is_some(), p.stamp))) else { return false };
    // nothing in such a one can have changed
    if coming || binary && !other {
        return false;
    }
    let path = match &old {
        Some(p) if !other => p.clone(),
        _ => {
            let name = if old.is_some() { name } else { format!("{name}.txt") };
            let chosen = dialog::save(h as isize, &name, old.as_ref().and_then(|p| p.parent()), &kind(tr("Text"), "*.txt"), &kind(tr("All files"), "*.*"));
            let Some(p) = chosen else { return false };
            p
        }
    };
    let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
    let shown_path = path.to_string_lossy().into_owned();
    if old.as_ref() == Some(&path) && was.is_some() && file::stamp(&path).is_some_and(|s| Some(s) != was) {
        let heading = tr("Another program changed {}").replace("{}", &name);
        if ask(h, &heading, std::slice::from_ref(&shown_path), &[tr("Overwrite"), tr("Cancel")]) != Some(0) {
            return false;
        }
    }
    let bytes = loop {
        let Some(Some((bytes, encoding))) = with(|a| a.page(id).map(|p| (text::write(&p.edit.text(), p.encoding, p.ends, p.mixed.as_ref(), p.hidden), p.encoding))) else { return false };
        if let Some(b) = bytes {
            break b;
        }
        // what has no place in the old encoding has one in Unicode
        let better = if matches!(encoding.kind, Kind::Page(_)) { text::NEW } else { Encoding { kind: Kind::Utf16Le, mark: true } };
        let heading = tr("Some characters do not exist in {}").replace("{}", encoding.name());
        let button = tr("Save as {}").replace("{}", better.name());
        if encoding == better || ask(h, &heading, std::slice::from_ref(&shown_path), &[&button, tr("Cancel")]) != Some(0) {
            return false;
        }
        with(|a| a.page(id).map(|p| p.encoding = better));
    };
    let wait = SetCursor(LoadCursorW(null_mut(), IDC_WAIT));
    let done = file::save(&path, &bytes);
    SetCursor(wait);
    match done {
        Ok(stamp) => {
            with(|a| a.page(id).map(|p| {
                if p.mixed.is_some() {
                    p.mixed = text::read(&bytes).mixed;
                }
                (p.path, p.stamp, p.news, p.turned) = (Some(path), stamp, false, false);
                p.edit.set_changed(false);
                let n = p.edit.len();
                p.known = (n <= KNOWN).then(|| p.edit.text());
                p.dirty = false;
            }));
            arrange(h);
            named(h);
            all_again(h);
            true
        }
        Err(e) => {
            let lines = [shown_path, file::why(&e)];
            let again = ask(h, &tr("{} could not be saved").replace("{}", &name), &lines, &[tr("Save as…"), tr("Cancel")]);
            again == Some(0) && save(h, i, true)
        }
    }
}

/// Did another program write to one of the files? Asked when the window comes to the front, by a thread: a disk may be slow.
pub(crate) unsafe fn ask_disk(h: HWND) {
    let Some(files) = with(|a| a.pages.all().iter().filter(|p| p.stamp.is_some() && !p.news && p.rest.is_none()).filter_map(|p| Some((p.id, p.path.clone()?))).collect::<Vec<_>>()) else { return };
    if files.is_empty() {
        return;
    }
    let h = h as isize;
    std::thread::spawn(move || {
        for (id, path) in files {
            let found = Box::into_raw(Box::new(file::stamp(&path)));
            if PostMessageW(h as HWND, WM_STAMP, id, found as isize) == 0 {
                drop(Box::from_raw(found));
            }
        }
    });
}
pub(crate) unsafe fn stamped(h: HWND, id: usize, found: Option<file::Stamp>) {
    let news = with(|a| {
        let p = a.page(id)?;
        let was = p.stamp?;
        // it may have been saved here since then
        if found == Some(was) || p.news || file::stamp(p.path.as_ref()?) == Some(was) {
            return None;
        }
        if found.is_some() {
            p.news = true;
        } else {
            // it is gone: what is here is all there is of it
            (p.stamp, p.turned) = (None, true);
        }
        Some(())
    });
    if news.flatten().is_some() {
        arrange(h);
        look_now(h, false);
        all_again(h);
    }
}
pub(crate) unsafe fn read_again(h: HWND) {
    let Some(Some((id, e, path))) = with(|a| a.pages.now().and_then(|p| Some((p.id, p.edit, p.path.clone()?)))) else { return };
    let read = if file::size(&path) > file::MOST { Err(tr("It is larger than {} MB").replace("{}", &(file::MOST >> 20).to_string())) } else { file::read(&path).map_err(|e| file::why(&e)) };
    match read {
        Ok((t, stamp)) => {
            edit::stop(e.0);
            let (at, (from, to)) = (e.scrolled().at, e.marked());
            with(|a| a.fill(h, id, t, stamp));
            arrange(h);
            e.mark(from, to);
            e.scroll_to(at);
            look_now(h, true);
            all_again(h);
        }
        Err(why) => complain(h, vec![(path, why)]),
    }
}
pub(crate) unsafe fn leave(h: HWND) {
    with(|a| a.pages.now_mut().map(|p| {
        (p.news, p.turned) = (false, true);
        p.stamp = p.path.as_ref().and_then(|p| file::stamp(p));
    }));
    arrange(h);
    look_now(h, false);
    all_again(h);
}

/// What is written in a field.
unsafe fn said(field: HWND) -> Vec<u16> {
    let mut units = vec![0u16; GetWindowTextLengthW(field).max(0) as usize + 1];
    let n = GetWindowTextW(field, units.as_mut_ptr(), units.len() as i32).max(0) as usize;
    units.truncate(n);
    units
}

pub(crate) unsafe fn strip(h: HWND, to: Strip) {
    let Some(Some((was, [find, _], e))) = with(|a| Some((a.strip, a.fields, a.edit()?))) else { return };
    // a word that is marked is what one wants to find
    let (from, end) = e.marked();
    let word = if matches!(to, Strip::Find | Strip::Replace) && from < end && end - from <= 200 { e.slice(from, end) } else { vec![] };
    let word = Some(word).filter(|w| !w.is_empty() && !w.contains(&13));
    if to == Strip::Line || was == Strip::Line {
        SetWindowTextW(find, wide("").as_ptr());
    }
    with(|a| {
        a.strip = to;
        (a.found, a.sought) = (None, None);
        a.hot = Hot::None;
        a.empty = [said(a.fields[0]).is_empty(), said(a.fields[1]).is_empty()];
    });
    if let Some(w) = word {
        let w: Vec<u16> = w.into_iter().chain([0]).collect();
        SetWindowTextW(find, w.as_ptr());
    }
    arrange(h);
    all_again(h);
    if to == Strip::None {
        SetFocus(e.0);
    } else {
        SetFocus(find);
        SendMessageW(find, EM_SETSEL as u32, 0, -1);
        if to != Strip::Line {
            seek(h, None);
        }
    }
    UpdateWindow(h);
}
pub(crate) unsafe fn typed(h: HWND) {
    let Some((strip, fields, empty)) = with(|a| (a.strip, a.fields, a.empty)) else { return };
    let now = fields.map(|f| said(f).is_empty());
    with(|a| a.empty = now);
    if strip == Strip::Find || strip == Strip::Replace {
        // only the first field is looked for
        if with(|a| a.sought.as_ref().is_some_and(|s| s.what == find::folded(&said(a.fields[0]), a.case))) != Some(true) {
            seek(h, None);
        }
    }
    if now != empty {
        all_again(h);
    }
}
pub(crate) unsafe fn turn_case(h: HWND) {
    with(|a| {
        a.case ^= true;
        a.sought = None;
    });
    seek(h, None);
    all_again(h);
}

/// Marks a place where the word is: the next one or the one before, or, while it is being typed, the nearest from the caret on.
unsafe fn seek(h: HWND, back: Option<bool>) {
    let Some(Some((e, field, case))) = with(|a| Some((a.edit()?, a.fields[0], a.case))) else { return };
    let what = find::folded(&said(field), case);
    let (from, to) = e.marked();
    let found = with(|a| {
        if what.is_empty() {
            (a.sought, a.found) = (None, None);
            return None;
        }
        if a.sought.as_ref().is_none_or(|s| s.case != case) {
            a.sought = Some(Sought { folded: find::folded(&e.text(), case), case, what: vec![], places: vec![] });
        }
        let s = a.sought.as_mut()?;
        if s.what != what {
            s.places = find::all(&s.folded, &what).collect();
            s.what = what;
        }
        let i = find::step(&s.places, if back.is_some() { (from, to) } else { (from, from) }, back == Some(true));
        a.found = Some((i.map_or(0, |i| i + 1), s.places.len()));
        i.map(|i| (s.places[i], s.places[i] + s.what.len()))
    }).flatten();
    if let Some((from, to)) = found {
        e.show(from, to);
    } else if back.is_none() {
        e.mark(from, from);
    }
    all_again(h);
}
pub(crate) unsafe fn replace(h: HWND, all: bool) {
    let Some(Some((e, fields, case))) = with(|a| Some((a.edit()?, a.fields, a.case))) else { return };
    let (what, new) = (said(fields[0]), said(fields[1]));
    if what.is_empty() || !free() {
        return;
    }
    edit::stop(e.0);
    if all {
        let Some(s) = find::swap(&e.text(), &what, &new, case) else { return seek(h, Some(false)) };
        let at = e.scrolled().at;
        e.put(s.from, s.to, &s.new);
        e.mark(s.from, s.from);
        e.scroll_to(at);
        with(|a| {
            a.pages.now_mut().map(|p| p.anchors = Default::default());
            (a.sought, a.found) = (None, Some((DONE, s.count)));
        });
    } else {
        let (from, to) = e.marked();
        if to > from && to - from == what.len() && find::folded(&e.slice(from, to), case) == find::folded(&what, case) {
            e.put(from, to, &new);
            e.mark(from + new.len(), from + new.len());
            with(|a| a.sought = None);
        }
        seek(h, Some(false));
    }
    // what was found is known for the text as it is now
    WRITTEN.set(false);
    look_soon(h);
    all_again(h);
}
pub(crate) unsafe fn go_to_line(h: HWND) {
    let Some(Some((e, field))) = with(|a| Some((a.edit()?, a.fields[0]))) else { return };
    let number: String = String::from_utf16_lossy(&said(field)).chars().filter(|c| c.is_ascii_digit()).collect();
    strip(h, Strip::None);
    if let Ok(n) = number.parse::<usize>() {
        let at = find::line(&e.text(), n);
        e.show(at, at);
    }
}

unsafe fn on_screen(h: HWND, r: RECT) -> RECT {
    let mut p = POINT { x: r.left, y: r.top };
    ClientToScreen(h, &mut p);
    RECT { left: p.x, top: p.y, right: p.x + r.right - r.left, bottom: p.y + r.bottom - r.top }
}
fn row<'a>(id: usize, glyph: &'static str, label: &'a str, off: bool) -> Row<'a> {
    Row::Item { id, glyph, label, checked: false, off }
}

/// The lists of the menu row and of its buttons, with the keys for what is in them.
pub(crate) unsafe fn menu(h: HWND, what: Hot) {
    let Some(Some((r, e, kept, binary, coming))) = with(|a| {
        let p = a.pages.now()?;
        Some((a.place_of(what)?, p.edit, a.kept, p.binary, p.rest.is_some()))
    }) else { return };
    let key = |s: &str, k: &str| format!("{s}\t{k}");
    let locked = binary || coming;
    let marked = { let (from, to) = e.marked(); from < to };
    let text = IsClipboardFormatAvailable(13) != 0;
    // the texts live as long as the rows
    let words: Vec<String> = match what {
        Hot::File => vec![key(tr("New tab"), "Ctrl+T"), key(tr("Open…"), "Ctrl+O"), key(tr("Save"), "Ctrl+S"), key(tr("Save as…"), "Ctrl+Shift+S"), key(tr("Close tab"), "Ctrl+W")],
        Hot::Edit => vec![
            key(tr("Undo"), "Ctrl+Z"), key(tr("Redo"), "Ctrl+Y"), key(tr("Cut"), "Ctrl+X"), key(tr("Copy"), "Ctrl+C"), key(tr("Paste"), "Ctrl+V"),
            key(tr("Find…"), "Ctrl+F"), key(tr("Next match"), "F3"), key(tr("Replace…"), "Ctrl+H"), key(tr("Go to line…"), "Ctrl+G"),
            key(tr("Select all"), "Ctrl+A"), key(tr("Time and date"), "F5"),
        ],
        Hot::View | Hot::Gear => vec![key(tr("Wrap long lines"), "Alt+Z")],
        Hot::Heading => (1..=3).map(|n| format!("{} {n}", tr("Heading"))).collect(),
        Hot::Table => (2..=6).map(|n| format!("{n} × {n}")).collect(),
        _ => vec![],
    };
    let wrap = |label| Row::Item { id: WRAP, glyph: "\u{E751}", label, checked: kept.wrap, off: false };
    let rows: Vec<Row> = match what {
        Hot::File => vec![
            row(NEW, "\u{E710}", &words[0], false),
            row(OPEN, "\u{E838}", &words[1], false),
            Row::Sep,
            row(SAVE, "\u{E74E}", &words[2], locked),
            row(SAVE_AS, "\u{E792}", &words[3], coming),
            Row::Sep,
            row(CLOSE, "\u{E711}", &words[4], false),
        ],
        Hot::Edit => vec![
            row(UNDO, "\u{E7A7}", &words[0], locked || !e.can_undo()),
            row(REDO, "\u{E7A6}", &words[1], locked || !e.can_redo()),
            Row::Sep,
            row(CUT, "\u{E8C6}", &words[2], locked || !marked),
            row(COPY, "\u{E8C8}", &words[3], !marked),
            row(PASTE, "\u{E77F}", &words[4], locked || !text),
            row(DELETE, "\u{E74D}", tr("Delete"), locked || !marked),
            Row::Sep,
            row(FIND, "\u{E721}", &words[5], false),
            row(keys::NEXT, "\u{E70D}", &words[6], false),
            row(REPLACE, "\u{E8AB}", &words[7], locked),
            row(LINE, "\u{E8FD}", &words[8], false),
            Row::Sep,
            row(ALL, "\u{E8B3}", &words[9], false),
            row(DATE, "\u{E823}", &words[10], locked),
        ],
        Hot::View => vec![Row::Sub("\u{E8A3}", tr("Zoom"), zooms(kept.zoom)), wrap(&words[0])],
        Hot::Gear => vec![Row::Sub("\u{E8D2}", tr("Font size"), sizes(kept.size)), wrap(&words[0])],
        Hot::Heading => {
            let mut v: Vec<Row> = words.iter().enumerate().map(|(i, s)| row(HEADING + i + 1, "", s, locked)).collect();
            v.extend([Row::Sep, row(HEADING, "", tr("Normal text"), locked)]);
            v
        }
        Hot::List => vec![row(BULLETS, "", tr("Bulleted list"), locked), row(NUMBERS, "", tr("Numbered list"), locked)],
        Hot::Table => words.iter().enumerate().map(|(i, s)| row(TABLE + i + 2, "", s, locked)).collect(),
        _ => return,
    };
    let c = opened(h, &rows, r, what);
    if c != 0 {
        command(h, c);
    }
}
fn sizes(now: i32) -> Vec<Row<'static>> {
    const ALL: [(i32, &str); 9] = [(12, "12"), (13, "13"), (14, "14"), (15, "15"), (16, "16"), (18, "18"), (20, "20"), (24, "24"), (28, "28")];
    ALL.iter().map(|(z, s)| Row::Item { id: SIZE + *z as usize, glyph: "", label: s, checked: *z == now, off: false }).collect()
}
fn zooms(now: i32) -> Vec<Row<'static>> {
    const ALL: [(i32, &str); 7] = [(75, "75 %"), (100, "100 %"), (125, "125 %"), (150, "150 %"), (175, "175 %"), (200, "200 %"), (300, "300 %")];
    ALL.iter().map(|(z, s)| Row::Item { id: ZOOM + *z as usize, glyph: "", label: s, checked: *z == now, off: false }).collect()
}
/// Shows it under a button, or above it where there is no room, and gives what was chosen.
unsafe fn opened(h: HWND, rows: &[Row], button: RECT, of: Hot) -> usize {
    rust_explorer::lend::tip(h, "", RECT::default());
    with(|a| a.open = Some(of));
    all_again(h);
    let button = on_screen(h, button);
    // those at the right edge go along that
    let right = matches!(of, Hot::Gear | Hot::Zoom | Hot::Ends | Hot::Encoding);
    let c = if right { shared_menu::show(h, rows, POINT { x: 0, y: 0 }, Some(button)) } else { shared_menu::drop(h, rows, button) };
    with(|a| a.open = None);
    all_again(h);
    c.max(0) as usize
}
/// The lists behind the line below.
pub(crate) unsafe fn choose(h: HWND, what: Hot) {
    let Some(Some((r, encoding, ends, mixed, z, locked))) = with(|a| {
        let p = a.pages.now()?;
        Some((a.place_of(what)?, p.encoding, p.ends, p.mixed.is_some(), a.kept.zoom, p.binary || p.rest.is_some()))
    }) else { return };
    let item = |id, label, checked| Row::Item { id, glyph: "", label, checked, off: locked };
    let rows: Vec<Row> = match what {
        Hot::Encoding => Encoding::all().into_iter().enumerate().map(|(i, e)| item(ENCODING + i, e.name(), e == encoding)).collect(),
        Hot::Ends => Ends::ALL.into_iter().enumerate().map(|(i, e)| item(ENDS + i, e.long(), e == ends && !mixed)).collect(),
        _ => zooms(z),
    };
    let c = opened(h, &rows, r, what);
    if c != 0 {
        command(h, c);
    }
}
/// The menu of a right click on the text.
pub(crate) unsafe fn context(h: HWND, lp: LPARAM) {
    let (Some(e), free) = (edit_now(), free()) else { return };
    let (from, to) = e.marked();
    let mut p = POINT { x: i32::from(lp as i16), y: i32::from((lp >> 16) as i16) };
    if lp == -1 {
        let (x, y) = e.point_of(to);
        p = POINT { x, y: y + with(|a| a.px(20)).unwrap_or(20) };
        ClientToScreen(e.0, &mut p);
    }
    let text = IsClipboardFormatAvailable(13) != 0;
    let key = |s: &str, k: &str| format!("{s}\t{k}");
    let words = [key(tr("Undo"), "Ctrl+Z"), key(tr("Redo"), "Ctrl+Y"), key(tr("Cut"), "Ctrl+X"), key(tr("Copy"), "Ctrl+C"), key(tr("Paste"), "Ctrl+V"), key(tr("Select all"), "Ctrl+A")];
    let rows = [
        row(UNDO, "\u{E7A7}", &words[0], !free || !e.can_undo()),
        row(REDO, "\u{E7A6}", &words[1], !free || !e.can_redo()),
        Row::Sep,
        row(CUT, "\u{E8C6}", &words[2], !free || from == to),
        row(COPY, "\u{E8C8}", &words[3], from == to),
        row(PASTE, "\u{E77F}", &words[4], !free || !text),
        row(DELETE, "\u{E74D}", tr("Delete"), !free || from == to),
        Row::Sep,
        row(ALL, "\u{E8B3}", &words[5], e.len() == 0),
    ];
    let c = shared_menu::show(h, &rows, p, None);
    if c > 0 {
        command(h, c as usize);
    }
}
