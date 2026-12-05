//! Minimal headless Bevy app using the `considerate` plugin.
//!
//! ```text
//! cargo run --example bevy_headless --features bevy
//! ```
//!
//! Three villagers share one reasoner. A system drains their needs over
//! time; the plugin re-evaluates each brain every 0.5 s of virtual time and
//! writes `ActionChanged` messages, which we print.

use std::sync::Arc;
use std::time::Duration;

use bevy_app::{App, Update};
use bevy_ecs::prelude::*;
use bevy_time::{Time, TimePlugin, TimeUpdateStrategy};
use considerate::bevy::{
    ActionChanged, Brain, ChosenAction, ConsideratePlugin, ConsiderateSystems,
};
use considerate::{Action, Curve, Reasoner};

/// The context component the reasoner reads.
#[derive(Component)]
struct Needs {
    hunger: f32,
    energy: f32,
}

#[derive(Component)]
struct Villager(&'static str);

fn drain_needs(time: Res<Time>, mut q: Query<(&mut Needs, Option<&ChosenAction>)>) {
    let dt = time.delta_secs();
    for (mut needs, chosen) in &mut q {
        match chosen.map(|c| &*c.name) {
            Some("eat") => needs.hunger = (needs.hunger - 0.12 * dt).max(0.0),
            Some("sleep") => needs.energy = (needs.energy + 0.1 * dt).min(1.0),
            _ => {}
        }
        needs.hunger = (needs.hunger + 0.05 * dt).min(1.0);
        needs.energy = (needs.energy - 0.04 * dt).max(0.0);
    }
}

fn report(
    time: Res<Time>,
    mut changes: MessageReader<ActionChanged>,
    q: Query<(&Villager, &Brain<Needs>, &Needs)>,
) {
    for change in changes.read() {
        let Ok((villager, brain, needs)) = q.get(change.entity) else {
            continue;
        };
        let name = |id: Option<considerate::ActionId>| {
            id.map_or("<none>", |id| brain.reasoner().action_name(id))
        };
        println!(
            "t={:>4.1}s  {:<5} {:>6} -> {:<6} (hunger {:.2}, energy {:.2})",
            time.elapsed_secs(),
            villager.0,
            name(change.previous),
            name(change.action),
            needs.hunger,
            needs.energy
        );
    }
}

fn main() {
    let reasoner = Arc::new(
        Reasoner::builder()
            .action(
                Action::new("eat")
                    .consider("hunger", |n: &Needs| n.hunger, Curve::logistic(10.0, 0.5))
                    .with_inertia(0.3),
            )
            .action(
                Action::new("sleep")
                    .consider("tired", |n: &Needs| 1.0 - n.energy, Curve::power(2.0))
                    .with_inertia(0.3),
            )
            .action(Action::new("work").with_weight(0.35))
            .build()
            .expect("valid reasoner"),
    );

    let mut app = App::new();
    app.add_plugins((TimePlugin, ConsideratePlugin::<Needs>::default()))
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_millis(
            100,
        )))
        .add_systems(
            Update,
            (
                drain_needs.before(ConsiderateSystems::Evaluate),
                report.after(ConsiderateSystems::Evaluate),
            ),
        );

    for (i, (name, hunger, energy)) in [("Ada", 0.2, 0.9), ("Bo", 0.6, 0.5), ("Cy", 0.1, 0.2)]
        .into_iter()
        .enumerate()
    {
        app.world_mut().spawn((
            Villager(name),
            Needs { hunger, energy },
            Brain::new(reasoner.clone())
                .with_interval(0.5)
                .with_seed(i as u64),
        ));
    }

    // 30 seconds of simulated time at 10 updates per second.
    for _ in 0..300 {
        app.update();
    }
}
