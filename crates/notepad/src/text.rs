//! Between the bytes of a file and the text in the window. Whatever is not touched there comes back byte for byte: the marks at
//! the beginning, the ends of the lines also where a file mixes them, and the characters the text field cannot hold.
//!
//! In the window a line ends with `\r` alone, as the text field of Windows has it.
use windows_sys::Win32::Globalization::*;

const RETURN: u16 = b'\r' as u16;
const FEED: u16 = b'\n' as u16;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Utf8,
    Utf16Le,
    Utf16Be,
    /// One of the code pages of Windows, by its number.
    Page(u32),
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Encoding {
    pub kind: Kind,
    /// The file begins with the mark of its encoding.
    pub mark: bool,
}
pub const NEW: Encoding = Encoding { kind: Kind::Utf8, mark: false };

/// The code page this computer uses for what is no Unicode.
pub fn page() -> u32 {
    unsafe { GetACP() }
}

impl Encoding {
    /// Those to choose from.
    pub fn all() -> [Encoding; 5] {
        let it = |kind, mark| Encoding { kind, mark };
        [it(Kind::Utf8, false), it(Kind::Utf8, true), it(Kind::Utf16Le, true), it(Kind::Utf16Be, true), it(Kind::Page(page()), false)]
    }
    /// Names everybody uses, in every language.
    pub fn name(self) -> &'static str {
        match self.kind {
            Kind::Utf8 if self.mark => "UTF-8 BOM",
            Kind::Utf8 => "UTF-8",
            Kind::Utf16Le => "UTF-16 LE",
            Kind::Utf16Be => "UTF-16 BE",
            Kind::Page(_) => "ANSI",
        }
    }
    fn bytes(self) -> &'static [u8] {
        match self.kind {
            _ if !self.mark => &[],
            Kind::Utf8 => &[0xEF, 0xBB, 0xBF],
            Kind::Utf16Le => &[0xFF, 0xFE],
            Kind::Utf16Be => &[0xFE, 0xFF],
            Kind::Page(_) => &[],
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Ends {
    Crlf,
    Lf,
    Cr,
}
impl Ends {
    pub const ALL: [Ends; 3] = [Ends::Crlf, Ends::Lf, Ends::Cr];
    pub fn name(self) -> &'static str {
        match self {
            Ends::Crlf => "CRLF",
            Ends::Lf => "LF",
            Ends::Cr => "CR",
        }
    }
    pub fn long(self) -> &'static str {
        match self {
            Ends::Crlf => "Windows (CRLF)",
            Ends::Lf => "Unix (LF)",
            Ends::Cr => "Macintosh (CR)",
        }
    }
    fn units(self) -> &'static [u16] {
        match self {
            Ends::Crlf => &[RETURN, FEED],
            Ends::Lf => &[FEED],
            Ends::Cr => &[RETURN],
        }
    }
}

/// How the lines of a file end that mixes them, and by which the lines are known again after something was written.
#[derive(Clone, PartialEq, Debug)]
pub struct Mixed {
    ends: Vec<Ends>,
    lines: Vec<u32>,
}

/// What the text field would change without a word, such as a zero or the sign for what could not be read. They take places
/// that no text uses, and go back to what they were in the file.
fn odd(c: u16) -> Option<u16> {
    Some(match c {
        0 => 0,
        7 => 1,
        0x2028 => 2,
        0x2029 => 3,
        0xFDD0..=0xFDEF => 4 + c - 0xFDD0,
        0xFFF9..=0xFFFF => 36 + c - 0xFFF9,
        _ => return None,
    })
}
const ODD: u16 = 43;
fn was_odd(n: u16) -> u16 {
    match n {
        0 => 0,
        1 => 7,
        2 => 0x2028,
        3 => 0x2029,
        4..=35 => 0xFDD0 + n - 4,
        _ => 0xFFF9 + n - 36,
    }
}

/// A file as it was read.
#[derive(Clone, PartialEq, Debug)]
pub struct Text {
    /// The lines end with `\r`.
    pub units: Vec<u16>,
    pub encoding: Encoding,
    pub ends: Ends,
    pub mixed: Option<Mixed>,
    /// Where the characters stand for which the text field has no room.
    pub hidden: Option<u16>,
    /// There are zeros in it: a program or a picture, not a text.
    pub binary: bool,
}

