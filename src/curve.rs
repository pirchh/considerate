//! Response curves: map a normalized input in `[0, 1]` to a utility in `[0, 1]`.
//!
//! A [`Curve`] is plain data. It can be cloned, compared, printed, and (with the
//! `serde` feature) loaded from RON/JSON so designers can tune it without
//! recompiling.
//!
//! Every curve follows the same two rules:
//!
//! 1. The input is clamped to `[0, 1]` before the formula is applied
//!    (`NaN` is treated as `0`).
//! 2. The output is clamped to `[0, 1]` after the formula is applied
//!    (`NaN`, e.g. from degenerate parameters, becomes `0`).
//!
//! Most variants share the "IAUS" parameter vocabulary popularised by Dave
//! Mark: `slope` (m), `exponent` (k), `x_shift` (c) and `y_shift` (b).

use core::fmt;

#[cfg(feature = "serde")]
use serde::{Deserialize, Serialize};

#[cfg(feature = "serde")]
fn one() -> f32 {
    1.0
}

#[cfg(feature = "serde")]
fn two() -> f32 {
    2.0
}

#[cfg(feature = "serde")]
fn ten() -> f32 {
    10.0
}

#[cfg(feature = "serde")]
fn half() -> f32 {
    0.5
}

/// A response curve mapping an input in `[0, 1]` to a score in `[0, 1]`.
///
/// See the [module documentation](self) for the clamping rules shared by all
/// variants. Formulas below use `x` for the (already clamped) input.
///
/// With the `serde` feature, omitted parameters take sensible defaults
/// (`slope`/`exponent` = 1 unless noted, shifts = 0), so
/// `Linear()` in RON is the identity curve.
///
/// # Examples
///
/// ```
/// use considerate::Curve;
///
/// let identity = Curve::linear();
/// assert_eq!(identity.evaluate(0.25), 0.25);
///
/// // Out-of-range inputs and outputs are clamped.
/// let steep = Curve::Linear { slope: 4.0, x_shift: 0.0, y_shift: 0.0 };
/// assert_eq!(steep.evaluate(0.5), 1.0);
/// assert_eq!(steep.evaluate(-3.0), 0.0);
///
/// // S-curve centred on 0.5.
/// let s = Curve::logistic(10.0, 0.5);
/// assert!((s.evaluate(0.5) - 0.5).abs() < 1e-6);
/// ```
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(Serialize, Deserialize))]
pub enum Curve {
    /// Always returns `value` (clamped). Handy as a placeholder or a bias.
    Constant {
        /// The constant output.
        value: f32,
    },
    /// `y = slope * (x - x_shift) + y_shift`
    ///
    /// `Linear { slope: -1, x_shift: 0, y_shift: 1 }` is the classic `1 - x`.
    Linear {
        /// Gradient `m`.
        #[cfg_attr(feature = "serde", serde(default = "one"))]
        slope: f32,
        /// Horizontal shift `c`.
        #[cfg_attr(feature = "serde", serde(default))]
        x_shift: f32,
        /// Vertical shift `b`.
        #[cfg_attr(feature = "serde", serde(default))]
        y_shift: f32,
    },
    /// `y = slope * (x - x_shift) ^ exponent + y_shift`
    ///
    /// Integer exponents use exact integer powers, so odd exponents keep the
    /// sign of `x - x_shift`. Non-integer exponents use the odd extension
    /// `sign(b) * |b| ^ exponent`, so negative bases never produce `NaN`.
    Polynomial {
        /// Vertical scale `m`.
        #[cfg_attr(feature = "serde", serde(default = "one"))]
        slope: f32,
        /// Power `k` (default 2 with serde).
        #[cfg_attr(feature = "serde", serde(default = "two"))]
        exponent: f32,
        /// Horizontal shift `c`.
        #[cfg_attr(feature = "serde", serde(default))]
        x_shift: f32,
        /// Vertical shift `b`.
        #[cfg_attr(feature = "serde", serde(default))]
        y_shift: f32,
    },
    /// `y = 1 / (1 + e^(-slope * (x - x_shift))) + y_shift`
    ///
    /// An S-curve whose midpoint is at `x = x_shift`. A negative `slope`
    /// flips it into a falling S-curve.
    Logistic {
        /// Steepness (default 10 with serde). Negative values flip the curve.
        #[cfg_attr(feature = "serde", serde(default = "ten"))]
        slope: f32,
        /// Midpoint of the S (default 0.5 with serde).
        #[cfg_attr(feature = "serde", serde(default = "half"))]
        x_shift: f32,
        /// Vertical shift `b`.
        #[cfg_attr(feature = "serde", serde(default))]
        y_shift: f32,
    },
    /// `y = 0.5 + ln(u / (1 - u)) / slope + y_shift`, where
    /// `u = clamp(x - x_shift, 1e-6, 1 - 1e-6)`.
    ///
    /// The inverse of [`Curve::Logistic`] (with the same `slope` and a
    /// midpoint of 0.5): flat in the middle, steep at both ends.
    Logit {
        /// Inverse steepness (default 10 with serde): larger is flatter.
        #[cfg_attr(feature = "serde", serde(default = "ten"))]
        slope: f32,
        /// Horizontal shift `c`.
        #[cfg_attr(feature = "serde", serde(default))]
        x_shift: f32,
        /// Vertical shift `b`.
        #[cfg_attr(feature = "serde", serde(default))]
        y_shift: f32,
    },
    /// `y = high` if `x >= threshold`, otherwise `low`.
    Step {
        /// Input at which the output switches from `low` to `high`.
        #[cfg_attr(feature = "serde", serde(default = "half"))]
        threshold: f32,
        /// Output below the threshold.
        #[cfg_attr(feature = "serde", serde(default))]
        low: f32,
        /// Output at or above the threshold.
        #[cfg_attr(feature = "serde", serde(default = "one"))]
        high: f32,
    },
    /// Hermite smoothstep: `t = clamp((x - edge0) / (edge1 - edge0), 0, 1)`,
    /// `y = t * t * (3 - 2t)`.
    ///
    /// If `edge0 > edge1` the curve falls instead of rising. If the edges are
    /// equal it degenerates to a step at that point.
    SmoothStep {
        /// Input where the output starts leaving 0.
        #[cfg_attr(feature = "serde", serde(default))]
        edge0: f32,
        /// Input where the output reaches 1.
        #[cfg_attr(feature = "serde", serde(default = "one"))]
        edge1: f32,
    },
    /// `y = slope / (x - x_shift) + y_shift` (a hyperbola).
    ///
    /// Useful for "closer is much more urgent" responses, for example
    /// `Inverse { slope: 0.05, x_shift: 0.0, y_shift: 0.0 }` saturates at 1
    /// for `x <= 0.05` and decays towards 0 as `x` grows. Division by zero
    /// yields an infinity, which the output clamp turns into 1 (or 0 for a
    /// negative slope). For a simple `1 - x`, use [`Curve::Linear`] instead.
    Inverse {
        /// Numerator `m`.
        #[cfg_attr(feature = "serde", serde(default = "one"))]
        slope: f32,
        /// Horizontal shift `c` (the asymptote).
        #[cfg_attr(feature = "serde", serde(default))]
        x_shift: f32,
        /// Vertical shift `b`.
        #[cfg_attr(feature = "serde", serde(default))]
        y_shift: f32,
    },
    /// Piecewise-linear interpolation through `(x, y)` control points.
    ///
    /// Inputs before the first point / after the last point take that point's
    /// `y`. Points must be sorted by `x`; [`Curve::piecewise`] and
    /// [`Curve::normalized`] sort them (and drop `NaN` points) for you, and
    /// every [`Consideration`](crate::Consideration) normalizes its curve on
    /// construction. An empty point list evaluates to 0.
    Piecewise {
        /// Control points `(x, y)`, sorted by `x`.
        points: Vec<(f32, f32)>,
    },
}

