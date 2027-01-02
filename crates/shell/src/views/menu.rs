//! Right-click menus.
use crate::search;
use crate::state::*;
use crate::ui::*;
use smooth_compose::painter::Shared;
use smooth_core::start::{Pin, Tile};
use smooth_core::i18n::tr;
use smooth_core::rect;
use smooth_core::removal::{self, Remove};
use smooth_core::stash::StashKind;

struct Item {
    glyph: char,
    label: String,
    act: Act,
    bad: bool,
}
const ROW: f32 = 34.0;
const GAP: f32 = 9.0;
/// Marks a line that only says something.
const QUESTION: char = ' ';
/// Leaves the place of the icon empty.
const NONE: char = '\0';

/// Names what the uninstaller belongs to, which may be more than the app that was clicked.
pub fn question(st: &State, id: &str) -> String {
    let name = match st.app(id).map(|a| &a.remove) {
        Some(Remove::Entry(e)) => removal::title(&st.app_name(id), e),
        _ => st.app_name(id),
    };
    tr("Uninstall {}?").replace("{}", &name)
}
fn items(st: &State, monitor: isize, m: &Menu) -> Vec<Option<Item>> {
    let i = |glyph, label: &str, act| Some(Item { glyph, label: label.into(), act, bad: false });
    let bad = |glyph, label: &str, act| Some(Item { glyph, label: label.into(), act, bad: true });
    match m {
        Menu::App(id) => {
            let t = st.tasks.iter().find(|t| t.id == *id);
            let windows = st.windows_on(id, monitor).len();
            let open = windows > 0;
            let game = id.starts_with("steam:");
            let mut v = vec![];
            if open && !game {
                v.push(i(g::ADD, tr("New window"), Act::NewWindow(id.clone())));
            } else if !open {
                v.push(i(g::WINDOW, tr("Open"), Act::Launch(id.clone())));
            }
            if !game {
                v.push(i(g::SHIELD, tr("Run as administrator"), Act::Admin(id.clone())));
            }
            v.extend(search::place(st, id).map(|(glyph, label, act)| i(glyph, label, act)));
            if windows > 1 {
                // The way to them without a mouse to hover with.
                v.push(i(g::APPS, tr("All windows"), Act::Windows(id.clone())));
            }
            v.push(None);
            v.push(if t.is_some_and(|t| t.pinned) { i(g::UNPIN, tr("Unpin from the bar"), Act::Unpin(id.clone())) } else { i(g::PIN, tr("Pin to the bar"), Act::Pin(id.clone())) });
            v.push(if st.cfg.bar.icons.contains_key(id) { i(g::RESTART, tr("Original icon"), Act::ResetIcon(id.clone())) } else { i(g::PICTURE, tr("Change icon…"), Act::ChooseIcon(id.clone())) });
            v.push(i(g::HIDE, tr("Hide from the bar"), Act::HideApp(id.clone())));
            if open {
                v.push(None);
                v.push(i(g::CLOSE, if windows > 1 { tr("Close all windows") } else { tr("Close") }, Act::CloseApp(id.clone())));
                // Explorer is also the desktop.
                if !id.eq_ignore_ascii_case(smooth_core::tasks::EXPLORER) {
                    v.push(bad(g::STOP, tr("End task"), Act::EndTask(id.clone())));
                }
            }
            v
        }
        Menu::Todo(n) => {
            use smooth_core::config::{Repeat, TodoSort};
            let (n, today) = (*n, st.today());
            let Some(t) = st.todos.get(n) else { return vec![] };
            let set = |f: fn(&mut smooth_core::store::Todo)| Act::TodoSet(n, std::rc::Rc::new(f));
            let due = |days: i64| Act::TodoSet(n, std::rc::Rc::new(move |t| t.due = Some(today.add(days))));
            let mark = |on: bool, glyph: char| if on { g::CHECK } else { glyph };
            let mut v = vec![
                i(g::EDIT, tr("Rename"), Act::TodoRename(n)),
                i(g::STAR, if t.star { tr("Not important") } else { tr("Important") }, set(|t| t.star ^= true)),
                None,
                i(mark(t.due == Some(today), g::CLOCK), tr("Today"), due(0)),
                i(mark(t.due == Some(today.add(1)), g::CLOCK), tr("Tomorrow"), due(1)),
                i(mark(t.due == Some(today.add(7)), g::CLOCK), tr("In a week"), due(7)),
            ];
            if t.due.is_some() {
                v.push(i(g::CLOSE, tr("No date"), set(|t| t.due = None)));
            }
            v.push(None);
            v.push(i(mark(t.repeat == Repeat::Daily, g::RESTART), tr("Every day"), set(|t| t.repeat = if t.repeat == Repeat::Daily { Repeat::Never } else { Repeat::Daily })));
            v.push(i(mark(t.repeat == Repeat::Weekly, g::RESTART), tr("Every week"), set(|t| t.repeat = if t.repeat == Repeat::Weekly { Repeat::Never } else { Repeat::Weekly })));
            if st.cfg.home.todo_sort == TodoSort::Own {
                // What dragging does, for the keyboard.
                let order = smooth_core::todo::order(&st.todos, TodoSort::Own);
                let at = order.iter().position(|o| *o == n).unwrap_or(0);
                let beside = |to: Option<usize>| to.and_then(|k| order.get(k).copied()).filter(|o| st.todos[*o].star == t.star);
                let moves: Vec<_> = [(beside(at.checked_sub(1)), g::UP, tr("Move up")), (beside(Some(at + 1)), g::DOWN, tr("Move down"))].into_iter().filter_map(|(to, gl, l)| Some(i(gl, l, Act::TodoMove(n, to?)))).collect();
                if !moves.is_empty() {
                    v.push(None);
                    v.extend(moves);
                }
            }
            v.extend([None, bad(g::DELETE, tr("Delete"), Act::TodoDelete(n))]);
            v
        }
        Menu::StartFolder(id) => {
            vec![i(g::FOLDER, tr("Open folder"), Act::StartTile(Tile::Folder(*id))), i(g::EDIT, tr("Rename"), Act::EditFolder(*id)), i(g::APPS, tr("Ungroup"), Act::Ungroup(*id))]
        }
        Menu::StartApp(id) => {
            let [run, pins, gone] = search::with_app(st, id);
            let mut v = vec![i(g::WINDOW, tr("Open"), Act::Launch(id.clone()))];
            v.extend(run.into_iter().map(|(glyph, label, act)| i(glyph, label, act)));
            v.push(None);
            let start = st.start_pins();
            if let Some(f) = st.start_folder().filter(|f| f.apps.contains(id)) {
                v.push(i(g::BACK, tr("Move out of folder"), Act::MoveOut(f.id, id.clone())));
            } else if start.0.iter().any(|p| matches!(p, Pin::App(a) if a == id)) {
                // What dragging does, for the keyboard.
                v.extend(start.folders().take(4).map(|f| i(g::FOLDER, &tr("Move to {}").replacen("{}", &f.name, 1), Act::Group(id.clone(), Tile::Folder(f.id)))));
                if let Some(next) = start.neighbour(id) {
                    v.push(i(g::ADD, &tr("New folder with {}").replacen("{}", &st.app_name(next), 1), Act::Group(id.clone(), Tile::App(next.into()))));
                }
            }
            v.extend(pins.into_iter().map(|(glyph, label, act)| i(glyph, label, act)));
            let hidden = st.cfg.bar.start_hidden.contains(id);
            v.push(if hidden { i(g::SHOW, tr("Show in Start"), Act::StartHide(id.clone(), false)) } else { i(g::HIDE, tr("Hide from Start"), Act::StartHide(id.clone(), true)) });
            for g in &st.cfg.bar.start_groups {
                let (inside, name, app) = (g.apps.contains(id), g.name.clone(), id.clone());
                let act = Act::Set(std::rc::Rc::new(move |c: &mut smooth_core::config::Config| {
                    if !inside {
                        c.bar.start_hidden.retain(|h| *h != app);
                    }
                    if let Some(g) = c.bar.start_groups.iter_mut().find(|g| g.name == name) {
                        g.apps.retain(|a| *a != app);
                        if !inside {
                            g.apps.push(app.clone());
                        }
                    }
                }));
                v.push(i(if inside { g::CHECK } else { g::ADD }, &g.name, act));
            }
            if !gone.is_empty() {
                v.push(None);
                v.extend(gone.into_iter().map(|(glyph, label, act)| bad(glyph, label, act)));
            }
            v
        }
        Menu::Uninstall(id) => {
            // The question comes first, right under the pointer, so a second click hits nothing.
            let first = Item { glyph: QUESTION, label: question(st, id), act: Act::None, bad: false };
            vec![Some(first), None, bad(g::DELETE, tr("Uninstall"), Act::Uninstall(id.clone())), i(g::CLOSE, tr("Cancel"), Act::None)]
        }
        Menu::File(path) => {
            vec![i(g::WINDOW, tr("Open"), Act::Url(path.clone())), i(g::FOLDER, tr("Show in folder"), Act::Reveal(path.clone())), i(g::COPY, tr("Copy the path"), Act::Copy(path.clone()))]
        }
        Menu::Bar => {
            let mut v = vec![];
            v.extend([
                i(g::SETTINGS, tr("Settings"), Act::Open(What::Settings(Page::General))),
                i(g::APPS, tr("What is on the bar"), Act::Open(What::Settings(Page::Islands))),
                None,
            ]);
            v.extend(crate::tools::TOOLS[..crate::tools::IN_MENU].iter().map(|t| i(t.glyph, tr(t.name), Act::Run(t.line.into(), false))));
            v.extend([None, i(g::FOLDER, tr("Files"), Act::Files), i(g::SPEED, tr("Task Manager"), Act::Tasks)]);
            if st.general().terminal {
                v.push(i(g::PROMPT, crate::parts::TERMINAL_NAME, Act::Terminal));
            }
            if st.general().notepad {
                v.push(i(g::NOTE, crate::parts::NOTEPAD_NAME, Act::Notepad));
            }
            if !st.permanent.active {
                v.push(i(g::RESTART, tr("Restart Explorer"), Act::RestartExplorer));
            }
            if !st.permanent.fixed() {
                v.extend([None, i(g::CLOSE, tr("Quit"), Act::Quit)]);
            }
            v
        }
        Menu::Language => {
            let now = st.cfg.general.language.as_str();
            let line = |code: &str, label: &str| {
                let chosen = code.to_string();
                let act = Act::Set(std::rc::Rc::new(move |c: &mut smooth_core::config::Config| c.general.language = chosen.clone()));
                i(if now == code { g::CHECK } else { NONE }, label, act)
            };
            let mut v = vec![line(smooth_core::i18n::AUTO, tr("Auto"))];
            v.extend(smooth_core::i18n::locales().iter().map(|l| line(l.code, l.name())));
            v
        }
        Menu::Power => {
            let mut v = vec![i(g::LOCK, tr("Lock"), Act::Session(Session::Lock)), i(g::MOON, tr("Sleep"), Act::Session(Session::Sleep))];
            if st.hibernates {
                v.push(i(g::HIBERNATE, tr("Hibernate"), Act::Session(Session::Hibernate)));
            }
            v.extend([
                i(g::SIGN_OUT, tr("Sign out"), Act::Session(Session::SignOut)),
                None,
                i(g::RESTART, tr("Restart"), Act::Session(Session::Restart)),
                i(g::POWER, tr("Shut down"), Act::Session(Session::ShutDown)),
            ]);
            v
        }
        Menu::System => {
            let tools = |from: usize, to: usize| crate::tools::TOOLS[from..to].iter().map(|t| i(t.glyph, tr(t.name), Act::Run(t.line.into(), false)));
            let g = st.general();
            let mut v = vec![i(g::APPS, tr("Installed apps"), Act::Url("ms-settings:appsfeatures".into()))];
            v.extend(tools(0, crate::tools::IN_MENU - 1));
            v.push(None);
            if g.terminal {
                v.push(i(g::PROMPT, crate::parts::TERMINAL_NAME, Act::Terminal));
                v.push(i(g::SHIELD, &format!("{} ({})", crate::parts::TERMINAL_NAME, tr("Administrator")), Act::TerminalAdmin));
            } else {
                v.push(i(g::PROMPT, "Windows PowerShell", Act::Run("powershell.exe".into(), false)));
                v.push(i(g::SHIELD, &format!("Windows PowerShell ({})", tr("Administrator")), Act::Run("powershell.exe".into(), true)));
            }
            v.extend([
                None,
                i(g::SPEED, tr("Task Manager"), Act::Tasks),
                i(g::SETTINGS, tr("Windows settings"), Act::Url("ms-settings:".into())),
                i(g::FOLDER, tr("Files"), Act::Files),
                i(g::SEARCH, tr("Search"), Act::Open(What::Start)),
            ]);
            v.extend(tools(crate::tools::IN_MENU - 1, crate::tools::IN_MENU));
            v.extend([None, i(g::POWER, tr("Power"), Act::Open(What::Menu(Menu::Power))), i(g::SCREEN, tr("Show desktop"), Act::ShowDesktop)]);
            v
        }
        Menu::Tray(pid, key) => {
            let (glyph, label) = if st.cfg.bar.tray_pins.contains(key) { (g::UNPIN, tr("Unpin from the bar")) } else { (g::PIN, tr("Pin to the bar")) };
            let mut rows = vec![];
            // Its own menu is out of reach, so at least offer to bring it up.
            if let Some(n) = st.tray.iter().position(|t| t.pin_key == *key && t.stand_in.is_some()) {
                rows.push(i(g::WINDOW, tr("Open"), Act::Tray(n)));
                rows.push(i(g::RESTART, tr("Restart it to get its own menu"), Act::TrayRestart(n)));
            }
            rows.push(i(glyph, label, super::quick::toggle_pin(key.clone())));
            if let Some(pid) = pid {
                rows.push(bad(g::STOP, tr("End task"), Act::EndProcess(*pid)));
            }
            rows
        }
        Menu::Bluetooth(name) => {
            let mut v = vec![];
            if let Some(d) = st.net.devices.iter().find(|d| d.name == *name && d.audio) {
                if d.connected {
                    v.push(i(g::CLOSE, tr("Disconnect"), Act::Link(name.clone(), false)));
                    v.push(i(g::SPEAKER, tr("Play through this device"), Act::Prefer(name.clone())));
                } else {
                    v.push(i(g::BLUETOOTH, tr("Connect"), Act::Link(name.clone(), true)));
                }
                v.push(None);
            }
            v.push(i(g::SETTINGS, tr("Open Windows settings"), Act::Url("ms-settings:bluetooth".into())));
            v
        }
        Menu::Stash(id) => {
            let Some(x) = st.stash.items.iter().find(|i| i.id == *id) else { return vec![] };
            let mut v = vec![
                i(g::PASTE, tr("Paste"), Act::Paste(*id)),
                i(g::COPY, tr("Copy"), Act::StashCopy(*id)),
                i(if x.pinned { g::UNPIN } else { g::PIN }, if x.pinned { tr("Unpin") } else { tr("Keep") }, Act::StashPin(*id)),
                None,
            ];
            match &x.kind {
                StashKind::Files(f) => {
                    if let Some(f) = f.first() {
                        v.push(i(g::WINDOW, tr("Open"), Act::Url(f.clone())));
                        v.push(i(g::FOLDER, tr("Show in folder"), Act::Reveal(f.clone())));
                    }
                }
                StashKind::Text(_) if x.link().is_some() => v.extend(x.link().into_iter().flat_map(|l| [i(g::GLOBE, tr("Open link"), Act::Url(l.into())), i(g::QR, tr("QR code"), Act::StashQr(*id))])),
                StashKind::Image(p) => {
                    v.extend([i(g::WINDOW, tr("Open"), Act::Url(p.clone())), i(g::EDIT, tr("Draw on it"), Act::Edit(p.clone())), i(g::FOLDER, tr("Show in folder"), Act::Reveal(p.clone()))])
                }
                _ => {}
            }
            if v.last().is_some_and(|l| l.is_some()) {
                v.push(None);
            }
            v.push(bad(g::DELETE, tr("Delete"), Act::StashDelete(*id)));
            v
        }
    }
}

