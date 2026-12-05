//! Errors produced when building a reasoner.

use std::error::Error;
use std::fmt;

/// Why a [`Reasoner`](crate::Reasoner) could not be built.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub enum BuildError {
    /// The reasoner has no actions.
    NoActions,
    /// Two actions share a name.
    DuplicateAction(String),
    /// The fallback names an action that does not exist.
    UnknownFallback(String),
    /// A data definition references an input that is not registered.
    UnknownInput {
        /// The action containing the consideration.
        action: String,
        /// The missing input name.
        input: String,
    },
    /// A numeric parameter is out of range (negative, `NaN`, infinite, ...).
    InvalidParameter {
        /// Where the bad value was found (an action name or `"reasoner"`).
        owner: String,
        /// The parameter name.
        parameter: &'static str,
        /// The rejected value.
        value: f64,
    },
}

impl fmt::Display for BuildError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            BuildError::NoActions => f.write_str("reasoner has no actions"),
            BuildError::DuplicateAction(name) => write!(f, "duplicate action name `{name}`"),
            BuildError::UnknownFallback(name) => {
                write!(f, "fallback action `{name}` is not defined")
            }
            BuildError::UnknownInput { action, input } => write!(
                f,
                "action `{action}` references unknown input `{input}` (register it in the InputRegistry)"
            ),
            BuildError::InvalidParameter {
                owner,
                parameter,
                value,
            } => write!(f, "invalid {parameter} {value} on `{owner}`"),
        }
    }
}

impl Error for BuildError {}
