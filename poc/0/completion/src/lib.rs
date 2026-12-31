#![forbid(unsafe_code)]
#![doc = include_str!("../README.md")]

use linqr::policy::{Policy, RuleError};
use p1_domain::Todo;

/// A draft may stay untitled until someone marks it done.
#[expect(
    clippy::comparison_to_empty,
    reason = "Keep the LinqR predicate a scalar comparison for query translation"
)]
pub fn rules() -> Result<Policy<Todo>, RuleError> {
    Policy::<Todo>::new().must("completed_title", "A completed Todo needs a title.", |t| {
        !t.done || t.title != ""
    })
}
