//! Scoring, compensation, selection, inertia, cooldowns and build validation.

use considerate::{
    Action, ActionId, BuildError, Compensation, Curve, Reasoner, ReasonerState, Selection,
};

/// A context that is just a list of values; inputs index into it.
type Ctx = Vec<f32>;

fn input(i: usize) -> impl Fn(&Ctx) -> f32 + Send + Sync {
    move |c: &Ctx| c[i]
}

fn name(r: &Reasoner<Ctx>, id: Option<ActionId>) -> &str {
    id.map_or("<none>", |id| r.action_name(id))
}

// ---------------------------------------------------------------- compensation

#[test]
fn iaus_compensation_formula() {
    // n = 3: modification = 2/3.
    let scores = [0.5_f32, 0.8, 1.0];
    let m = 1.0 - 1.0 / 3.0;
    let expected: f32 = scores.iter().map(|&s| s + (1.0 - s) * m * s).product();
    let got = Compensation::Iaus.combine(scores);
    assert!((got - expected).abs() < 1e-6, "{got} vs {expected}");
    // Hand-computed: 0.5 -> 0.6667, 0.8 -> 0.9067, 1.0 -> 1.0
    assert!((got - 0.604_444).abs() < 1e-5);
}

#[test]
fn compensation_modes() {
    let s = [0.9_f32; 4];
    assert!((Compensation::None.combine(s) - 0.9f32.powi(4)).abs() < 1e-6);
    assert!((Compensation::GeometricMean.combine(s) - 0.9).abs() < 1e-6);
    let iaus = Compensation::Iaus.combine(s);
    assert!(iaus > Compensation::None.combine(s) && iaus < 0.9);
    // Zero always vetoes.
    for mode in [
        Compensation::None,
        Compensation::Iaus,
        Compensation::GeometricMean,
    ] {
        assert_eq!(mode.combine([0.9, 0.0, 1.0]), 0.0);
        assert_eq!(mode.combine([1.0, 1.0]), 1.0);
    }
}

#[test]
fn compensation_counters_factor_count_bias() {
    // Action A: one consideration at 0.7. Action B: four at 0.9.
    // Without compensation A wins (0.7 > 0.656); with IAUS B wins.
    let ctx: Ctx = vec![0.7, 0.9];
    let build = |mode| {
        let mut b = Action::new("b");
        for _ in 0..4 {
            b = b.consider("x", input(1), Curve::linear());
        }
        Reasoner::builder()
            .compensation(mode)
            .action(Action::new("a").consider("x", input(0), Curve::linear()))
            .action(b)
            .build()
            .unwrap()
    };
    let plain = build(Compensation::None);
    let iaus = build(Compensation::Iaus);
    let d = plain.decide(&ctx, &mut ReasonerState::new());
    assert_eq!(name(&plain, d.action), "a");
    let d = iaus.decide(&ctx, &mut ReasonerState::new());
    assert_eq!(name(&iaus, d.action), "b");
}

#[test]
fn action_without_considerations_scores_its_weight() {
    let r = Reasoner::<Ctx>::builder()
        .action(Action::new("idle").with_weight(0.25))
        .build()
        .unwrap();
    let d = r.decide(&vec![], &mut ReasonerState::new());
    assert_eq!(d.score, 0.25);
    assert_eq!(r.score_action(ActionId::from_index(0), &vec![]), 0.25);
}

// ------------------------------------------------------------------ selection

fn three_actions(selection: Selection) -> Reasoner<Ctx> {
    Reasoner::builder()
        .selection(selection)
        .action(Action::new("low").consider("v", input(0), Curve::linear()))
        .action(Action::new("mid").consider("v", input(1), Curve::linear()))
        .action(Action::new("high").consider("v", input(2), Curve::linear()))
        .build()
        .unwrap()
}

#[test]
fn highest_score_picks_max_and_ties_go_first() {
    let r = three_actions(Selection::HighestScore);
    let d = r.decide(&vec![0.2, 0.5, 0.9], &mut ReasonerState::new());
    assert_eq!(name(&r, d.action), "high");
    assert!((d.score - 0.9).abs() < 1e-6);
    let d = r.decide(&vec![0.7, 0.7, 0.1], &mut ReasonerState::new());
    assert_eq!(name(&r, d.action), "low");
}

