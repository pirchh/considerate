//! Data-driven reasoner: actions and curves come from `examples/data/survival.ron`.
//!
//! ```text
//! cargo run --example data_driven --features serde
//! cargo run --example data_driven --features serde -- --watch   # hot-reload; Ctrl+C to stop
//! cargo run --example data_driven --features serde -- path/to/brain.ron
//! ```
//!
//! In `--watch` mode the simulation ticks twice a second and the file is
//! re-read whenever it changes. Edit a curve, save, and watch the decisions
//! change without recompiling. A file that fails to parse or build is
//! reported and the previous reasoner is kept.

#[path = "shared/world.rs"]
mod world;

use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use considerate::data::ReasonerDef;
use considerate::{InputRegistry, Reasoner, ReasonerState};
use world::{Senses, World};

/// Inputs the data file may reference, by name.
fn inputs() -> InputRegistry<Senses> {
    let mut r = InputRegistry::new();
    r.register("hunger", |s: &Senses| s.hunger)
        .register("thirst", |s: &Senses| s.thirst)
        .register("fatigue", |s: &Senses| s.fatigue)
        .register("threat", |s: &Senses| s.threat)
        .register("food_nearby", |s: &Senses| s.food_nearby)
        .register("water_nearby", |s: &Senses| s.water_nearby);
    r
}

fn load(path: &Path, inputs: &InputRegistry<Senses>) -> Result<Reasoner<Senses>, String> {
    let text =
        std::fs::read_to_string(path).map_err(|e| format!("read {}: {e}", path.display()))?;
    let def: ReasonerDef = ron::from_str(&text).map_err(|e| format!("parse: {e}"))?;
    def.build(inputs).map_err(|e| format!("build: {e}"))
}

fn modified(path: &Path) -> Option<SystemTime> {
    std::fs::metadata(path).and_then(|m| m.modified()).ok()
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let watch = args.iter().any(|a| a == "--watch");
    let path = args
        .iter()
        .find(|a| !a.starts_with("--"))
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            Path::new(env!("CARGO_MANIFEST_DIR")).join("examples/data/survival.ron")
        });

    let inputs = inputs();
    let mut brain = match load(&path, &inputs) {
        Ok(b) => b,
        Err(e) => {
            eprintln!("error: {e}");
            std::process::exit(1);
        }
    };
    let mut stamp = modified(&path);
    println!(
        "loaded {} actions from {}",
        brain.actions().len(),
        path.display()
    );

    let mut state = ReasonerState::with_capacity(brain.actions().len(), 1);
    let mut world = World::new();
    let ticks = if watch { u32::MAX } else { 40 };

    for _ in 0..ticks {
        if watch {
            std::thread::sleep(Duration::from_millis(500));
            let now = modified(&path);
            if now != stamp {
                stamp = now;
                match load(&path, &inputs) {
                    Ok(new_brain) => {
                        // Hot swap: keep the current action if it still exists.
                        let current = state.current().map(|id| brain.action_name(id).to_owned());
                        state.reset();
                        state.set_current(current.and_then(|n| new_brain.action_id(&n)));
                        brain = new_brain;
                        println!("-- reloaded {} --", path.display());
                    }
                    Err(e) => println!("-- reload failed, keeping previous brain: {e} --"),
                }
            }
        }

        let senses = world.senses();
        let (decision, trace) = brain.decide_traced(&senses, &mut state);
        let action = decision.action.map_or("<none>", |id| brain.action_name(id));
        println!(
            "{}  {} {action:<6} ({:.3})",
            world.status_line(),
            if decision.changed() { "*" } else { " " },
            decision.score
        );
        if decision.changed() {
            println!("\n{trace}");
        }
        world.step(action);
        state.advance(1.0);
    }
}
