//! Finding files by their names: in lists of our own, and through the index Windows already keeps. Nothing looks into a file.
use smooth_core::search::Only;
use std::cmp::Reverse;
use std::io::{BufRead, BufReader, BufWriter, Write};
use std::os::windows::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::time::Duration;
use windows::core::*;
use windows::Storage::Search::*;
use windows::Storage::*;
use windows::Win32::System::Threading::{GetCurrentThread, SetThreadPriority, THREAD_MODE_BACKGROUND_BEGIN, THREAD_PRIORITY_BELOW_NORMAL};

#[derive(Clone, Debug, PartialEq)]
pub struct Hit {
    pub name: String,
    pub path: String,
    pub folder: bool,
}

/// Files and folders under the user's profile whose name contains every word of `query`.
pub fn search(only: &Only, query: &str, max: usize) -> Result<Vec<Hit>> {
    let Some((home, names)) = home().zip(names(only, query)) else { return Ok(vec![]) };
    find(&home, &names, max)
}

/// The path that was typed or pasted, also with the quotation marks of "Copy as path" and with `%APPDATA%`.
/// Whether it is there is not asked.
pub fn typed_path(query: &str) -> Option<String> {
    let q = query.trim().trim_matches('"').trim();
    let q = if q.starts_with('%') { crate::util::expand(q) } else { q.replace('/', "\\") };
    let b = q.as_bytes();
    let there = b.len() >= 3 && b[0].is_ascii_alphabetic() && b[1] == b':' && b[2] == b'\\' || q.strip_prefix(r"\\").is_some_and(|r| r.split('\\').filter(|p| !p.is_empty()).count() >= 2);
    there.then_some(q)
}
/// What is at such a path, then what is in that folder. Of a path that is not complete: what it can become.
pub fn at(path: &str, max: usize) -> Vec<Hit> {
    let p = Path::new(path);
    let hit = |p: &Path, folder| Hit { name: p.file_name().unwrap_or(p.as_os_str()).to_string_lossy().into_owned(), path: p.to_string_lossy().into_owned(), folder };
    let here = std::fs::metadata(p).ok();
    let mut out: Vec<Hit> = here.iter().map(|m| hit(p, m.is_dir())).collect();
    let (dir, start) = match (&here, p.parent()) {
        (Some(m), _) if m.is_dir() => (p, String::new()),
        (None, Some(dir)) => (dir, p.file_name().unwrap_or_default().to_string_lossy().to_lowercase()),
        _ => return out,
    };
    let mut inside: Vec<Hit> = std::fs::read_dir(dir).into_iter().flatten().flatten()
        .filter(|e| e.file_name().to_string_lossy().to_lowercase().starts_with(&start) && e.metadata().is_ok_and(|m| m.file_attributes() & 2 == 0))
        .map(|e| hit(&e.path(), e.path().is_dir()))
        .collect();
    inside.sort_by_key(|h| (!h.folder, h.name.to_lowercase()));
    out.extend(inside);
    out.truncate(max);
    out
}

/// The names under the profile are kept in a file, not in memory: a search reads it line by line.
fn list_file() -> PathBuf {
    crate::util::data_dir().join("files.idx")
}
/// The same of all that is not under the profile: every disk that is built in. Windows indexes none of that by itself.
fn disks_file() -> PathBuf {
    crate::util::data_dir().join("disks.idx")
}
static READING: AtomicBool = AtomicBool::new(false);
/// How old the lists may get. A whole disk takes longer to read, and less happens there.
const HOME_AGE: Duration = Duration::from_secs(600);
const DISKS_AGE: Duration = Duration::from_secs(3 * 3600);
fn older(file: &Path, than: Duration) -> bool {
    let age = std::fs::metadata(file).and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok());
    age.is_none_or(|a| a > than)
}
/// Nobody reads a list while it is written.
fn write(to: &Path, names: impl FnOnce(&mut BufWriter<std::fs::File>) -> std::io::Result<()>) {
    let part = to.with_extension("part");
    let written = std::fs::File::create(&part).and_then(|f| {
        let mut w = BufWriter::new(f);
        names(&mut w)?;
        w.flush()
    });
    if written.is_ok() {
        let _ = std::fs::rename(&part, to);
    }
}