impl Curve {
    /// Identity curve, `y = x`.
    #[must_use]
    pub const fn linear() -> Self {
        Curve::Linear {
            slope: 1.0,
            x_shift: 0.0,
            y_shift: 0.0,
        }
    }

    /// Falling line, `y = 1 - x`.
    #[must_use]
    pub const fn inverse_linear() -> Self {
        Curve::Linear {
            slope: -1.0,
            x_shift: 0.0,
            y_shift: 1.0,
        }
    }

    /// `y = x ^ exponent`. Exponents above 1 bend the curve down (slow start),
    /// exponents between 0 and 1 bend it up (fast start).
    #[must_use]
    pub const fn power(exponent: f32) -> Self {
        Curve::Polynomial {
            slope: 1.0,
            exponent,
            x_shift: 0.0,
            y_shift: 0.0,
        }
    }

    /// S-curve with the given steepness, centred on `midpoint`.
    #[must_use]
    pub const fn logistic(slope: f32, midpoint: f32) -> Self {
        Curve::Logistic {
            slope,
            x_shift: midpoint,
            y_shift: 0.0,
        }
    }

    /// Logit curve (inverse S) with the given inverse steepness.
    #[must_use]
    pub const fn logit(slope: f32) -> Self {
        Curve::Logit {
            slope,
            x_shift: 0.0,
            y_shift: 0.0,
        }
    }

