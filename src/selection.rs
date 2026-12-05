//! Selection strategies: how a reasoner picks among scored actions.

#[cfg(feature = "serde")]
use serde::{Deserialize, Serialize};

/// How the [`Reasoner`](crate::Reasoner) turns scores into a choice.
///
/// In every strategy, actions scoring 0 or below the reasoner's
/// [`min_score`](crate::ReasonerBuilder::min_score) are never candidates. If
/// there are no candidates, the fallback action (if any) is chosen.
///
/// The weighted-random strategies need the `rand` feature (on by default).
/// They draw from the per-agent RNG in [`ReasonerState`](crate::ReasonerState),
/// which is seeded explicitly, so runs are reproducible.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
#[cfg_attr(feature = "serde", derive(Serialize, Deserialize))]
pub enum Selection {
    /// Pick the action with the highest final score. Ties go to the action
    /// declared first. Fully deterministic. The default.
    #[default]
    HighestScore,
    /// Pick randomly among the `n` best candidates, with probability
    /// proportional to score. Adds variety while still avoiding bad choices.
    #[cfg(feature = "rand")]
    WeightedRandomTopN {
        /// How many of the best actions to consider (`>= 1`).
        n: usize,
    },
    /// Pick randomly, proportional to score, among candidates scoring at
    /// least `best * (1 - band)`. For example `band: 0.1` keeps everything
    /// within 10% of the best score.
    #[cfg(feature = "rand")]
    WeightedRandomBand {
        /// Width of the band as a fraction of the best score, in `[0, 1]`.
        band: f32,
    },
}

impl Selection {
    /// The fraction of the best score an action must reach to remain a
    /// candidate, used for early-out pruning. `None` means pruning against the
    /// best score is not possible (top-N).
    pub(crate) fn prune_factor(self) -> Option<f32> {
        match self {
            Selection::HighestScore => Some(1.0),
            #[cfg(feature = "rand")]
            Selection::WeightedRandomBand { band } => Some(1.0 - band),
            #[cfg(feature = "rand")]
            Selection::WeightedRandomTopN { .. } => None,
        }
    }
}
