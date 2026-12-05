//! The reasoner: scores every action and picks one.

use std::collections::HashSet;
use std::fmt;

use crate::action::{Action, ActionId};
use crate::compensation::{Accumulator, Compensation};
use crate::error::BuildError;
use crate::selection::Selection;
use crate::state::ReasonerState;
use crate::trace::{ActionStatus, ActionTrace, ConsiderationTrace, DecisionTrace};

#[cfg(feature = "rand")]
use rand::RngExt;

/// The outcome of [`Reasoner::decide`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Decision {
    /// The chosen action, or `None` if nothing qualified and there is no
    /// fallback.
    pub action: Option<ActionId>,
    /// The chosen action's final score (0 if `action` is `None`).
    pub score: f32,
    /// The action that was current before this decision.
    pub previous: Option<ActionId>,
    /// `true` if no action qualified and the fallback was chosen.
    pub used_fallback: bool,
}

impl Decision {
    /// `true` if the chosen action differs from the previous one.
    #[must_use]
    pub fn changed(&self) -> bool {
        self.action != self.previous
    }
}

/// An immutable set of actions plus a selection policy.
///
/// A reasoner holds no per-agent data, so one reasoner (typically behind an
/// [`Arc`](std::sync::Arc)) can drive any number of agents, each with its own
/// [`ReasonerState`]. Evaluation never allocates once the state's buffers are
/// sized (the first call, or [`ReasonerState::with_capacity`]).
///
/// # Example
///
/// ```
/// use considerate::{Action, Curve, Reasoner, ReasonerState};
///
/// struct Npc { hunger: f32, threat: f32 }
///
/// let brain = Reasoner::builder()
///     .action(Action::new("eat").consider("hunger", |n: &Npc| n.hunger, Curve::linear()))
///     .action(
///         Action::new("flee")
///             .consider("threat", |n: &Npc| n.threat, Curve::power(0.5))
///             .with_weight(2.0),
///     )
///     .action(Action::new("idle").with_weight(0.1))
///     .build()
///     .unwrap();
///
/// let mut state = ReasonerState::new();
/// let calm = Npc { hunger: 0.6, threat: 0.0 };
/// let d = brain.decide(&calm, &mut state);
/// assert_eq!(brain.action_name(d.action.unwrap()), "eat");
///
/// let scary = Npc { hunger: 0.6, threat: 0.5 };
/// let d = brain.decide(&scary, &mut state);
/// assert_eq!(brain.action_name(d.action.unwrap()), "flee");
/// assert!(d.changed());
/// ```
pub struct Reasoner<C> {
    actions: Vec<Action<C>>,
    selection: Selection,
    compensation: Compensation,
    min_score: f32,
    fallback: Option<ActionId>,
    early_out: bool,
}

/// Builder for [`Reasoner`]. Obtain one with [`Reasoner::builder`].
pub struct ReasonerBuilder<C> {
    actions: Vec<Action<C>>,
    selection: Selection,
    compensation: Compensation,
    min_score: f32,
    fallback: Option<String>,
    early_out: bool,
}

impl<C> Default for ReasonerBuilder<C> {
    fn default() -> Self {
        Self {
            actions: Vec::new(),
            selection: Selection::default(),
            compensation: Compensation::default(),
            min_score: 0.0,
            fallback: None,
            early_out: true,
        }
    }
}

impl<C> ReasonerBuilder<C> {
    /// Adds an action. Actions are evaluated in the order they are added.
    #[must_use]
    pub fn action(mut self, action: Action<C>) -> Self {
        self.actions.push(action);
        self
    }

    /// Adds several actions.
    #[must_use]
    pub fn actions(mut self, actions: impl IntoIterator<Item = Action<C>>) -> Self {
        self.actions.extend(actions);
        self
    }

    /// Sets the selection strategy (default [`Selection::HighestScore`]).
    #[must_use]
    pub fn selection(mut self, selection: Selection) -> Self {
        self.selection = selection;
        self
    }