    /// Step from 0 to 1 at `threshold`.
    #[must_use]
    pub const fn step(threshold: f32) -> Self {
        Curve::Step {
            threshold,
            low: 0.0,
            high: 1.0,
        }
    }

    /// Smoothstep rising from 0 at `edge0` to 1 at `edge1`.
    #[must_use]
    pub const fn smoothstep(edge0: f32, edge1: f32) -> Self {
        Curve::SmoothStep { edge0, edge1 }
    }

    /// Constant output.
    #[must_use]
    pub const fn constant(value: f32) -> Self {
        Curve::Constant { value }
    }

    /// Piecewise-linear curve through `points`. Points are sorted by `x` and
    /// points containing `NaN` are dropped.
    ///
    /// ```
    /// use considerate::Curve;
    ///
    /// // A "comfort band": best around 0.5, bad at the extremes.
    /// let band = Curve::piecewise([(1.0, 0.0), (0.0, 0.0), (0.5, 1.0)]);
    /// assert_eq!(band.evaluate(0.5), 1.0);
    /// assert_eq!(band.evaluate(0.25), 0.5);
    /// assert_eq!(band.evaluate(1.0), 0.0);
    /// ```
    #[must_use]
    pub fn piecewise(points: impl IntoIterator<Item = (f32, f32)>) -> Self {
        Curve::Piecewise {
            points: points.into_iter().collect(),
        }
        .normalized()
    }

    /// Returns the curve with any internal invariants restored. Currently this
    /// only affects [`Curve::Piecewise`], whose points are sorted by `x` with
    /// `NaN` points removed. Other variants are returned unchanged.
    #[must_use]
    pub fn normalized(self) -> Self {
        match self {
            Curve::Piecewise { mut points } => {
                points.retain(|(x, y)| !x.is_nan() && !y.is_nan());
                points.sort_by(|a, b| a.0.total_cmp(&b.0));
                Curve::Piecewise { points }
            }
            other => other,
        }
    }

    /// Short, stable name of the variant (`"Linear"`, `"Logistic"`, ...).
    #[must_use]
    pub const fn kind(&self) -> &'static str {
        match self {
            Curve::Constant { .. } => "Constant",
            Curve::Linear { .. } => "Linear",
            Curve::Polynomial { .. } => "Polynomial",
            Curve::Logistic { .. } => "Logistic",
            Curve::Logit { .. } => "Logit",
            Curve::Step { .. } => "Step",
            Curve::SmoothStep { .. } => "SmoothStep",
            Curve::Inverse { .. } => "Inverse",
            Curve::Piecewise { .. } => "Piecewise",
        }
    }

    /// Evaluates the curve. The input is clamped to `[0, 1]` (`NaN` → 0)
    /// and the output is clamped to `[0, 1]` (`NaN` → 0).
    ///
    /// This never allocates.
    #[must_use]
    pub fn evaluate(&self, x: f32) -> f32 {
        let x = clamp01(x);
        let y = match *self {
            Curve::Constant { value } => value,
            Curve::Linear {
                slope,
                x_shift,
                y_shift,
            } => slope * (x - x_shift) + y_shift,
            Curve::Polynomial {
                slope,
                exponent,
                x_shift,
                y_shift,
            } => slope * signed_pow(x - x_shift, exponent) + y_shift,
            Curve::Logistic {
                slope,
                x_shift,
                y_shift,
            } => 1.0 / (1.0 + (-slope * (x - x_shift)).exp()) + y_shift,
            Curve::Logit {
                slope,
                x_shift,
                y_shift,
            } => {
                const EPS: f32 = 1e-6;
                let u = (x - x_shift).clamp(EPS, 1.0 - EPS);
                0.5 + (u / (1.0 - u)).ln() / slope + y_shift
            }
            Curve::Step {
                threshold,
                low,
                high,
            } => {
                if x >= threshold {
                    high
                } else {
                    low
                }
            }
            Curve::SmoothStep { edge0, edge1 } => {
                if edge0 == edge1 {
                    if x >= edge0 { 1.0 } else { 0.0 }
                } else {
                    let t = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
                    t * t * (3.0 - 2.0 * t)
                }
            }
            Curve::Inverse {
                slope,
                x_shift,
                y_shift,
            } => slope / (x - x_shift) + y_shift,
            Curve::Piecewise { ref points } => piecewise_eval(points, x),
        };
        clamp01(y)
    }

    /// Renders the curve as an ASCII plot, `width` columns by `height` rows,
    /// with `y = 1` at the top. Intended for terminals, logs and docs.
    ///
    /// ```
    /// use considerate::Curve;
    ///
    /// let plot = Curve::step(0.5).ascii_plot(10, 3);
    /// assert_eq!(
    ///     plot,
    ///     "1 |     *****\n  |     *    \n0 |*****     \n  +----------\n"
    /// );
    /// ```
    #[must_use]
    pub fn ascii_plot(&self, width: usize, height: usize) -> String {
        let width = width.max(2);
        let height = height.max(2);
        let mut grid = vec![vec![' '; width]; height];
        let row_of = |y: f32| -> usize {
            let r = ((1.0 - y) * (height - 1) as f32).round() as usize;
            r.min(height - 1)
        };
        let mut prev: Option<usize> = None;
        for (col, column) in (0..width).map(|c| (c, c as f32 / (width - 1) as f32)) {
            let row = row_of(self.evaluate(column));
            // Connect to the previous column so steep sections stay visible.
            let (lo, hi) = match prev {
                Some(p) if p < row => (p + 1, row),
                Some(p) if p > row => (row, p - 1),
                _ => (row, row),
            };
            for line in grid.iter_mut().take(hi + 1).skip(lo) {
                line[col] = '*';
            }
            grid[row][col] = '*';
            prev = Some(row);
        }
        let mut out = String::with_capacity((width + 4) * (height + 1));
        for (i, line) in grid.iter().enumerate() {
            let label = if i == 0 {
                '1'
            } else if i == height - 1 {
                '0'
            } else {
                ' '
            };
            out.push(label);
            out.push_str(" |");
            out.extend(line.iter());
            out.push('\n');
        }
        out.push_str("  +");
        out.extend(core::iter::repeat_n('-', width));
        out.push('\n');
        out
    }
}

