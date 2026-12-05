//! Data-driven reasoners (requires the `serde` feature).
//!
//! Designers describe actions and considerations in RON, JSON, TOML or any
//! other serde format, referring to inputs by name. Programmers register
//! those inputs once in an [`InputRegistry`]. [`ReasonerDef::build`] wires
//! the two together and validates everything.
//!
//! Because a [`Reasoner`] is immutable and agent memory lives in
//! [`ReasonerState`](crate::ReasonerState), hot-reloading is just: re-read
//! the file, rebuild, swap the `Arc<Reasoner>`, and (if the action list
//! changed) call [`ReasonerState::reset`](crate::ReasonerState::reset) or
//! remap the current action by name.
//!
//! # Format
//!
//! ```
//! use considerate::{data::ReasonerDef, InputRegistry, ReasonerState};
//!
//! struct Npc { hunger: f32, energy: f32 }
//!
//! let ron_text = r#"
//! (
//!     min_score: 0.05,
//!     fallback: Some("idle"),
//!     actions: [
//!         (
//!             name: "eat",
//!             inertia: 0.2,
//!             considerations: [
//!                 (input: "hunger", curve: Logistic(slope: 12.0, x_shift: 0.5)),
//!             ],
//!         ),
//!         (
//!             name: "sleep",
//!             considerations: [
//!                 (name: "tired", input: "energy", curve: Linear(slope: -1.0, y_shift: 1.0)),
//!             ],
//!         ),
//!         (name: "idle", weight: 0.0),
//!     ],
//! )
//! "#;
//!
//! let def: ReasonerDef = ron::from_str(ron_text).unwrap();
//!
//! let mut inputs = InputRegistry::<Npc>::new();
//! inputs
//!     .register("hunger", |n: &Npc| n.hunger)
//!     .register("energy", |n: &Npc| n.energy);
//!
//! let reasoner = def.build(&inputs).unwrap();
//! let d = reasoner.decide(&Npc { hunger: 0.9, energy: 0.8 }, &mut ReasonerState::new());
//! assert_eq!(reasoner.action_name(d.action.unwrap()), "eat");
//! ```
//!
//! Every field except `actions`, an action's `name`, and a consideration's
//! `input` and `curve` is optional. A consideration's `name` defaults to its
//! input name.

use serde::{Deserialize, Serialize};

use crate::action::Action;
use crate::compensation::Compensation;
use crate::consideration::Consideration;
use crate::curve::Curve;
use crate::error::BuildError;
use crate::input::InputRegistry;
use crate::reasoner::Reasoner;
use crate::selection::Selection;

fn one() -> f32 {
    1.0
}

fn yes() -> bool {
    true
}

/// Serializable description of a [`Reasoner`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ReasonerDef {
    /// Selection strategy (default `HighestScore`).
    #[serde(default)]
    pub selection: Selection,
    /// Score combination (default `Iaus`).
    #[serde(default)]
    pub compensation: Compensation,
    /// Minimum score for an action to be chosen (default 0).
    #[serde(default)]
    pub min_score: f32,
    /// Name of the fallback action (default none).
    #[serde(default)]
    pub fallback: Option<String>,
    /// Whether early-out pruning is enabled (default true).
    #[serde(default = "yes")]
    pub early_out: bool,
    /// The actions, in evaluation order.
    pub actions: Vec<ActionDef>,
}

/// Serializable description of an [`Action`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ActionDef {
    /// Unique action name.
    pub name: String,
    /// Weight (default 1).
    #[serde(default = "one")]
    pub weight: f32,
    /// Inertia bonus (default 0).
    #[serde(default)]
    pub inertia: f32,
    /// Cooldown in seconds (default 0).
    #[serde(default)]
    pub cooldown: f64,
    /// Considerations (default none, i.e. base score 1).
    #[serde(default)]
    pub considerations: Vec<ConsiderationDef>,
}

/// Serializable description of a [`Consideration`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ConsiderationDef {
    /// Display name. Empty (the default) means "use the input name".
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub name: String,
    /// Name of a registered input.
    pub input: String,
    /// Response curve.
    pub curve: Curve,
}

impl ReasonerDef {
    /// Builds a reasoner, resolving input names through `inputs`.
    ///
    /// # Errors
    ///
    /// [`BuildError::UnknownInput`] for an unregistered input name, plus any
    /// error from [`ReasonerBuilder::build`](crate::ReasonerBuilder::build).
    pub fn build<C>(&self, inputs: &InputRegistry<C>) -> Result<Reasoner<C>, BuildError> {
        let mut builder = Reasoner::builder()
            .selection(self.selection)
            .compensation(self.compensation)
            .min_score(self.min_score)
            .early_out(self.early_out);
        if let Some(fb) = &self.fallback {
            builder = builder.fallback(fb.clone());
        }
        for a in &self.actions {
            let mut action = Action::new(a.name.clone())
                .with_weight(a.weight)
                .with_inertia(a.inertia)
                .with_cooldown(a.cooldown);
            for c in &a.considerations {
                let input = inputs
                    .get(&c.input)
                    .ok_or_else(|| BuildError::UnknownInput {
                        action: a.name.clone(),
                        input: c.input.clone(),
                    })?;
                let name = if c.name.is_empty() {
                    c.input.clone()
                } else {
                    c.name.clone()
                };
                action = action.with_consideration(Consideration::from_shared(
                    name,
                    input.clone(),
                    c.curve.clone(),
                ));
            }
            builder = builder.action(action);
        }
        builder.build()
    }
}
