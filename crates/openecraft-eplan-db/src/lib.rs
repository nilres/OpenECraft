//! The database of an EPLAN project read directly (issue #2569): a backup (`.zw1`) or the project folder (`.edb`). It gives
//! tables, records and fields and knows nothing of their meaning; what they mean for a project is for the crates above.
//!
//! The format, found by looking at the files of a project shared for this purpose:
//! - Every table is a C-ISAM file ([`isam`]): `<name>.eod` holds records of a fixed length, `<name>.eox` says the length.
//! - A record begins with fixed columns; behind them stands a list of all its fields ([`fields`]), often packed. A packed
//!   list too long for the record goes on in the table `Blob` or `XBlob`.
//! - The database describes itself ([`schema`]): `Blob` holds the columns of every table and the type of every field. So
//!   nothing here depends on a version of EPLAN, and what does not fit its own description is refused, not guessed.
//! - A project is several databases: its own, and one per symbol library, for the function definitions and the settings.
//!
//! The files are not trusted: sizes are limited, damaged ones give an error and never a panic, and nothing is written.

mod database;
pub mod fields;
mod files;
pub mod isam;
pub mod pxf;
pub mod schema;
#[cfg(any(test, feature = "test-support"))]
pub mod testing;

pub use database::{databases, Database, ObjectId, Record};
pub use fields::{Field, Value};
pub use files::{Files, MAX_UNPACKED};