impl Default for Curve {
    /// The identity curve, `y = x`.
    fn default() -> Self {
        Curve::linear()
    }
}

impl fmt::Display for Curve {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Curve::Constant { value } => write!(f, "Constant({value})"),
            Curve::Linear {
                slope,
                x_shift,
                y_shift,
            } => write!(f, "Linear(m={slope}, c={x_shift}, b={y_shift})"),
            Curve::Polynomial {
                slope,
                exponent,
                x_shift,
                y_shift,
            } => write!(
                f,
                "Polynomial(m={slope}, k={exponent}, c={x_shift}, b={y_shift})"
            ),
            Curve::Logistic {
                slope,
                x_shift,
                y_shift,
            } => write!(f, "Logistic(m={slope}, c={x_shift}, b={y_shift})"),
            Curve::Logit {
                slope,
                x_shift,
                y_shift,
            } => write!(f, "Logit(m={slope}, c={x_shift}, b={y_shift})"),
            Curve::Step {
                threshold,
                low,
                high,
            } => write!(f, "Step(at={threshold}, {low}->{high})"),
            Curve::SmoothStep { edge0, edge1 } => write!(f, "SmoothStep({edge0}..{edge1})"),
            Curve::Inverse {
                slope,
                x_shift,
                y_shift,
            } => write!(f, "Inverse(m={slope}, c={x_shift}, b={y_shift})"),
            Curve::Piecewise { points } => write!(f, "Piecewise({} points)", points.len()),
        }
    }
}

#[inline]
pub(crate) fn clamp01(v: f32) -> f32 {
    if v.is_nan() { 0.0 } else { v.clamp(0.0, 1.0) }
}

#[inline]
fn signed_pow(base: f32, exponent: f32) -> f32 {
    if exponent.fract() == 0.0 && exponent.abs() <= 64.0 {
        base.powi(exponent as i32)
    } else if base < 0.0 {
        -(-base).powf(exponent)
    } else {
        base.powf(exponent)
    }
}

#[inline]
fn piecewise_eval(points: &[(f32, f32)], x: f32) -> f32 {
    let (first, last) = match (points.first(), points.last()) {
        (Some(f), Some(l)) => (*f, *l),
        _ => return 0.0,
    };
    if x <= first.0 {
        return first.1;
    }
    if x >= last.0 {
        return last.1;
    }
    // First index whose x is > input; guaranteed to be in 1..len here.
    let i = points.partition_point(|p| p.0 <= x);
    let (x0, y0) = points[i - 1];
    let (x1, y1) = points[i];
    if x1 == x0 {
        return y1;
    }
    y0 + (y1 - y0) * (x - x0) / (x1 - x0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ascii_plot_shape() {
        let p = Curve::linear().ascii_plot(5, 5);
        assert_eq!(
            p,
            "1 |    *\n  |   * \n  |  *  \n  | *   \n0 |*    \n  +-----\n"
        );
    }

    #[test]
    fn signed_pow_odd_extension() {
        assert_eq!(signed_pow(-0.25, 0.5), -0.5);
        assert_eq!(signed_pow(-0.5, 3.0), -0.125);
        assert_eq!(signed_pow(0.25, 0.5), 0.5);
    }
}