#[test]
fn min_score_and_fallback() {
    let r = Reasoner::builder()
        .min_score(0.3)
        .fallback("idle")
        .action(Action::new("work").consider("v", input(0), Curve::linear()))
        .action(Action::new("idle").with_weight(0.0))
        .build()
        .unwrap();
    let mut s = ReasonerState::new();
    let d = r.decide(&vec![0.29], &mut s);
    assert_eq!(name(&r, d.action), "idle");
    assert!(d.used_fallback);
    let d = r.decide(&vec![0.31], &mut s);
    assert_eq!(name(&r, d.action), "work");
    assert!(!d.used_fallback);

    // Without a fallback nothing is chosen.
    let r = Reasoner::builder()
        .min_score(0.3)
        .action(Action::new("work").consider("v", input(0), Curve::linear()))
        .build()
        .unwrap();
    let d = r.decide(&vec![0.1], &mut ReasonerState::new());
    assert_eq!(d.action, None);
    assert_eq!(d.score, 0.0);
}

#[test]
fn zero_score_is_never_chosen() {
    let r = three_actions(Selection::HighestScore);
    let d = r.decide(&vec![0.0, 0.0, 0.0], &mut ReasonerState::new());
    assert_eq!(d.action, None);
}

#[cfg(feature = "rand")]
mod weighted {
    use super::*;

    fn run(selection: Selection, seed: u64, ctx: &Ctx, n: usize) -> Vec<String> {
        let r = three_actions(selection);
        let mut s = ReasonerState::with_seed(seed);
        (0..n)
            .map(|_| {
                // Clear current action each time so inertia never applies.
                s.set_current(None);
                name(&r, r.decide(ctx, &mut s).action).to_owned()
            })
            .collect()
    }

    #[test]
    fn same_seed_same_sequence() {
        let ctx = vec![0.5, 0.6, 0.7];
        for sel in [
            Selection::WeightedRandomTopN { n: 3 },
            Selection::WeightedRandomBand { band: 0.5 },
        ] {
            let a = run(sel, 7, &ctx, 50);
            let b = run(sel, 7, &ctx, 50);
            let c = run(sel, 8, &ctx, 50);
            assert_eq!(a, b);
            assert_ne!(a, c, "different seeds should differ over 50 draws");
        }
    }

    #[test]
    fn top_n_only_picks_from_top_n() {
        let ctx = vec![0.5, 0.6, 0.7];
        let picks = run(Selection::WeightedRandomTopN { n: 2 }, 1, &ctx, 400);
        assert!(!picks.iter().any(|p| p == "low"));
        let mids = picks.iter().filter(|p| *p == "mid").count();
        let highs = picks.iter().filter(|p| *p == "high").count();
        // Proportional to score: expected 0.6/1.3 = 46% mid.
        let frac = mids as f64 / 400.0;
        assert!((0.38..0.54).contains(&frac), "mid fraction {frac}");
        assert_eq!(mids + highs, 400);
    }

    #[test]
    fn top_one_is_highest_score() {
        let ctx = vec![0.5, 0.6, 0.7];
        let picks = run(Selection::WeightedRandomTopN { n: 1 }, 3, &ctx, 20);
        assert!(picks.iter().all(|p| p == "high"));
    }

    #[test]
    fn top_n_ties_are_capped_in_declaration_order() {
        // All tie; top-2 must only ever pick "low" or "mid".
        let ctx = vec![0.5, 0.5, 0.5];
        let picks = run(Selection::WeightedRandomTopN { n: 2 }, 9, &ctx, 200);
        assert!(picks.iter().all(|p| p != "high"));
        assert!(picks.iter().any(|p| p == "low"));
        assert!(picks.iter().any(|p| p == "mid"));
    }

    #[test]
    fn band_excludes_actions_outside_band() {
        // best = 0.8; band 0.2 -> floor 0.64; 0.7 and 0.8 qualify, 0.3 doesn't.
        let ctx = vec![0.3, 0.7, 0.8];
        let picks = run(Selection::WeightedRandomBand { band: 0.2 }, 5, &ctx, 300);
        assert!(!picks.iter().any(|p| p == "low"));
        assert!(picks.iter().any(|p| p == "mid"));
        assert!(picks.iter().any(|p| p == "high"));
        // Band 0 degenerates to highest score.
        let picks = run(Selection::WeightedRandomBand { band: 0.0 }, 5, &ctx, 50);
        assert!(picks.iter().all(|p| p == "high"));
    }