fn from_page(bytes: &[u8], page: u32) -> Vec<u16> {
    if bytes.is_empty() {
        return vec![];
    }
    unsafe {
        let n = MultiByteToWideChar(page, 0, bytes.as_ptr(), bytes.len() as i32, std::ptr::null_mut(), 0);
        let mut units = vec![0u16; n.max(0) as usize];
        MultiByteToWideChar(page, 0, bytes.as_ptr(), bytes.len() as i32, units.as_mut_ptr(), n);
        units
    }
}
/// `None`: there are characters this page does not have.
fn to_page(units: &[u16], page: u32) -> Option<Vec<u8>> {
    if units.is_empty() {
        return Some(vec![]);
    }
    const UTF8: u32 = 65001;
    unsafe {
        let mut lost = 0;
        let (how, told): (u32, *mut i32) = if page == UTF8 { (0, std::ptr::null_mut()) } else { (WC_NO_BEST_FIT_CHARS, &mut lost) };
        let n = WideCharToMultiByte(page, how, units.as_ptr(), units.len() as i32, std::ptr::null_mut(), 0, std::ptr::null(), told);
        let mut bytes = vec![0u8; n.max(0) as usize];
        WideCharToMultiByte(page, how, units.as_ptr(), units.len() as i32, bytes.as_mut_ptr(), n, std::ptr::null(), told);
        (n > 0 && lost == 0).then_some(bytes)
    }
}

/// UTF-16 without a mark: every other byte of ordinary text is zero.
fn wide_without_mark(bytes: &[u8]) -> Option<Kind> {
    let some = &bytes[..bytes.len().min(4096) & !1];
    let zeros = |from: usize| some.iter().skip(from).step_by(2).filter(|b| **b == 0).count();
    let (even, odd, half) = (zeros(0), zeros(1), some.len() / 2);
    match () {
        _ if bytes.len() % 2 != 0 || half < 2 => None,
        _ if odd * 10 > half * 7 && even == 0 => Some(Kind::Utf16Le),
        _ if even * 10 > half * 7 && odd == 0 => Some(Kind::Utf16Be),
        _ => None,
    }
}

pub fn read(bytes: &[u8]) -> Text {
    read_with(bytes, page())
}
fn read_with(bytes: &[u8], page: u32) -> Text {
    let marked = [Kind::Utf8, Kind::Utf16Le, Kind::Utf16Be].into_iter().map(|kind| Encoding { kind, mark: true }).find(|e| bytes.starts_with(e.bytes()));
    // half a character at the end, or a wrong mark: then it is taken for what it is byte by byte
    let marked = marked.filter(|e| if e.kind == Kind::Utf8 { std::str::from_utf8(&bytes[3..]).is_ok() } else { bytes.len() % 2 == 0 });
    let encoding = marked.or_else(|| wide_without_mark(bytes).map(|kind| Encoding { kind, mark: false })).unwrap_or(NEW);
    let body = &bytes[encoding.bytes().len()..];
    let wide = |f: fn([u8; 2]) -> u16| body.chunks_exact(2).map(|b| f([b[0], b[1]])).collect::<Vec<_>>();
    let (units, encoding) = match encoding.kind {
        Kind::Utf16Le => (wide(u16::from_le_bytes), encoding),
        Kind::Utf16Be => (wide(u16::from_be_bytes), encoding),
        _ => match std::str::from_utf8(body) {
            Ok(s) => (s.encode_utf16().collect(), encoding),
            Err(_) => {
                // Not every page can give back each byte. This one can.
                const WEST: u32 = 1252;
                let units = from_page(body, page);
                let (page, units) = if to_page(&units, page).as_deref() == Some(body) { (page, units) } else { (WEST, from_page(body, WEST)) };
                (units, Encoding { kind: Kind::Page(page), mark: false })
            }
        },
    };
    let binary = units.contains(&0);
    let (units, ends, mixed) = one_end(units);
    let (units, hidden) = hide(units);
    Text { units, encoding, ends, mixed, hidden, binary }
}

/// Every line ends with `\r` from here on. Also how they did, and the most frequent way where there are several.
fn one_end(mut units: Vec<u16>) -> (Vec<u16>, Ends, Option<Mixed>) {
    let mut ends = vec![];
    let (mut to, mut i) = (0, 0);
    while i < units.len() {
        let c = units[i];
        let end = match c {
            RETURN if units.get(i + 1) == Some(&FEED) => Ends::Crlf,
            RETURN => Ends::Cr,
            FEED => Ends::Lf,
            _ => {
                units[to] = c;
                (to, i) = (to + 1, i + 1);
                continue;
            }
        };
        ends.push(end);
        units[to] = RETURN;
        (to, i) = (to + 1, i + end.units().len());
    }
    units.truncate(to);
    let many = |e: Ends| ends.iter().filter(|x| **x == e).count();
    // the first of those that are as frequent
    let most = Ends::ALL.into_iter().rev().max_by_key(|e| many(*e)).filter(|_| !ends.is_empty()).unwrap_or(Ends::Crlf);
    let mixed = (many(most) != ends.len()).then(|| Mixed { lines: hashes(&units), ends });
    (units, most, mixed)
}

