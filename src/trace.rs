//! Decision traces: "why did my NPC do that?"
//!
//! A [`DecisionTrace`] records every action the reasoner looked at, every
//! consideration's raw input and curve output, and the final scores. Print it
//! (it implements [`Display`](std::fmt::Display) as a table), log it, or
//! serialize it (with the `serde` feature) for an external debugger.
//!
//! Traces are produced by [`Reasoner::decide_traced`](crate::Reasoner::decide_traced)
//! and [`Reasoner::decide_traced_into`](crate::Reasoner::decide_traced_into).
//! Tracing evaluates every consideration of every action (early-out is
//! disabled while tracing) so the table is complete; the decision itself is
//! identical to an untraced one.

use std::fmt::{self, Write as _};

#[cfg(feature = "serde")]
use serde::{Deserialize, Serialize};

/// The full record of one decision.
#[derive(Debug, Clone, PartialEq, Default)]
#[cfg_attr(feature = "serde", derive(Serialize, Deserialize))]
pub struct DecisionTrace {
    /// Agent clock at decision time.
    pub time: f64,
    /// Name of the action that was current before this decision.
    pub previous: Option<String>,
    /// Name of the chosen action, if any.
    pub chosen: Option<String>,
    /// Final score of the chosen action (0 if it was chosen as a fallback
    /// without being a candidate).
    pub chosen_score: f32,
    /// `true` if no action qualified and the fallback was used.
    pub used_fallback: bool,
    /// The reasoner's minimum score.
    pub min_score: f32,
    /// One entry per action, in declaration order.
    pub actions: Vec<ActionTrace>,
}

/// How an action fared in a decision.
#[derive(Debug, Clone, Copy, PartialEq)]
#[cfg_attr(feature = "serde", derive(Serialize, Deserialize))]
pub enum ActionStatus {
    /// The action was scored normally.
    Scored,
    /// The action was skipped because it is cooling down.
    OnCooldown {
        /// Remaining cooldown at decision time.
        remaining: f64,
    },
}

/// One action's row in a [`DecisionTrace`].
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(Serialize, Deserialize))]
pub struct ActionTrace {
    /// Action name.
    pub name: String,
    /// Whether it was scored or skipped.
    pub status: ActionStatus,
    /// The action's weight.
    pub weight: f32,
    /// Inertia multiplier applied (`1 + inertia` for the current action,
    /// otherwise 1).
    pub inertia_multiplier: f32,
    /// Combined, compensated consideration score in `[0, 1]`.
    pub base_score: f32,
    /// `base_score * weight * inertia_multiplier`.
    pub final_score: f32,
    /// Per-consideration details, in evaluation order.
    pub considerations: Vec<ConsiderationTrace>,
}

/// One consideration's row in a [`DecisionTrace`].
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(Serialize, Deserialize))]
pub struct ConsiderationTrace {
    /// Consideration name.
    pub name: String,
    /// The value the input returned, before any clamping.
    pub input: f32,
    /// Short description of the curve, e.g. `Logistic(m=10, c=0.5, b=0)`.
    pub curve: String,
    /// Curve output in `[0, 1]`.
    pub output: f32,
    /// The factor actually multiplied into the score after
    /// [compensation](crate::Compensation).
    pub compensated: f32,
}

impl DecisionTrace {
    /// Creates an empty trace (reuse it with
    /// [`Reasoner::decide_traced_into`](crate::Reasoner::decide_traced_into)).
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Looks up an action's row by name.
    #[must_use]
    pub fn action(&self, name: &str) -> Option<&ActionTrace> {
        self.actions.iter().find(|a| a.name == name)
    }

    /// Actions sorted by final score, best first.
    #[must_use]
    pub fn ranked(&self) -> Vec<&ActionTrace> {
        let mut v: Vec<&ActionTrace> = self.actions.iter().collect();
        v.sort_by(|a, b| b.final_score.total_cmp(&a.final_score));
        v
    }

    pub(crate) fn clear(&mut self) {
        self.time = 0.0;
        self.previous = None;
        self.chosen = None;
        self.chosen_score = 0.0;
        self.used_fallback = false;
        self.min_score = 0.0;
        self.actions.clear();
    }
}

impl ActionTrace {
    /// Looks up a consideration's row by name.
    #[must_use]
    pub fn consideration(&self, name: &str) -> Option<&ConsiderationTrace> {
        self.considerations.iter().find(|c| c.name == name)
    }
}

impl fmt::Display for DecisionTrace {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let chosen = self.chosen.as_deref().unwrap_or("<none>");
        write!(f, "t={:.2}  chose {chosen}", self.time)?;
        if self.chosen.is_some() {
            write!(f, " ({:.3})", self.chosen_score)?;
        }
        if self.used_fallback {
            f.write_str(" [fallback]")?;
        }
        match &self.previous {
            Some(p) if self.chosen.as_deref() == Some(p.as_str()) => {
                f.write_str("  (continuing)")?
            }
            Some(p) => write!(f, "  (was {p})")?,
            None => {}
        }
        f.write_char('\n')?;

        let name_w = self
            .actions
            .iter()
            .flat_map(|a| {
                core::iter::once(a.name.len())
                    .chain(a.considerations.iter().map(|c| c.name.len() + 4))
            })
            .max()
            .unwrap_or(6)
            .max(6);
        let curve_w = self
            .actions
            .iter()
            .flat_map(|a| a.considerations.iter().map(|c| c.curve.len()))
            .max()
            .unwrap_or(5)
            .max(5);

        writeln!(
            f,
            "  {:<name_w$}  {:>6}  {:<curve_w$}  {:>6}  {:>6}  {:>6}  {:>7}",
            "action", "input", "curve", "output", "comp", "weight", "score"
        )?;
        for a in &self.actions {
            let marker = if self.chosen.as_deref() == Some(a.name.as_str()) {
                '>'
            } else {
                ' '
            };
            let mut weight = format!("{:.2}", a.weight);
            if a.inertia_multiplier != 1.0 {
                let _ = write!(weight, "x{:.2}", a.inertia_multiplier);
            }
            match a.status {
                ActionStatus::Scored => {
                    let below = if a.final_score < self.min_score || a.final_score <= 0.0 {
                        "  (below min)"
                    } else {
                        ""
                    };
                    writeln!(
                        f,
                        "{marker} {:<name_w$}  {:>6}  {:<curve_w$}  {:>6}  {:>6.3}  {:>6}  {:>7.3}{below}",
                        a.name, "", "", "", a.base_score, weight, a.final_score
                    )?;
                }
                ActionStatus::OnCooldown { remaining } => {
                    writeln!(
                        f,
                        "{marker} {:<name_w$}  {:>6}  {:<curve_w$}  {:>6}  {:>6}  {:>6}  {:>7}  (cooldown {remaining:.1}s)",
                        a.name, "", "", "", "-", weight, "-"
                    )?;
                }
            }
            for c in &a.considerations {
                let label = format!("  - {}", c.name);
                writeln!(
                    f,
                    "  {:<name_w$}  {:>6.3}  {:<curve_w$}  {:>6.3}  {:>6.3}",
                    label, c.input, c.curve, c.output, c.compensated
                )?;
            }
        }
        Ok(())
    }
}