    /// Sets how consideration scores are combined (default
    /// [`Compensation::Iaus`]).
    #[must_use]
    pub fn compensation(mut self, compensation: Compensation) -> Self {
        self.compensation = compensation;
        self
    }

    /// Actions whose final score is below this are never chosen (default 0;
    /// a final score of exactly 0 is never chosen either).
    #[must_use]
    pub fn min_score(mut self, min_score: f32) -> Self {
        self.min_score = min_score;
        self
    }

    /// Names the action to choose when nothing else qualifies. The fallback
    /// is also scored normally like any other action; give it weight 0 if it
    /// should *only* ever be chosen as a fallback. Cooldowns do not block a
    /// fallback.
    #[must_use]
    pub fn fallback(mut self, action_name: impl Into<String>) -> Self {
        self.fallback = Some(action_name.into());
        self
    }

    /// Enables or disables early-out (default enabled). With early-out, an
    /// action stops evaluating considerations as soon as it provably cannot
    /// beat the current best (or reach `min_score`). This never changes the
    /// decision; it only saves work. It does not apply to
    /// `WeightedRandomTopN` or while tracing.
    #[must_use]
    pub fn early_out(mut self, enabled: bool) -> Self {
        self.early_out = enabled;
        self
    }

    /// Validates the configuration and builds the reasoner.
    ///
    /// # Errors
    ///
    /// Returns a [`BuildError`] if there are no actions, names collide, the
    /// fallback is unknown, or a weight/inertia/cooldown/min-score/selection
    /// parameter is negative, `NaN` or infinite.
    pub fn build(self) -> Result<Reasoner<C>, BuildError> {
        if self.actions.is_empty() {
            return Err(BuildError::NoActions);
        }
        u32::try_from(self.actions.len()).map_err(|_| BuildError::InvalidParameter {
            owner: "reasoner".into(),
            parameter: "action count",
            value: self.actions.len() as f64,
        })?;
        let invalid = |owner: &str, parameter: &'static str, value: f64| {
            Err(BuildError::InvalidParameter {
                owner: owner.to_owned(),
                parameter,
                value,
            })
        };
        let mut names = HashSet::new();
        for a in &self.actions {
            if !names.insert(a.name()) {
                return Err(BuildError::DuplicateAction(a.name().to_owned()));
            }
            if !(a.weight().is_finite() && a.weight() >= 0.0) {
                return invalid(a.name(), "weight", a.weight().into());
            }
            if !(a.inertia().is_finite() && a.inertia() >= 0.0) {
                return invalid(a.name(), "inertia", a.inertia().into());
            }
            if !(a.cooldown().is_finite() && a.cooldown() >= 0.0) {
                return invalid(a.name(), "cooldown", a.cooldown());
            }
        }
        if !(self.min_score.is_finite() && self.min_score >= 0.0) {
            return invalid("reasoner", "min_score", self.min_score.into());
        }
        match self.selection {
            Selection::HighestScore => {}
            #[cfg(feature = "rand")]
            Selection::WeightedRandomTopN { n } => {
                if n == 0 {
                    return invalid("reasoner", "top-n", 0.0);
                }
            }
            #[cfg(feature = "rand")]
            Selection::WeightedRandomBand { band } => {
                if !(0.0..=1.0).contains(&band) {
                    return invalid("reasoner", "band", band.into());
                }
            }
        }
        let fallback = match self.fallback {
            None => None,
            Some(name) => Some(
                self.actions
                    .iter()
                    .position(|a| a.name() == name)
                    .map(ActionId::from_index)
                    .ok_or(BuildError::UnknownFallback(name))?,
            ),
        };
        Ok(Reasoner {
            actions: self.actions,
            selection: self.selection,
            compensation: self.compensation,
            min_score: self.min_score,
            fallback,
            early_out: self.early_out,
        })
    }
}

impl<C> Reasoner<C> {
    /// Starts building a reasoner.
    #[must_use]
    pub fn builder() -> ReasonerBuilder<C> {
        ReasonerBuilder::default()
    }

