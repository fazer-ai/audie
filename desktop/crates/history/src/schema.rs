//! The database: its tables, and how a connection is opened.
//!
//! A migration that shipped is never edited, and a new one only adds. That is what lets an older
//! version of the app open a file a newer one wrote.

use std::path::Path;

use rusqlite::Connection;
use rusqlite_migration::{Error, M, MigrationDefinitionError, Migrations};

use crate::HistoryError;

const MIGRATIONS: &[M<'_>] = &[M::up(include_str!("schema/0001_history.sql"))];

pub(crate) fn open(path: &Path) -> Result<Connection, HistoryError> {
    let mut connection = Connection::open(path)?;
    // Readers go on while something is saved. NORMAL can lose the last entry in a power cut, and
    // never the file.
    connection.pragma_update(None, "journal_mode", "WAL")?;
    connection.pragma_update(None, "synchronous", "NORMAL")?;
    connection.pragma_update(None, "foreign_keys", true)?;
    // Text the user deleted is overwritten, not only unlinked.
    connection.pragma_update(None, "secure_delete", true)?;

    match Migrations::from_slice(MIGRATIONS).to_latest(&mut connection) {
        // A newer version of the app wrote it.
        Err(Error::MigrationDefinition(MigrationDefinitionError::DatabaseTooFarAhead)) => {}
        migrated => migrated?,
    }
    Ok(connection)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_migrations_are_valid() {
        Migrations::from_slice(MIGRATIONS).validate().unwrap();
    }
}
