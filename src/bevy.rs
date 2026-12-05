//! Optional Bevy integration (requires the `bevy` feature).
//!
//! The integration is deliberately small:
//!
//! * [`Brain<C>`]: a component holding a shared [`Reasoner<C>`], the agent's
//!   [`ReasonerState`] and an evaluation interval.
//! * [`ConsideratePlugin<C>`]: adds a system (in [`ConsiderateSystems`],
//!   in `Update`) that, for each entity with both a `C` component and a
//!   `Brain<C>`, re-evaluates the reasoner whenever the brain's interval has
//!   elapsed.
//! * [`ChosenAction`]: a component the system inserts, updates (only when
//!   the choice changes, so `Changed<ChosenAction>` is meaningful) and removes
//!   (when nothing is chosen).
//! * [`ActionChanged`]: a message written whenever an entity's choice changes.
//!
//! The context type `C` is a component on the agent entity. If your
//! decision inputs live in several components, add a small system that
//! assembles them into one context component before
//! [`ConsiderateSystems::Evaluate`].
//!
//! The crate depends on `bevy_app`, `bevy_ecs` and `bevy_time` directly (not
//! on the `bevy` umbrella crate), which keeps compile times down. The types
//! are the same ones the `bevy` crate re-exports.
//!
//! ```
//! use std::sync::Arc;
//! use std::time::Duration;
//! use bevy_app::App;
//! use bevy_ecs::prelude::*;
//! use bevy_time::{TimePlugin, TimeUpdateStrategy};
//! use considerate::bevy::{Brain, ChosenAction, ConsideratePlugin};
//! use considerate::{Action, Curve, Reasoner};
//!
//! #[derive(Component)]
//! struct Needs { hunger: f32 }
//!
//! let reasoner = Arc::new(
//!     Reasoner::builder()
//!         .action(Action::new("eat").consider("hunger", |n: &Needs| n.hunger, Curve::linear()))
//!         .action(Action::new("idle").with_weight(0.3))
//!         .build()
//!         .unwrap(),
//! );
//!
//! let mut app = App::new();
//! app.add_plugins((TimePlugin, ConsideratePlugin::<Needs>::default()))
//!     .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_millis(100)));
//! let npc = app
//!     .world_mut()
//!     .spawn((Needs { hunger: 0.9 }, Brain::new(reasoner).with_interval(0.25)))
//!     .id();
//! app.update();
//!
//! let chosen = app.world().get::<ChosenAction>(npc).unwrap();
//! assert_eq!(&*chosen.name, "eat");
//! ```

use std::marker::PhantomData;
use std::sync::Arc;

use bevy_app::{App, Plugin, Update};
use bevy_ecs::prelude::*;
use bevy_time::Time;

use crate::action::ActionId;
use crate::reasoner::{Decision, Reasoner};
use crate::state::ReasonerState;

/// System sets used by the plugin.
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub enum ConsiderateSystems {
    /// Evaluates due brains and updates [`ChosenAction`].
    Evaluate,
}

/// Holds a shared reasoner plus per-agent state. Pair it with a `C`
/// component on the same entity.
#[derive(Component)]
pub struct Brain<C: Send + Sync + 'static> {
    reasoner: Arc<Reasoner<C>>,
    /// Per-agent reasoner memory.
    pub state: ReasonerState,
    interval: f64,
    next_evaluation: f64,
    last_decision: Option<Decision>,
}

