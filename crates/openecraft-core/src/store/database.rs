//! The database a project folder keeps its rows in (`project.oecdb`). The core cannot
//! open one (no SQLite on the web), so an application that can registers it once at
//! its start ([`set_database`]; `openecraft-store-sqlite` implements it). Without one
//! a project folder keeps its rows as split files, as before.

use super::Changeset;
use crate::storage::Files;
use std::path::Path;
use std::sync::OnceLock;

/// The rows (the index, `pages/`, `data/` of the split format) of project folders.
/// A database is named by its path; an implementation may keep it open between calls.
pub trait RowDb: Send + Sync {
    /// All rows of the database, read from the file as it is now.
    fn read(&self, db: &Path) -> Result<Files, String>;
    /// Makes the database hold exactly `rows` (created when missing), in one
    /// transaction that is written when this returns. A row another program changed
    /// since [`RowDb::read`] stays as it is. Returns the rows changed and those kept.
    fn replace(&self, db: &Path, rows: &Files) -> Result<(usize, usize), String>;
    /// Applies the changes in one transaction that is written when this returns.
    /// Rows another program changed stay (as for `replace`). Returns the rows changed
    /// and those kept.
    fn apply(&self, db: &Path, set: &Changeset) -> Result<(usize, usize), String>;
    /// Closes the database, so that its file is complete and can be moved.
    fn close(&self, db: &Path);
}

static DATABASE: OnceLock<&'static dyn RowDb> = OnceLock::new();

/// Registers the database of project folders; the first call wins.
pub fn set_database(db: &'static dyn RowDb) {
    let _ = DATABASE.set(db);
}

/// The registered database, if the application has one.
pub fn database() -> Option<&'static dyn RowDb> {
    DATABASE.get().copied()
}
