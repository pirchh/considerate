//! A terminal survival NPC: eat, drink, sleep, flee or wander.
//!
//! Run with:
//!
//! ```text
//! cargo run --example survival            # one line per tick, a trace on every change
//! cargo run --example survival -- --all   # a full trace every tick
//! ```

#[path = "shared/world.rs"]
mod world;

use considerate::{Action, Curve, DecisionTrace, Reasoner, ReasonerState};
use world::{Senses, World};

fn build_brain() -> Reasoner<Senses> {
    let safe = || Curve::inverse_linear();
    Reasoner::builder()
        .min_score(0.05)
        .fallback("wander")
        .action(
            Action::new("flee")
                .consider("threat", |s: &Senses| s.threat, Curve::smoothstep(0.3, 0.8))
                .with_weight(3.0),
        )
        .action(
            Action::new("eat")
                .consider("hunger", |s: &Senses| s.hunger, Curve::logistic(10.0, 0.5))
                .consider("food_nearby", |s: &Senses| s.food_nearby, Curve::power(0.5))
                .consider("safe", |s: &Senses| s.threat, safe())
                .with_inertia(0.25)
                .with_cooldown(4.0),
        )
        .action(
            Action::new("drink")
                .consider("thirst", |s: &Senses| s.thirst, Curve::logistic(12.0, 0.45))
                .consider(
                    "water_nearby",
                    |s: &Senses| s.water_nearby,
                    Curve::power(0.5),
                )
                .consider("safe", |s: &Senses| s.threat, safe())
                .with_inertia(0.25)
                .with_cooldown(4.0),
        )
        .action(
            Action::new("sleep")
                .consider(
                    "fatigue",
                    |s: &Senses| s.fatigue,
                    Curve::piecewise([(0.0, 0.0), (0.6, 0.2), (0.85, 1.0)]),
                )
                .consider(
                    "no threat",
                    |s: &Senses| s.threat,
                    Curve::Step {
                        threshold: 0.2,
                        low: 1.0,
                        high: 0.0,
                    },
                )
                .with_inertia(0.3),
        )
        .action(Action::new("wander").with_weight(0.1))
        .build()
        .expect("valid reasoner")
}

fn main() {
    let trace_every_tick = std::env::args().any(|a| a == "--all");
    let brain = build_brain();
    let mut state = ReasonerState::with_capacity(brain.actions().len(), 1);
    let mut trace = DecisionTrace::new();
    let mut world = World::new();

    for _ in 0..60 {
        let senses = world.senses();
        let decision = brain.decide_traced_into(&senses, &mut state, &mut trace);
        let action = decision.action.map_or("<none>", |id| brain.action_name(id));
        let marker = if decision.changed() { "*" } else { " " };
        println!(
            "{}  {marker} {action:<6} ({:.3})",
            world.status_line(),
            decision.score
        );
        if decision.changed() || trace_every_tick {
            println!();
            for line in trace.to_string().lines() {
                println!("      {line}");
            }
            println!();
        }
        world.step(action);
        state.advance(1.0);
    }
}
