//! Combining consideration scores into an action score.
//!
//! Multiplying scores in `[0, 1]` has a well-known bias: the more factors an
//! action has, the lower its product tends to be, even if every factor is
//! "pretty good". An action with four considerations at 0.9 scores
//! `0.9^4 = 0.656`, while an action with one consideration at 0.7 beats it.
//! [`Compensation`] counteracts this.

#[cfg(feature = "serde")]
use serde::{Deserialize, Serialize};

/// How consideration scores are combined into an action's base score.
///
/// All modes return a value in `[0, 1]`, and all of them return 0 as soon as
/// any single consideration scores 0 (a consideration can always veto an
/// action). An action with no considerations has a base score of 1.
///
/// # The IAUS compensation factor (default)
///
/// From Dave Mark's *Infinite Axis Utility System* (GDC 2015, "Building a
/// Better Centaur"). For an action with `n` considerations, each consideration
/// score `s` is adjusted before multiplying:
///
/// ```text
/// modification = 1 - 1/n
/// make_up      = (1 - s) * modification
/// s'           = s + make_up * s
/// score        = s'_1 * s'_2 * ... * s'_n
/// ```
///
/// With `n = 1` nothing changes; with more considerations, each factor is
/// pulled up towards 1 in proportion to how far below 1 it is. A factor of
/// exactly 1 or exactly 0 is never changed.
///
/// ```
/// use considerate::Compensation;
///
/// // Four considerations at 0.9: plain product = 0.656..., IAUS = 0.876...
/// let plain = Compensation::None.combine([0.9; 4]);
/// let iaus = Compensation::Iaus.combine([0.9; 4]);
/// assert!((plain - 0.6561).abs() < 1e-4);
/// // s' = 0.9 + (0.1 * 0.75) * 0.9 = 0.9675; 0.9675^4 = 0.8762
/// assert!((iaus - 0.9675f32.powi(4)).abs() < 1e-6);
/// ```
///
/// Note that compensation depends on `n`, so adding a consideration that
/// always returns 1.0 to an action slightly *raises* that action's score
/// (its other factors get more make-up). It never lowers it.
///
/// # Geometric mean
///
/// `score = (s_1 * ... * s_n) ^ (1/n)`. Fully removes the count bias (four
/// factors at 0.9 score 0.9), at the cost of making a single weak factor
/// less decisive.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Hash)]
#[cfg_attr(feature = "serde", derive(Serialize, Deserialize))]
pub enum Compensation {
    /// Plain product, no compensation.
    None,
    /// Dave Mark's IAUS make-up formula (see the type docs). The default.
    #[default]
    Iaus,
    /// Geometric mean of the consideration scores.
    GeometricMean,
}

impl Compensation {
    /// Combines consideration scores (each clamped to `[0, 1]`) into a base
    /// score in `[0, 1]`.
    #[must_use]
    pub fn combine(self, scores: impl IntoIterator<Item = f32>) -> f32 {
        let scores = scores.into_iter();
        // Two passes would need the count up front; collect the count cheaply
        // when the iterator knows it, otherwise fall back to a small buffer.
        let (lo, hi) = scores.size_hint();
        if Some(lo) == hi {
            let mut acc = Accumulator::new(self, lo);
            for s in scores {
                acc.push(s);
            }
            acc.finish()
        } else {
            let buf: Vec<f32> = scores.collect();
            let mut acc = Accumulator::new(self, buf.len());
            for s in buf {
                acc.push(s);
            }
            acc.finish()
        }
    }
}

/// Incremental combiner used by the reasoner hot loop (no allocation).
#[derive(Debug, Clone, Copy)]
pub(crate) struct Accumulator {
    mode: Compensation,
    n: usize,
    modification: f32,
    product: f32,
}

impl Accumulator {
    #[inline]
    pub(crate) fn new(mode: Compensation, n: usize) -> Self {
        let modification = if n == 0 { 0.0 } else { 1.0 - 1.0 / n as f32 };
        Self {
            mode,
            n,
            modification,
            product: 1.0,
        }
    }

    /// Adds one consideration score; returns the factor actually multiplied
    /// in (the compensated score for IAUS, the raw score otherwise).
    #[inline]
    pub(crate) fn push(&mut self, score: f32) -> f32 {
        let s = crate::curve::clamp01(score);
        let factor = match self.mode {
            Compensation::Iaus => {
                let make_up = (1.0 - s) * self.modification;
                (s + make_up * s).min(1.0)
            }
            Compensation::None | Compensation::GeometricMean => s,
        };
        self.product *= factor;
        factor
    }

    /// An upper bound on the final score given the factors seen so far
    /// (remaining factors are all <= 1).
    #[inline]
    pub(crate) fn upper_bound(&self) -> f32 {
        self.finish()
    }

    #[inline]
    pub(crate) fn is_zero(&self) -> bool {
        self.product <= 0.0
    }

    #[inline]
    pub(crate) fn finish(&self) -> f32 {
        match self.mode {
            Compensation::GeometricMean if self.n > 1 => {
                self.product.max(0.0).powf(1.0 / self.n as f32)
            }
            _ => self.product,
        }
        .clamp(0.0, 1.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn single_consideration_is_unchanged() {
        for mode in [
            Compensation::None,
            Compensation::Iaus,
            Compensation::GeometricMean,
        ] {
            assert_eq!(mode.combine([0.37]), 0.37);
        }
    }

    #[test]
    fn empty_is_one() {
        assert_eq!(Compensation::Iaus.combine(std::iter::empty()), 1.0);
    }

    #[test]
    fn unsized_iterator_path() {
        let v = [0.5, 0.5];
        let a = Compensation::Iaus.combine(v.iter().copied().filter(|_| true));
        let b = Compensation::Iaus.combine(v);
        assert_eq!(a, b);
    }
}