    /// All actions, in declaration order (index = [`ActionId::index`]).
    #[must_use]
    pub fn actions(&self) -> &[Action<C>] {
        &self.actions
    }

    /// The action with this id.
    ///
    /// # Panics
    ///
    /// Panics if the id does not belong to this reasoner.
    #[must_use]
    pub fn action(&self, id: ActionId) -> &Action<C> {
        &self.actions[id.index()]
    }

    /// The name of the action with this id.
    ///
    /// # Panics
    ///
    /// Panics if the id does not belong to this reasoner.
    #[must_use]
    pub fn action_name(&self, id: ActionId) -> &str {
        self.actions[id.index()].name()
    }

    /// Looks up an action id by name.
    #[must_use]
    pub fn action_id(&self, name: &str) -> Option<ActionId> {
        self.actions
            .iter()
            .position(|a| a.name() == name)
            .map(ActionId::from_index)
    }

    /// The selection strategy.
    #[must_use]
    pub fn selection(&self) -> Selection {
        self.selection
    }

    /// The compensation mode.
    #[must_use]
    pub fn compensation(&self) -> Compensation {
        self.compensation
    }

    /// The minimum score.
    #[must_use]
    pub fn min_score(&self) -> f32 {
        self.min_score
    }

    /// The fallback action, if any.
    #[must_use]
    pub fn fallback(&self) -> Option<ActionId> {
        self.fallback
    }

    /// Scores one action against `ctx` (base score times weight, no inertia,
    /// ignoring cooldowns). Handy for tests and tooling.
    #[must_use]
    pub fn score_action(&self, id: ActionId, ctx: &C) -> f32 {
        let action = &self.actions[id.index()];
        let mut acc = Accumulator::new(self.compensation, action.considerations().len());
        for c in action.considerations() {
            acc.push(c.score(ctx));
            if acc.is_zero() {
                break;
            }
        }
        acc.finish() * action.weight()
    }

    /// Scores all actions, picks one according to the selection strategy and
    /// updates `state` (current action, cooldowns, last scores, RNG).
    ///
    /// Does not allocate once `state` has been sized for this reasoner.
    pub fn decide(&self, ctx: &C, state: &mut ReasonerState) -> Decision {
        self.run(ctx, state, None)
    }

    /// Like [`decide`](Self::decide), but also returns a full
    /// [`DecisionTrace`]. Allocates; meant for debugging.
    ///
    /// ```
    /// use considerate::{Action, Curve, Reasoner, ReasonerState};
    ///
    /// let r = Reasoner::builder()
    ///     .action(Action::new("drink").consider("thirst", |t: &f32| *t, Curve::linear()))
    ///     .action(Action::new("idle").with_weight(0.2))
    ///     .build()
    ///     .unwrap();
    ///
    /// let (decision, trace) = r.decide_traced(&0.7, &mut ReasonerState::new());
    /// assert_eq!(trace.chosen.as_deref(), Some("drink"));
    /// assert_eq!(trace.action("drink").unwrap().considerations[0].input, 0.7);
    /// println!("{trace}");
    /// # assert!(decision.action.is_some());
    /// ```
    pub fn decide_traced(&self, ctx: &C, state: &mut ReasonerState) -> (Decision, DecisionTrace) {
        let mut trace = DecisionTrace::new();
        let d = self.run(ctx, state, Some(&mut trace));
        (d, trace)
    }

    /// Like [`decide_traced`](Self::decide_traced), but writes into an
    /// existing trace (clearing it first) so its buffers can be reused.
    pub fn decide_traced_into(
        &self,
        ctx: &C,
        state: &mut ReasonerState,
        trace: &mut DecisionTrace,
    ) -> Decision {
        self.run(ctx, state, Some(trace))
    }

