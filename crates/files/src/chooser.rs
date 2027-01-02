#![allow(unsafe_op_in_unsafe_fn)]
//! The file manager as the window in which a file or a folder is chosen: for the Run window of the bar, and in the place of
//! that of Windows when another program asks. What was chosen goes to whoever started it, a line for each. For a file that is to
//! be saved there is a field for its name, and the last line is a bar, the kind, and `!` if another file is to be replaced.
use crate::*;
use std::{cell::Cell, io::Write, sync::LazyLock};
use ui::{pal, rc, sc};
use windows_sys::Win32::System::Diagnostics::Debug::MessageBeep;
use windows_sys::Win32::Graphics::Gdi::{CreateSolidBrush, SetBkColor, SetTextColor, DT_CENTER, DT_LEFT, DeleteObject, GetDC, GetTextExtentPoint32W, HDC, HFONT, MapWindowPoints, ReleaseDC, SelectObject, SetBkMode, TRANSPARENT};

const FLAG: &str = "--pick";
/// The fields and buttons, and the same gap between them and on every side of them (DIP).
const FIELD: i32 = 30;
const GAP: i32 = 8;
/// How high the strip with the buttons is (DIP), with the line above it.
pub(crate) const STRIP: i32 = FIELD + 2 * GAP + 1;
const WATCH: usize = 0x5043;
const FRAME: usize = 0x5044;
const BEGIN: usize = 0x5045;

struct How {
    folder: bool,
    many: bool,
    /// Not to open one: the name it is to have, as the program suggests it.
    save: Option<String>,
    /// The kind that is shown at first.
    kind: usize,
    /// What the kinds of files are called, and the patterns of each.
    kinds: Vec<(String, Vec<String>)>,
    /// The window it is for. When that goes, so does this one.
    of: isize,
}
static HOW: LazyLock<Option<How>> = LazyLock::new(|| read(winrust_common::launch::args()).inspect(|h| KIND.store(h.kind, Relaxed)));
/// Which of the kinds is shown.
static KIND: AtomicUsize = AtomicUsize::new(0);
thread_local! {
    static HOT: Cell<Option<Part>> = const { Cell::new(None) };
    static DOWN: Cell<Option<Part>> = const { Cell::new(None) };
    /// The field for the name, the font and the ground it has, and the file that was last taken from the list.
    static NAME: Cell<HWND> = const { Cell::new(ptr::null_mut()) };
    static DRESS: Cell<(isize, isize)> = const { Cell::new((0, 0)) };
    static TAKEN: std::cell::RefCell<Option<PathBuf>> = const { std::cell::RefCell::new(None) };
}

/// `--pick=open|folder|save`, `--pick-many`, `--pick-of=<window>`, `--pick-kinds=<name>|*.a;*.b|<name>|*.*`, `--pick-kind=<number>`,
/// `--pick-name=<name>`.
fn read(args: impl Iterator<Item = String>) -> Option<How> {
    let mut how = How { folder: false, many: false, save: None, kind: 0, kinds: vec![], of: 0 };
    let (mut asked, mut name) = (None, String::new());
    for a in args {
        let Some(a) = a.strip_prefix(FLAG) else { continue };
        if let Some(k) = a.strip_prefix('=') { asked = Some(k.to_string()); }
        else if a == "-many" { how.many = true; }
        else if let Some(h) = a.strip_prefix("-of=") { how.of = h.parse().unwrap_or(0); }
        else if let Some(n) = a.strip_prefix("-name=") { name = n.to_string(); }
        else if let Some(k) = a.strip_prefix("-kind=") { how.kind = k.parse().unwrap_or(0); }
        else if let Some(k) = a.strip_prefix("-kinds=") {
            let all: Vec<&str> = k.split('|').collect();
            how.kinds = all.as_chunks::<2>().0.iter().map(|[name, p]| (name.trim().to_string(), p.split(';').map(|p| p.trim().to_lowercase()).filter(|p| !p.is_empty()).collect())).collect();
        }
    }
    let asked = asked?;
    how.folder = asked == "folder";
    how.save = (asked == "save").then_some(name);
    how.kind = how.kind.min(how.kinds.len().saturating_sub(1));
    Some(how)
}
pub(crate) fn is_flag(arg: &str) -> bool { arg.starts_with(FLAG) }
pub(crate) fn on() -> bool { HOW.is_some() }

