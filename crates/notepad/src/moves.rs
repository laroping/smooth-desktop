//! What moves and fades in the window, as in the terminal: each has a number that runs to where it belongs on a spring, and the
//! window is painted again only while one of them is on its way.
use smooth_motion::{Animated, Spring};
use std::collections::HashMap;
use std::time::Instant;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum What {
    /// Of a tab, by its number: where it is, how wide, how much it is chosen and pointed at.
    X(usize),
    W(usize),
    On(usize),
    Hot(usize),
    Cross(usize),
    /// Where the button behind the last tab is.
    Add,
    /// How much something else is pointed at.
    Lit(crate::paint::Hot),
}

const QUICK: Spring = Spring { omega: 26.0, zeta: 1.0 };
const SLIDE: Spring = Spring { omega: 22.0, zeta: 0.9 };

#[derive(Default)]
pub struct Moves {
    at: HashMap<What, Animated>,
    /// One of them was on its way when it was last asked for.
    pub busy: bool,
}
impl Moves {
    /// Where `what` is now, on its way to `to`. Seen for the first time it starts at `from`.
    pub fn to(&mut self, what: What, from: f32, to: f32) -> f32 {
        let now = Instant::now();
        let a = self.at.entry(what).or_insert_with(|| Animated::new(from));
        if a.target() != to {
            let spring = if matches!(what, What::X(_) | What::W(_) | What::Add) { SLIDE } else { QUICK };
            a.go(now, to, winrust_common::motion::enabled().then_some(spring));
        }
        self.busy |= !a.settled(now);
        a.value(now)
    }
    pub fn forget(&mut self, tab: usize) {
        for w in [What::X(tab), What::W(tab), What::On(tab), What::Hot(tab), What::Cross(tab)] {
            self.at.remove(&w);
        }
    }
}
