//! The part the importers of other electrical CAD programs share. A reader fills a [`model::Source`] with
//! what its file says and nothing else; the rest of the crate writes it as a project.

pub mod jet;
pub mod model;
pub mod output;
pub mod report;
pub mod sort;
pub mod sqlite;
pub mod symbols;
pub mod union;
