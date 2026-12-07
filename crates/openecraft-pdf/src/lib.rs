//! PDF output of a project of openecraft-core (bookmarks, linked cross references, PDF/A, the fonts it
//! embeds) and the comments read back from a PDF.

use openecraft_core::{geom, model, review};
#[cfg(test)]
use openecraft_core::sample;

pub mod pdf;
pub mod pdf_comments;
