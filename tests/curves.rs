//! Curve math at key points, plus clamping behaviour.

use considerate::Curve;

const EPS: f32 = 1e-5;

fn close(a: f32, b: f32) -> bool {
    (a - b).abs() < EPS
}

macro_rules! assert_close {
    ($a:expr, $b:expr) => {{
        let (a, b) = ($a, $b);
        assert!(close(a, b), "{} = {a}, expected {b}", stringify!($a));
    }};
}

#[test]
fn constant() {
    let c = Curve::constant(0.3);
    for x in [0.0, 0.5, 1.0] {
        assert_close!(c.evaluate(x), 0.3);
    }
    assert_eq!(Curve::constant(7.0).evaluate(0.5), 1.0);
    assert_eq!(Curve::constant(-7.0).evaluate(0.5), 0.0);
}

#[test]
fn linear_identity_and_inverse() {
    let id = Curve::linear();
    let inv = Curve::inverse_linear();
    for x in [0.0, 0.25, 0.5, 0.75, 1.0] {
        assert_close!(id.evaluate(x), x);
        assert_close!(inv.evaluate(x), 1.0 - x);
    }
}

#[test]
fn linear_with_shifts() {
    // y = 2 (x - 0.25) + 0.1
    let c = Curve::Linear {
        slope: 2.0,
        x_shift: 0.25,
        y_shift: 0.1,
    };
    assert_close!(c.evaluate(0.25), 0.1);
    assert_close!(c.evaluate(0.5), 0.6);
    assert_close!(c.evaluate(0.0), 0.0); // -0.4 clamped
    assert_close!(c.evaluate(1.0), 1.0); // 1.6 clamped
}

#[test]
fn polynomial() {
    let sq = Curve::power(2.0);
    assert_close!(sq.evaluate(0.0), 0.0);
    assert_close!(sq.evaluate(0.5), 0.25);
    assert_close!(sq.evaluate(1.0), 1.0);

    let root = Curve::power(0.5);
    assert_close!(root.evaluate(0.25), 0.5);

    // Cubic centred at 0.5, scaled by 4, raised by 0.5:
    // y = 4 (x - 0.5)^3 + 0.5
    let cubic = Curve::Polynomial {
        slope: 4.0,
        exponent: 3.0,
        x_shift: 0.5,
        y_shift: 0.5,
    };
    assert_close!(cubic.evaluate(0.5), 0.5);
    assert_close!(cubic.evaluate(1.0), 1.0);
    assert_close!(cubic.evaluate(0.0), 0.0);
    assert_close!(cubic.evaluate(0.75), 4.0 * 0.015625 + 0.5);
    assert_close!(cubic.evaluate(0.25), -4.0 * 0.015625 + 0.5);

    // Non-integer exponent with a negative base uses the odd extension.
    let odd = Curve::Polynomial {
        slope: 1.0,
        exponent: 0.5,
        x_shift: 0.5,
        y_shift: 0.5,
    };
    assert_close!(odd.evaluate(0.25), 0.0); // 0.5 - sqrt(0.25)
    assert_close!(odd.evaluate(0.75), 1.0); // 0.5 + sqrt(0.25)
}

#[test]
fn logistic() {
    let s = Curve::logistic(10.0, 0.5);
    assert_close!(s.evaluate(0.5), 0.5);
    assert_close!(s.evaluate(0.0), 1.0 / (1.0 + 5f32.exp()));
    assert_close!(s.evaluate(1.0), 1.0 / (1.0 + (-5f32).exp()));
    // Symmetric about the midpoint.
    assert_close!(s.evaluate(0.3) + s.evaluate(0.7), 1.0);
    // Negative slope falls.
    let falling = Curve::logistic(-10.0, 0.5);
    assert!(falling.evaluate(0.1) > 0.95);
    assert!(falling.evaluate(0.9) < 0.05);
}

#[test]
fn logit_inverts_logistic() {
    let logistic = Curve::logistic(10.0, 0.5);
    let logit = Curve::logit(10.0);
    assert_close!(logit.evaluate(0.5), 0.5);
    for x in [0.2, 0.35, 0.5, 0.6, 0.8] {
        let y = logistic.evaluate(x);
        assert!((logit.evaluate(y) - x).abs() < 1e-3, "x={x}");
    }
    // Ends saturate instead of producing infinities / NaN.
    assert_eq!(logit.evaluate(0.0), 0.0);
    assert_eq!(logit.evaluate(1.0), 1.0);
}

#[test]
fn step() {
    let s = Curve::step(0.4);
    assert_eq!(s.evaluate(0.39), 0.0);
    assert_eq!(s.evaluate(0.4), 1.0);
    assert_eq!(s.evaluate(1.0), 1.0);
    let custom = Curve::Step {
        threshold: 0.5,
        low: 0.8,
        high: 0.2,
    };
    assert_close!(custom.evaluate(0.1), 0.8);
    assert_close!(custom.evaluate(0.9), 0.2);
}