impl<C: Send + Sync + 'static> Brain<C> {
    /// Creates a brain that evaluates every frame. Weighted-random selection
    /// uses the default seed; see [`Brain::with_seed`].
    #[must_use]
    pub fn new(reasoner: Arc<Reasoner<C>>) -> Self {
        let state =
            ReasonerState::with_capacity(reasoner.actions().len(), crate::state::DEFAULT_SEED);
        Self {
            reasoner,
            state,
            interval: 0.0,
            next_evaluation: f64::NEG_INFINITY,
            last_decision: None,
        }
    }

    /// Evaluates at most once every `seconds` of (virtual) time.
    #[must_use]
    pub fn with_interval(mut self, seconds: f64) -> Self {
        self.interval = seconds.max(0.0);
        self
    }

    /// Seeds the per-agent RNG used by weighted-random selection.
    #[must_use]
    pub fn with_seed(mut self, seed: u64) -> Self {
        self.state = ReasonerState::with_capacity(self.reasoner.actions().len(), seed);
        self
    }

    /// The shared reasoner.
    #[must_use]
    pub fn reasoner(&self) -> &Arc<Reasoner<C>> {
        &self.reasoner
    }

    /// Replaces the reasoner (e.g. after hot-reloading data). The current
    /// action is remapped by name and cooldowns are cleared. The next update
    /// re-evaluates immediately.
    pub fn set_reasoner(&mut self, reasoner: Arc<Reasoner<C>>) {
        let current = self
            .state
            .current()
            .map(|id| self.reasoner.action_name(id).to_owned());
        self.state.reset();
        self.state
            .set_current(current.and_then(|name| reasoner.action_id(&name)));
        self.reasoner = reasoner;
        self.next_evaluation = f64::NEG_INFINITY;
    }

    /// The evaluation interval in seconds.
    #[must_use]
    pub fn interval(&self) -> f64 {
        self.interval
    }

    /// The most recent decision, if the brain has been evaluated.
    #[must_use]
    pub fn last_decision(&self) -> Option<&Decision> {
        self.last_decision.as_ref()
    }

    /// Requests evaluation on the next update regardless of the interval.
    pub fn evaluate_now(&mut self) {
        self.next_evaluation = f64::NEG_INFINITY;
    }
}

/// The action an entity's brain currently wants to perform.
#[derive(Component, Debug, Clone, PartialEq)]
pub struct ChosenAction {
    /// Id within the brain's reasoner.
    pub id: ActionId,
    /// The action's name.
    pub name: Arc<str>,
}

/// Written when an entity's chosen action changes.
#[derive(Message, Debug, Clone, PartialEq)]
pub struct ActionChanged {
    /// The agent.
    pub entity: Entity,
    /// The previous action, if any.
    pub previous: Option<ActionId>,
    /// The new action, if any.
    pub action: Option<ActionId>,
}

/// Registers the evaluation system for context component `C`. Add one
/// plugin per context type.
pub struct ConsideratePlugin<C> {
    _marker: PhantomData<fn() -> C>,
}

impl<C> Default for ConsideratePlugin<C> {
    fn default() -> Self {
        Self {
            _marker: PhantomData,
        }
    }
}

impl<C: Component> Plugin for ConsideratePlugin<C> {
    fn build(&self, app: &mut App) {
        app.add_message::<ActionChanged>().add_systems(
            Update,
            evaluate_brains::<C>.in_set(ConsiderateSystems::Evaluate),
        );
    }
}

/// The system added by [`ConsideratePlugin`]. Public so you can schedule it
/// yourself (e.g. in `FixedUpdate`) instead of using the plugin.
pub fn evaluate_brains<C: Component>(
    time: Res<Time>,
    mut commands: Commands,
    mut brains: Query<(Entity, &C, &mut Brain<C>, Option<&mut ChosenAction>)>,
    mut changes: MessageWriter<ActionChanged>,
) {
    let now = time.elapsed_secs_f64();
    for (entity, ctx, mut brain, chosen) in &mut brains {
        if now < brain.next_evaluation {
            continue;
        }
        let brain = &mut *brain;
        brain.next_evaluation = now + brain.interval;
        brain.state.set_time(now);
        let decision = brain.reasoner.decide(ctx, &mut brain.state);
        brain.last_decision = Some(decision);

        let unchanged_component = matches!(
            (&chosen, decision.action),
            (Some(c), Some(id)) if c.id == id
        );
        if !unchanged_component {
            match (decision.action, chosen) {
                (Some(id), Some(mut c)) => {
                    c.id = id;
                    c.name = Arc::from(brain.reasoner.action_name(id));
                }
                (Some(id), None) => {
                    commands.entity(entity).insert(ChosenAction {
                        id,
                        name: Arc::from(brain.reasoner.action_name(id)),
                    });
                }
                (None, Some(_)) => {
                    commands.entity(entity).remove::<ChosenAction>();
                }
                (None, None) => {}
            }
        }
        if decision.changed() {
            changes.write(ActionChanged {
                entity,
                previous: decision.previous,
                action: decision.action,
            });
        }
    }
}