pub fn size(st: &State, sh: &Shared, ctx: Ctx, m: &Menu) -> (f32, f32) {
    let v = items(st, ctx.monitor, m);
    let w = v.iter().flatten().map(|i| sh.measure(&i.label, 13.0, if i.glyph == QUESTION { 600 } else { 400 }, None).0 - if i.glyph == QUESTION { 28.0 } else { 0.0 });
    let w = w.fold(120.0, f32::max).min(320.0);
    (w.ceil() + 68.0, v.iter().map(|i| if i.is_some() { ROW } else { GAP }).sum::<f32>() + 14.0)
}

pub fn draw(ui: &mut Ui, m: &Menu) {
    let c = ui.c;
    let mut a = ui.p.area().inset(7.0, 7.0);
    for i in items(ui.st, ui.ctx.monitor, m) {
        let Some(i) = i else {
            let r = a.cut_top(GAP);
            ui.p.fill(rect(r.x + 8.0, r.cy() - 0.5, r.w - 16.0, 1.0), 0.0, c.line);
            continue;
        };
        let r = a.cut_top(ROW);
        if i.glyph == QUESTION {
            ui.text(&i.label, r.inset(11.0, 0.0), 13.0, 600, c.text);
            continue;
        }
        ui.spot(r, &i.label, 11.0, i.act);
        let mut q = r.inset(11.0, 0.0);
        let col = if i.bad { c.bad } else { c.text };
        let place = q.cut_left(16.0);
        if i.glyph != NONE {
            ui.p.icon(i.glyph, place, 14.0, if i.bad { c.bad } else { c.dim });
        }
        q.cut_left(12.0);
        ui.text(&i.label, q, 13.0, 400, col);
    }
}
