//! The daily reading goal.
use serde::{Deserialize, Serialize};

/// Whether the daily reading goal counts time or pages.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GoalKind {
    #[default]
    Time,
    Pages,
}
