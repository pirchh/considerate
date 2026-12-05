//! Decision traces record exactly what the reasoner computed.

use considerate::{
    Action, ActionStatus, Compensation, Curve, DecisionTrace, Reasoner, ReasonerState,
};

struct Npc {
    hunger: f32,
    thirst: f32,
    threat: f32,
}

fn reasoner() -> Reasoner<Npc> {
    Reasoner::builder()
        .compensation(Compensation::Iaus)
        .action(
            Action::new("eat")
                .consider("hunger", |n: &Npc| n.hunger, Curve::power(2.0))
                .consider("safe", |n: &Npc| n.threat, Curve::inverse_linear())
                .with_inertia(0.2)
                .with_cooldown(3.0),
        )
        .action(
            Action::new("drink")
                .consider("thirst", |n: &Npc| n.thirst, Curve::linear())
                .consider("safe", |n: &Npc| n.threat, Curve::inverse_linear()),
        )
        .action(
            Action::new("flee")
                .consider("threat", |n: &Npc| n.threat, Curve::step(0.5))
                .with_weight(3.0),
        )
        .action(Action::new("idle").with_weight(0.1))
        .build()
        .unwrap()
}

#[test]
fn trace_matches_manual_computation() {
    let r = reasoner();
    let npc = Npc {
        hunger: 0.8,
        thirst: 0.5,
        threat: 0.2,
    };
    let (decision, trace) = r.decide_traced(&npc, &mut ReasonerState::new());

    assert_eq!(trace.chosen.as_deref(), Some("eat"));
    assert_eq!(trace.previous, None);
    assert!(!trace.used_fallback);
    assert_eq!(trace.actions.len(), 4);
    assert_eq!(decision.score, trace.chosen_score);

    let eat = trace.action("eat").unwrap();
    assert_eq!(eat.status, ActionStatus::Scored);
    let hunger = eat.consideration("hunger").unwrap();
    assert_eq!(hunger.input, 0.8);
    assert!((hunger.output - 0.64).abs() < 1e-6);
    assert_eq!(hunger.curve, "Polynomial(m=1, k=2, c=0, b=0)");
    // IAUS with n = 2: s' = s + (1 - s) * 0.5 * s
    let comp = |s: f32| s + (1.0 - s) * 0.5 * s;
    assert!((hunger.compensated - comp(0.64)).abs() < 1e-6);
    let safe = eat.consideration("safe").unwrap();
    assert!((safe.output - 0.8).abs() < 1e-6);
    let expected = comp(0.64) * comp(0.8);
    assert!((eat.base_score - expected).abs() < 1e-6);
    assert!((eat.final_score - expected).abs() < 1e-6);
    assert_eq!(eat.inertia_multiplier, 1.0);

    let flee = trace.action("flee").unwrap();
    assert_eq!(flee.final_score, 0.0);
    assert_eq!(flee.weight, 3.0);

    let idle = trace.action("idle").unwrap();
    assert!(idle.considerations.is_empty());
    assert!((idle.final_score - 0.1).abs() < 1e-6);

    // Ranked view: best first.
    assert_eq!(trace.ranked()[0].name, "eat");
}

#[test]
fn trace_shows_inertia_and_cooldown() {
    let r = reasoner();
    let mut state = ReasonerState::new();
    let npc = Npc {
        hunger: 0.8,
        thirst: 0.5,
        threat: 0.2,
    };
    r.decide(&npc, &mut state);
    let (_, trace) = r.decide_traced(&npc, &mut state);
    assert_eq!(trace.previous.as_deref(), Some("eat"));
    let eat = trace.action("eat").unwrap();
    assert!((eat.inertia_multiplier - 1.2).abs() < 1e-6);
    assert!((eat.final_score - eat.base_score * 1.2).abs() < 1e-6);

    // Threat appears: flee; eat goes on cooldown.
    let scared = Npc { threat: 0.9, ..npc };
    r.decide(&scared, &mut state);
    state.advance(1.0);
    let (_, trace) = r.decide_traced(&npc, &mut state);
    match trace.action("eat").unwrap().status {
        ActionStatus::OnCooldown { remaining } => assert!((remaining - 2.0).abs() < 1e-9),
        other => panic!("expected cooldown, got {other:?}"),
    }
    assert_eq!(trace.chosen.as_deref(), Some("drink"));
    let table = trace.to_string();
    assert!(table.contains("cooldown 2.0s"), "{table}");
}

#[test]
fn traced_and_untraced_decisions_agree() {
    let r = reasoner();
    let (mut a, mut b) = (ReasonerState::new(), ReasonerState::new());
    let mut trace = DecisionTrace::new();
    for i in 0..200 {
        let f = i as f32;
        let npc = Npc {
            hunger: (f * 0.37).sin().abs(),
            thirst: (f * 0.23).cos().abs(),
            threat: (f * 0.11).sin().abs(),
        };
        let d1 = r.decide(&npc, &mut a);
        let d2 = r.decide_traced_into(&npc, &mut b, &mut trace);
        assert_eq!(d1, d2, "tick {i}");
        assert_eq!(
            trace.chosen.as_deref(),
            d2.action.map(|id| r.action_name(id))
        );
        a.advance(0.5);
        b.advance(0.5);
    }
}

#[test]
fn trace_table_format() {
    let r = reasoner();
    let npc = Npc {
        hunger: 0.8,
        thirst: 0.5,
        threat: 0.2,
    };
    let (_, trace) = r.decide_traced(&npc, &mut ReasonerState::new());
    let table = trace.to_string();
    let lines: Vec<&str> = table.lines().collect();
    assert!(lines[0].starts_with("t=0.00  chose eat ("), "{table}");
    assert!(lines[1].contains("action") && lines[1].contains("score"));
    assert!(lines.iter().any(|l| l.starts_with("> eat")), "{table}");
    assert!(lines.iter().any(|l| l.contains("- hunger")), "{table}");
    assert!(table.contains("(below min)"), "flee scored 0: {table}");
}
