//! Problems and suggestions people send from the app, to the hub of fazer.ai.
//!
//! What they write goes to a file first and leaves it when the hub has it, so no connection loses
//! nothing. Neither the text nor the address of the person reaches the log or an error.

mod failures;
mod outbox;
mod system;

pub use failures::{Failure, Failures};
pub use outbox::{FeedbackError, Outbox, Outcome, Why};
pub use system::System;

use serde::Serialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Problem,
    Suggestion,
}

/// Who wants to be told when audie Pro is out. No `Debug`: it holds an address.
#[derive(Serialize)]
pub struct SignUp {
    pub email: String,
    /// The language to write to them in.
    pub locale: String,
}

/// No `Debug` on purpose: it holds what the person wrote.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Submission {
    pub kind: Kind,
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub email: Option<String>,
    pub app_version: String,
    pub os: System,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub locale: Option<String>,
    /// Only of a problem.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub errors: Vec<Failure>,
}