fn hashes(units: &[u16]) -> Vec<u32> {
    units.split(|c| *c == RETURN).map(|l| l.iter().fold(0x811C_9DC5, |h: u32, c| (h ^ u32::from(*c)).wrapping_mul(0x0100_0193))).collect()
}

fn hide(mut units: Vec<u16>) -> (Vec<u16>, Option<u16>) {
    if !units.iter().any(|c| odd(*c).is_some()) {
        return (units, None);
    }
    // places for private use; one range that this text does not use itself
    let free = [0xE900u16, 0xEA00, 0xEB00, 0xF300, 0xF500].into_iter().find(|b| !units.iter().any(|c| (*b..*b + ODD).contains(c)));
    let base = free.unwrap_or(0xE900);
    for c in &mut units {
        if let Some(n) = odd(*c) {
            *c = base + n;
        }
    }
    (units, Some(base))
}

/// The bytes of the file. `None`: the encoding does not have all of these characters.
pub fn write(units: &[u16], encoding: Encoding, ends: Ends, mixed: Option<&Mixed>, hidden: Option<u16>) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(units.len() + units.len() / 32);
    let each = mixed.map(|m| m.again(units, ends));
    let mut line = 0;
    for &c in units {
        match hidden {
            _ if c == RETURN => {
                out.extend_from_slice(each.as_ref().and_then(|e| e.get(line)).copied().unwrap_or(ends).units());
                line += 1;
            }
            Some(base) if (base..base + ODD).contains(&c) => out.push(was_odd(c - base)),
            _ => out.push(c),
        }
    }
    let mut bytes = encoding.bytes().to_vec();
    match encoding.kind {
        Kind::Utf8 => bytes.extend_from_slice(String::from_utf16(&out).ok()?.as_bytes()),
        Kind::Utf16Le => bytes.extend(out.iter().flat_map(|c| c.to_le_bytes())),
        Kind::Utf16Be => bytes.extend(out.iter().flat_map(|c| c.to_be_bytes())),
        Kind::Page(p) => bytes.extend(to_page(&out, p)?),
    }
    Some(bytes)
}