    fn run(
        &self,
        ctx: &C,
        state: &mut ReasonerState,
        mut trace: Option<&mut DecisionTrace>,
    ) -> Decision {
        let n = self.actions.len();
        state.ensure_len(n);
        let now = state.now;
        let previous = state.current.filter(|id| id.index() < n);
        let tracing = trace.is_some();
        let prune = if self.early_out && !tracing {
            self.selection.prune_factor()
        } else {
            None
        };

        if let Some(t) = trace.as_deref_mut() {
            t.clear();
            t.time = now;
            t.previous = previous.map(|id| self.action_name(id).to_owned());
            t.min_score = self.min_score;
        }

        let mut best = 0.0_f32;
        let mut best_idx: Option<usize> = None;

        for (i, action) in self.actions.iter().enumerate() {
            let is_current = previous.is_some_and(|p| p.index() == i);
            let multiplier = if is_current {
                1.0 + action.inertia()
            } else {
                1.0
            };
            let ceiling = action.weight() * multiplier;

            let cooldown_left = if is_current {
                0.0
            } else {
                state.cooldown_until[i] - now
            };
            if cooldown_left > 0.0 {
                state.scores[i] = 0.0;
                if let Some(t) = trace.as_deref_mut() {
                    t.actions.push(ActionTrace {
                        name: action.name().to_owned(),
                        status: ActionStatus::OnCooldown {
                            remaining: cooldown_left,
                        },
                        weight: action.weight(),
                        inertia_multiplier: multiplier,
                        base_score: 0.0,
                        final_score: 0.0,
                        considerations: Vec::new(),
                    });
                }
                continue;
            }

            // The score an action must reach to matter, when pruning.
            let cutoff = prune.map(|factor| {
                let vs_best = if best_idx.is_some() {
                    best * factor
                } else {
                    0.0
                };
                vs_best.max(self.min_score)
            });

            let considerations = action.considerations();
            let mut acc = Accumulator::new(self.compensation, considerations.len());
            let mut skipped = false;

            if !tracing && (ceiling <= 0.0 || cutoff.is_some_and(|cut| ceiling < cut)) {
                skipped = true;
            } else if let Some(t) = trace.as_deref_mut() {
                let mut rows = Vec::with_capacity(considerations.len());
                for c in considerations {
                    let (raw, out) = c.evaluate(ctx);
                    let factor = acc.push(out);
                    rows.push(ConsiderationTrace {
                        name: c.name().to_owned(),
                        input: raw,
                        curve: c.curve().to_string(),
                        output: out,
                        compensated: factor,
                    });
                }
                let base = acc.finish();
                t.actions.push(ActionTrace {
                    name: action.name().to_owned(),
                    status: ActionStatus::Scored,
                    weight: action.weight(),
                    inertia_multiplier: multiplier,
                    base_score: base,
                    final_score: base * ceiling,
                    considerations: rows,
                });
            } else {
                for c in considerations {
                    acc.push(c.score(ctx));
                    if acc.is_zero() {
                        break;
                    }
                    if let Some(cut) = cutoff
                        && acc.upper_bound() * ceiling < cut
                    {
                        skipped = true;
                        break;
                    }
                }
            }

            let score = if skipped { 0.0 } else { acc.finish() * ceiling };
            state.scores[i] = score;
            if score > best {
                best = score;
                best_idx = Some(i);
            }
        }

        let qualifies = |s: f32| s > 0.0 && s >= self.min_score;
        let picked: Option<usize> = match self.selection {
            Selection::HighestScore => best_idx.filter(|_| qualifies(best)),
            #[cfg(feature = "rand")]
            Selection::WeightedRandomBand { band } => {
                if best_idx.is_some() && qualifies(best) {
                    let floor = (best * (1.0 - band)).max(self.min_score);
                    weighted_pick(&state.scores, &mut state.rng, |_, s| s > 0.0 && s >= floor)
                } else {
                    None
                }
            }
            #[cfg(feature = "rand")]
            Selection::WeightedRandomTopN { n: top } => pick_top_n(state, top, &qualifies),
        };

        let (action, score, used_fallback) = match picked {
            Some(i) => (Some(ActionId::from_index(i)), state.scores[i], false),
            None => match self.fallback {
                Some(fb) => (Some(fb), state.scores[fb.index()], true),
                None => (None, 0.0, false),
            },
        };

        if action != previous
            && let Some(p) = previous
        {
            let cd = self.actions[p.index()].cooldown();
            if cd > 0.0 {
                state.cooldown_until[p.index()] = now + cd;
            }
        }
        state.current = action;

        if let Some(t) = trace {
            t.chosen = action.map(|id| self.action_name(id).to_owned());
            t.chosen_score = score;
            t.used_fallback = used_fallback;
        }

        Decision {
            action,
            score,
            previous,
            used_fallback,
        }
    }
}