    #[test]
    fn weighted_respects_min_score() {
        let r = Reasoner::builder()
            .selection(Selection::WeightedRandomTopN { n: 3 })
            .min_score(0.4)
            .action(Action::new("a").consider("v", input(0), Curve::linear()))
            .action(Action::new("b").consider("v", input(1), Curve::linear()))
            .build()
            .unwrap();
        let mut s = ReasonerState::with_seed(2);
        for _ in 0..100 {
            s.set_current(None);
            let d = r.decide(&vec![0.39, 0.5], &mut s);
            assert_eq!(name(&r, d.action), "b");
        }
    }
}

// -------------------------------------------------------------------- inertia

#[test]
fn inertia_prevents_flip_flop() {
    // Two actions whose inputs jitter around each other.
    let make = |inertia| {
        Reasoner::builder()
            .action(
                Action::new("a")
                    .consider("v", input(0), Curve::linear())
                    .with_inertia(inertia),
            )
            .action(
                Action::new("b")
                    .consider("v", input(1), Curve::linear())
                    .with_inertia(inertia),
            )
            .build()
            .unwrap()
    };
    let frames: Vec<Ctx> = (0..40)
        .map(|i| {
            let jitter = if i % 2 == 0 { 0.02 } else { -0.02 };
            vec![0.5 + jitter, 0.5 - jitter]
        })
        .collect();

    let count_switches = |r: &Reasoner<Ctx>| {
        let mut s = ReasonerState::new();
        frames
            .iter()
            .filter(|f| r.decide(f, &mut s).changed())
            .count()
    };
    // Without inertia it flips every frame (first decision counts as a change).
    assert_eq!(count_switches(&make(0.0)), 40);
    // With a 10% bonus it commits after the first decision.
    assert_eq!(count_switches(&make(0.1)), 1);
}

#[test]
fn inertia_yields_to_a_clearly_better_action() {
    let r = Reasoner::builder()
        .action(
            Action::new("a")
                .consider("v", input(0), Curve::linear())
                .with_inertia(0.25),
        )
        .action(Action::new("b").consider("v", input(1), Curve::linear()))
        .build()
        .unwrap();
    let mut s = ReasonerState::new();
    assert_eq!(name(&r, r.decide(&vec![0.6, 0.5], &mut s).action), "a");
    // a: 0.5 * 1.25 = 0.625 beats b: 0.6.
    let d = r.decide(&vec![0.5, 0.6], &mut s);
    assert_eq!(name(&r, d.action), "a");
    assert!((d.score - 0.625).abs() < 1e-6);
    // a: 0.5 * 1.25 = 0.625 loses to b: 0.7.
    assert_eq!(name(&r, r.decide(&vec![0.5, 0.7], &mut s).action), "b");
}

// ------------------------------------------------------------------- cooldown

#[test]
fn cooldown_blocks_reselection_until_elapsed() {
    let r = Reasoner::builder()
        .action(
            Action::new("eat")
                .consider("v", input(0), Curve::linear())
                .with_cooldown(5.0),
        )
        .action(Action::new("idle").with_weight(0.3))
        .build()
        .unwrap();
    let eat = r.action_id("eat").unwrap();
    let mut s = ReasonerState::new();

    // Eating while hungry; continuing is never blocked.
    for _ in 0..3 {
        assert_eq!(name(&r, r.decide(&vec![0.9], &mut s).action), "eat");
        s.advance(1.0);
    }
    assert!(!s.is_on_cooldown(eat));

    // Hunger drops: switch to idle, which starts eat's cooldown at t = 3.
    assert_eq!(name(&r, r.decide(&vec![0.1], &mut s).action), "idle");
    assert!(s.is_on_cooldown(eat));
    assert_eq!(s.cooldown_remaining(eat), 5.0);

    // Hungry again, but still cooling down.
    s.advance(4.0);
    assert_eq!(name(&r, r.decide(&vec![0.9], &mut s).action), "idle");
    assert_eq!(s.last_scores()[eat.index()], 0.0);

    // Cooldown expires at t = 8.
    s.advance(1.0);
    assert_eq!(name(&r, r.decide(&vec![0.9], &mut s).action), "eat");
}

