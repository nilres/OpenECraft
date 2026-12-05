//! The SQLite backend of the project store (native only: bundled SQLite does not
//! build for the browser).

mod folder;
mod sqlite;
#[cfg(test)]
mod stores;

pub use folder::register;
pub use sqlite::{SqliteStore, SCHEMA};
