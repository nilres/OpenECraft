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

/// The drawn fields of a page, all at once: the one list of them that comparison, `Debug`,
/// [`PageGraphics::is_empty`], [`PageGraphicsMut::assign`] and the graphics file of a page
/// (`storage::graphics`) are built on, in the order of [`PageGraphics::FIELDS`].
pub type Parts<'a> = (Option<&'a Document>, &'a [Shape], &'a [Dimension], &'a [ImageItem], &'a [RefDrawing]);

impl PartialEq for PageGraphics<'_> {
    fn eq(&self, other: &Self) -> bool {
        self.parts() == other.parts()
    }
}

impl std::fmt::Debug for PageGraphics<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let (document, shapes, dimensions, images, ref_drawings) = self.parts();
        let [d, s, m, i, r] = PageGraphics::FIELDS;
        f.debug_struct("PageGraphics").field(d, &document).field(s, &shapes).field(m, &dimensions).field(i, &images).field(r, &ref_drawings).finish()
    }
}

impl<'a> PageGraphics<'a> {
    /// Names of the drawn fields of [`Page`]: those of the graphics side of its split files
    /// (`storage::graphics`, whose test compares the two).
    pub const FIELDS: [&'static str; 5] = ["document", "shapes", "dimensions", "images", "ref_drawings"];

    /// The drawn fields, in the order of [`Self::FIELDS`].
    pub fn parts(&self) -> Parts<'a> {
        let Page { document, shapes, dimensions, images, ref_drawings, .. } = self.pg;
        (document.as_ref(), shapes, dimensions, images, ref_drawings)
    }

    /// File of a document page.
    pub fn document(&self) -> Option<&'a Document> {
        self.parts().0
    }

    pub fn shapes(&self) -> &'a [Shape] {
        self.parts().1
    }

    pub fn dimensions(&self) -> &'a [Dimension] {
        self.parts().2
    }

    pub fn images(&self) -> &'a [ImageItem] {
        self.parts().3
    }

    /// Reference drawings under the page.
    pub fn ref_drawings(&self) -> &'a [RefDrawing] {
        self.parts().4
    }

    /// No drawn content: no document and no drawn object.
    pub fn is_empty(&self) -> bool {
        let (document, shapes, dimensions, images, ref_drawings) = self.parts();
        document.is_none() && shapes.is_empty() && dimensions.is_empty() && images.is_empty() && ref_drawings.is_empty()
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

    /// Replaces every drawn field with a copy of those of `from`.
    pub fn assign(self, from: PageGraphics<'_>) {
        let (document, shapes, dimensions, images, ref_drawings) = from.parts();
        let Page { document: d, shapes: s, dimensions: m, images: i, ref_drawings: r, .. } = self.pg;
        (*d, *s, *m, *i, *r) = (document.cloned(), shapes.to_vec(), dimensions.to_vec(), images.to_vec(), ref_drawings.to_vec());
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