#[test]
fn manual_cooldown_and_reset() {
    let r = three_actions(Selection::HighestScore);
    let high = r.action_id("high").unwrap();
    let mut s = ReasonerState::new();
    s.start_cooldown(high, 2.0);
    let ctx = vec![0.1, 0.2, 0.9];
    assert_eq!(name(&r, r.decide(&ctx, &mut s).action), "mid");
    s.reset();
    assert_eq!(s.current(), None);
    assert_eq!(name(&r, r.decide(&ctx, &mut s).action), "high");
}

// ------------------------------------------------------------------ early-out

#[test]
fn early_out_never_changes_the_decision() {
    // Deterministic pseudo-random contexts.
    let mut seed = 0x1234_5678_u32;
    let mut next = move || {
        seed ^= seed << 13;
        seed ^= seed >> 17;
        seed ^= seed << 5;
        (seed % 1000) as f32 / 999.0
    };
    let build = |early| {
        let mut b = Reasoner::builder().early_out(early).min_score(0.05);
        for a in 0..8 {
            let mut action = Action::new(format!("a{a}"))
                .with_weight(1.0 + (a % 3) as f32)
                .with_inertia(0.15);
            for c in 0..4 {
                action = action.consider(format!("c{c}"), input(a * 4 + c), Curve::power(1.5));
            }
            b = b.action(action);
        }
        b.build().unwrap()
    };
    let (fast, slow) = (build(true), build(false));
    let (mut sf, mut ss) = (ReasonerState::new(), ReasonerState::new());
    for _ in 0..500 {
        let ctx: Ctx = (0..32).map(|_| next()).collect();
        let df = fast.decide(&ctx, &mut sf);
        let ds = slow.decide(&ctx, &mut ss);
        assert_eq!(df.action, ds.action);
        assert_eq!(df.score, ds.score);
    }
}

// ---------------------------------------------------------------- build checks

#[test]
fn build_errors() {
    assert_eq!(
        Reasoner::<Ctx>::builder().build().unwrap_err(),
        BuildError::NoActions
    );
    assert_eq!(
        Reasoner::<Ctx>::builder()
            .action(Action::new("x"))
            .action(Action::new("x"))
            .build()
            .unwrap_err(),
        BuildError::DuplicateAction("x".into())
    );
    assert_eq!(
        Reasoner::<Ctx>::builder()
            .action(Action::new("x"))
            .fallback("y")
            .build()
            .unwrap_err(),
        BuildError::UnknownFallback("y".into())
    );
    for bad in [
        Action::new("x").with_weight(-1.0),
        Action::new("x").with_weight(f32::NAN),
        Action::new("x").with_inertia(-0.1),
        Action::new("x").with_cooldown(f64::INFINITY),
    ] {
        let err = Reasoner::<Ctx>::builder().action(bad).build().unwrap_err();
        assert!(matches!(err, BuildError::InvalidParameter { .. }), "{err}");
    }
    assert!(
        Reasoner::<Ctx>::builder()
            .action(Action::new("x"))
            .min_score(f32::NAN)
            .build()
            .is_err()
    );
    #[cfg(feature = "rand")]
    {
        assert!(
            Reasoner::<Ctx>::builder()
                .action(Action::new("x"))
                .selection(Selection::WeightedRandomTopN { n: 0 })
                .build()
                .is_err()
        );
        assert!(
            Reasoner::<Ctx>::builder()
                .action(Action::new("x"))
                .selection(Selection::WeightedRandomBand { band: 1.5 })
                .build()
                .is_err()
        );
    }
    let msg = BuildError::UnknownInput {
        action: "eat".into(),
        input: "hungr".into(),
    }
    .to_string();
    assert!(msg.contains("hungr"));
}

#[test]
fn reasoner_is_send_sync_and_shareable() {
    fn assert_send_sync<T: Send + Sync>() {}
    assert_send_sync::<Reasoner<Ctx>>();
    assert_send_sync::<ReasonerState>();

    let r = std::sync::Arc::new(three_actions(Selection::HighestScore));
    let handles: Vec<_> = (0..4)
        .map(|i| {
            let r = r.clone();
            std::thread::spawn(move || {
                let mut s = ReasonerState::with_seed(i);
                r.decide(&vec![0.1, 0.2, 0.3], &mut s).action
            })
        })
        .collect();
    for h in handles {
        assert_eq!(h.join().unwrap(), r.action_id("high"));
    }
}
