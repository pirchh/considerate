//! Serde round-trips and data-driven building.
#![cfg(feature = "serde")]

use considerate::data::{ActionDef, ConsiderationDef, ReasonerDef};
use considerate::{
    Action, BuildError, Compensation, Curve, DecisionTrace, InputRegistry, Reasoner, ReasonerState,
    Selection,
};

fn all_curves() -> Vec<Curve> {
    vec![
        Curve::constant(0.4),
        Curve::Linear {
            slope: -1.0,
            x_shift: 0.1,
            y_shift: 1.0,
        },
        Curve::Polynomial {
            slope: 2.0,
            exponent: 3.0,
            x_shift: 0.5,
            y_shift: 0.5,
        },
        Curve::logistic(12.0, 0.4),
        Curve::logit(8.0),
        Curve::Step {
            threshold: 0.3,
            low: 0.1,
            high: 0.9,
        },
        Curve::smoothstep(0.2, 0.8),
        Curve::Inverse {
            slope: 0.05,
            x_shift: 0.0,
            y_shift: 0.0,
        },
        Curve::piecewise([(0.0, 0.0), (0.5, 1.0), (1.0, 0.2)]),
    ]
}

#[test]
fn curves_round_trip_ron_and_json() {
    for c in all_curves() {
        let ron_s = ron::to_string(&c).unwrap();
        assert_eq!(ron::from_str::<Curve>(&ron_s).unwrap(), c, "{ron_s}");
        let json = serde_json::to_string(&c).unwrap();
        assert_eq!(serde_json::from_str::<Curve>(&json).unwrap(), c, "{json}");
    }
}

