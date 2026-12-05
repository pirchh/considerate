//! Actions: what an agent can choose to do.

use std::fmt;

use crate::consideration::Consideration;
use crate::curve::Curve;
use crate::input::{Input, SharedInput};

/// Identifies an action inside a particular [`Reasoner`](crate::Reasoner).
///
/// It is the action's index in declaration order. Ids are only meaningful for
/// the reasoner that produced them; if you rebuild a reasoner (e.g. after
/// hot-reloading data), look ids up again by name with
/// [`Reasoner::action_id`](crate::Reasoner::action_id).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct ActionId(pub(crate) u32);

impl ActionId {
    /// The action's position in declaration order.
    #[must_use]
    pub const fn index(self) -> usize {
        self.0 as usize
    }

    /// Creates an id from an index. Prefer
    /// [`Reasoner::action_id`](crate::Reasoner::action_id) to build ids.
    ///
    /// # Panics
    ///
    /// Panics if `index` does not fit in a `u32`.
    #[must_use]
    pub fn from_index(index: usize) -> Self {
        Self(u32::try_from(index).expect("action index overflows u32"))
    }
}

impl fmt::Display for ActionId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "#{}", self.0)
    }
}

/// A candidate behaviour, scored by multiplying its considerations.
///
/// The final score of an action is
///
/// ```text
/// final = base * weight * (1 + inertia, only if it is the current action)
/// base  = Compensation::combine(consideration scores)    // in [0, 1]
/// ```
///
/// `base` is always in `[0, 1]`; `final` can exceed 1 when `weight > 1` or an
/// inertia bonus applies. Weights are the usual way to express priority
/// tiers (e.g. 1 for idle behaviours, 2 for needs, 3 for combat).
///
/// An action with no considerations has a base score of 1, so its final score
/// is just its weight: a cheap way to add a low-priority baseline such as
/// "wander" with weight 0.1.
///
/// ```
/// use considerate::{Action, Curve};
///
/// struct Npc { hunger: f32, food_nearby: bool }
///
/// let eat = Action::<Npc>::new("eat")
///     .consider("hunger", |n: &Npc| n.hunger, Curve::logistic(10.0, 0.5))
///     .consider("has food", |n: &Npc| n.food_nearby as u8 as f32, Curve::step(0.5))
///     .with_weight(2.0)
///     .with_inertia(0.25)
///     .with_cooldown(5.0);
///
/// assert_eq!(eat.name(), "eat");
/// assert_eq!(eat.considerations().len(), 2);
/// ```
pub struct Action<C> {
    name: String,
    considerations: Vec<Consideration<C>>,
    weight: f32,
    inertia: f32,
    cooldown: f64,
}

impl<C> Action<C> {
    /// Creates an action with no considerations, weight 1, no inertia and no
    /// cooldown.
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            considerations: Vec::new(),
            weight: 1.0,
            inertia: 0.0,
            cooldown: 0.0,
        }
    }

    /// Adds a consideration built from an input closure and a curve.
    #[must_use]
    pub fn consider(
        self,
        name: impl Into<String>,
        input: impl Input<C> + 'static,
        curve: Curve,
    ) -> Self {
        self.with_consideration(Consideration::new(name, input, curve))
    }

    /// Adds a consideration that uses a shared input.
    #[must_use]
    pub fn consider_shared(
        self,
        name: impl Into<String>,
        input: SharedInput<C>,
        curve: Curve,
    ) -> Self {
        self.with_consideration(Consideration::from_shared(name, input, curve))
    }

    /// Adds an existing consideration.
    #[must_use]
    pub fn with_consideration(mut self, consideration: Consideration<C>) -> Self {
        self.considerations.push(consideration);
        self
    }

    /// Sets the weight (priority multiplier). Must be finite and `>= 0`;
    /// validated when the reasoner is built.
    #[must_use]
    pub fn with_weight(mut self, weight: f32) -> Self {
        self.weight = weight;
        self
    }

    /// Sets the inertia (a.k.a. momentum) bonus. While this action is the
    /// agent's current action, its score is multiplied by `1 + inertia`.
    /// This makes agents commit to what they are doing instead of
    /// flip-flopping between two actions with similar scores. Typical values
    /// are 0.1 to 0.3. Must be finite and `>= 0`.
    #[must_use]
    pub fn with_inertia(mut self, inertia: f32) -> Self {
        self.inertia = inertia;
        self
    }

    /// Sets the cooldown in seconds. When the agent switches *away* from this
    /// action, it cannot be selected again until `cooldown` seconds of agent
    /// time have passed (see [`ReasonerState::advance`](crate::ReasonerState::advance)).
    /// Continuing the current action is never blocked. `0` disables the
    /// cooldown. Must be finite and `>= 0`.
    #[must_use]
    pub fn with_cooldown(mut self, seconds: f64) -> Self {
        self.cooldown = seconds;
        self
    }

    /// The action's name.
    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }

    /// The action's considerations, in evaluation order.
    #[must_use]
    pub fn considerations(&self) -> &[Consideration<C>] {
        &self.considerations
    }

    /// The weight.
    #[must_use]
    pub fn weight(&self) -> f32 {
        self.weight
    }

    /// The inertia bonus.
    #[must_use]
    pub fn inertia(&self) -> f32 {
        self.inertia
    }

    /// The cooldown in seconds.
    #[must_use]
    pub fn cooldown(&self) -> f64 {
        self.cooldown
    }
}

impl<C> Clone for Action<C> {
    fn clone(&self) -> Self {
        Self {
            name: self.name.clone(),
            considerations: self.considerations.clone(),
            weight: self.weight,
            inertia: self.inertia,
            cooldown: self.cooldown,
        }
    }
}

impl<C> fmt::Debug for Action<C> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Action")
            .field("name", &self.name)
            .field("considerations", &self.considerations)
            .field("weight", &self.weight)
            .field("inertia", &self.inertia)
            .field("cooldown", &self.cooldown)
            .finish()
    }
}
