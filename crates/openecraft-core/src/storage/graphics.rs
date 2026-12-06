//! The engineering and the graphics of a page apart (plan 3.25): `pages/<id>.json` holds
//! what a check, report, connection or cross-reference reads, `pages/<id>.graphics.json`
//! what is only drawn. A page without drawn content has no graphics file. In memory a
//! page stays one [`Page`]; the split of its fields is in `docs/architecture/storage.md`.

use crate::document::Document;
use crate::model::{Dimension, ImageItem, Page, Shape};
use serde::{Deserialize, Serialize};
use std::borrow::Cow;

/// Ending of the graphics file of a page.
pub const EXT: &str = ".graphics.json";

/// The graphics file of a page (path as in [`super::Files`]).
pub fn path(id: u64) -> String {
    format!("{}/{id}{EXT}", super::PAGES)
}

/// What is only drawn of a page: the content of its graphics file.
#[derive(Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Graphics<'a> {
    #[serde(skip_serializing_if = "Option::is_none")]
    document: Option<Cow<'a, Document>>,
    #[serde(skip_serializing_if = "none")]
    shapes: Cow<'a, [Shape]>,
    #[serde(skip_serializing_if = "none")]
    dimensions: Cow<'a, [Dimension]>,
    #[serde(skip_serializing_if = "none")]
    images: Cow<'a, [ImageItem]>,
}

fn none<T>(list: &[T]) -> bool {
    list.is_empty()
}

impl<'a> Graphics<'a> {
    pub(crate) fn of(pg: &'a Page) -> Graphics<'a> {
        Graphics {
            document: pg.document.as_ref().map(Cow::Borrowed),
            shapes: Cow::Borrowed(&pg.shapes),
            dimensions: Cow::Borrowed(&pg.dimensions),
            images: Cow::Borrowed(&pg.images),
        }
    }

    /// The page has no drawn content: no graphics file.
    pub(crate) fn is_empty(&self) -> bool {
        self.document.is_none() && self.shapes.is_empty() && self.dimensions.is_empty() && self.images.is_empty()
    }
}

/// The engineering file of a page: the page without what [`Graphics`] holds.
pub(crate) fn engineering_file(pg: &Page) -> Result<Vec<u8>, String> {
    crate::model::graphics_apart(|| super::canonical(pg))
}

/// Whether the engineering of two pages is the same. Every field is named, so a new field
/// of [`Page`] does not compile until it has a side.
pub(crate) fn engineering_eq(a: &Page, b: &Page) -> bool {
    let Page {
        id,
        name,
        description,
        section,
        assignment,
        function,
        installation,
        location,
        other,
        product,
        designation,
        locked,
        generated,
        condition,
        title_block,
        frame,
        scale,
        document: _,
        kind,
        plan,
        model,
        report,
        symbols,
        wires,
        texts,
        shapes: _,
        dimensions: _,
        images: _,
        conn_defs,
        cable_defs,
        junctions,
        values,
        macro_boxes,
        structure_boxes,
        moved_lines,
        extra,
    } = a;
    *id == b.id
        && *name == b.name
        && *description == b.description
        && *section == b.section
        && *assignment == b.assignment
        && *function == b.function
        && *installation == b.installation
        && *location == b.location
        && *other == b.other
        && *product == b.product
        && *designation == b.designation
        && *locked == b.locked
        && *generated == b.generated
        && *condition == b.condition
        && *title_block == b.title_block
        && *frame == b.frame
        && *scale == b.scale
        && *kind == b.kind
        && *plan == b.plan
        && *model == b.model
        && *report == b.report
        && *symbols == b.symbols
        && *wires == b.wires
        && *texts == b.texts
        && *conn_defs == b.conn_defs
        && *cable_defs == b.cable_defs
        && *junctions == b.junctions
        && *values == b.values
        && *macro_boxes == b.macro_boxes
        && *structure_boxes == b.structure_boxes
        && *moved_lines == b.moved_lines
        && *extra == b.extra
}

/// The page of `own` (its engineering) with the graphics of `drawn`.
pub(crate) fn combined(own: &Page, drawn: &Page) -> Page {
    Page { document: drawn.document.clone(), shapes: drawn.shapes.clone(), dimensions: drawn.dimensions.clone(), images: drawn.images.clone(), ..own.clone() }
}

#[cfg(test)]
mod tests;
