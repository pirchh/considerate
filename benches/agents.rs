//! Throughput benchmark: 10,000 agents x 10 actions x 4 considerations.
//!
//! ```text
//! cargo bench --bench agents
//! ```

use std::hint::black_box;
use std::time::Duration;

use considerate::{Action, Curve, DecisionTrace, Reasoner, ReasonerState, Selection};
use criterion::{Criterion, Throughput, criterion_group, criterion_main};

const AGENTS: usize = 10_000;
const ACTIONS: usize = 10;
const CONSIDERATIONS: usize = 4;
const INPUTS: usize = 16;

type Ctx = [f32; INPUTS];

fn curve(k: usize) -> Curve {
    match k % 5 {
        0 => Curve::logistic(10.0, 0.5),
        1 => Curve::power(2.0),
        2 => Curve::inverse_linear(),
        3 => Curve::smoothstep(0.1, 0.9),
        _ => Curve::piecewise([(0.0, 0.1), (0.5, 0.9), (1.0, 0.4)]),
    }
}

fn reasoner(selection: Selection, early_out: bool) -> Reasoner<Ctx> {
    let mut b = Reasoner::builder()
        .selection(selection)
        .early_out(early_out)
        .min_score(0.01);
    for a in 0..ACTIONS {
        let mut action = Action::new(format!("action{a}"))
            .with_weight(1.0 + (a % 3) as f32 * 0.5)
            .with_inertia(0.2);
        for c in 0..CONSIDERATIONS {
            let i = (a * 3 + c * 5) % INPUTS;
            action = action.consider(format!("c{c}"), move |ctx: &Ctx| ctx[i], curve(a + c));
        }
        b = b.action(action);
    }
    b.build().unwrap()
}

/// Deterministic, varied contexts so scores (and early-out) behave like a
/// real population rather than 10k clones.
fn contexts() -> Vec<Ctx> {
    let mut s = 0x2545_F491_u32;
    (0..AGENTS)
        .map(|_| {
            core::array::from_fn(|_| {
                s ^= s << 13;
                s ^= s >> 17;
                s ^= s << 5;
                (s % 10_000) as f32 / 9_999.0
            })
        })
        .collect()
}

fn bench(c: &mut Criterion) {
    let ctxs = contexts();
    let mut group = c.benchmark_group("decide_10k_agents_10x4");
    group
        .throughput(Throughput::Elements(AGENTS as u64))
        .sample_size(40)
        .measurement_time(Duration::from_secs(6));

    let variants = [
        ("highest_score", Selection::HighestScore, true),
        ("highest_score_no_early_out", Selection::HighestScore, false),
        (
            "weighted_top3",
            Selection::WeightedRandomTopN { n: 3 },
            false,
        ),
        (
            "weighted_band_10pct",
            Selection::WeightedRandomBand { band: 0.1 },
            true,
        ),
    ];
    for (name, selection, early_out) in variants {
        let r = reasoner(selection, early_out);
        let mut states: Vec<ReasonerState> = (0..AGENTS)
            .map(|i| ReasonerState::with_capacity(ACTIONS, i as u64))
            .collect();
        group.bench_function(name, |b| {
            b.iter(|| {
                for (ctx, state) in ctxs.iter().zip(states.iter_mut()) {
                    black_box(r.decide(black_box(ctx), state));
                }
            });
        });
    }
    group.finish();

    let mut group = c.benchmark_group("single_decision");
    let r = reasoner(Selection::HighestScore, true);
    let mut state = ReasonerState::with_capacity(ACTIONS, 0);
    group.bench_function("decide", |b| {
        b.iter(|| black_box(r.decide(black_box(&ctxs[0]), &mut state)));
    });
    let mut trace = DecisionTrace::new();
    group.bench_function("decide_traced_into", |b| {
        b.iter(|| black_box(r.decide_traced_into(black_box(&ctxs[0]), &mut state, &mut trace)));
    });
    group.finish();
}

criterion_group!(benches, bench);
criterion_main!(benches);