/// What programs make for themselves and nobody looks for by name.
fn junk(name: &str) -> bool {
    name.rsplit_once('.').is_some_and(|(_, e)| ["o", "obj", "rmeta", "rlib", "pdb", "ilk", "pyc", "tmp"].iter().any(|j| e.eq_ignore_ascii_case(j)))
}

/// Read the names again, in the background, where a list is too old.
pub fn warm() {
    let (mine, rest) = (older(&list_file(), HOME_AGE), older(&disks_file(), DISKS_AGE));
    if !mine && !rest || READING.swap(true, SeqCst) {
        return;
    }
    crate::util::thread("file names", move || {
        let home = home().map(PathBuf::from);
        if let Some(h) = home.as_ref().filter(|_| mine) {
            unsafe {
                let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_BELOW_NORMAL);
            }
            write(&list_file(), |w| walk(h, &[], w));
        }
        if rest {
            // Everything else that wants the disk or the processor goes first.
            unsafe {
                let _ = SetThreadPriority(GetCurrentThread(), THREAD_MODE_BACKGROUND_BEGIN);
            }
            let system = PathBuf::from(crate::util::expand("%SystemRoot%"));
            let data = PathBuf::from(crate::util::expand("%ProgramData%"));
            let not: Vec<PathBuf> = home.into_iter().chain([system, data]).collect();
            write(&disks_file(), |w| crate::stats::fixed().into_iter().try_for_each(|d| walk(Path::new(&format!("{d}:\\")), &not, w)));
        }
        READING.store(false, SeqCst);
    });
}
/// A line that begins with `>` names a folder; those after it are what is in it. `not`: folders that are left out.
fn walk(root: &Path, not: &[PathBuf], out: &mut impl Write) -> std::io::Result<()> {
    // Hidden and system.
    const SKIP: u32 = 0x2 | 0x4;
    let mut dirs = vec![root.to_path_buf()];
    while let Some(dir) = dirs.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else { continue };
        let entries: Vec<_> = entries.flatten().map(|e| (e.file_name().to_string_lossy().into_owned(), e)).collect();
        // Folders that say they only hold what can be made again, such as `target` of Rust.
        if entries.iter().any(|e| e.0 == "CACHEDIR.TAG") {
            continue;
        }
        writeln!(out, ">{}", dir.display().to_string().trim_end_matches('\\'))?;
        for (name, e) in entries {
            let Ok(m) = e.metadata() else { continue };
            if m.file_attributes() & SKIP != 0 || name.starts_with('.') || junk(&name) || ["AppData", "node_modules", "Start Menu", "__pycache__"].contains(&name.as_str()) {
                continue;
            }
            // Links are not followed, they can go round in circles.
            if m.is_dir() {
                let p = e.path();
                if not.iter().any(|n| n.as_os_str().eq_ignore_ascii_case(p.as_os_str())) {
                    continue;
                }
                dirs.push(p);
            }
            writeln!(out, "{}{}\t{name}", if m.is_dir() { 'd' } else { 'f' }, m.last_write_time() / 10_000_000)?;
        }
    }
    Ok(())
}
/// How well a name answers: the whole of it, its beginning, the beginnings of its words, or somewhere inside.
fn rank(name: &str, query: &str, words: &[String]) -> u8 {
    let stem = name.rsplit_once('.').map_or(name, |n| n.0);
    if name == query || stem == query {
        0
    } else if name.starts_with(query) {
        1
    } else if words.iter().all(|w| name.match_indices(w.as_str()).any(|(i, _)| name[..i].chars().next_back().is_none_or(|c| !c.is_alphanumeric()))) {
        2
    } else {
        3
    }
}
/// How well it answers, if it is from one of the other disks, and when it was changed.
type Key = (u8, bool, Reverse<u64>);
/// The best `max` of a list, added to those of another one. `go`: false when nobody wants to know any more.
fn pick(list: impl BufRead, only: &Only, query: &str, max: usize, disks: bool, mut found: Vec<(Key, Hit)>, go: impl Fn() -> bool) -> Vec<(Key, Hit)> {
    let words: Vec<String> = query.split_whitespace().map(str::to_lowercase).collect();
    // Without a word: the latest of that kind.
    if words.is_empty() && *only == Only::All {
        return found;
    }
    let (query, mut n) = (words.join(" "), 0u32);
    let (mut list, mut line, mut lower, mut dir) = (list, String::new(), String::new(), String::new());
    loop {
        n = n.wrapping_add(1);
        if n.is_multiple_of(4096) && !go() {
            break;
        }
        line.clear();
        if !list.read_line(&mut line).is_ok_and(|n| n > 0) {
            break;
        }
        let l = line.trim_end();
        if let Some(d) = l.strip_prefix('>') {
            dir.clear();
            dir.push_str(d);
            continue;
        }
        let Some((head, name)) = l.split_once('\t') else { continue };
        lower.clear();
        if name.is_ascii() {
            lower.push_str(name);
            lower.make_ascii_lowercase();
        } else {
            lower.extend(name.chars().flat_map(char::to_lowercase));
        }
        if !words.iter().all(|w| lower.contains(w)) || !only.fits(&lower, head.starts_with('d')) {
            continue;
        }
        let key = (rank(&lower, &query, &words), disks, Reverse(head.get(1..).and_then(|t| t.parse().ok()).unwrap_or(0)));
        if found.len() < max || found.last().is_some_and(|f| key < f.0) {
            let at = found.partition_point(|f| f.0 <= key);
            found.insert(at, (key, Hit { name: name.into(), path: format!("{dir}\\{name}"), folder: head.starts_with('d') }));
            found.truncate(max);
        }
    }
    found
}
/// The best of what another program has found, and nothing that nobody looks for.
pub(crate) fn best(found: Vec<Hit>, only: &Only, query: &str, max: usize) -> Vec<Hit> {
    let words: Vec<String> = query.split_whitespace().map(str::to_lowercase).collect();
    let whole = words.join(" ");
    let mut v: Vec<(u8, Hit)> = found.into_iter().filter(|h| !of_no_use(h) && only.fits(&h.name.to_lowercase(), h.folder)).map(|h| (rank(&h.name.to_lowercase(), &whole, &words), h)).collect();
    v.sort_by_key(|(r, h)| (*r, h.name.chars().count()));
    v.into_iter().take(max).map(|f| f.1).collect()
}
/// The same question as `search`, answered from the list of names, and with those of all `disks`. Empty until there is one.
pub fn quick(only: &Only, query: &str, max: usize, disks: bool, go: impl Fn() -> bool) -> Vec<Hit> {
    warm();
    let mut found = vec![];
    for (file, other) in [(list_file(), false), (disks_file(), true)] {
        if let Some(f) = std::fs::File::open(file).ok().filter(|_| disks || !other) {
            found = pick(BufReader::with_capacity(256 << 10, f), only, query, max, other, found, &go);
        }
    }
    // A disk may have been taken out since.
    let there = crate::stats::fixed();
    found.into_iter().filter(|f| !f.0 .1 || f.1.path.chars().next().is_some_and(|d| there.contains(&d.to_ascii_uppercase()))).map(|f| f.1).collect()
}

