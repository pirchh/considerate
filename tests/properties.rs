//! Property tests: score bounds and the effect of a neutral (always 1.0)
//! consideration under each compensation mode.

use considerate::{Action, Compensation, Curve, Reasoner, ReasonerState};
use proptest::prelude::*;

fn any_f32() -> impl Strategy<Value = f32> {
    prop_oneof![
        8 => -100.0f32..100.0,
        1 => Just(0.0f32),
        1 => Just(1.0f32),
        1 => prop::num::f32::ANY,
    ]
}

fn any_curve() -> impl Strategy<Value = Curve> {
    prop_oneof![
        any_f32().prop_map(|value| Curve::Constant { value }),
        (any_f32(), any_f32(), any_f32()).prop_map(|(slope, x_shift, y_shift)| Curve::Linear {
            slope,
            x_shift,
            y_shift
        }),
        (any_f32(), any_f32(), any_f32(), any_f32()).prop_map(
            |(slope, exponent, x_shift, y_shift)| Curve::Polynomial {
                slope,
                exponent,
                x_shift,
                y_shift
            }
        ),
        (any_f32(), any_f32(), any_f32()).prop_map(|(slope, x_shift, y_shift)| {
            Curve::Logistic {
                slope,
                x_shift,
                y_shift,
            }
        }),
        (any_f32(), any_f32(), any_f32()).prop_map(|(slope, x_shift, y_shift)| Curve::Logit {
            slope,
            x_shift,
            y_shift
        }),
        (any_f32(), any_f32(), any_f32()).prop_map(|(threshold, low, high)| Curve::Step {
            threshold,
            low,
            high
        }),
        (any_f32(), any_f32()).prop_map(|(edge0, edge1)| Curve::SmoothStep { edge0, edge1 }),
        (any_f32(), any_f32(), any_f32()).prop_map(|(slope, x_shift, y_shift)| Curve::Inverse {
            slope,
            x_shift,
            y_shift
        }),
        prop::collection::vec((any_f32(), any_f32()), 0..6).prop_map(Curve::piecewise),
    ]
}

fn mode() -> impl Strategy<Value = Compensation> {
    prop_oneof![
        Just(Compensation::None),
        Just(Compensation::Iaus),
        Just(Compensation::GeometricMean),
    ]
}

/// Consideration scores for several actions.
fn score_sets() -> impl Strategy<Value = Vec<Vec<f32>>> {
    prop::collection::vec(prop::collection::vec(0.0f32..=1.0, 1..6), 2..6)
}

