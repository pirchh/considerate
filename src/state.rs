//! Per-agent decision memory.

use crate::action::ActionId;

#[cfg(feature = "rand")]
use rand::{SeedableRng, rngs::Xoshiro256PlusPlus};

/// Default RNG seed used by [`ReasonerState::new`].
pub const DEFAULT_SEED: u64 = 0x5EED_C0DE_D00D_F00D;

/// Everything a [`Reasoner`](crate::Reasoner) remembers about one agent
/// between decisions: the current action (for inertia), the agent clock and
/// cooldowns, the last scores, and the RNG for weighted-random selection.
///
/// Reasoners are immutable and can be shared by thousands of agents; each
/// agent owns one `ReasonerState`.
///
/// Time is whatever unit you advance it in; cooldowns are expressed in the
/// same unit (seconds by convention).
///
/// ```
/// use considerate::ReasonerState;
///
/// let mut state = ReasonerState::with_seed(42);
/// state.advance(0.5);
/// state.advance(0.25);
/// assert_eq!(state.now(), 0.75);
/// assert_eq!(state.current(), None);
/// ```
#[derive(Debug, Clone)]
pub struct ReasonerState {
    pub(crate) current: Option<ActionId>,
    pub(crate) now: f64,
    pub(crate) cooldown_until: Vec<f64>,
    pub(crate) scores: Vec<f32>,
    #[cfg(feature = "rand")]
    pub(crate) scratch: Vec<f32>,
    #[cfg(feature = "rand")]
    pub(crate) rng: Xoshiro256PlusPlus,
}

impl ReasonerState {
    /// Creates a state at time 0 with the [`DEFAULT_SEED`]. Agents that use
    /// weighted-random selection should normally get distinct seeds via
    /// [`ReasonerState::with_seed`].
    #[must_use]
    pub fn new() -> Self {
        Self::with_seed(DEFAULT_SEED)
    }

    /// Creates a state at time 0 whose RNG is seeded with `seed`. Without the
    /// `rand` feature the seed is ignored.
    #[must_use]
    #[cfg_attr(not(feature = "rand"), allow(unused_variables))]
    pub fn with_seed(seed: u64) -> Self {
        Self {
            current: None,
            now: 0.0,
            cooldown_until: Vec::new(),
            scores: Vec::new(),
            #[cfg(feature = "rand")]
            scratch: Vec::new(),
            #[cfg(feature = "rand")]
            rng: Xoshiro256PlusPlus::seed_from_u64(seed),
        }
    }

    /// Creates a state with buffers pre-sized for a reasoner with
    /// `action_count` actions, so even the first decision does not allocate.
    #[must_use]
    pub fn with_capacity(action_count: usize, seed: u64) -> Self {
        let mut s = Self::with_seed(seed);
        s.ensure_len(action_count);
        s
    }

    /// The action chosen by the last decision, if any.
    #[must_use]
    pub fn current(&self) -> Option<ActionId> {
        self.current
    }

    /// The agent clock.
    #[must_use]
    pub fn now(&self) -> f64 {
        self.now
    }

    /// Advances the agent clock by `dt`.
    pub fn advance(&mut self, dt: f64) {
        self.now += dt;
    }

    /// Sets the agent clock (e.g. from an engine's elapsed time).
    pub fn set_time(&mut self, now: f64) {
        self.now = now;
    }

    /// Final scores from the most recent decision, indexed by
    /// [`ActionId::index`]. Actions that were skipped by early-out, are on
    /// cooldown or were vetoed by a zero consideration show 0.
    #[must_use]
    pub fn last_scores(&self) -> &[f32] {
        &self.scores
    }

    /// Returns `true` if `action` is cooling down at the current time.
    #[must_use]
    pub fn is_on_cooldown(&self, action: ActionId) -> bool {
        self.cooldown_remaining(action) > 0.0
    }

    /// Remaining cooldown for `action`, or 0.
    #[must_use]
    pub fn cooldown_remaining(&self, action: ActionId) -> f64 {
        self.cooldown_until
            .get(action.index())
            .map_or(0.0, |until| (until - self.now).max(0.0))
    }

    /// Puts `action` on cooldown for `duration` from now, regardless of its
    /// configured cooldown. Use this when an action *completes* in your game
    /// logic and you want to block it immediately.
    pub fn start_cooldown(&mut self, action: ActionId, duration: f64) {
        self.ensure_len(action.index() + 1);
        self.cooldown_until[action.index()] = self.now + duration;
    }

    /// Clears the current action and all cooldowns but keeps the clock and
    /// RNG. Call this after swapping in a rebuilt reasoner whose action list
    /// changed.
    pub fn reset(&mut self) {
        self.current = None;
        self.cooldown_until.fill(f64::NEG_INFINITY);
        self.scores.fill(0.0);
    }

    /// Forces the current action (e.g. after hot-reloading, re-map it by
    /// name with [`Reasoner::action_id`](crate::Reasoner::action_id)).
    pub fn set_current(&mut self, action: Option<ActionId>) {
        self.current = action;
    }

    pub(crate) fn ensure_len(&mut self, n: usize) {
        if self.cooldown_until.len() < n {
            self.cooldown_until.resize(n, f64::NEG_INFINITY);
        }
        if self.scores.len() != n {
            self.scores.resize(n, 0.0);
        }
        #[cfg(feature = "rand")]
        if self.scratch.capacity() < n {
            self.scratch.reserve(n - self.scratch.len());
        }
    }
}

impl Default for ReasonerState {
    fn default() -> Self {
        Self::new()
    }
}
