//! Schematics printed to PDF, read back into projects.

pub mod color;
pub mod content;
pub mod document;
pub mod font;
pub mod forms;
pub mod graphics;
pub mod kinds;
pub mod labels;
pub mod objects;
pub mod page;
pub mod picture;
pub mod plan;
pub mod references;
pub mod source;
pub mod symbols;
pub mod tags;
pub mod terminals;
pub mod titles;
pub mod wires;

use openecraft_import::model::Source;


/// Reads a PDF file into a project. `name`: that of the project.
pub fn read(bytes: &[u8], name: &str) -> Result<Source, String> {
    Ok(source::source(&document::read(bytes)?, name))
}
