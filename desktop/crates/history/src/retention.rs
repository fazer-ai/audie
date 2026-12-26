//! What is kept, and for how long.

use std::time::Duration;

use jiff::Timestamp;
use rusqlite::params;

use crate::store::{History, millis};
use crate::{HistoryError, Kind};

/// Which entries stay by themselves. A favorite always stays, and does not count.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Retention {
    Everything,
    /// Only what is younger than this.
    For(Duration),
    /// Only the newest ones, this many.
    Newest(u32),
}

impl History {
    /// Deletes what `retention` no longer keeps, with its files. Returns how many entries went. Each
    /// kind is kept apart, so a day of short dictations does not push the readings out.
    pub fn retain(
        &self,
        kind: Kind,
        retention: Retention,
        now: Timestamp,
    ) -> Result<usize, HistoryError> {
        match retention {
            Retention::Everything => Ok(0),
            Retention::For(age) => {
                let oldest = now.as_millisecond().saturating_sub(millis(age));
                self.delete_where(
                    "kind = ?1 AND favorite = 0 AND at < ?2",
                    params![kind, oldest],
                )
            }
            Retention::Newest(count) => self.delete_where(
                "id IN (SELECT id FROM entry WHERE kind = ?1 AND favorite = 0
                        ORDER BY at DESC, id DESC LIMIT -1 OFFSET ?2)",
                params![kind, count],
            ),
        }
    }
}
