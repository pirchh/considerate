//! # considerate
//!
//! An engine-agnostic **utility AI** library in the style of Dave Mark's
//! *Infinite Axis Utility System* (IAUS), with first-class decision traces so
//! you can always answer "why did my NPC do that?".
//!
//! ## Concepts
//!
//! * **Context** (`C`): any type you define that describes the agent's
//!   situation. The library never looks inside it.
//! * **[`Input`]**: reads one number in `[0, 1]` from the context, e.g.
//!   hunger or distance to the nearest threat. Any `Fn(&C) -> f32` works.
//! * **[`Curve`]**: shapes an input into a utility in `[0, 1]` (linear,
//!   polynomial, logistic, logit, step, smoothstep, inverse, piecewise).
//! * **[`Consideration`]**: an input plus a curve.
//! * **[`Action`]**: a named list of considerations, multiplied together with
//!   [`Compensation`] for the number of factors, then scaled by a weight, an
//!   optional inertia bonus, and gated by an optional cooldown.
//! * **[`Reasoner`]**: an immutable set of actions plus a [`Selection`]
//!   strategy, minimum score and fallback. Share one across many agents.
//! * **[`ReasonerState`]**: per-agent memory (current action, cooldowns,
//!   clock, RNG).
//! * **[`DecisionTrace`]**: a full, printable, serializable record of a
//!   decision.
//!
//! ## Quick start
//!
//! ```
//! use considerate::{Action, Curve, Reasoner, ReasonerState};
//!
//! struct Npc { hunger: f32, thirst: f32, threat: f32 }
//!
//! let brain = Reasoner::builder()
//!     .action(
//!         Action::new("eat")
//!             .consider("hunger", |n: &Npc| n.hunger, Curve::logistic(10.0, 0.5))
//!             .with_inertia(0.2),
//!     )
//!     .action(
//!         Action::new("drink")
//!             .consider("thirst", |n: &Npc| n.thirst, Curve::power(2.0))
//!             .with_inertia(0.2),
//!     )
//!     .action(
//!         Action::new("flee")
//!             .consider("threat", |n: &Npc| n.threat, Curve::smoothstep(0.2, 0.6))
//!             .with_weight(3.0),
//!     )
//!     .action(Action::new("wander").with_weight(0.1))
//!     .build()
//!     .expect("valid reasoner");
//!
//! let mut state = ReasonerState::new();
//! let npc = Npc { hunger: 0.8, thirst: 0.3, threat: 0.0 };
//!
//! let decision = brain.decide(&npc, &mut state);
//! assert_eq!(brain.action_name(decision.action.unwrap()), "eat");
//!
//! // Same thing, with an explanation:
//! let (_, trace) = brain.decide_traced(&npc, &mut state);
//! println!("{trace}");
//! ```
//!
//! ## Feature flags
//!
//! | feature | default | what it enables |
//! |---------|---------|-----------------|
//! | `rand`  | yes     | weighted-random [`Selection`] strategies (seeded, deterministic) |
//! | `serde` | no      | `Serialize`/`Deserialize` for curves, traces, settings and the `data` module |
//! | `bevy`  | no      | the `bevy` module: `Brain` component, plugin, `ChosenAction`, `ActionChanged` |

#![cfg_attr(docsrs, feature(doc_cfg))]
#![warn(missing_docs)]

mod action;
mod compensation;
mod consideration;
pub mod curve;
mod error;
pub mod input;
mod reasoner;
mod selection;
mod state;
pub mod trace;

#[cfg(feature = "serde")]
#[cfg_attr(docsrs, doc(cfg(feature = "serde")))]
pub mod data;

#[cfg(feature = "bevy")]
#[cfg_attr(docsrs, doc(cfg(feature = "bevy")))]
pub mod bevy;

pub use action::{Action, ActionId};
pub use compensation::Compensation;
pub use consideration::Consideration;
pub use curve::Curve;
pub use error::BuildError;
pub use input::{Input, InputRegistry, SharedInput};
pub use reasoner::{Decision, Reasoner, ReasonerBuilder};
pub use selection::Selection;
pub use state::{DEFAULT_SEED, ReasonerState};
pub use trace::{ActionStatus, ActionTrace, ConsiderationTrace, DecisionTrace};

// Compile and run the README's Rust examples as doctests.
#[cfg(doctest)]
#[doc = include_str!("../README.md")]
struct ReadmeDoctests;