/// Strict order between two scores, ignoring near-ties that floating-point
/// rounding could legitimately flip.
fn clearly_greater(a: f32, b: f32) -> bool {
    a > b + 1e-5
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(2000))]

    #[test]
    fn curve_output_in_unit_interval(curve in any_curve(), x in any_f32()) {
        let y = curve.evaluate(x);
        prop_assert!((0.0..=1.0).contains(&y), "{curve:?} at {x} gave {y}");
    }

    #[test]
    fn combined_score_in_unit_interval(
        mode in mode(),
        scores in prop::collection::vec(any_f32(), 0..10),
    ) {
        let s = mode.combine(scores.iter().copied());
        prop_assert!((0.0..=1.0).contains(&s), "{mode:?} {scores:?} -> {s}");
    }

    #[test]
    fn reasoner_scores_in_unit_interval(
        mode in mode(),
        curves in prop::collection::vec(any_curve(), 1..5),
        inputs in prop::collection::vec(any_f32(), 5),
    ) {
        // Weight 1, no inertia: every final score must stay in [0, 1].
        let mut action = Action::<Vec<f32>>::new("a");
        for (i, c) in curves.into_iter().enumerate() {
            action = action.consider(format!("c{i}"), move |v: &Vec<f32>| v[i], c);
        }
        let r = Reasoner::builder().compensation(mode).action(action).build().unwrap();
        let (d, trace) = r.decide_traced(&inputs, &mut ReasonerState::new());
        prop_assert!((0.0..=1.0).contains(&d.score));
        for a in &trace.actions {
            prop_assert!((0.0..=1.0).contains(&a.base_score));
            prop_assert!((0.0..=1.0).contains(&a.final_score));
            for c in &a.considerations {
                prop_assert!((0.0..=1.0).contains(&c.output));
                prop_assert!((0.0..=1.0).contains(&c.compensated));
            }
        }
    }

    /// Under every mode, giving an action an extra consideration that always
    /// returns 1.0 never lowers its score, so it can never lose rank against
    /// any other action. (A neutral consideration is never a penalty.)
    #[test]
    fn neutral_consideration_never_penalizes(mode in mode(), sets in score_sets(), pick in 0usize..6) {
        let target = pick % sets.len();
        let before: Vec<f32> = sets.iter().map(|s| mode.combine(s.iter().copied())).collect();
        let mut augmented = sets[target].clone();
        augmented.push(1.0);
        let after_target = mode.combine(augmented.iter().copied());
        prop_assert!(after_target >= before[target] - 1e-6);
        for (j, &other) in before.iter().enumerate() {
            if j != target && clearly_greater(before[target], other) {
                prop_assert!(after_target > other);
            }
        }
    }

    /// Without compensation, a 1.0 consideration is an exact no-op, so the
    /// ranking of all actions is unchanged no matter which actions get one.
    #[test]
    fn neutral_consideration_is_noop_without_compensation(
        sets in score_sets(),
        mask in prop::collection::vec(any::<bool>(), 6),
    ) {
        for (i, s) in sets.iter().enumerate() {
            let before = Compensation::None.combine(s.iter().copied());
            let mut s2 = s.clone();
            if mask[i] {
                s2.push(1.0);
            }
            prop_assert_eq!(Compensation::None.combine(s2), before);
        }
    }

    /// With compensation that removes the count bias completely (geometric
    /// mean), adding a 1.0 consideration to every action leaves the ranking
    /// unchanged when actions have the same number of considerations.
    #[test]
    fn neutral_consideration_preserves_ranking_geometric(
        n in 1usize..6,
        sets in prop::collection::vec(prop::collection::vec(0.0f32..=1.0, 6), 2..6),
    ) {
        let mode = Compensation::GeometricMean;
        let score = |s: &[f32], extra: bool| {
            let mut v = s[..n].to_vec();
            if extra { v.push(1.0); }
            mode.combine(v)
        };
        for a in &sets {
            for b in &sets {
                if clearly_greater(score(a, false), score(b, false)) {
                    prop_assert!(score(a, true) >= score(b, true));
                }
            }
        }
    }

    /// The reasoner's choice is consistent with the neutral-consideration
    /// property: augmenting the winning action never makes it lose.
    #[test]
    fn winner_keeps_winning_with_neutral_consideration(
        mode in mode(),
        values in prop::collection::vec(0.01f32..=1.0, 12),
    ) {
        let build = |extra: bool| {
            let mut b = Reasoner::<Vec<f32>>::builder().compensation(mode);
            for a in 0..4 {
                let mut action = Action::new(format!("a{a}"));
                for c in 0..3 {
                    let i = a * 3 + c;
                    action = action.consider(format!("c{c}"), move |v: &Vec<f32>| v[i], Curve::linear());
                }
                b = b.action(action);
            }
            let r = b.build().unwrap();
            let d = r.decide(&values, &mut ReasonerState::new());
            let winner = d.action.unwrap().index();
            if !extra {
                return (winner, d.score);
            }
            // Rebuild with a neutral consideration on the winner only.
            let mut b = Reasoner::<Vec<f32>>::builder().compensation(mode);
            for (idx, action) in r.actions().iter().enumerate() {
                let mut action = action.clone();
                if idx == winner {
                    action = action.consider("neutral", |_: &Vec<f32>| 1.0, Curve::linear());
                }
                b = b.action(action);
            }
            let r2 = b.build().unwrap();
            let d2 = r2.decide(&values, &mut ReasonerState::new());
            (d2.action.unwrap().index(), d2.score)
        };
        let (w1, s1) = build(false);
        let (w2, s2) = build(true);
        prop_assert_eq!(w1, w2);
        prop_assert!(s2 >= s1 - 1e-6);
    }
}

/// Documents (and pins) a subtle property of the IAUS formula: because the
/// make-up depends on the number of considerations, a neutral consideration
/// *raises* an action's score slightly. It is never a penalty, but it is not
/// a perfect no-op either, so near-ties between actions with different
/// consideration counts can reorder.
#[test]
fn iaus_neutral_consideration_raises_score() {
    let base = Compensation::Iaus.combine([0.5, 0.5]);
    let with_neutral = Compensation::Iaus.combine([0.5, 0.5, 1.0]);
    // n=2: 0.625^2 = 0.390625; n=3: (0.5 + 0.25 * 2/3)^2 = 0.4444...
    assert!((base - 0.390_625).abs() < 1e-6);
    assert!((with_neutral - (2.0f32 / 3.0).powi(2)).abs() < 1e-6);

    // Concrete reordering example: A = [0.1, 1.0] slightly beats
    // B = [0.279, 0.279]; after adding 1.0 to both, B wins.
    let a = Compensation::Iaus.combine([0.1, 1.0]);
    let b = Compensation::Iaus.combine([0.279, 0.279]);
    assert!(a > b);
    let a2 = Compensation::Iaus.combine([0.1, 1.0, 1.0]);
    let b2 = Compensation::Iaus.combine([0.279, 0.279, 1.0]);
    assert!(b2 > a2);
}
