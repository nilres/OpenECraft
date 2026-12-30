//! The linked drawings of a page as its graphics.

use super::{at, r2};
use crate::project::{Drawing, Window};
use openecraft_dwg::dwg;
use openecraft_dxf::dxf_import::DxfOptions;
use openecraft_import::model::{self, Loss, LossKind, Point, Rgb};
use openecraft_model::geom::P;
use openecraft_model::graphics::outline;
use openecraft_model::model::{Page, Project, Shape, ShapeKind, TextItem, VAnchor};

const TOLERANCE: f64 = 0.01;

/// Where the points of a read drawing lie on the page.
struct Place {
    scale: f64,
    shift: Point,
    from: Point,
    to: Point,
}

impl Place {
    fn point(&self, p: P) -> Point {
        (self.shift.0 + self.scale * f64::from(p.x), self.shift.1 + self.scale * f64::from(p.y))
    }

    fn holds(&self, q: Point) -> bool {
        q.0 >= self.from.0 - TOLERANCE && q.0 <= self.to.0 + TOLERANCE && q.1 >= self.from.1 - TOLERANCE && q.1 <= self.to.1 + TOLERANCE
    }

    /// `min` and `max` are the bounds of the drawing, `origin` the place of its upper left corner on the read page.
    fn new(w: &Window, min: P, max: P, origin: P) -> Option<Place> {
        let (sx, sy) = (w.size.0 / w.view.0, w.size.1 / w.view.1);
        if (sx - sy).abs() > TOLERANCE * sx.max(sy) {
            return None;
        }
        let scale = (sx + sy) / 2.0;
        let shift = (
            w.at.0 + w.size.0 / 2.0 + scale * (f64::from(min.x) - f64::from(origin.x) - w.center.0),
            w.at.1 + w.size.1 / 2.0 - scale * (f64::from(max.y) + f64::from(origin.y) - w.center.1),
        );
        Some(Place { scale, shift, from: w.at, to: (w.at.0 + w.size.0, w.at.1 + w.size.1) })
    }
}

/// Draws the part of the drawing the page shows. A shape that is only partly in it is left out.
pub(super) fn draw(page: &mut model::Page, d: &Drawing) -> Vec<Loss> {
    let lost = |kind, text: &str, count, more: &str| Loss { kind, text: text.into(), count, place: format!("{}: {}{more}", page.name, d.link) };
    let not_drawn = |why: &str| vec![lost(LossKind::Missing, "linked drawing", 1, &format!(" ({why})"))];
    let Some(window) = d.window else { return not_drawn("its place is not said") };
    if !d.millimetres {
        return not_drawn("its unit is not millimetres");
    }
    let mut project = Project::default();
    let read = match dwg::import_page(&mut project, &d.data, "", 0, DxfOptions { fit: false, symbols: None }) {
        Ok(read) => read,
        Err(e) => return not_drawn(&e),
    };
    let Some(place) = Place::new(&window, read.source_min, read.source_max, read.page_origin) else { return not_drawn("its scale is not the same in both directions") };
    let Some(sheet) = project.pages.get(read.page) else { return not_drawn("it is empty") };
    let (shapes, texts, cut) = on_page(sheet, &place);
    let mut out = Vec::new();
    if cut > 0 {
        out.push(lost(LossKind::Missing, "shape of a linked drawing that is partly outside of its window", cut, ""));
    }
    if !read.skipped.is_empty() {
        out.push(lost(LossKind::Missing, "kinds of elements of a linked drawing", read.skipped.len(), &format!(" ({})", read.skipped.join(", "))));
    }
    page.shapes.extend(shapes);
    page.texts.extend(texts);
    out
}

/// The shapes and texts within the window, and how many shapes lie partly in it.
fn on_page(sheet: &Page, place: &Place) -> (Vec<model::Shape>, Vec<model::Text>, usize) {
    let (mut shapes, mut cut) = (Vec::new(), 0);
    for s in sheet.graphics().shapes() {
        let (points, closed) = outline(s);
        let points: Vec<Point> = points.into_iter().map(|p| place.point(p)).collect();
        let inside = points.iter().filter(|&&p| place.holds(p)).count();
        if inside == points.len() && inside > 0 {
            shapes.push(shape(s, points, closed, place));
        } else if inside > 0 {
            cut += 1;
        }
    }
    let texts = sheet.texts.iter().filter(|t| place.holds(place.point(t.pos))).map(|t| text(t, place)).collect();
    (shapes, texts, cut)
}

fn shape(s: &Shape, outline: Vec<Point>, closed: bool, place: &Place) -> model::Shape {
    let own = |kind: &str| (kind.to_owned(), vec![place.point(s.a), place.point(s.b)]);
    let (kind, points) = match s.kind {
        ShapeKind::Line => own("Line"),
        ShapeKind::Circle => own("Circle"),
        ShapeKind::Arc if !s.pie => own("Arc"),
        ShapeKind::Rect if s.angle == 0.0 => own("Rect"),
        ShapeKind::Ellipse if s.angle == 0.0 => own("Ellipse"),
        _ => (if closed { "Polygon" } else { "Polyline" }.to_owned(), outline),
    };
    let color: Option<Rgb> = s.color;
    // An area without a colour would be black.
    model::Shape { kind, points: points.into_iter().map(at).collect(), filled: s.fill && color.is_some(), dashed: s.dashed, width: f64::from(s.width), color, sweep: f64::from(s.sweep), ..Default::default() }
}

fn text(t: &TextItem, place: &Place) -> model::Text {
    model::Text {
        at: at(place.point(t.pos)),
        text: t.text.clone(),
        size: r2(f64::from(t.size) * place.scale),
        angle: f64::from(t.angle),
        anchor: Some(t.align),
        vertical: match t.valign {
            VAnchor::Middle => "Middle".into(),
            VAnchor::Bottom => "Bottom".into(),
            _ => String::new(),
        },
        color: t.color,
        bold: t.bold,
        italic: t.italic,
        underline: t.underline,
        width_factor: f64::from(t.width_factor),
        link: t.link.clone(),
        ..Default::default()
    }
}

#[cfg(test)]
mod tests;
