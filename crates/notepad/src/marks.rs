//! Markdown: the buttons put its signs into the text and take them out again. The text stays what it is, a plain one.

const RETURN: u16 = b'\r' as u16;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mark {
    /// 1 to 3, and 0 for none.
    Heading(usize),
    Bullets,
    Numbers,
    Bold,
    Italic,
    Struck,
    Link,
    /// So many columns, and as many rows.
    Table(usize),
    /// Every sign goes.
    Plain,
}

/// What the lines are replaced with, and what is marked in them then.
#[derive(PartialEq, Debug)]
pub struct Change {
    pub new: Vec<u16>,
    pub from: usize,
    pub to: usize,
}

/// `lines` are whole lines, `from` and `to` what is marked in them.
pub fn change(lines: &[u16], (from, to): (usize, usize), mark: Mark) -> Change {
    let text = String::from_utf16_lossy(lines);
    match mark {
        Mark::Bold => around(lines, from, to, '*', 2),
        Mark::Italic => around(lines, from, to, '*', 1),
        Mark::Struck => around(lines, from, to, '~', 2),
        Mark::Link => link(lines, from, to),
        Mark::Table(n) => table(lines, to, n),
        Mark::Heading(n) => each(&text, |all| {
            let sign = format!("{} ", "#".repeat(n));
            let out = n == 0 || all.iter().any(|l| !l.trim().is_empty()) && all.iter().filter(|l| !l.trim().is_empty()).all(|l| l.starts_with(&sign));
            all.iter().map(|l| if out || l.trim().is_empty() && all.len() > 1 { heading(l).into() } else { format!("{sign}{}", heading(l)) }).collect()
        }),
        Mark::Bullets | Mark::Numbers => each(&text, |all| {
            let is = |l: &str| if mark == Mark::Bullets { bullet(l).is_some() } else { number(l).is_some() };
            let out = all.iter().any(|l| !l.trim().is_empty()) && all.iter().filter(|l| !l.trim().is_empty()).all(|l| is(l));
            let mut n = 0;
            all.iter().map(|l| {
                if l.trim().is_empty() && all.len() > 1 {
                    return l.to_string();
                }
                n += 1;
                let (room, rest) = l.split_at(l.len() - l.trim_start().len());
                let rest = item(rest);
                match mark {
                    _ if out => format!("{room}{rest}"),
                    Mark::Bullets => format!("{room}- {rest}"),
                    _ => format!("{room}{n}. {rest}"),
                }
            }).collect()
        }),
        Mark::Plain => each(&text, |all| all.iter().map(|l| plain(l)).collect()),
    }
}

/// Does something to every line, and marks all of them if there are several. In a single one the caret goes to the end.
fn each(text: &str, f: impl Fn(&[&str]) -> Vec<String>) -> Change {
    let all: Vec<&str> = text.split('\r').collect();
    let new: Vec<u16> = f(&all).join("\r").encode_utf16().collect();
    let n = new.len();
    Change { new, from: if all.len() > 1 { 0 } else { n }, to: n }
}

fn heading(l: &str) -> &str {
    let rest = l.trim_start_matches('#');
    if rest.len() < l.len() && l.len() - rest.len() <= 6 && (rest.starts_with(' ') || rest.is_empty()) { rest.trim_start() } else { l }
}
fn bullet(l: &str) -> Option<&str> {
    let l = l.trim_start();
    ["- ", "* ", "+ "].iter().find_map(|s| l.strip_prefix(s))
}
fn number(l: &str) -> Option<&str> {
    let l = l.trim_start();
    let rest = l.trim_start_matches(|c: char| c.is_ascii_digit());
    (rest.len() < l.len()).then_some(rest)?.strip_prefix(". ")
}
fn item(l: &str) -> &str {
    bullet(l).or_else(|| number(l)).unwrap_or(l)
}

/// A line without any sign.
fn plain(l: &str) -> String {
    let (room, rest) = l.split_at(l.len() - l.trim_start().len());
    let mut s = heading(item(rest)).to_string();
    // [text](url) becomes its text
    let mut from = 0;
    while let Some(a) = s[from..].find('[').map(|i| i + from) {
        let Some(b) = s[a..].find("](").map(|i| i + a) else { break };
        let Some(c) = s[b..].find(')').map(|i| i + b) else { break };
        let text = s[a + 1..b].to_string();
        s.replace_range(a..=c, &text);
        from = a + text.len();
    }
    for sign in ["***", "**", "~~", "*"] {
        // only in pairs: a single one is a star
        while let Some(a) = s.find(sign) {
            let Some(b) = s[a + sign.len()..].find(sign).map(|i| i + a + sign.len()).filter(|b| *b > a + sign.len()) else { break };
            if s[a + sign.len()..].starts_with(' ') || s[..b].ends_with(' ') {
                break;
            }
            s.replace_range(b..b + sign.len(), "");
            s.replace_range(a..a + sign.len(), "");
        }
    }
    format!("{room}{s}")
}

