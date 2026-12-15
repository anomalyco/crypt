//! A small seeded generator (mulberry32), so the synthetic mailbox is the same on every launch.

pub(crate) struct Random {
    state: u32,
}

impl Random {
    pub(crate) fn new(seed: u32) -> Self {
        Random { state: seed }
    }

    /// A number in [0, 1).
    pub(crate) fn next(&mut self) -> f64 {
        self.state = self.state.wrapping_add(0x6d2b_79f5);
        let s = self.state;
        let mut t = (s ^ (s >> 15)).wrapping_mul(1 | s);
        t = t.wrapping_add((t ^ (t >> 7)).wrapping_mul(61 | t)) ^ t;
        f64::from(t ^ (t >> 14)) / 4_294_967_296.0
    }

    /// An integer in min..=max.
    pub(crate) fn int(&mut self, min: i64, max: i64) -> i64 {
        min + (self.next() * (max - min + 1) as f64).floor() as i64
    }

    pub(crate) fn pick<'a, T>(&mut self, items: &'a [T]) -> &'a T {
        let i = ((self.next() * items.len() as f64).floor() as usize).min(items.len().saturating_sub(1));
        &items[i]
    }

    pub(crate) fn chance(&mut self, p: f64) -> bool {
        self.next() < p
    }
}
