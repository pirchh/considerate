//! Inputs: how considerations read the world.
//!
//! An [`Input`] reads a single number from your context type `C` (whatever
//! your game passes to [`Reasoner::decide`](crate::Reasoner::decide)). Inputs
//! are expected to return a value normalized to `[0, 1]`; anything outside is
//! clamped by the [`Curve`](crate::Curve) that consumes it.
//!
//! Any `Fn(&C) -> f32 + Send + Sync` closure or function is an input.

use std::collections::HashMap;
use std::fmt;
use std::sync::Arc;

/// Reads a normalized `f32` from a context.
///
/// Implemented for every `Fn(&C) -> f32 + Send + Sync`, so you rarely need to
/// implement it by hand. Implement it manually when an input carries
/// configuration (e.g. a normalisation range):
///
/// ```
/// use considerate::Input;
///
/// struct Npc { distance_to_threat: f32 }
///
/// /// Distance remapped so 0 m -> 1.0 ("very close") and >= max m -> 0.0.
/// struct Proximity { max: f32 }
///
/// impl Input<Npc> for Proximity {
///     fn read(&self, npc: &Npc) -> f32 {
///         1.0 - (npc.distance_to_threat / self.max).clamp(0.0, 1.0)
///     }
/// }
///
/// let p = Proximity { max: 20.0 };
/// assert_eq!(p.read(&Npc { distance_to_threat: 5.0 }), 0.75);
/// ```
pub trait Input<C: ?Sized>: Send + Sync {
    /// Returns the input value, ideally in `[0, 1]`.
    fn read(&self, ctx: &C) -> f32;
}

impl<C: ?Sized, F> Input<C> for F
where
    F: Fn(&C) -> f32 + Send + Sync,
{
    #[inline]
    fn read(&self, ctx: &C) -> f32 {
        self(ctx)
    }
}

/// A reference-counted, type-erased input. Cheap to clone and share between
/// many considerations and reasoners.
pub type SharedInput<C> = Arc<dyn Input<C>>;

/// A name → input lookup table, used to build reasoners from data.
///
/// Register each input once in code; designers then refer to it by name in
/// RON/JSON definitions (see [`ReasonerDef`](crate::data::ReasonerDef), behind
/// the `serde` feature).
///
/// ```
/// use considerate::InputRegistry;
///
/// struct Npc { hunger: f32, thirst: f32 }
///
/// let mut inputs = InputRegistry::<Npc>::new();
/// inputs
///     .register("hunger", |n: &Npc| n.hunger)
///     .register("thirst", |n: &Npc| n.thirst);
///
/// let hunger = inputs.get("hunger").unwrap();
/// assert_eq!(hunger.read(&Npc { hunger: 0.3, thirst: 0.9 }), 0.3);
/// assert!(inputs.get("fatigue").is_none());
/// ```
pub struct InputRegistry<C> {
    inputs: HashMap<String, SharedInput<C>>,
}

impl<C> InputRegistry<C> {
    /// Creates an empty registry.
    #[must_use]
    pub fn new() -> Self {
        Self {
            inputs: HashMap::new(),
        }
    }

    /// Registers `input` under `name`, replacing any previous input with that
    /// name.
    pub fn register(
        &mut self,
        name: impl Into<String>,
        input: impl Input<C> + 'static,
    ) -> &mut Self {
        self.inputs.insert(name.into(), Arc::new(input));
        self
    }

    /// Registers an already shared input under `name`.
    pub fn register_shared(&mut self, name: impl Into<String>, input: SharedInput<C>) -> &mut Self {
        self.inputs.insert(name.into(), input);
        self
    }

    /// Looks up an input by name.
    #[must_use]
    pub fn get(&self, name: &str) -> Option<&SharedInput<C>> {
        self.inputs.get(name)
    }

    /// Returns `true` if an input with this name is registered.
    #[must_use]
    pub fn contains(&self, name: &str) -> bool {
        self.inputs.contains_key(name)
    }

    /// Iterates over registered input names (in unspecified order).
    pub fn names(&self) -> impl Iterator<Item = &str> {
        self.inputs.keys().map(String::as_str)
    }

    /// Number of registered inputs.
    #[must_use]
    pub fn len(&self) -> usize {
        self.inputs.len()
    }

    /// Returns `true` if no inputs are registered.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.inputs.is_empty()
    }
}

impl<C> Default for InputRegistry<C> {
    fn default() -> Self {
        Self::new()
    }
}

impl<C> Clone for InputRegistry<C> {
    fn clone(&self) -> Self {
        Self {
            inputs: self.inputs.clone(),
        }
    }
}

impl<C> fmt::Debug for InputRegistry<C> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut names: Vec<&str> = self.names().collect();
        names.sort_unstable();
        f.debug_struct("InputRegistry")
            .field("inputs", &names)
            .finish()
    }
}
