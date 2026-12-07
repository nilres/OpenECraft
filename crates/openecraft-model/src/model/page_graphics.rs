//! What is only drawn of a page behind accessors (plan 3.27 / 3.3, section 6): the document,
//! shapes, dimensions, images and reference drawings. Readers go through [`Page::graphics`]
//! and the other accessors, so that the drawn fields can later stay on disk until a page is
//! shown. Until the last part of PR 7 they stay public fields of [`Page`], always loaded, and
//! the accessors borrow them; the calls (`pg.graphics().shapes()`,
//! `pg.graphics_mut().shapes_mut()`) stay the same when they move into `PageGraphics`. Direct
//! uses of the fields are counted by `graphics_fields.txt` of the conventions tests; the reader
//! list is in `docs/architecture/storage.md`.

use super::document::Document;
use super::{Dimension, ImageItem, Page, RefDrawing, Shape};

/// The drawn fields of a page, for reading.
#[derive(Clone, Copy)]
pub struct PageGraphics<'a> {
    pg: &'a Page,
}

impl PartialEq for PageGraphics<'_> {
    fn eq(&self, other: &Self) -> bool {
        self.document() == other.document()
            && self.shapes() == other.shapes()
            && self.dimensions() == other.dimensions()
            && self.images() == other.images()
            && self.ref_drawings() == other.ref_drawings()
    }
}

impl std::fmt::Debug for PageGraphics<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PageGraphics")
            .field("document", &self.document())
            .field("shapes", &self.shapes())
            .field("dimensions", &self.dimensions())
            .field("images", &self.images())
            .field("ref_drawings", &self.ref_drawings())
            .finish()
    }
}

impl<'a> PageGraphics<'a> {
    /// File of a document page.
    pub fn document(&self) -> Option<&'a Document> {
        self.pg.document.as_ref()
    }

    pub fn shapes(&self) -> &'a [Shape] {
        &self.pg.shapes
    }

    pub fn dimensions(&self) -> &'a [Dimension] {
        &self.pg.dimensions
    }

    pub fn images(&self) -> &'a [ImageItem] {
        &self.pg.images
    }

    /// Reference drawings under the page.
    pub fn ref_drawings(&self) -> &'a [RefDrawing] {
        &self.pg.ref_drawings
    }

    /// No drawn content: no document and no drawn object.
    pub fn is_empty(&self) -> bool {
        self.document().is_none() && self.shapes().is_empty() && self.dimensions().is_empty() && self.images().is_empty() && self.ref_drawings().is_empty()
    }
}

/// The drawn fields of a page, for an edit. Each `…_mut` hands out one field; take
/// `graphics_mut()` again for the next.
pub struct PageGraphicsMut<'a> {
    pg: &'a mut Page,
}

impl<'a> PageGraphicsMut<'a> {
    pub fn document_mut(self) -> &'a mut Option<Document> {
        &mut self.pg.document
    }

    pub fn shapes_mut(self) -> &'a mut Vec<Shape> {
        &mut self.pg.shapes
    }

    pub fn dimensions_mut(self) -> &'a mut Vec<Dimension> {
        &mut self.pg.dimensions
    }

    pub fn images_mut(self) -> &'a mut Vec<ImageItem> {
        &mut self.pg.images
    }

    pub fn ref_drawings_mut(self) -> &'a mut Vec<RefDrawing> {
        &mut self.pg.ref_drawings
    }
}

impl Page {
    /// The drawn fields; for jobs, commands and exports (they load once they can be on disk).
    pub fn graphics(&self) -> PageGraphics<'_> {
        PageGraphics { pg: self }
    }

    /// The drawn fields for an edit (they load, and are copied when shared, once they can be
    /// on disk).
    pub fn graphics_mut(&mut self) -> PageGraphicsMut<'_> {
        PageGraphicsMut { pg: self }
    }

    /// The drawn fields if they are loaded, else none and a load requested, after which the
    /// front end repaints: what drawing uses, so that it never waits on the disk. Always
    /// loaded for now.
    pub fn graphics_ready(&self) -> Option<PageGraphics<'_>> {
        Some(self.graphics())
    }

    /// The drawn fields if they are loaded, without requesting a load. Always loaded for now.
    pub fn graphics_if_loaded(&self) -> Option<PageGraphics<'_>> {
        Some(self.graphics())
    }

    /// Whether the page has drawn content, without loading it.
    pub fn has_graphics(&self) -> bool {
        !self.graphics().is_empty()
    }

    /// Runs `f` with the drawn fields; what was not loaded before is not kept loaded after
    /// (whole-project readers: exports, archives, comparisons).
    pub fn with_graphics<R>(&self, f: impl FnOnce(PageGraphics<'_>) -> R) -> R {
        f(self.graphics())
    }
}

#[cfg(test)]
mod tests;
