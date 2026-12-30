use serde::{Deserialize, Serialize};

use crate::AppError;

/// A file on its way to text. One that became text is an entry of the history, and no longer here,
/// unless there is something to say about it.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct FileJob {
    pub id: u32,
    pub name: String,
    pub state: FileState,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase", tag = "kind")]
pub enum FileState {
    Waiting,
    Working {
        percent: u8,
    },
    /// Stays until the person closes it. `file_cut_short` has a text in the history.
    Failed {
        error: AppError,
    },
}

/// The name is the person's, so it stays out of a debug print.
impl std::fmt::Debug for FileJob {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("FileJob")
            .field("id", &self.id)
            .field("state", &self.state)
            .finish_non_exhaustive()
    }
}