/// Picks an index with probability proportional to its score, among indices
/// accepted by `include`. Two passes, no allocation.
#[cfg(feature = "rand")]
fn weighted_pick(
    scores: &[f32],
    rng: &mut rand::rngs::Xoshiro256PlusPlus,
    mut include: impl FnMut(usize, f32) -> bool,
) -> Option<usize> {
    let total: f32 = scores
        .iter()
        .enumerate()
        .filter(|&(i, &s)| include(i, s))
        .map(|(_, &s)| s)
        .sum();
    if total <= 0.0 || !total.is_finite() {
        return None;
    }
    let mut r = rng.random::<f32>() * total;
    let mut last = None;
    for (i, &s) in scores.iter().enumerate() {
        if include(i, s) {
            last = Some(i);
            if r < s {
                return Some(i);
            }
            r -= s;
        }
    }
    last
}

#[cfg(feature = "rand")]
fn pick_top_n(
    state: &mut ReasonerState,
    top: usize,
    qualifies: &impl Fn(f32) -> bool,
) -> Option<usize> {
    state.scratch.clear();
    state
        .scratch
        .extend(state.scores.iter().copied().filter(|&s| qualifies(s)));
    let count = state.scratch.len();
    if count == 0 {
        return None;
    }
    if count <= top {
        return weighted_pick(&state.scores, &mut state.rng, |_, s| qualifies(s));
    }
    // Threshold = the `top`-th largest qualifying score.
    let k = count - top;
    let (_, threshold, _) = state.scratch.select_nth_unstable_by(k, f32::total_cmp);
    let threshold = *threshold;
    let greater = state.scratch.iter().filter(|&&s| s > threshold).count();
    let equal_allowed = top - greater;
    // Members: everything above the threshold plus the first `equal_allowed`
    // actions (in declaration order) exactly at it.
    let scores = &state.scores;
    let is_member = |i: usize, s: f32| -> bool {
        if !qualifies(s) || s < threshold {
            return false;
        }
        if s > threshold {
            return true;
        }
        let rank = scores[..i]
            .iter()
            .filter(|&&p| qualifies(p) && p == threshold)
            .count();
        rank < equal_allowed
    };
    weighted_pick(scores, &mut state.rng, is_member)
}

impl<C> Clone for Reasoner<C> {
    fn clone(&self) -> Self {
        Self {
            actions: self.actions.clone(),
            selection: self.selection,
            compensation: self.compensation,
            min_score: self.min_score,
            fallback: self.fallback,
            early_out: self.early_out,
        }
    }
}

impl<C> fmt::Debug for Reasoner<C> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Reasoner")
            .field("actions", &self.actions)
            .field("selection", &self.selection)
            .field("compensation", &self.compensation)
            .field("min_score", &self.min_score)
            .field("fallback", &self.fallback)
            .field("early_out", &self.early_out)
            .finish()
    }
}

impl<C> fmt::Debug for ReasonerBuilder<C> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ReasonerBuilder")
            .field("actions", &self.actions)
            .field("selection", &self.selection)
            .field("compensation", &self.compensation)
            .field("min_score", &self.min_score)
            .field("fallback", &self.fallback)
            .field("early_out", &self.early_out)
            .finish()
    }
}
