//! Headless Bevy integration test.
#![cfg(feature = "bevy")]

use std::sync::Arc;
use std::time::Duration;

use bevy_app::App;
use bevy_ecs::prelude::*;
use bevy_time::{TimePlugin, TimeUpdateStrategy};
use considerate::bevy::{ActionChanged, Brain, ChosenAction, ConsideratePlugin};
use considerate::{Action, Curve, Reasoner};

#[derive(Component)]
struct Needs {
    hunger: f32,
}

#[derive(Resource, Default)]
struct Log(Vec<(Entity, Option<String>)>);

fn record(
    mut reader: MessageReader<ActionChanged>,
    brains: Query<&Brain<Needs>>,
    mut log: ResMut<Log>,
) {
    for m in reader.read() {
        let name = m.action.map(|id| {
            brains
                .get(m.entity)
                .unwrap()
                .reasoner()
                .action_name(id)
                .to_owned()
        });
        log.0.push((m.entity, name));
    }
}

fn app() -> (App, Entity) {
    let reasoner = Arc::new(
        Reasoner::builder()
            .action(Action::new("eat").consider("hunger", |n: &Needs| n.hunger, Curve::linear()))
            .action(Action::new("idle").with_weight(0.3))
            .build()
            .unwrap(),
    );
    let mut app = App::new();
    app.add_plugins((TimePlugin, ConsideratePlugin::<Needs>::default()))
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_millis(
            100,
        )))
        .init_resource::<Log>()
        .add_systems(
            bevy_app::Update,
            record.after(considerate::bevy::ConsiderateSystems::Evaluate),
        );
    let npc = app
        .world_mut()
        .spawn((
            Needs { hunger: 0.9 },
            Brain::new(reasoner).with_interval(0.25),
        ))
        .id();
    (app, npc)
}

#[test]
fn brain_chooses_and_reports_changes() {
    let (mut app, npc) = app();
    app.update();
    let chosen = app.world().get::<ChosenAction>(npc).unwrap().clone();
    assert_eq!(&*chosen.name, "eat");
    assert_eq!(
        app.world().resource::<Log>().0,
        vec![(npc, Some("eat".to_owned()))]
    );

    // Hunger drops; the brain only re-evaluates once its interval elapses.
    app.world_mut().get_mut::<Needs>(npc).unwrap().hunger = 0.1;
    app.update(); // t = 0.1 (not due)
    assert_eq!(&*app.world().get::<ChosenAction>(npc).unwrap().name, "eat");
    for _ in 0..3 {
        app.update();
    }
    assert_eq!(&*app.world().get::<ChosenAction>(npc).unwrap().name, "idle");
    let log = &app.world().resource::<Log>().0;
    assert_eq!(log.last().unwrap(), &(npc, Some("idle".to_owned())));
    assert_eq!(log.len(), 2);

    let brain = app.world().get::<Brain<Needs>>(npc).unwrap();
    assert!(brain.last_decision().is_some());
}

#[test]
fn hot_swap_reasoner_keeps_current_by_name() {
    let (mut app, npc) = app();
    app.update();
    let swapped = Arc::new(
        Reasoner::builder()
            .action(Action::new("idle").with_weight(0.3))
            .action(Action::new("eat").consider("hunger", |n: &Needs| n.hunger, Curve::linear()))
            .build()
            .unwrap(),
    );
    {
        let mut brain = app.world_mut().get_mut::<Brain<Needs>>(npc).unwrap();
        brain.set_reasoner(swapped.clone());
        assert_eq!(brain.state.current(), swapped.action_id("eat"));
    }
    app.update();
    let chosen = app.world().get::<ChosenAction>(npc).unwrap();
    assert_eq!(&*chosen.name, "eat");
    assert_eq!(Some(chosen.id), swapped.action_id("eat"));
}
