# considerate

[![CI](https://github.com/pirchh/considerate/actions/workflows/ci.yml/badge.svg)](https://github.com/pirchh/considerate/actions/workflows/ci.yml)
[![License: MIT OR Apache-2.0](https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-blue.svg)](#license)

**Utility AI for game NPCs that can explain itself.**

`considerate` is an engine-agnostic implementation of the *Infinite Axis
Utility System* (IAUS) popularised by Dave Mark: every action an agent could
take is scored from a handful of *considerations* (an input read from your
game, shaped by a response curve), and the agent does whatever scores best.

The headline feature is the **decision trace**. Any decision can be recorded
with every action, every consideration's raw input, curve output and
compensated factor, and the final scores, then printed as a table, logged or
serialized. "Why did my NPC do that?" becomes something you can read instead
of something you guess.

```text
t=27.00  chose drink (0.507)  (was flee)
  action             input  curve                             output    comp  weight    score
  flee                                                                 0.104    3.00    0.312
    - threat         0.400  SmoothStep(0.3..0.8)               0.104   0.104
  eat                                                                      -    1.00        -  (cooldown 1.0s)
> drink                                                                0.507    1.00    0.507
...
```

(A complete, real trace is shown [below](#debugging-with-traces).)

* No engine dependency. Your context type is any Rust type; inputs are
  closures.
* Nine curve families, all clamped to `[0, 1]`, all serializable.
* IAUS compensation so actions with many considerations are not unfairly
  penalised.
* Inertia (momentum) and cooldowns to stop dithering.
* Highest-score or seeded weighted-random selection, minimum score, fallback.
* Designers can define actions in RON/JSON and hot-reload them.
* Zero allocations per decision on the hot path; one reasoner can be shared
  by any number of agents.
* Optional, small Bevy plugin.

## Contents

- [Why utility AI?](#why-utility-ai)
- [Concepts](#concepts)
- [Quick start](#quick-start)
- [How scores are computed](#how-scores-are-computed)
- [Curve reference](#curve-reference)
- [Selection, inertia and cooldowns](#selection-inertia-and-cooldowns)
- [Data-driven reasoners](#data-driven-reasoners)
- [Debugging with traces](#debugging-with-traces)
- [Bevy](#bevy)
- [Performance](#performance)
- [Limitations](#limitations)
- [Comparison with other crates](#comparison-with-other-crates)
- [Feature flags and MSRV](#feature-flags-and-msrv)
- [License](#license)

## Why utility AI?

**Finite state machines** are simple and predictable, but every transition is
hand-written. With many states the transition graph grows quickly, and
behaviour only changes where a designer remembered to add an edge.

**Behavior trees** scale better and are great at *sequencing* ("walk to the
door, open it, go through"). Choosing *between* alternatives, though, comes
down to priority order and boolean conditions, so blending several soft
factors (hungry *and* far from food *and* a bit scared) tends to turn into
nested conditions and magic thresholds.

**Utility AI** turns each alternative into a score computed from continuous
inputs. New actions don't need edges to every other action, behaviour degrades
gracefully in situations nobody planned for, and tuning is about curve shapes
rather than control flow.

It is not free:

* Scores are less obviously predictable than an explicit tree. That is why
  this crate puts so much weight on traces.
* Utility AI chooses *what* to do. It does not sequence multi-step behaviour
  or execute anything; that is still your game code (or a small FSM/BT under
  each action). Many games combine the two.
* Getting curves right takes iteration, which is why definitions can live in
  data files and be hot-reloaded.

## Concepts

| Concept | Type | What it is |
|---|---|---|
| Context | your `C` | Whatever describes an agent's situation. The library never looks inside. |
| Input | [`Input<C>`] | Reads one number from the context, ideally normalised to `[0, 1]`. Any `Fn(&C) -> f32 + Send + Sync` is an input. |
| Curve | [`Curve`] | Maps the input to a utility in `[0, 1]`. |
| Consideration | [`Consideration<C>`] | Input + curve. |
| Action | [`Action<C>`] | Name, considerations, weight, inertia, cooldown. |
| Reasoner | [`Reasoner<C>`] | Immutable set of actions + selection strategy. Share it across agents. |
| State | [`ReasonerState`] | Per-agent memory: current action, cooldowns, clock, RNG, last scores. |
| Trace | [`DecisionTrace`] | Full record of one decision. |

[`Input<C>`]: https://docs.rs/considerate/latest/considerate/input/trait.Input.html
[`Curve`]: https://docs.rs/considerate/latest/considerate/curve/enum.Curve.html
[`Consideration<C>`]: https://docs.rs/considerate/latest/considerate/struct.Consideration.html
[`Action<C>`]: https://docs.rs/considerate/latest/considerate/struct.Action.html
[`Reasoner<C>`]: https://docs.rs/considerate/latest/considerate/struct.Reasoner.html
[`ReasonerState`]: https://docs.rs/considerate/latest/considerate/struct.ReasonerState.html
[`DecisionTrace`]: https://docs.rs/considerate/latest/considerate/trace/struct.DecisionTrace.html

## Quick start

```toml
[dependencies]
considerate = { git = "https://github.com/pirchh/considerate" }
```

```rust
use considerate::{Action, Curve, Reasoner, ReasonerState};

struct Npc { hunger: f32, thirst: f32, threat: f32 }

let brain = Reasoner::builder()
    .action(
        Action::new("eat")
            .consider("hunger", |n: &Npc| n.hunger, Curve::logistic(10.0, 0.5))
            .with_inertia(0.2),
    )
    .action(
        Action::new("drink")
            .consider("thirst", |n: &Npc| n.thirst, Curve::power(2.0))
            .with_inertia(0.2),
    )
    .action(
        Action::new("flee")
            .consider("threat", |n: &Npc| n.threat, Curve::smoothstep(0.2, 0.6))
            .with_weight(3.0),
    )
    .action(Action::new("wander").with_weight(0.1))
    .build()
    .expect("valid reasoner");

let mut state = ReasonerState::new();          // one per agent
let npc = Npc { hunger: 0.8, thirst: 0.3, threat: 0.0 };

let decision = brain.decide(&npc, &mut state);   // allocation-free
assert_eq!(brain.action_name(decision.action.unwrap()), "eat");

let (_, trace) = brain.decide_traced(&npc, &mut state);
println!("{trace}");                             // explain it
```

Advance the agent clock with `state.advance(dt)` (or `state.set_time(t)`) so
cooldowns progress. Run the examples:

```text
cargo run --example survival                    # eat/drink/sleep/flee/wander, traces on every change
cargo run --example survival -- --all           # a trace every tick
cargo run --example data_driven --features serde [-- --watch]
cargo run --example bevy_headless --features bevy
cargo run --example curve_gallery               # ASCII plots + regenerates docs/curves.svg
```

## How scores are computed

For each action:

```text
s_i   = curve_i(input_i(ctx))                 each in [0, 1]
base  = Compensation::combine(s_1 .. s_n)     in [0, 1]
final = base * weight * (1 + inertia if this is the agent's current action)
```

* An action with **no considerations** has `base = 1`, so its final score is
  its weight. That is a cheap way to express a baseline like "wander" at 0.1.
* A consideration scoring **0 vetoes** the action in every compensation mode.
* `final` can exceed 1 when `weight > 1` or inertia applies; `base` cannot.
* Actions on cooldown are skipped. Scores of exactly 0 or below `min_score`
  never qualify; if nothing qualifies, the fallback (if any) is chosen.

### The compensation factor

Multiplying numbers in `[0, 1]` biases against actions with more
considerations: four considerations at 0.9 give `0.9^4 = 0.656`, which loses
to a single consideration at 0.7. IAUS fixes this by "making up" part of each
factor's shortfall, scaled by how many factors there are. With `n`
considerations:

```text
modification = 1 - 1/n
make_up      = (1 - s) * modification
s'           = s + make_up * s
base         = s'_1 * s'_2 * ... * s'_n
```

With the same numbers, four factors of 0.9 become `0.9675^4 = 0.876`, so the
well-supported action wins. `n = 1` is unchanged, and factors of exactly 0 or
1 are never changed.

Choose the mode with `ReasonerBuilder::compensation`:

| Mode | Formula | Notes |
|---|---|---|
| `Iaus` (default) | as above | Dave Mark's formula. |
| `None` | plain product | No correction. |
| `GeometricMean` | `(s_1 ... s_n)^(1/n)` | Removes the count bias completely; a single weak factor matters less. |

One subtlety worth knowing (it is pinned by a test): because the IAUS
make-up depends on `n`, adding a consideration that always returns 1.0 to an
action slightly *raises* that action's score. It can never lower it, so a
neutral consideration is never a penalty, but it is not an exact no-op, and
near-ties between actions with different consideration counts can reorder. The
plain product treats it as an exact no-op; the geometric mean preserves
rankings between actions with equal consideration counts.

## Curve reference

Every curve clamps its input to `[0, 1]` before applying the formula, and
clamps its output to `[0, 1]` afterwards (`NaN` becomes 0). Parameter names
follow the IAUS vocabulary: `slope` (m), `exponent` (k), `x_shift` (c),
`y_shift` (b).

![Curve shapes](docs/curves.svg)

*Generated by `cargo run --example curve_gallery`.*

| Curve | Formula | Typical use |
|---|---|---|
| `Constant { value }` | `value` | Bias, placeholder |
| `Linear { slope, x_shift, y_shift }` | `m (x - c) + b` | Proportional response; `1 - x` via `Curve::inverse_linear()` |
| `Polynomial { slope, exponent, x_shift, y_shift }` | `m (x - c)^k + b` | Slow start (`k > 1`) or fast start (`k < 1`); odd extension for negative bases |
| `Logistic { slope, x_shift, y_shift }` | `1 / (1 + e^(-m (x - c))) + b` | Soft threshold around `c` |
| `Logit { slope, x_shift, y_shift }` | `0.5 + ln(u / (1 - u)) / m + b`, `u = x - c` | Inverse of logistic: indifferent in the middle, decisive at the ends |
| `Step { threshold, low, high }` | `high if x >= threshold else low` | Hard gates ("can see target") |
| `SmoothStep { edge0, edge1 }` | Hermite `t^2 (3 - 2t)` between the edges | Smooth gate over a range; falls if `edge0 > edge1` |
| `Inverse { slope, x_shift, y_shift }` | `m / (x - c) + b` | Urgency that explodes when something gets close |
| `Piecewise { points }` | Linear interpolation through `(x, y)` points | Anything a designer can draw |

Curves also render themselves for terminals and logs:

```rust
println!("{}", considerate::Curve::logistic(10.0, 0.5).ascii_plot(40, 8));
```

```text
1 |                              **********
  |                         *****
  |                      ***
  |                    **
  |                  **
  |               ***
  |          *****
0 |**********
  +----------------------------------------
```

## Selection, inertia and cooldowns

| `Selection` | Behaviour |
|---|---|
| `HighestScore` (default) | Best final score; ties go to the action declared first. |
| `WeightedRandomTopN { n }` | Random among the `n` best candidates, proportional to score. |
| `WeightedRandomBand { band }` | Random, proportional to score, among candidates scoring at least `best * (1 - band)`. |

The weighted strategies need the `rand` feature (on by default) and draw from
the per-agent RNG in `ReasonerState`, seeded with `ReasonerState::with_seed`,
so runs are reproducible.

**Inertia.** `Action::with_inertia(0.2)` multiplies the action's score by 1.2
while it is the agent's current action. Two actions with similar scores no
longer flip-flop every tick; a clearly better alternative still wins.

**Cooldown.** `Action::with_cooldown(4.0)` blocks re-selecting an action for
4 time units after the agent switches *away* from it. Continuing the current
action is never blocked. To start a cooldown when an action *completes* in
your game logic, call `ReasonerState::start_cooldown(id, duration)`.

**Minimum score and fallback.** `ReasonerBuilder::min_score(0.05)` and
`.fallback("idle")`. Give the fallback weight 0 if it should only ever be
chosen as a fallback.

**Early-out.** By default each action stops evaluating considerations as soon
as it provably cannot beat the current best or reach `min_score` (every
remaining factor is at most 1). This never changes the result. It is not used
for `WeightedRandomTopN` or while tracing.

## Data-driven reasoners

With the `serde` feature, a reasoner can be described in RON, JSON or any
serde format. Inputs are referenced by name; register them once in code:

```ron
(
    min_score: 0.05,
    fallback: Some("wander"),
    actions: [
        (
            name: "flee",
            weight: 3.0,
            considerations: [
                (input: "threat", curve: SmoothStep(edge0: 0.3, edge1: 0.8)),
            ],
        ),
        (
            name: "eat",
            inertia: 0.25,
            cooldown: 4.0,
            considerations: [
                (input: "hunger", curve: Logistic(slope: 10.0, x_shift: 0.5)),
                (input: "food_nearby", curve: Polynomial(exponent: 0.5)),
                (name: "safe", input: "threat", curve: Linear(slope: -1.0, y_shift: 1.0)),
            ],
        ),
        (name: "wander", weight: 0.1),
    ],
)
```

```rust,ignore
use considerate::{data::ReasonerDef, InputRegistry};

let mut inputs = InputRegistry::<Senses>::new();
inputs
    .register("hunger", |s: &Senses| s.hunger)
    .register("threat", |s: &Senses| s.threat)
    .register("food_nearby", |s: &Senses| s.food_nearby);

let def: ReasonerDef = ron::from_str(&std::fs::read_to_string("brain.ron")?)?;
let brain = def.build(&inputs)?; // errors name the action and the missing input
```

Everything except `actions`, an action's `name`, and a consideration's
`input` and `curve` is optional; curve parameters have defaults too
(`Linear()` is the identity). See
[`examples/data/survival.ron`](examples/data/survival.ron) for a complete file.

**Hot reload.** A reasoner is immutable and agent memory lives in
`ReasonerState`, so reloading is: re-read the file, `build` again, swap the
reasoner (typically an `Arc`), and either `state.reset()` or remap the current
action by name with `Reasoner::action_id`. `examples/data_driven.rs --watch`
does exactly that, keeping the old reasoner if the new file fails to parse or
build. Watching files is left to you (or your engine's asset system).

## Debugging with traces

`Reasoner::decide_traced` returns a `DecisionTrace` alongside the decision
(`decide_traced_into` reuses an existing trace's buffers). Tracing evaluates
every consideration of every action so the table is complete; the decision is
identical to an untraced one (this is tested).

This is real output from `cargo run --example survival`, three seconds after
a wolf showed up:

```text
t=27.00  chose drink (0.507)  (was flee)
  action             input  curve                             output    comp  weight    score
  flee                                                                 0.104    3.00    0.312
    - threat         0.400  SmoothStep(0.3..0.8)               0.104   0.104
  eat                                                                      -    1.00        -  (cooldown 1.0s)
> drink                                                                0.507    1.00    0.507
    - thirst         0.490  Logistic(m=12, c=0.45, b=0)        0.618   0.775
    - water_nearby   0.530  Polynomial(m=1, k=0.5, c=0, b=0)   0.728   0.860
    - safe           0.400  Linear(m=-1, c=0, b=1)             0.600   0.760
  sleep                                                                0.000    1.00    0.000  (below min)
    - fatigue        0.550  Piecewise(3 points)                0.183   0.258
    - no threat      0.400  Step(at=0.2, 1->0)                 0.000   0.000
  wander                                                               1.000    0.10    0.100
```

Reading it: `input` is the raw value the input returned, `output` the curve
result, `comp` the factor after compensation (for action rows, the combined
`base` score), `weight` shows the weight and, if the action is current, the
inertia multiplier (`1.00x1.25`), and `score` is the final score. `>` marks
the chosen action. Here the wolf has dropped back (threat 0.40), so `flee`'s
smoothstep falls to 0.104 and even its weight of 3 only gets it to 0.312.
`eat` is cooling down because the NPC abandoned it to flee three seconds ago,
and `sleep` is vetoed by its "no threat" step. `drink` wins with 0.507, held
back mostly by the "safe" consideration.

With the `serde` feature traces serialize (`serde_json::to_string(&trace)`),
which makes it easy to stream them to an in-game overlay or an external tool.
`trace.ranked()` sorts actions by score, and `trace.action("eat")` /
`.consideration("hunger")` give direct access for assertions in tests.

## Bevy

Enable the `bevy` feature. It depends only on `bevy_app`, `bevy_ecs` and
`bevy_time` 0.20 (no rendering, audio or windowing), so it compiles quickly
and works with the full `bevy` crate, whose types are the same.

```rust,ignore
use std::sync::Arc;
use bevy::prelude::*;
use considerate::bevy::{ActionChanged, Brain, ChosenAction, ConsideratePlugin};
use considerate::{Action, Curve, Reasoner};

#[derive(Component)]
struct Needs { hunger: f32 } // the context type: a component on the agent

fn setup(mut commands: Commands) {
    let brain = Arc::new(
        Reasoner::builder()
            .action(Action::new("eat").consider("hunger", |n: &Needs| n.hunger, Curve::linear()))
            .action(Action::new("idle").with_weight(0.3))
            .build()
            .unwrap(),
    );
    commands.spawn((Needs { hunger: 0.9 }, Brain::new(brain).with_interval(0.25)));
}

fn act(q: Query<(&ChosenAction, &mut Needs), Changed<ChosenAction>>) { /* ... */ }
fn log(mut changes: MessageReader<ActionChanged>) { /* ... */ }

App::new()
    .add_plugins((DefaultPlugins, ConsideratePlugin::<Needs>::default()))
    .add_systems(Startup, setup)
    .add_systems(Update, (act, log));
```

* `Brain<C>`: shared `Arc<Reasoner<C>>`, the agent's `ReasonerState`, an
  evaluation interval (seconds of virtual time) and RNG seed.
  `Brain::set_reasoner` hot-swaps a reasoner and remaps the current action by
  name.
* `ConsideratePlugin<C>` runs `evaluate_brains::<C>` in `Update`, in
  `ConsiderateSystems::Evaluate`, for entities that have both `C` and
  `Brain<C>`. The system is public if you prefer to schedule it yourself.
* `ChosenAction { id, name }` is inserted, updated only when the choice
  changes (so `Changed<ChosenAction>` is meaningful), and removed when nothing
  is chosen.
* `ActionChanged { entity, previous, action }` is written on every change.

If your inputs span several components, add a system before
`ConsiderateSystems::Evaluate` that assembles them into one context component.
See `examples/bevy_headless.rs` and `tests/bevy.rs`.

## Performance

`cargo bench --bench agents` evaluates **10,000 agents, each choosing among
10 actions with 4 considerations** (mixed logistic, polynomial, linear,
smoothstep and piecewise curves; per-agent contexts vary). Measured on
an Intel Core i9-12900K, Windows 11, Rust 1.98.1, single thread, Criterion
medians:

| Benchmark | Time per 10k agents | Per agent | Agents / second |
|---|---:|---:|---:|
| `HighestScore` (early-out on, default) | 5.78 ms | 578 ns | 1.73 M |
| `HighestScore`, early-out off | 7.88 ms | 788 ns | 1.27 M |
| `WeightedRandomTopN { n: 3 }` | 8.84 ms | 884 ns | 1.13 M |
| `WeightedRandomBand { band: 0.1 }` (early-out on) | 6.37 ms | 637 ns | 1.57 M |

| Single agent | Time |
|---|---:|
| `decide` | 480 ns |
| `decide_traced_into` (reused trace) | 13.6 µs |

Without early-out that is 40 consideration evaluations per agent, roughly
20 ns each including the input call, curve and bookkeeping. At a typical
re-evaluation rate of a few times per second, a single core handles hundreds
of thousands of agents.

* `decide` does not allocate once `ReasonerState` is sized; a test with a
  counting global allocator enforces this for all selection strategies.
* Early-out matters when weights differ or scores are spread out; how much it
  saves depends entirely on your data.
* A reasoner is `Send + Sync` and states are independent, so batches of agents
  parallelise trivially (e.g. with `rayon`'s `par_iter_mut` over states). The
  crate does not do this for you.
* Tracing allocates (names and curve descriptions are strings); use it for
  debugging or for a sampled subset of agents.

## Limitations

* **Choosing, not doing.** The crate decides which action is best. Executing
  it (pathfinding, animation, multi-step sequences, success or failure) is
  your code. There is no built-in action lifecycle.
* **One target per action.** IAUS-style "score this action once per possible
  target" is not built in. Model it in your context (e.g. compute the best
  target's inputs first) or create one action per target type.
* **Inputs must be normalised by you.** The library clamps, but choosing a
  sensible `[0, 1]` mapping for distances, health and so on is part of
  designing inputs.
* **Cooldowns are time-based** and start when the agent switches away from an
  action (or when you call `start_cooldown`).
* **Action ids are indices**, valid only for the reasoner that produced them.
  After a hot reload, remap by name.
* **IAUS compensation is not count-invariant** (see above).
* `Curve::Piecewise` needs sorted points; constructors, `Consideration::new`
  and data loading sort them for you.
* **Not yet published on crates.io;** the API may change before 1.0.

## Comparison with other crates

* **[big-brain](https://crates.io/crates/big-brain)** is the best-known
  utility AI crate for Bevy. It is ECS-native: scorers and actions are
  components driven by your own systems, and actions have a managed lifecycle
  (`Requested`, `Executing`, `Success`, ...), so it covers *executing*
  behaviour, which `considerate` deliberately does not. It is Bevy-only, and
  its latest release (0.22.0, November 2024) targets Bevy 0.15. Pick it if you
  want the ECS to own the whole think/act loop and are on a compatible Bevy.
  `considerate` is engine-agnostic, focuses on the scoring model (curves,
  compensation, inertia, cooldowns), data-driven definitions and traces, and
  its Bevy layer is a thin optional adapter for Bevy 0.20.
* **[emergent](https://crates.io/crates/emergent)** is a broader
  engine-agnostic toolkit that combines several decision-making techniques,
  utility-based reasoning among them. Pick it if you want one crate for
  multiple AI paradigms; pick `considerate` if you specifically want IAUS-style
  utility scoring with traces and data files.

Corrections are welcome; these summaries are based on each crate's published
documentation at the time of writing.

## Feature flags and MSRV

| Feature | Default | Enables |
|---|---|---|
| `rand` | yes | Weighted-random selection strategies |
| `serde` | no | Serialization of curves, settings and traces; the `data` module |
| `bevy` | no | The `bevy` module (Bevy 0.20) |

Minimum supported Rust version: **1.95** (required by Bevy 0.20's crates; CI
checks it). Without the `bevy` feature the
core builds on **Rust 1.88**; CI checks that with `--ignore-rust-version`,
since a package can only declare one `rust-version`.

## License

Licensed under either of

* Apache License, Version 2.0 ([LICENSE-APACHE](LICENSE-APACHE) or
  <http://www.apache.org/licenses/LICENSE-2.0>)
* MIT license ([LICENSE-MIT](LICENSE-MIT) or <http://opensource.org/licenses/MIT>)

at your option.

Unless you explicitly state otherwise, any contribution intentionally
submitted for inclusion in the work by you, as defined in the Apache-2.0
license, shall be dual licensed as above, without any additional terms or
conditions.