/// The same everywhere else, for those who let Windows index more than their own folders. A disk it does not index has
/// nothing to say, and says so at once.
pub fn elsewhere(only: &Only, query: &str, max: usize) -> Vec<Hit> {
    let Some((home, names)) = home().zip(names(only, query)) else { return vec![] };
    let filter = format!("{names} AND NOT System.ItemPathDisplay:~<\"{home}\\\"");
    let mut out = vec![];
    for disk in crate::stats::fixed() {
        if out.len() < max {
            out.extend(find(&format!("{disk}:\\"), &filter, max - out.len()).unwrap_or_default());
        }
    }
    out
}

/// What programs keep for themselves, and shortcuts to apps, which are found as apps.
const OF_NO_USE: [&str; 2] = [r"\AppData\", r"\Start Menu\"];

fn of_no_use(h: &Hit) -> bool {
    junk(&h.name) || h.path.contains(r"\target\") || OF_NO_USE.iter().any(|p| h.path.contains(p))
}
fn home() -> Option<String> {
    std::env::var("USERPROFILE").ok().filter(|h| !h.is_empty())
}
/// The question to the index: every word somewhere in the name.
fn names(only: &Only, query: &str) -> Option<String> {
    let kind = match only {
        Only::All => None,
        Only::Apps => return None,
        Only::Files => Some("NOT System.ItemType:=\"Directory\"".to_string()),
        Only::Folders => Some("System.ItemType:=\"Directory\"".to_string()),
        // Of `.tar.gz` the index knows only the last part.
        Only::Ending(e) => Some(format!("System.FileExtension:=\".{}\"", e.rsplit('.').next().unwrap_or(e))),
    };
    let words: Vec<String> = query.split_whitespace().map(|w| w.replace(['"', '*', '(', ')', ':'], "")).filter(|w| !w.is_empty()).collect();
    let all: Vec<String> = words.iter().map(|w| format!("System.FileName:~=\"{w}\"")).chain(kind).collect();
    (!all.is_empty()).then(|| all.join(" AND "))
}
fn find(dir: &str, filter: &str, max: usize) -> Result<Vec<Hit>> {
    let o = QueryOptions::new()?;
    o.SetFolderDepth(FolderDepth::Deep)?;
    o.SetIndexerOption(IndexerOption::OnlyUseIndexer)?;
    o.SetUserSearchFilter(&HSTRING::from(filter))?;
    let sort = o.SortOrder()?;
    sort.Clear()?;
    sort.Append(&SortEntry { PropertyName: h!("System.DateModified").clone(), AscendingOrder: false })?;
    let dir = StorageFolder::GetFolderFromPathAsync(&HSTRING::from(dir))?.join()?;
    let items = dir.CreateItemQueryWithOptions(&o)?.GetItemsAsync(0, max as u32)?.join()?;
    Ok(items
        .into_iter()
        .filter_map(|i| Some(Hit { name: i.Name().ok()?.to_string(), path: i.Path().ok()?.to_string(), folder: i.IsOfType(StorageItemTypes::Folder).unwrap_or(false) }))
        .filter(|h| !h.path.is_empty() && !of_no_use(h))
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_path_is_a_path() {
        let t = |q: &str| typed_path(q);
        assert_eq!(t(r#" "C:\My files\a - b.mp4" "#).as_deref(), Some(r"C:\My files\a - b.mp4"));
        assert_eq!(t("d:/x y").as_deref(), Some(r"d:\x y"));
        assert_eq!(t(r"\\nas\films new").as_deref(), Some(r"\\nas\films new"));
        assert!(t(r"%windir%\system32").is_some_and(|p| p.to_lowercase().ends_with(r":\windows\system32")));
        for no in ["c:", "note: this", "https://a.b/c d", r"\\nas", "50% off", "a/b c"] {
            assert_eq!(t(no), None, "{no}");
        }
    }
    #[test]
    fn a_path_with_spaces_leads_to_its_file() {
        let dir = std::env::temp_dir().join(format!("smooth path {}", std::process::id()));
        std::fs::create_dir_all(dir.join("Sub folder")).unwrap();
        std::fs::write(dir.join("Green Meadow - promo.mp4"), "").unwrap();
        let names = |p: PathBuf| at(&p.to_string_lossy(), 8).into_iter().map(|h| h.name).collect::<Vec<_>>();
        assert_eq!(names(dir.join("Green Meadow - promo.mp4")), ["Green Meadow - promo.mp4"]);
        assert_eq!(names(dir.join("green mead")), ["Green Meadow - promo.mp4"]);
        assert_eq!(names(dir.clone())[1..], ["Sub folder", "Green Meadow - promo.mp4"]);
        assert!(names(dir.join("nothing here")).is_empty());
        std::fs::remove_dir_all(dir).unwrap();
    }
    #[test]
    fn the_name_itself_comes_first() {
        let list = ">C:\\a\nf30\t7fri4oz.bin\nf20\tmy 4oz take.wav\nf10\t4oz.wav\n>C:\\b\nf40\tnotes.txt\n";
        let found: Vec<_> = pick(list.as_bytes(), &Only::All, "4OZ", 8, false, vec![], || true).into_iter().map(|h| h.1.path).collect();
        assert_eq!(found, ["C:\\a\\4oz.wav", "C:\\a\\my 4oz take.wav", "C:\\a\\7fri4oz.bin"]);
        let of = |only: Only, q: &str| pick(list.as_bytes(), &only, q, 8, false, vec![], || true).into_iter().map(|h| h.1.name).collect::<Vec<_>>();
        assert_eq!(of(Only::Ending("wav".into()), ""), ["my 4oz take.wav", "4oz.wav"], "the latest first");
        assert_eq!(of(Only::Ending("bin".into()), "4oz"), ["7fri4oz.bin"]);
        assert!(of(Only::Folders, "4oz").is_empty() && of(Only::All, "").is_empty());
        assert!(junk("x4oz.o") && !junk("4oz.wav"));
    }
    #[test]
    fn a_whole_name_on_another_disk_comes_before_a_part_of_one_at_home() {
        let (home, disks) = (">C:\\me\nf9\troberts space.txt\nf8\tmy roberts.txt\n", ">G:\nd1\tRoberts Space Industries\nd1\tRoberts\n");
        let of = |q: &str| {
            let first = pick(home.as_bytes(), &Only::All, q, 8, false, vec![], || true);
            pick(disks.as_bytes(), &Only::All, q, 8, true, first, || true).into_iter().map(|h| h.1.path).collect::<Vec<_>>()
        };
        assert_eq!(of("roberts"), ["G:\\Roberts", "C:\\me\\roberts space.txt", "G:\\Roberts Space Industries", "C:\\me\\my roberts.txt"]);
        assert_eq!(of("roberts industries"), ["G:\\Roberts Space Industries"]);
        assert!(pick(disks.repeat(3000).as_bytes(), &Only::All, "roberts", 9000, true, vec![], || false).len() < 9000, "it stops when something else is typed");
    }
    #[test]
    fn a_disk_is_read_without_what_is_left_out() {
        let dir = std::env::temp_dir().join(format!("smooth disks {}", std::process::id()));
        for d in ["Games\\Roberts Space Industries", "Me\\Secret", "cache"] {
            std::fs::create_dir_all(dir.join(d)).unwrap();
        }
        std::fs::write(dir.join("cache\\CACHEDIR.TAG"), "").unwrap();
        std::fs::write(dir.join("cache\\made.txt"), "").unwrap();
        let mut out = vec![];
        walk(&dir, &[dir.join("me")], &mut out).unwrap();
        let out = String::from_utf8(out).unwrap();
        assert!(out.contains("\tRoberts Space Industries") && !out.contains("Secret") && !out.contains("made.txt"), "{out}");
        std::fs::remove_dir_all(dir).unwrap();
    }
    /// By hand: how long all disks take, and how long a question to them.
    #[test]
    #[ignore]
    fn how_long_all_disks_take() {
        let (t, mut out) = (std::time::Instant::now(), vec![]);
        let not: Vec<PathBuf> = home().into_iter().chain([crate::util::expand("%SystemRoot%"), crate::util::expand("%ProgramData%")]).map(PathBuf::from).collect();
        for d in crate::stats::fixed() {
            walk(Path::new(&format!("{d}:\\")), &not, &mut out).unwrap();
        }
        println!("read in {:?}: {} names, {} MB", t.elapsed(), out.iter().filter(|b| **b == 10).count(), out.len() >> 20);
        let t = std::time::Instant::now();
        let n = pick(&out[..], &Only::All, "unins", 100, true, vec![], || true).len();
        println!("asked in {:?}: {n}", t.elapsed());
    }
}