impl Mixed {
    /// How the lines of the changed text end: those before and after what was changed as they did, new ones like most.
    fn again(&self, units: &[u16], most: Ends) -> Vec<Ends> {
        let now = hashes(units);
        let (new, old) = (now.len(), self.lines.len());
        let same = now.iter().zip(&self.lines).take_while(|(a, b)| a == b).count();
        let rest = (new.min(old) - same).min(now.iter().rev().zip(self.lines.iter().rev()).take_while(|(a, b)| a == b).count());
        (0..new.saturating_sub(1)).map(|i| {
            let was = if i < same || new == old { i } else if i >= new - rest { i + old - new } else { usize::MAX };
            self.ends.get(was).copied().unwrap_or(most)
        }).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn back(t: &Text) -> Vec<u8> {
        write(&t.units, t.encoding, t.ends, t.mixed.as_ref(), t.hidden).unwrap()
    }
    fn units(s: &str) -> Vec<u16> {
        s.encode_utf16().collect()
    }
    fn wide(s: &str, mark: bool, f: fn(u16) -> [u8; 2]) -> Vec<u8> {
        mark.then_some(0xFEFF).into_iter().chain(s.encode_utf16()).flat_map(f).collect()
    }

    #[test]
    fn every_encoding_comes_back_byte_for_byte() {
        let s = "Zeile 1\r\nстрока 2 – 日本語 😀\r\n\r\nend";
        let marked = [&[0xEF, 0xBB, 0xBF], s.as_bytes()].concat();
        let all = [
            (s.as_bytes().to_vec(), Kind::Utf8, false),
            (marked, Kind::Utf8, true),
            (wide(s, true, u16::to_le_bytes), Kind::Utf16Le, true),
            (wide(s, true, u16::to_be_bytes), Kind::Utf16Be, true),
            (wide("plain text\r\nof two lines", false, u16::to_le_bytes), Kind::Utf16Le, false),
            (wide("plain text\r\nof two lines", false, u16::to_be_bytes), Kind::Utf16Be, false),
            (b"Gr\xFC\xDFe aus M\xFCnchen\r\n".to_vec(), Kind::Page(1252), false),
        ];
        for (bytes, kind, mark) in all {
            let t = read_with(&bytes, 1252);
            assert_eq!(t.encoding, Encoding { kind, mark });
            assert!(!t.binary && t.mixed.is_none() && t.ends == Ends::Crlf && !t.units.contains(&FEED));
            assert_eq!(back(&t), bytes, "{kind:?}");
        }
        assert_eq!(read_with(b"Gr\xFC\xDFe", 1252).units, units("Grüße"));
    }
    #[test]
    fn nothing_and_only_a_mark() {
        for bytes in [&b""[..], &[0xEF, 0xBB, 0xBF], &[0xFF, 0xFE], &[0xFE, 0xFF], b"a", b"\r", b"\n", b"\r\n"] {
            let t = read_with(bytes, 1252);
            assert_eq!(back(&t), bytes, "{bytes:?}");
            assert!(!t.binary);
        }
        assert_eq!((read(b"").encoding, read(b"").ends), (NEW, Ends::Crlf));
    }
    #[test]
    fn the_ends_of_lines_stay() {
        for (bytes, ends) in [(&b"a\r\nb\r\n"[..], Ends::Crlf), (b"a\nb\n\n", Ends::Lf), (b"a\rb\r\rc", Ends::Cr)] {
            let t = read(bytes);
            assert_eq!((t.ends, t.mixed.is_none()), (ends, true));
            assert_eq!(back(&t), bytes);
        }
        let t = read(b"a\nb\n");
        assert_eq!(write(&t.units, t.encoding, Ends::Crlf, None, None).unwrap(), b"a\r\nb\r\n");
    }
    #[test]
    fn mixed_ends_stay_where_nothing_was_written() {
        let bytes = b"1\r\n2\n3\n4\r5\n6\r\n7\r\r\n8";
        let t = read(bytes);
        assert_eq!((t.ends, t.mixed.is_some()), (Ends::Crlf, true));
        assert_eq!(back(&t), bytes);
        let edit = |from: &str, to: &str| {
            let s = String::from_utf16(&t.units).unwrap().replace(from, to);
            String::from_utf8(write(&units(&s), t.encoding, t.ends, t.mixed.as_ref(), None).unwrap()).unwrap()
        };
        assert_eq!(edit("3", "three"), "1\r\n2\nthree\n4\r5\n6\r\n7\r\r\n8");
        assert_eq!(edit("3", "3\rnew"), "1\r\n2\n3\nnew\r\n4\r5\n6\r\n7\r\r\n8");
        assert_eq!(edit("3\r4\r", ""), "1\r\n2\n5\n6\r\n7\r\r\n8");
        assert_eq!(edit("8", "8\r9"), "1\r\n2\n3\n4\r5\n6\r\n7\r\r\n8\r\n9");
    }
    #[test]
    fn a_program_is_known_and_not_destroyed() {
        let all: Vec<u8> = (0..=255).chain(0..=255).collect();
        for page in [1252, 1251, 932, 65001] {
            let t = read_with(&all, page);
            assert!(t.binary, "{page}");
            assert!(!t.units.iter().any(|c| odd(*c).is_some()), "{page}");
            assert_eq!(back(&t), all, "{page}");
        }
        // half a character at the end of what says it is UTF-16
        let t = read(&[0xFF, 0xFE, 65, 0, 66]);
        assert_eq!(back(&t), [0xFF, 0xFE, 65, 0, 66]);
    }
    #[test]
    fn characters_the_field_would_change_are_kept() {
        let s = "a\u{2028}b\u{FFFD}c\u{FFFC}\u{7}d \u{E900}";
        let t = read(s.as_bytes());
        assert!(!t.binary && t.hidden == Some(0xEA00));
        assert!(!t.units.iter().any(|c| odd(*c).is_some()));
        assert_eq!(back(&t), s.as_bytes());
        for n in 0..ODD {
            assert_eq!(odd(was_odd(n)), Some(n));
        }
    }
    #[test]
    fn what_an_encoding_does_not_have_is_not_written() {
        let t = units("Grüße, 日本");
        let to = |kind| write(&t, Encoding { kind, mark: false }, Ends::Crlf, None, None);
        assert!(to(Kind::Page(1252)).is_none() && to(Kind::Utf8).is_some());
        assert_eq!(write(&units("Grüße"), Encoding { kind: Kind::Page(1252), mark: false }, Ends::Lf, None, None).unwrap(), b"Gr\xFC\xDFe");
        // half of a pair is no character: only UTF-16 can hold it
        assert!(write(&[65, 0xD800], NEW, Ends::Crlf, None, None).is_none());
        assert!(write(&[65, 0xD800], Encoding { kind: Kind::Utf16Le, mark: true }, Ends::Crlf, None, None).is_some());
    }
}
