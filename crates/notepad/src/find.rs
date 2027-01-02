//! Looking for text, and putting other text in its place. Places are counted in UTF-16 units, as the text field does.
use windows_sys::Win32::UI::WindowsAndMessaging::CharLowerBuffW;

/// A text, or its small letters where these do not matter. It has the same length.
pub fn folded(text: &[u16], case: bool) -> Vec<u16> {
    let mut t = text.to_vec();
    if !case {
        for part in t.chunks_mut(1 << 12) {
            // Windows is asked only where there is more than English: a large log is done in a moment
            if part.iter().all(|c| *c < 128) {
                part.iter_mut().filter(|c| (65..=90).contains(*c)).for_each(|c| *c += 32);
            } else {
                unsafe { CharLowerBuffW(part.as_mut_ptr(), part.len() as u32) };
            }
        }
    }
    t
}

/// Every place where `what` is, one after the other. Both are `folded`.
pub fn all<'a>(text: &'a [u16], what: &'a [u16]) -> impl Iterator<Item = usize> + 'a {
    let mut from = 0;
    std::iter::from_fn(move || {
        let at = first(text, what, from)?;
        from = at + what.len();
        Some(at)
    })
}
fn first(text: &[u16], what: &[u16], from: usize) -> Option<usize> {
    let (head, n) = (*what.first()?, what.len());
    let last = text.len().checked_sub(n)?;
    let mut at = from;
    while at <= last {
        at += text[at..=last].iter().position(|c| *c == head)?;
        if text[at..at + n] == *what {
            return Some(at);
        }
        at += 1;
    }
    None
}
/// Which of the `places` comes after what is marked (`from` to `to`), or before it. Behind the last one comes the first.
pub fn step(places: &[usize], (from, to): (usize, usize), back: bool) -> Option<usize> {
    let last = places.len().checked_sub(1)?;
    Some(if back {
        places.partition_point(|p| *p < from).checked_sub(1).unwrap_or(last)
    } else {
        Some(places.partition_point(|p| *p < to)).filter(|i| *i <= last).unwrap_or(0)
    })
}

/// Where the line with this number begins, the first being 1. Past the end it is the last one.
pub fn line(text: &[u16], number: usize) -> usize {
    let mut ends = text.iter().enumerate().filter(|(_, c)| **c == RETURN).map(|(i, _)| i + 1);
    let mut at = 0;
    for _ in 1..number {
        match ends.next() {
            Some(i) => at = i,
            None => break,
        }
    }
    at
}
/// How many lines end before the end of `text`, and how many characters there are behind the last of them.
pub fn count(text: &[u16]) -> (usize, usize) {
    let lines = text.iter().filter(|c| **c == RETURN).count();
    (lines, text.len() - text.iter().rposition(|c| *c == RETURN).map_or(0, |i| i + 1))
}
const RETURN: u16 = b'\r' as u16;

/// What to put where, so that all places have `with`: from the first to the last of them, and how many there were.
pub struct Swap {
    pub from: usize,
    pub to: usize,
    pub new: Vec<u16>,
    pub count: usize,
}
pub fn swap(text: &[u16], what: &[u16], with: &[u16], case: bool) -> Option<Swap> {
    let (t, w) = (folded(text, case), folded(what, case));
    let at: Vec<usize> = all(&t, &w).collect();
    let (from, to) = (*at.first()?, at.last()? + w.len());
    let mut new = Vec::with_capacity(to - from);
    let mut done = from;
    for p in &at {
        new.extend_from_slice(&text[done..*p]);
        new.extend_from_slice(with);
        done = p + w.len();
    }
    Some(Swap { from, to, new, count: at.len() })
}

#[cfg(test)]
mod tests {
    use super::*;
    fn u(s: &str) -> Vec<u16> {
        s.encode_utf16().collect()
    }
    #[test]
    fn it_goes_on_from_the_beginning() {
        let t = u("one two one two one");
        let at: Vec<usize> = all(&t, &u("one")).collect();
        assert_eq!(at, [0, 8, 16]);
        let go = |a, b, back| step(&at, (a, b), back).unwrap();
        assert_eq!((go(0, 0, false), go(0, 3, false), go(8, 11, false), go(16, 19, false)), (0, 1, 2, 0));
        assert_eq!((go(16, 19, true), go(8, 11, true), go(0, 3, true), go(5, 5, true)), (1, 0, 2, 0));
        assert_eq!((step(&[], (0, 0), false), step(&[], (0, 0), true)), (None, None));
        assert_eq!((all(&t, &[]).count(), all(&[], &u("a")).count(), all(&u("on"), &u("one")).count()), (0, 0, 0));
    }
    #[test]
    fn lines_and_columns() {
        let t = u("ab\rc\r\rlast");
        assert_eq!([0, 1, 2, 3, 4, 99].map(|n| line(&t, n)), [0, 0, 3, 5, 6, 6]);
        assert_eq!((line(&[], 5), count(&[]), count(&t[..2]), count(&t[..4]), count(&t)), (0, (0, 0), (0, 2), (1, 1), (3, 4)));
    }
    #[test]
    fn letters_may_be_large_or_small() {
        let t = u("Ärger ÄRGER ärger, İx ß");
        let find = |w: &str, case| all(&folded(&t, case), &folded(&u(w), case)).collect::<Vec<_>>();
        assert_eq!((find("ärger", false), find("ärger", true)), (vec![0, 6, 12], vec![12]));
        assert_eq!(folded(&t, false).len(), t.len());
        assert_eq!(find("aa", false), [0usize; 0]);
    }
    #[test]
    fn they_do_not_overlap() {
        assert_eq!(all(&u("aaaaa"), &u("aa")).collect::<Vec<_>>(), [0, 2]);
        assert_eq!(step(&[0, 2], (1, 3), true), Some(0));
    }
    #[test]
    fn everything_at_once() {
        let t = u("a cat, a Cat; concatenate.");
        let go = |w: &str, with: &str, case| swap(&t, &u(w), &u(with), case).map(|s| (String::from_utf16(&[&t[..s.from], &s.new, &t[s.to..]].concat()).unwrap(), s.count));
        assert_eq!(go("cat", "dog", false), Some(("a dog, a dog; condogenate.".into(), 3)));
        assert_eq!(go("Cat", "", true), Some(("a cat, a ; concatenate.".into(), 1)));
        assert_eq!(go("a", "aa", false).unwrap().1, 6);
        assert_eq!((go("bird", "x", false), go("", "x", false)), (None, None));
    }
}