/// Is a file of that name one of those asked for? Folders always are.
pub(crate) fn shows(name: &str) -> bool {
    let Some(how) = &*HOW else { return true };
    !how.folder && how.kinds.get(KIND.load(Relaxed)).is_none_or(|k| fits(name, &k.1))
}
fn fits(name: &str, patterns: &[String]) -> bool {
    let name = name.to_lowercase();
    patterns.is_empty() || patterns.iter().any(|p| p == "*" || p == "*.*" || like(name.as_bytes(), p.as_bytes()))
}
/// `*` is anything and `?` one letter.
fn like(name: &[u8], p: &[u8]) -> bool {
    match (p.first(), name.first()) {
        (None, n) => n.is_none(),
        (Some(b'*'), _) => (0..=name.len()).any(|i| like(&name[i..], &p[1..])),
        (Some(b'?'), Some(_)) => like(&name[1..], &p[1..]),
        (Some(a), Some(b)) if a == b => like(&name[1..], &p[1..]),
        _ => false,
    }
}

/// What an ending this pattern asks for: `.txt` of `*.txt`.
fn ending(pattern: &str) -> Option<&str> {
    pattern.strip_prefix('*').filter(|e| e.len() > 1 && e.starts_with('.') && !e.contains(['*', '?']))
}
/// The name with the ending of a kind, unless it has one of that already. `old`: an ending of that kind is taken away first.
fn ended(name: &str, kind: &[String], old: Option<&[String]>) -> String {
    let lower = name.to_lowercase();
    let Some(new) = kind.first().and_then(|p| ending(p)) else { return name.into() };
    if kind.iter().filter_map(|p| ending(p)).any(|e| lower.ends_with(e)) { return name.into(); }
    let was = old.into_iter().flatten().filter_map(|p| ending(p)).find(|e| lower.ends_with(e)).map_or(0, str::len);
    format!("{}{new}", name.get(..name.len() - was).unwrap_or(name))
}
/// What was typed as a name, in this folder. None: no file can be called that.
fn named(typed: &str, here: &Path) -> Option<PathBuf> {
    let t = typed.trim().trim_matches('"').trim();
    let p = Path::new(t);
    let last = if p.is_absolute() && here.join(p).is_dir() { "" } else { p.file_name()?.to_str()? };
    if t.is_empty() || last.contains(['<', '>', ':', '"', '|', '?', '*']) || t.ends_with(['\\', '/']) && !p.is_dir() { return None; }
    Some(here.join(p)).filter(|p| p.is_absolute())
}
fn typed() -> String {
    let e = NAME.get();
    if e.is_null() { return String::new(); }
    let mut b = [0u16; 1024];
    let n = unsafe { GetWindowTextW(e, b.as_mut_ptr(), 1024) }.max(0) as usize;
    String::from_utf16_lossy(&b[..n])
}
fn kind_now(how: &How) -> &[String] { how.kinds.get(KIND.load(Relaxed)).map_or(&[], |k| &k.1) }
/// Into the field, with all of it selected but the ending.
unsafe fn write_name(name: &str) {
    let e = NAME.get();
    SetWindowTextW(e, w(name).as_ptr());
    let stem = Path::new(name).file_stem().map_or(0, |s| s.to_string_lossy().encode_utf16().count());
    SendMessageW(e, 0x00B1, 0, stem as isize); // EM_SETSEL
}
/// The field lies where the strip has its place for it. As a layer it lets the ground through, glass or not.
unsafe fn lay_name(h: HWND, name: RECT) {
    let Some(first) = HOW.as_ref().and_then(|w| w.save.as_ref()) else { return };
    let at = rc(name.left + sc(36), (name.top + name.bottom - sc(18)) / 2, name.right - sc(10), (name.top + name.bottom + sc(18)) / 2);
    if NAME.get().is_null() {
        let e = CreateWindowExW(0, w("EDIT").as_ptr(), ptr::null(), WS_CHILD | ES_AUTOHSCROLL as u32, 0, 0, 0, 0, h, 0x5046 as _, GetModuleHandleW(ptr::null()), ptr::null());
        if e.is_null() { return; }
        NAME.set(e);
        SendMessageW(e, 0x00C5, 1000, 0); // EM_LIMITTEXT
        winrust_common::caret::smooth(e);
        write_name(first);
        SetTimer(h, BEGIN, 30, None);
    }
    let (e, (font, _)) = (NAME.get(), DRESS.get());
    let mut is: RECT = std::mem::zeroed();
    GetWindowRect(e, &mut is);
    MapWindowPoints(ptr::null_mut(), h, &mut is as *mut RECT as *mut POINT, 2);
    if (is.left, is.top, is.right, is.bottom) != (at.left, at.top, at.right, at.bottom) {
        // another size or another scale
        let new = ui::font(13, 400, winrust_common::style::ui_face());
        SendMessageW(e, WM_SETFONT, new as usize, 1);
        if font != 0 { DeleteObject(font as _); }
        DRESS.set((new as isize, DRESS.get().1));
        SetWindowPos(e, ptr::null_mut(), at.left, at.top, at.right - at.left, at.bottom - at.top, SWP_NOACTIVATE | SWP_SHOWWINDOW);
        // Written while there was less room, it has scrolled: from its first letter again.
        let (mut from, mut to) = (0u32, 0u32);
        SendMessageW(e, 0x00B0, &mut from as *mut u32 as usize, &mut to as *mut u32 as isize); // EM_GETSEL
        SendMessageW(e, 0x00B1, 0, 0); // EM_SETSEL
        SendMessageW(e, 0x00B7, 0, 0); // EM_SCROLLCARET
        SendMessageW(e, 0x00B1, from as usize, to as isize);
    }
    winrust_common::frost::field(e, winrust_common::frost::on(h), ui::pill(), pal().bg, winrust_common::frost::bars());
}
/// A file that is clicked gives its name.
unsafe fn take_name() {
    if let [one] = &picked().0[..] && TAKEN.with_borrow(|t| t.as_ref() != Some(one)) {
        write_name(&one.file_name().unwrap_or_default().to_string_lossy());
        TAKEN.set(Some(one.clone()));
    }
}
/// The name is taken, or says where to go, or is none.
unsafe fn save(h: HWND) {
    let Some(how) = &*HOW else { return };
    let Some(path) = named(&typed(), &cur_dir()) else {
        MessageBeep(0x30);
        SetFocus(NAME.get());
        return;
    };
    if path.is_dir() {
        write_name(how.save.as_deref().unwrap_or(""));
        return go(h, path);
    }
    // Windows gives it the ending of the kind if it has none. So that is the file that would be replaced.
    let full = path.file_name().map(|n| path.with_file_name(if Path::new(n).extension().is_some() { n.to_string_lossy().into_owned() } else { ended(&n.to_string_lossy(), kind_now(how), None) })).unwrap_or(path);
    let there = full.exists();
    if there {
        let title = t!("Файл уже существует", "File already exists", ar: "الملف موجود مسبقًا", ja: "ファイルは既に存在します", pt: "O arquivo já existe", zh: "文件已存在", cs: "Soubor již existuje", es: "El archivo ya existe", de: "Datei ist bereits vorhanden", fr: "Le fichier existe déjà", tr: "Dosya zaten var", tw: "檔案已存在", ko: "파일이 이미 있습니다", uk: "Файл уже існує", pl: "Plik już istnieje");
        let replace = t!("Заменить", "Replace", ar: "استبدال", ja: "置き換える", pt: "Substituir", zh: "替换", cs: "Nahradit", es: "Reemplazar", de: "Ersetzen", fr: "Remplacer", tr: "Değiştir", tw: "取代", ko: "바꾸기", uk: "Замінити", pl: "Zastąp");
        let lines = [full.to_string_lossy().into_owned()];
        let (said, _) = ask_box::show(h, &ask_box::Ask { title: "Smooth Desktop", heading: title, lines: &lines, check: None, buttons: &[replace, ask_box::cancel_label()], first: 1 });
        if said != Some(0) { SetFocus(NAME.get()); return; }
    }
    done(h, &[full, PathBuf::from(format!("|{}{}", KIND.load(Relaxed), if there { "!" } else { "" }))]);
}

