//! Which tabs there are and which one is shown.

pub struct Tabs<T> {
    all: Vec<T>,
    at: usize,
}
impl<T> Default for Tabs<T> {
    fn default() -> Self {
        Tabs { all: vec![], at: 0 }
    }
}
impl<T> Tabs<T> {
    pub fn all(&self) -> &[T] {
        &self.all
    }
    pub fn iter_mut(&mut self) -> std::slice::IterMut<'_, T> {
        self.all.iter_mut()
    }
    pub fn len(&self) -> usize {
        self.all.len()
    }
    pub fn at(&self) -> usize {
        self.at
    }
    pub fn now(&self) -> Option<&T> {
        self.all.get(self.at)
    }
    pub fn now_mut(&mut self) -> Option<&mut T> {
        self.all.get_mut(self.at)
    }
    /// A new one comes last, and is shown.
    pub fn open(&mut self, t: T) {
        self.all.push(t);
        self.at = self.all.len() - 1;
    }
    pub fn go(&mut self, i: usize) {
        if i < self.all.len() {
            self.at = i;
        }
    }
    /// The next one, or the one before. Behind the last one comes the first.
    pub fn step(&self, back: bool) -> usize {
        let n = self.all.len().max(1);
        (self.at + if back { n - 1 } else { 1 }) % n
    }
    /// The digits 1 to 8, and 9 for the last one.
    pub fn digit(&self, d: usize) -> usize {
        if d == 9 { self.all.len().saturating_sub(1) } else { d.saturating_sub(1) }
    }
    /// The one after it is shown then, or the one before where it was the last.
    pub fn close(&mut self, i: usize) -> Option<T> {
        let gone = (i < self.all.len()).then(|| self.all.remove(i))?;
        if self.at > i || self.at >= self.all.len() {
            self.at = self.at.saturating_sub(1);
        }
        Some(gone)
    }
    /// It is taken to another place, and the one that is shown stays so.
    pub fn carry(&mut self, from: usize, to: usize) {
        if from >= self.all.len() || to >= self.all.len() || from == to {
            return;
        }
        let t = self.all.remove(from);
        self.all.insert(to, t);
        self.at = match self.at {
            a if a == from => to,
            a if from < a && a <= to => a - 1,
            a if to <= a && a < from => a + 1,
            a => a,
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn of(s: &str) -> Tabs<char> {
        let mut t = Tabs::default();
        s.chars().for_each(|c| t.open(c));
        t
    }
    fn is(t: &Tabs<char>) -> (String, Option<char>) {
        (t.all().iter().collect(), t.now().copied())
    }
    #[test]
    fn opening_and_closing() {
        let mut t = of("abcd");
        assert_eq!(is(&t), ("abcd".into(), Some('d')));
        t.go(1);
        assert_eq!((t.close(1), is(&t)), (Some('b'), ("acd".into(), Some('c'))));
        assert_eq!((t.close(0), is(&t)), (Some('a'), ("cd".into(), Some('c'))));
        t.go(1);
        assert_eq!((t.close(1), is(&t)), (Some('d'), ("c".into(), Some('c'))));
        assert_eq!((t.close(7), t.close(0), t.close(0), t.now()), (None, Some('c'), None, None));
    }
    #[test]
    fn going_round() {
        let mut t = of("abc");
        assert_eq!((t.step(false), t.step(true)), (0, 1));
        t.go(0);
        assert_eq!((t.step(false), t.step(true)), (1, 2));
        assert_eq!((t.digit(1), t.digit(3), t.digit(9)), (0, 2, 2));
        t.go(t.digit(5));
        assert_eq!(t.now(), Some(&'a'));
        assert_eq!(Tabs::<char>::default().step(true), 0);
    }
    #[test]
    fn carrying_keeps_what_is_shown() {
        for shown in 0..4 {
            for from in 0..4 {
                for to in 0..4 {
                    let mut t = of("abcd");
                    t.go(shown);
                    let (now, moved) = (t.now().copied(), t.all()[from]);
                    t.carry(from, to);
                    assert_eq!((t.now().copied(), t.all()[to], t.len()), (now, moved, 4));
                }
            }
        }
    }
}