fn is_word(c: u16) -> bool {
    char::from_u32(c.into()).is_none_or(|c| c.is_alphanumeric() || c == '_')
}
/// Signs before and after every line that is marked, or the word the caret is in. Where they are, they go.
fn around(t: &[u16], mut from: usize, mut to: usize, sign: char, n: usize) -> Change {
    let c = sign as u16;
    let caret = from == to;
    let at = from;
    if caret {
        while from > 0 && is_word(t[from - 1]) {
            from -= 1;
        }
        while to < t.len() && is_word(t[to]) {
            to += 1;
        }
    }
    let space = |c: u16| c == 32 || c == 9 || c == RETURN;
    let run = |a: usize, b: usize| {
        let before = t[..a].iter().rev().take_while(|x| **x == c).count();
        before.min(t[b..].iter().take_while(|x| **x == c).count())
    };
    // one star is italic, two are bold, three are both
    let has = |r: usize| if sign == '*' && n == 1 { r == 1 || r >= 3 } else { r >= n };
    // the parts between the ends of lines, without the room around them
    let mut parts = vec![];
    let mut start = from;
    for i in from..=to {
        if i == to || t[i] == RETURN {
            let (mut a, mut b) = (start, i);
            while a < b && space(t[a]) {
                a += 1;
            }
            while b > a && space(t[b - 1]) {
                b -= 1;
            }
            if a < b || from == to {
                // The signs at its ends belong to the outside, also where only those of one end are marked.
                let bare = (a + t[a..b].iter().take_while(|x| **x == c).count(), b - t[a..b].iter().rev().take_while(|x| **x == c).count());
                if bare.0 < bare.1 && has(run(bare.0, bare.1)) {
                    (a, b) = bare;
                }
                while b - a > 2 && t[a] == c && t[b - 1] == c {
                    (a, b) = (a + 1, b - 1);
                }
                parts.push((a, b));
            }
            start = i + 1;
        }
    }
    let out = !parts.is_empty() && parts.iter().all(|(a, b)| has(run(*a, *b)));
    let (mut new, mut done, mut first, mut last) = (vec![], 0, None, 0);
    for (a, b) in parts {
        if out {
            new.extend_from_slice(&t[done..a - n]);
        } else {
            new.extend_from_slice(&t[done..a]);
            new.extend(std::iter::repeat_n(c, n));
        }
        first.get_or_insert(new.len());
        new.extend_from_slice(&t[a..b]);
        last = new.len();
        if out {
            done = b + n;
        } else {
            new.extend(std::iter::repeat_n(c, n));
            done = b;
        }
    }
    let first = first.unwrap_or(from);
    new.extend_from_slice(&t[done..]);
    if caret {
        // it stays where it was in the word
        let p = first + at.saturating_sub(from).min(last - first);
        return Change { new, from: p, to: p };
    }
    Change { new, from: first, to: last.max(first) }
}

fn link(t: &[u16], from: usize, to: usize) -> Change {
    let find = |s: &str, a: usize, b: usize| {
        let s: Vec<u16> = s.encode_utf16().collect();
        (a..b.saturating_sub(s.len() - 1)).find(|i| t[*i..].starts_with(&s))
    };
    // in one already: its text is what stays
    let open = t[..from].iter().rposition(|c| *c == b'[' as u16).or((t.get(from) == Some(&(b'[' as u16))).then_some(from));
    if let Some(a) = open {
        if let Some(m) = find("](", a, t.len()) {
            if let Some(e) = find(")", m, t.len()).filter(|e| to <= *e + 1 && !t[a..*e].contains(&RETURN)) {
                let new = [&t[..a], &t[a + 1..m], &t[e + 1..]].concat();
                return Change { new, from: a, to: m - 1 };
            }
        }
    }
    let u = |s: &str| s.encode_utf16().collect::<Vec<u16>>();
    let new = [&t[..from], &u("["), &t[from..to], &u("](url)"), &t[to..]].concat();
    // what is to be written next is marked: the address, or the text first
    if from == to { Change { new, from: from + 1, to: from + 1 } } else { Change { new, from: to + 3, to: to + 6 } }
}