#[test]
fn curve_defaults_when_fields_omitted() {
    assert_eq!(ron::from_str::<Curve>("Linear()").unwrap(), Curve::linear());
    assert_eq!(
        ron::from_str::<Curve>("Polynomial()").unwrap(),
        Curve::power(2.0)
    );
    assert_eq!(
        ron::from_str::<Curve>("Logistic()").unwrap(),
        Curve::logistic(10.0, 0.5)
    );
    assert_eq!(
        serde_json::from_str::<Curve>(r#"{"Step":{"threshold":0.25}}"#).unwrap(),
        Curve::step(0.25)
    );
    assert_eq!(
        ron::from_str::<Curve>("SmoothStep()").unwrap(),
        Curve::smoothstep(0.0, 1.0)
    );
}

#[test]
fn settings_round_trip() {
    let selections = vec![
        Selection::HighestScore,
        #[cfg(feature = "rand")]
        Selection::WeightedRandomTopN { n: 3 },
        #[cfg(feature = "rand")]
        Selection::WeightedRandomBand { band: 0.15 },
    ];
    for s in selections {
        let text = ron::to_string(&s).unwrap();
        assert_eq!(ron::from_str::<Selection>(&text).unwrap(), s);
    }
    for c in [
        Compensation::None,
        Compensation::Iaus,
        Compensation::GeometricMean,
    ] {
        let text = serde_json::to_string(&c).unwrap();
        assert_eq!(serde_json::from_str::<Compensation>(&text).unwrap(), c);
    }
}

fn sample_def() -> ReasonerDef {
    ReasonerDef {
        selection: Selection::HighestScore,
        compensation: Compensation::Iaus,
        min_score: 0.05,
        fallback: Some("idle".into()),
        early_out: true,
        actions: vec![
            ActionDef {
                name: "eat".into(),
                weight: 1.0,
                inertia: 0.2,
                cooldown: 2.0,
                considerations: vec![ConsiderationDef {
                    name: String::new(),
                    input: "hunger".into(),
                    curve: Curve::logistic(10.0, 0.5),
                }],
            },
            ActionDef {
                name: "idle".into(),
                weight: 0.0,
                inertia: 0.0,
                cooldown: 0.0,
                considerations: vec![],
            },
        ],
    }
}

#[test]
fn reasoner_def_round_trips() {
    let def = sample_def();
    let ron_s = ron::ser::to_string_pretty(&def, ron::ser::PrettyConfig::default()).unwrap();
    assert_eq!(ron::from_str::<ReasonerDef>(&ron_s).unwrap(), def);
    let json = serde_json::to_string_pretty(&def).unwrap();
    assert_eq!(serde_json::from_str::<ReasonerDef>(&json).unwrap(), def);
}

struct Npc {
    hunger: f32,
}

#[test]
fn def_builds_equivalent_reasoner() {
    let mut inputs = InputRegistry::<Npc>::new();
    inputs.register("hunger", |n: &Npc| n.hunger);
    let from_data = sample_def().build(&inputs).unwrap();
    let in_code = Reasoner::builder()
        .min_score(0.05)
        .fallback("idle")
        .action(
            Action::new("eat")
                .consider("hunger", |n: &Npc| n.hunger, Curve::logistic(10.0, 0.5))
                .with_inertia(0.2)
                .with_cooldown(2.0),
        )
        .action(Action::new("idle").with_weight(0.0))
        .build()
        .unwrap();

    let (mut a, mut b) = (ReasonerState::new(), ReasonerState::new());
    for i in 0..=20 {
        let npc = Npc {
            hunger: i as f32 / 20.0,
        };
        let (da, ta) = from_data.decide_traced(&npc, &mut a);
        let (db, tb) = in_code.decide_traced(&npc, &mut b);
        assert_eq!(da, db);
        assert_eq!(ta, tb);
    }
}

#[test]
fn unknown_input_is_reported() {
    let inputs = InputRegistry::<Npc>::new();
    let err = sample_def().build(&inputs).unwrap_err();
    assert_eq!(
        err,
        BuildError::UnknownInput {
            action: "eat".into(),
            input: "hunger".into()
        }
    );
}

#[test]
fn json_definition_with_defaults() {
    let json = r#"{
        "actions": [
            { "name": "eat", "considerations": [
                { "input": "hunger", "curve": { "Polynomial": { "exponent": 3.0 } } }
            ]},
            { "name": "idle", "weight": 0.1 }
        ]
    }"#;
    let def: ReasonerDef = serde_json::from_str(json).unwrap();
    assert!(def.early_out);
    assert_eq!(def.actions[0].weight, 1.0);
    let mut inputs = InputRegistry::<Npc>::new();
    inputs.register("hunger", |n: &Npc| n.hunger);
    let r = def.build(&inputs).unwrap();
    let d = r.decide(&Npc { hunger: 0.9 }, &mut ReasonerState::new());
    assert_eq!(r.action_name(d.action.unwrap()), "eat");
    assert_eq!(r.actions()[0].considerations()[0].name(), "hunger");
}

#[test]
fn trace_round_trips() {
    let mut inputs = InputRegistry::<Npc>::new();
    inputs.register("hunger", |n: &Npc| n.hunger);
    let r = sample_def().build(&inputs).unwrap();
    let mut state = ReasonerState::new();
    r.decide(&Npc { hunger: 0.9 }, &mut state);
    r.decide(&Npc { hunger: 0.0 }, &mut state); // eat -> idle, eat cools down
    let (_, trace) = r.decide_traced(&Npc { hunger: 0.9 }, &mut state);
    let json = serde_json::to_string(&trace).unwrap();
    let back: DecisionTrace = serde_json::from_str(&json).unwrap();
    assert_eq!(back, trace);
    let ron_s = ron::to_string(&trace).unwrap();
    assert_eq!(ron::from_str::<DecisionTrace>(&ron_s).unwrap(), trace);
}

#[test]
fn example_data_file_parses_and_builds() {
    let text = include_str!("../examples/data/survival.ron");
    let def: ReasonerDef = ron::from_str(text).unwrap();
    let mut inputs = InputRegistry::<[f32; 6]>::new();
    for (i, name) in [
        "hunger",
        "thirst",
        "fatigue",
        "threat",
        "food_nearby",
        "water_nearby",
    ]
    .iter()
    .enumerate()
    {
        inputs.register(*name, move |c: &[f32; 6]| c[i]);
    }
    def.build(&inputs).unwrap();
}