#[test]
fn smoothstep() {
    let s = Curve::smoothstep(0.0, 1.0);
    assert_eq!(s.evaluate(0.0), 0.0);
    assert_close!(s.evaluate(0.5), 0.5);
    assert_eq!(s.evaluate(1.0), 1.0);
    assert_close!(s.evaluate(0.25), 0.15625);

    let window = Curve::smoothstep(0.2, 0.6);
    assert_eq!(window.evaluate(0.1), 0.0);
    assert_close!(window.evaluate(0.4), 0.5);
    assert_eq!(window.evaluate(0.7), 1.0);

    let falling = Curve::smoothstep(1.0, 0.0);
    assert_close!(falling.evaluate(0.25), 1.0 - 0.15625);

    let degenerate = Curve::smoothstep(0.5, 0.5);
    assert_eq!(degenerate.evaluate(0.49), 0.0);
    assert_eq!(degenerate.evaluate(0.5), 1.0);
}

#[test]
fn inverse() {
    let c = Curve::Inverse {
        slope: 0.1,
        x_shift: 0.0,
        y_shift: 0.0,
    };
    assert_eq!(c.evaluate(0.0), 1.0); // +inf clamped
    assert_eq!(c.evaluate(0.05), 1.0); // 2.0 clamped
    assert_close!(c.evaluate(0.1), 1.0);
    assert_close!(c.evaluate(0.5), 0.2);
    assert_close!(c.evaluate(1.0), 0.1);

    let negative = Curve::Inverse {
        slope: -0.1,
        x_shift: 0.0,
        y_shift: 1.0,
    };
    assert_eq!(negative.evaluate(0.0), 0.0); // -inf clamped
    assert_close!(negative.evaluate(0.5), 0.8);
}

#[test]
fn piecewise() {
    let c = Curve::piecewise([(0.2, 0.0), (0.4, 1.0), (0.8, 0.5)]);
    assert_eq!(c.evaluate(0.0), 0.0); // before first point
    assert_close!(c.evaluate(0.3), 0.5);
    assert_close!(c.evaluate(0.4), 1.0);
    assert_close!(c.evaluate(0.6), 0.75);
    assert_close!(c.evaluate(1.0), 0.5); // after last point

    // Unsorted input and NaN points are cleaned up.
    let messy = Curve::piecewise([(1.0, 1.0), (f32::NAN, 0.3), (0.0, 0.0)]);
    assert_close!(messy.evaluate(0.5), 0.5);

    assert_eq!(Curve::piecewise([]).evaluate(0.5), 0.0);
    assert_close!(Curve::piecewise([(0.3, 0.7)]).evaluate(0.9), 0.7);

    // Vertical segment (duplicate x) acts as a jump.
    let jump = Curve::piecewise([(0.0, 0.0), (0.5, 0.0), (0.5, 1.0), (1.0, 1.0)]);
    assert_eq!(jump.evaluate(0.49), 0.0);
    assert_eq!(jump.evaluate(0.51), 1.0);
}

#[test]
fn input_is_clamped() {
    let id = Curve::linear();
    assert_eq!(id.evaluate(-5.0), 0.0);
    assert_eq!(id.evaluate(5.0), 1.0);
    assert_eq!(id.evaluate(f32::NAN), 0.0);
    assert_eq!(id.evaluate(f32::INFINITY), 1.0);
    assert_eq!(id.evaluate(f32::NEG_INFINITY), 0.0);
    // Clamping happens before the formula: 2x at x = 5 is 2 * 1, not 10.
    let half = Curve::Linear {
        slope: 0.5,
        x_shift: 0.0,
        y_shift: 0.0,
    };
    assert_eq!(half.evaluate(5.0), 0.5);
}

#[test]
fn outputs_always_in_unit_interval() {
    let curves = [
        Curve::constant(3.0),
        Curve::Linear {
            slope: 50.0,
            x_shift: 0.3,
            y_shift: -2.0,
        },
        Curve::Polynomial {
            slope: -3.0,
            exponent: 1.7,
            x_shift: 0.9,
            y_shift: 0.2,
        },
        Curve::Logistic {
            slope: 0.0,
            x_shift: 0.0,
            y_shift: 0.0,
        },
        Curve::Logit {
            slope: 0.0,
            x_shift: 0.5,
            y_shift: 0.0,
        },
        Curve::Inverse {
            slope: 1.0,
            x_shift: 0.5,
            y_shift: 0.0,
        },
        Curve::Polynomial {
            slope: 1.0,
            exponent: -2.0,
            x_shift: 0.0,
            y_shift: 0.0,
        },
    ];
    for c in &curves {
        for i in 0..=100 {
            let y = c.evaluate(i as f32 / 100.0);
            assert!((0.0..=1.0).contains(&y), "{c} at {i} gave {y}");
        }
    }
}

#[test]
fn display_and_kind() {
    assert_eq!(Curve::linear().kind(), "Linear");
    assert_eq!(
        Curve::logistic(10.0, 0.5).to_string(),
        "Logistic(m=10, c=0.5, b=0)"
    );
    assert_eq!(Curve::default(), Curve::linear());
}