/// What the list has selected: files, and folders.
fn picked() -> (Vec<PathBuf>, Vec<PathBuf>) {
    let (_, _, paths) = listing::selected();
    let dirs: std::collections::HashSet<PathBuf> = ST.with_borrow(|st| st.rows.iter().filter(|r| r.dir).map(|r| exact::row_path(&st.dir, &r.name)).collect());
    let (folders, files) = paths.into_iter().partition(|p| dirs.contains(p));
    (files, folders)
}
/// What would be answered now.
fn answer() -> Vec<PathBuf> {
    let Some(how) = &*HOW else { return vec![] };
    let (files, folders) = picked();
    if !how.folder { return if how.many || files.len() == 1 { files } else { vec![] }; }
    let here = cur_dir();
    if folders.len() == 1 { folders } else if here.is_absolute() && !this_pc(&here) { vec![here] } else { vec![] }
}
unsafe fn done(h: HWND, paths: &[PathBuf]) {
    let mut out = std::io::stdout();
    for p in paths { let _ = writeln!(out, "{}", p.to_string_lossy()); }
    let _ = out.flush();
    PostMessageW(h, WM_CLOSE, 0, 0);
}
/// Enter or a double click. Folders are left: those open as always.
pub(crate) unsafe fn opened(h: HWND, items: Vec<(PathBuf, bool)>) -> Vec<(PathBuf, bool)> {
    let (folders, files): (Vec<_>, Vec<_>) = items.into_iter().partition(|i| i.1);
    let Some(how) = &*HOW else { return folders };
    if how.save.is_some() {
        if let [(one, _)] = &files[..] {
            write_name(&one.file_name().unwrap_or_default().to_string_lossy());
            save(h);
        }
        return folders;
    }
    if !files.is_empty() && !how.folder && (how.many || files.len() == 1) {
        done(h, &files.into_iter().map(|f| f.0).collect::<Vec<_>>());
        return vec![];
    }
    folders
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Part { Kind, Cancel, Open }
/// Where they are in a strip of that size, and the field with the name before them. `kind`: how wide the field for the kind of
/// files is, or 0.
fn parts(strip: RECT, kind: i32) -> ([(Part, RECT); 3], RECT) {
    let (top, tall) = (strip.bottom - sc(GAP) - sc(FIELD), sc(FIELD));
    let mut right = strip.right - sc(GAP);
    let mut next = |w: i32| { let r = rc(right - w, top, right, top + tall); right -= w + sc(GAP); r };
    let (open, cancel) = (next(sc(84)), next(sc(76)));
    let kind = if kind > 0 { next(kind.min((strip.right - strip.left) / 3)) } else { rc(0, 0, 0, 0) };
    ([(Part::Open, open), (Part::Cancel, cancel), (Part::Kind, kind)], rc(strip.left + sc(GAP), top, right, top + tall))
}
/// As wide as the longest name of a kind, with its arrow.
fn kind_width() -> i32 {
    thread_local!(static WIDE: Cell<(i32, i32)> = const { Cell::new((0, 0)) });
    let (at, known) = WIDE.get();
    if at == sc(96) { return known; }
    let Some(how) = HOW.as_ref().filter(|w| w.kinds.len() > 1) else { return 0 };
    let wide = unsafe {
        let (dc, f) = (GetDC(ptr::null_mut()), ui::font(13, 400, winrust_common::style::ui_face()) as HFONT);
        let old = SelectObject(dc, f);
        let wide = how.kinds.iter().map(|k| { let (mut z, t) = (SIZE { cx: 0, cy: 0 }, w(&k.0)); GetTextExtentPoint32W(dc, t.as_ptr(), t.len() as i32 - 1, &mut z); z.cx }).max().unwrap_or(0);
        SelectObject(dc, old);
        DeleteObject(f);
        ReleaseDC(ptr::null_mut(), dc);
        (wide + sc(44)).clamp(sc(96), sc(220))
    };
    WIDE.set((sc(96), wide));
    wide
}
unsafe fn strip(h: HWND) -> RECT {
    let (c, nav, mut r) = (split::client(h), ui::NAVWND.get() as HWND, std::mem::zeroed::<RECT>());
    // beside the pane, if there is one
    if !nav.is_null() && GetWindowRect(nav, &mut r) != 0 { MapWindowPoints(ptr::null_mut(), h, &mut r as *mut RECT as *mut POINT, 2); }
    rc(r.right.max(0), c.bottom - sc(STRIP), c.right, c.bottom)
}
unsafe fn part_at(h: HWND, lp: LPARAM) -> Option<Part> {
    let (x, y) = (lp as i16 as i32, (lp >> 16) as i16 as i32);
    parts(strip(h), kind_width()).0.into_iter().find(|(_, r)| ui::inside(r, x, y)).map(|p| p.0)
}

/// The strip below the files, in the look of the one above them: what is chosen, which kind of files is shown, and the two buttons.
pub(crate) unsafe fn paint(h: HWND, dc: HDC, strip: RECT) {
    let Some(how) = &*HOW else { return };
    if how.save.is_some() {
        lay_name(h, parts(strip, kind_width()).1);
        take_name();
    }
    ui::frame_begin();
    let make = |size, face: &str| ui::font(size, 400, face) as HFONT;
    let (body, signs, arrow) = (make(13, winrust_common::style::ui_face()), make(14, winrust_common::style::icon_face()), make(9, winrust_common::style::icon_face()));
    let old = SelectObject(dc, body);
    SetBkMode(dc, TRANSPARENT as i32);
    let (chosen, folders) = if how.save.is_some() { (named(&typed(), &cur_dir()).into_iter().collect(), vec![]) } else { (answer(), picked().1) };
    let (all, name) = parts(strip, kind_width());
    // On glass these are of ice as the tiles of the bar above, and the one that answers is the brightest.
    let iced = winrust_common::ice::on();
    let round = sc(if iced { 14 } else { 8 });
    // as calm as the tab in front, which has the same colour
    let calm = if iced { ui::mix(pal().bg, pal().text, 0.13) } else { ui::mix(pal().bg, pal().accent, 0.5) };
    for (key, (part, r)) in (3100..).zip(all) {
        if r.right <= r.left { continue; }
        let can = part != Part::Open || !chosen.is_empty() || !folders.is_empty();
        let base = match part { Part::Open if can => calm, _ => ui::pill() };
        ui::fill(dc, r, base, round);
        if can { ui::glow(dc, key, r, base, ui::mix(base, pal().text, if part == Part::Open { 0.14 } else { 0.08 }), round, HOT.get() == Some(part)); }
        ui::ice(dc, r, round, match part { Part::Open if can => 0.75, _ if can => 0.5, _ => ui::FAINT });
        let ink = if can { pal().text } else { ui::off() };
        let label = match part {
            Part::Kind => {
                SelectObject(dc, arrow);
                ui::text(dc, "\u{E70D}", rc(r.right - sc(26), r.top, r.right - sc(6), r.bottom), pal().dim, DT_CENTER);
                SelectObject(dc, body);
                ui::text(dc, &how.kinds[KIND.load(Relaxed).min(how.kinds.len() - 1)].0, rc(r.left + sc(12), r.top, r.right - sc(28), r.bottom), ink, DT_LEFT);
                continue;
            }
            Part::Cancel => t!("Отмена", "Cancel", ar: "إلغاء الأمر", ja: "キャンセル", pt: "Cancelar", zh: "取消", es: "Cancelar", tw: "取消", uk: "Скасувати", de: "Abbrechen", fr: "Annuler", tr: "İptal", pl: "Anuluj"),
            Part::Open if how.folder => t!("Выбрать", "Select", ar: "تحديد", ja: "選択", pt: "Selecionar", zh: "选择", es: "Elegir", tw: "選擇", uk: "Вибрати", de: "Auswählen", fr: "Choisir", tr: "Seç", pl: "Wybierz"),
            Part::Open if how.save.is_some() => t!("Сохранить", "Save", ar: "حفظ", ja: "保存", pt: "Salvar", zh: "保存", cs: "Uložit", es: "Guardar", tw: "儲存", ko: "저장", uk: "Зберегти", de: "Speichern", fr: "Enregistrer", tr: "Kaydet", pl: "Zapisz"),
            Part::Open => t!("Открыть", "Open", ar: "فتح", ja: "開く", pt: "Abrir", zh: "打开", es: "Abrir", tw: "開啟", uk: "Відкрити", de: "Öffnen", fr: "Ouvrir", tr: "Aç", pl: "Otwórz"),
        };
        ui::text(dc, label, rc(r.left + sc(8), r.top, r.right - sc(8), r.bottom), ink, DT_CENTER);
    }
    ui::fill(dc, name, ui::pill(), round);
    ui::ice(dc, name, round, 0.2);
    SelectObject(dc, signs);
    ui::text(dc, if how.folder { "\u{E8B7}" } else { "\u{E8A5}" }, rc(name.left + sc(8), name.top, name.left + sc(32), name.bottom), if chosen.is_empty() { pal().dim } else { pal().accent }, DT_CENTER);
    SelectObject(dc, body);
    let what = match &chosen[..] {
        _ if how.save.is_some() => String::new(), // the field says it
        [] => if how.folder { t!("Выберите папку", "Choose a folder", ar: "اختر مجلدًا", ja: "フォルダーを選択", pt: "Escolha uma pasta", zh: "请选择文件夹", es: "Elige una carpeta", tw: "請選擇資料夾", uk: "Виберіть папку", de: "Ordner auswählen", fr: "Choisissez un dossier", tr: "Klasör seçin", pl: "Wybierz folder") } else { t!("Выберите файл", "Choose a file", ar: "اختر ملفًا", ja: "ファイルを選択", pt: "Escolha um arquivo", zh: "请选择文件", es: "Elige un archivo", tw: "請選擇檔案", uk: "Виберіть файл", de: "Datei auswählen", fr: "Choisissez un fichier", tr: "Dosya seçin", pl: "Wybierz plik") }.to_string(),
        [one] => one.file_name().map_or_else(|| one.to_string_lossy().into(), |n| n.to_string_lossy().into_owned()),
        many => format!("{}:  {}", ui::items_text(many.len()), many.iter().take(12).filter_map(|p| p.file_name()).map(|n| n.to_string_lossy()).collect::<Vec<_>>().join(", ")),
    };
    ui::text(dc, &what, rc(name.left + sc(38), name.top, name.right - sc(14), name.bottom), if chosen.is_empty() { pal().dim } else { pal().text }, DT_LEFT);
    SelectObject(dc, old);
    for f in [body, signs, arrow] { DeleteObject(f); }
    if ui::BUSY.get() { winrust_common::frames::next(h, FRAME); } else { KillTimer(h, FRAME); }
}

unsafe fn press(h: HWND, part: Part) {
    let Some(how) = &*HOW else { return };
    match part {
        Part::Cancel => { PostMessageW(h, WM_CLOSE, 0, 0); }
        Part::Open if how.save.is_some() => save(h),
        Part::Open => {
            let all = answer();
            if !all.is_empty() { return done(h, &all); }
            if let [dir] = &picked().1[..] { go(h, dir.clone()); }
        }
        Part::Kind => {
            let m = CreatePopupMenu();
            for (i, k) in how.kinds.iter().enumerate() { menu::item(m, i + 1, "", &k.0, i == KIND.load(Relaxed)); }
            let mut r = parts(strip(h), kind_width()).0[2].1;
            MapWindowPoints(h, ptr::null_mut(), &mut r as *mut RECT as *mut POINT, 2);
            let to = menu::under(Some((r, false)), || menu::track(h, m));
            DestroyMenu(m);
            let was = KIND.load(Relaxed);
            if to > 0 && KIND.swap(to as usize - 1, Relaxed) != to as usize - 1 {
                if how.save.is_some() {
                    let (old, name) = (how.kinds.get(was).map(|k| &k.1[..]), typed());
                    if !name.trim().is_empty() && Path::new(&name).extension().is_some() { write_name(&ended(&name, kind_now(how), old)); }
                }
                reload_kept(h);
            }
        }
    }
}

/// Before the window sees a message. An answer: it was for the strip.
pub(crate) unsafe fn before(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> Option<LRESULT> {
    if m == WM_CTLCOLOREDIT && !NAME.get().is_null() && lp as HWND == NAME.get() {
        SetTextColor(wp as HDC, pal().text);
        SetBkColor(wp as HDC, ui::pill());
        let (font, was) = DRESS.get();
        if was != 0 { DeleteObject(was as _); }
        DRESS.set((font, CreateSolidBrush(ui::pill()) as isize));
        return Some(DRESS.get().1);
    }
    ours(h, m, wp, lp).then_some(0)
}
unsafe fn ours(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> bool {
    let Some(how) = HOW.as_ref().filter(|_| !split::is_half()) else { return false };
    let dirty = || { InvalidateRect(h, &strip(h), 0); };
    match m {
        WM_CREATE if how.of != 0 => {
            // It belongs to the window it is for, and so it is always above that one and the program behind it, which can
            // neither be used nor put away until this is answered.
            if IsWindow(how.of as HWND) != 0 { SetWindowLongPtrW(h, GWLP_HWNDPARENT, how.of); }
            SetTimer(h, WATCH, 700, None);
            false
        }
        WM_TIMER if wp == WATCH => { if IsWindow(how.of as HWND) == 0 { PostMessageW(h, WM_CLOSE, 0, 0); } true }
        WM_TIMER if wp == BEGIN => { KillTimer(h, BEGIN); SetFocus(NAME.get()); true }
        // the button is dim without a name
        WM_COMMAND if (wp >> 16) == 0x0300 && lp as HWND == NAME.get() && lp != 0 => { dirty(); true }
        WM_TIMER if wp == FRAME => { KillTimer(h, FRAME); dirty(); true }
        WM_MOUSEMOVE => {
            let hot = part_at(h, lp);
            if HOT.replace(hot) != hot {
                dirty();
                use windows_sys::Win32::UI::Input::KeyboardAndMouse::{TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent};
                TrackMouseEvent(&mut TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: h, dwHoverTime: 0 });
            }
            hot.is_some()
        }
        0x02A3 => { if HOT.take().is_some() { dirty(); } false } // WM_MOUSELEAVE
        WM_LBUTTONDOWN => match part_at(h, lp) { Some(p) => { DOWN.set(Some(p)); SetCapture(h); true } None => false },
        WM_LBUTTONUP => match DOWN.take() {
            Some(p) => { ReleaseCapture(); if part_at(h, lp) == Some(p) { press(h, p); } true }
            None => false,
        },
        _ => false,
    }
}
/// Esc leaves without an answer, where it would do nothing else. In the field for the name Enter saves.
pub(crate) unsafe fn escape(h: HWND, msg: &MSG) -> bool {
    if on() && !h.is_null() && msg.message == WM_KEYDOWN && !msg.hwnd.is_null() && msg.hwnd == NAME.get() {
        match msg.wParam {
            0x0D => { save(h); return true; }
            0x1B => { PostMessageW(h, WM_CLOSE, 0, 0); return true; }
            _ => return false, // what the keys do with files is not meant here
        }
    }
    if !on() || h.is_null() || msg.message != WM_KEYDOWN || msg.wParam != 0x1B || ui::searching() || focus_is_text_input(h) { return false; }
    PostMessageW(h, WM_CLOSE, 0, 0);
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn what_was_asked_for_is_read_from_the_command_line() {
        let args = |a: &[&str]| read(a.iter().map(|s| s.to_string()).collect::<Vec<_>>().into_iter());
        assert!(args(&["x.exe", "--files", "C:\\"]).is_none());
        let how = args(&["--files", "C:\\", "--pick=open", "--pick-many", "--pick-of=42", "--pick-kinds=Pictures|*.PNG;*.jp?g|All|*.*"]).unwrap();
        assert!((how.folder, how.many, how.of, how.kinds.len()) == (false, true, 42, 2));
        assert!(fits("a.Png", &how.kinds[0].1) && fits("b.jpeg", &how.kinds[0].1) && !fits("a.png.txt", &how.kinds[0].1) && fits("none", &how.kinds[1].1));
        let how = args(&["--pick=save", "--pick-name=a b.txt", "--pick-kind=7", "--pick-kinds=Text|*.txt|All|*.*"]).unwrap();
        assert_eq!((how.save.as_deref(), how.kind, how.folder), (Some("a b.txt"), 1, false));
        assert!(args(&["--pick=folder"]).unwrap().folder && is_flag("--pick-many") && !is_flag("--new-window"));
    }
    #[test]
    fn a_name_gets_the_ending_of_its_kind() {
        let k = |p: &[&str]| p.iter().map(|p| p.to_string()).collect::<Vec<_>>();
        let (png, jpg, all) = (k(&["*.png"]), k(&["*.jpg", "*.jpeg"]), k(&["*.*"]));
        assert_eq!(ended("a", &png, None), "a.png");
        assert_eq!(ended("a.PNG", &png, None), "a.PNG");
        assert_eq!(ended("a.b.png", &jpg, Some(&png)), "a.b.jpg");
        assert_eq!(ended("a.JPEG", &png, Some(&jpg)), "a.png");
        assert_eq!(ended("v1.2", &png, Some(&jpg)), "v1.2.png");
        assert_eq!(ended("a.png", &all, Some(&png)), "a.png");
    }
    #[test]
    fn what_is_typed_is_a_file_in_this_folder_or_a_path() {
        let here = std::env::temp_dir();
        assert_eq!(named(" \"a b.txt\" ", &here), Some(here.join("a b.txt")));
        assert_eq!(named("sub\\a.txt", &here), Some(here.join("sub\\a.txt")));
        assert_eq!(named("C:\\x\\a.txt", &here), Some(PathBuf::from("C:\\x\\a.txt")));
        assert_eq!(named("C:\\", &here), Some(PathBuf::from("C:\\")), "a place to go to");
        for no in ["", "  ", "a?.txt", "a:b", "<x>", "nothing\\"] { assert_eq!(named(no, &here), None, "{no}"); }
        assert_eq!(named("a.txt", Path::new("::{20D04FE0}")), None, "no folder");
    }
}
