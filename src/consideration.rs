//! Considerations: an input paired with a response curve.

use std::fmt;
use std::sync::Arc;

use crate::curve::Curve;
use crate::input::{Input, SharedInput};

/// One factor in an action's score: an [`Input`] read from the context and
/// shaped by a [`Curve`].
///
/// ```
/// use considerate::{Consideration, Curve};
///
/// struct Npc { hunger: f32 }
///
/// let c = Consideration::new("hungry", |n: &Npc| n.hunger, Curve::power(2.0));
/// assert_eq!(c.score(&Npc { hunger: 0.5 }), 0.25);
///
/// let (raw, out) = c.evaluate(&Npc { hunger: 0.5 });
/// assert_eq!((raw, out), (0.5, 0.25));
/// ```
pub struct Consideration<C> {
    name: String,
    input: SharedInput<C>,
    curve: Curve,
}

impl<C> Consideration<C> {
    /// Creates a consideration. The curve is [normalized](Curve::normalized).
    pub fn new(name: impl Into<String>, input: impl Input<C> + 'static, curve: Curve) -> Self {
        Self::from_shared(name, Arc::new(input), curve)
    }

    /// Creates a consideration from an input that is already shared (for
    /// example one taken from an [`InputRegistry`](crate::InputRegistry)).
    pub fn from_shared(name: impl Into<String>, input: SharedInput<C>, curve: Curve) -> Self {
        Self {
            name: name.into(),
            input,
            curve: curve.normalized(),
        }
    }

    /// The consideration's name (shown in traces).
    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }

    /// The response curve.
    #[must_use]
    pub fn curve(&self) -> &Curve {
        &self.curve
    }

    /// The input.
    #[must_use]
    pub fn input(&self) -> &SharedInput<C> {
        &self.input
    }

    /// Reads the input and returns `(raw_input, curve_output)`.
    /// `curve_output` is always in `[0, 1]`.
    #[inline]
    pub fn evaluate(&self, ctx: &C) -> (f32, f32) {
        let raw = self.input.read(ctx);
        (raw, self.curve.evaluate(raw))
    }

    /// Reads the input and returns the curve output in `[0, 1]`.
    #[inline]
    pub fn score(&self, ctx: &C) -> f32 {
        self.evaluate(ctx).1
    }
}

impl<C> Clone for Consideration<C> {
    fn clone(&self) -> Self {
        Self {
            name: self.name.clone(),
            input: Arc::clone(&self.input),
            curve: self.curve.clone(),
        }
    }
}

impl<C> fmt::Debug for Consideration<C> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Consideration")
            .field("name", &self.name)
            .field("curve", &self.curve)
            .finish_non_exhaustive()
    }
}