fn table(t: &[u16], at: usize, n: usize) -> Change {
    let row = |cell: &str| format!("|{}", format!(" {cell} |").repeat(n));
    let mut s = vec![row("   "), row("---")];
    s.extend((1..n).map(|_| row("   ")));
    // after the line of the caret, or in its place if that is empty
    let end = t[at..].iter().position(|c| *c == RETURN).map_or(t.len(), |i| i + at);
    let start = t[..at].iter().rposition(|c| *c == RETURN).map_or(0, |i| i + 1);
    let before = if start == end { "" } else { "\r" };
    let s: Vec<u16> = format!("{before}{}", s.join("\r")).encode_utf16().collect();
    let caret = end + before.len() + 2;
    Change { new: [&t[..end], &s, &t[end..]].concat(), from: caret, to: caret }
}

#[cfg(test)]
mod tests {
    use super::*;
    /// The marked part is between `<` and `>`; only one of them is the caret.
    fn go(s: &str, mark: Mark) -> String {
        let plain: Vec<u16> = s.replace(['<', '>'], "").encode_utf16().collect();
        let from = s.find('<').or(s.find('>')).map(|i| s[..i].encode_utf16().count()).unwrap();
        let to = s.find('>').map_or(from, |i| s[..i].replace('<', "").encode_utf16().count());
        let c = change(&plain, (from, to), mark);
        let part = |a: usize, b: usize| String::from_utf16(&c.new[a..b]).unwrap();
        if c.from == c.to { format!("{}>{}", part(0, c.from), part(c.from, c.new.len())) } else { format!("{}<{}>{}", part(0, c.from), part(c.from, c.to), part(c.to, c.new.len())) }
    }
    /// There, and back to where it was.
    fn both(a: &str, mark: Mark, b: &str) {
        assert_eq!((go(a, mark).as_str(), go(b, mark).as_str()), (b, a), "{mark:?}");
    }
    #[test]
    fn signs_around_words_come_and_go() {
        both("a <bold> word", Mark::Bold, "a **<bold>** word");
        both("a <word>", Mark::Italic, "a *<word>*");
        both("<gone>", Mark::Struck, "~~<gone>~~");
        both("**<both>**", Mark::Italic, "***<both>***");
        both("*<both>*", Mark::Bold, "***<both>***");
        both("the wo>rd here", Mark::Bold, "the **wo>rd** here");
        both("x > y", Mark::Bold, "x **>** y");
        // also where the signs themselves are marked, or the room beside the word
        assert_eq!(go("a <**bold**> word", Mark::Bold), "a <bold> word");
        assert_eq!(go("a< bold >word", Mark::Bold), "a **<bold>** word");
        assert_eq!(go("<Grüße 😀>", Mark::Bold), "**<Grüße 😀>**");
    }
    #[test]
    fn every_line_has_signs_of_its_own() {
        assert_eq!(go("<one\r\rtwo>", Mark::Bold), "**<one**\r\r**two>**");
        assert_eq!(go("**<one**\r\r**two>**", Mark::Bold), "<one\r\rtwo>");
    }
    #[test]
    fn headings() {
        both("Title>", Mark::Heading(1), "# Title>");
        assert_eq!(go("# Ti>tle", Mark::Heading(3)), "### Title>");
        assert_eq!(go("## Ti>tle", Mark::Heading(0)), "Title>");
        assert_eq!(go(">", Mark::Heading(2)), "## >");
        assert_eq!(go("#no heading>", Mark::Heading(0)), "#no heading>");
    }
    #[test]
    fn lists() {
        both("<a\rb>", Mark::Bullets, "<- a\r- b>");
        both("<a\r\rb>", Mark::Numbers, "<1. a\r\r2. b>");
        assert_eq!(go("<- a\r  - b>", Mark::Numbers), "<1. a\r  2. b>");
        assert_eq!(go(">", Mark::Bullets), "- >");
        assert_eq!(go("2027 was>", Mark::Numbers), "1. 2027 was>");
    }
    #[test]
    fn links_and_tables() {
        assert_eq!(go("see <here> now", Mark::Link), "see [here](<url>) now");
        assert_eq!(go("see [he>re](url) now", Mark::Link), "see <here> now");
        assert_eq!(go("see [here](<url>) now", Mark::Link), "see <here> now");
        assert_eq!(go(">", Mark::Link), "[>](url)");
        assert_eq!(go(">", Mark::Table(2)), "| >    |     |\r| --- | --- |\r|     |     |");
        assert!(go("text>\rmore", Mark::Table(2)).starts_with("text\r| >") && go("text>\rmore", Mark::Table(2)).ends_with("|\rmore"));
    }
    #[test]
    fn plain_again() {
        assert_eq!(go("<## A **bold** and *soft* ~~old~~ [link](https://a.b) 2 * 3\r- ***x***\r  1. y>", Mark::Plain), "<A bold and soft old link 2 * 3\rx\r  y>");
        assert_eq!(go("a * b>", Mark::Plain), "a * b>");
    }
}
