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

/// The fields of [`Page`] in the graphics file. Free texts stay in the page file: the check
/// of the translations reads them, and a path function text gives the functions of its column
/// their function text.
pub const FIELDS: [&str; 4] = ["document", "shapes", "dimensions", "images"];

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

fn none<T: Clone>(list: &Cow<'_, [T]>) -> bool {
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

/// The page without what [`Graphics`] holds: the content of its engineering file. Every
/// field is named, so a new field of [`Page`] does not compile until it has a side.
pub(crate) fn engineering(pg: &Page) -> Page {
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
    } = pg;
    Page {
        id: *id,
        name: name.clone(),
        description: description.clone(),
        section: *section,
        assignment: assignment.clone(),
        function: function.clone(),
        installation: installation.clone(),
        location: location.clone(),
        other: other.clone(),
        product: product.clone(),
        designation: designation.clone(),
        locked: *locked,
        generated: *generated,
        condition: condition.clone(),
        title_block: title_block.clone(),
        frame: frame.clone(),
        scale: *scale,
        document: None,
        kind: *kind,
        plan: plan.clone(),
        model: model.clone(),
        report: report.clone(),
        symbols: symbols.clone(),
        wires: wires.clone(),
        texts: texts.clone(),
        shapes: Vec::new(),
        dimensions: Vec::new(),
        images: Vec::new(),
        conn_defs: conn_defs.clone(),
        cable_defs: cable_defs.clone(),
        junctions: junctions.clone(),
        values: values.clone(),
        macro_boxes: macro_boxes.clone(),
        structure_boxes: structure_boxes.clone(),
        moved_lines: moved_lines.clone(),
        extra: extra.clone(),
    }
}

/// The page of `own` (its engineering) with the graphics of `drawn`.
pub(crate) fn combined(own: &Page, drawn: &Page) -> Page {
    let Graphics { document, shapes, dimensions, images } = Graphics::of(drawn);
    Page { document: document.map(Cow::into_owned), shapes: shapes.into_owned(), dimensions: dimensions.into_owned(), images: images.into_owned(), ..engineering(own) }
}

#[cfg(test)]
mod tests;
