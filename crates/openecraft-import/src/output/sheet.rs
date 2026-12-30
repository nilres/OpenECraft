//! Sheets of a source without a frame of their own: OpenECraft draws an A3 one with a title block around them, which
//! does not fit a larger drawing or one with a sheet the source drew itself.

use super::frames::PAPERS;
use super::Writer;
use openecraft_core::frame::PlotFrame;
use openecraft_core::geom::{p, P};
use openecraft_core::graphics::map_shape;
use openecraft_core::model::{Page, ShapeKind};
use serde_json::json;

/// The sheet of a page without a frame.
const STANDARD: (f32, f32) = (420.0, 297.0);
/// Symbols count with their place only.
const TOLERANCE: f32 = 2.0;

impl Writer<'_> {
    /// Frames without a line for pages that need another sheet than the standard one. A page as a whole moves by
    /// whole millimetres, so what is joined stays so.
    pub(super) fn sheets(&mut self) -> Result<Vec<PlotFrame>, String> {
        let mut out: Vec<PlotFrame> = Vec::new();
        if !self.src.default_frame.is_empty() {
            return Ok(out);
        }
        for i in 0..self.pages.len() {
            let page = &mut self.pages[i];
            let Some((low, high)) = extent(page).filter(|_| page.frame.is_empty()) else { continue };
            let inside = low.x >= -TOLERANCE && low.y >= -TOLERANCE;
            let fits = |x: f32, y: f32| x <= STANDARD.0 + TOLERANCE && y <= STANDARD.1 + TOLERANCE;
            let drawn = draws_its_sheet(page, low, high);
            if !drawn && inside && fits(high.x, high.y) {
                continue;
            }
            let (width, height) = (high.x - low.x, high.y - low.y);
            let (d, size) = if drawn {
                let size = paper(width, height);
                (p(((size.0 - width) / 2.0 - low.x).round(), ((size.1 - height) / 2.0 - low.y).round()), size)
            } else {
                let d = p((-low.x).max(0.0).ceil(), (-low.y).max(0.0).ceil());
                (d, paper(high.x + d.x, high.y + d.y))
            };
            if d != p(0.0, 0.0) {
                shift(page, d);
                self.count("page moved onto its sheet");
            }
            let page = &mut self.pages[i];
            if !drawn && fits(high.x + d.x, high.y + d.y) {
                continue;
            }
            page.frame = format!("Sheet {} x {}", size.0, size.1);
            if !out.iter().any(|f| f.name == page.frame) {
                let frame = json!({ "name": page.frame, "visible": false, "paper": "Custom", "landscape": size.0 >= size.1, "custom": [size.0, size.1] });
                out.push(serde_json::from_value(frame).map_err(|e| e.to_string())?);
            }
            self.count("sheet size taken from the drawing");
        }
        Ok(out)
    }
}

/// The places of a page, each once.
fn each_place(page: &mut Page, f: &mut impl FnMut(&mut P)) {
    page.symbols.iter_mut().for_each(|s| f(&mut s.pos));
    page.wires.iter_mut().for_each(|w| [&mut w.a, &mut w.b].into_iter().for_each(&mut *f));
    page.texts.iter_mut().for_each(|t| f(&mut t.pos));
    page.junctions.iter_mut().for_each(|j| f(&mut j.pos));
    page.conn_defs.iter_mut().for_each(|c| f(&mut c.pos));
    page.cable_defs.iter_mut().for_each(|c| [&mut c.a, &mut c.b].into_iter().for_each(&mut *f));
}

fn shift(page: &mut Page, d: P) {
    let moved = |q: P| p(q.x + d.x, q.y + d.y);
    each_place(page, &mut |q| *q = moved(*q));
    if !page.graphics().shapes().is_empty() {
        page.graphics_mut().shapes_mut().iter_mut().for_each(|s| map_shape(s, moved));
    }
    if !page.graphics().images().is_empty() {
        page.graphics_mut().images_mut().iter_mut().for_each(|i| (i.a, i.b) = (moved(i.a), moved(i.b)));
    }
}

fn extent(page: &mut Page) -> Option<(P, P)> {
    let mut points = Vec::new();
    each_place(page, &mut |q| points.push(*q));
    points.extend(page.graphics().shapes().iter().flat_map(|s| if s.pts.is_empty() { vec![s.a, s.b] } else { s.pts.clone() }));
    points.extend(page.graphics().images().iter().flat_map(|i| [i.a, i.b]));
    let first = *points.first()?;
    Some(points.iter().fold((first, first), |(l, h), q| (p(l.x.min(q.x), l.y.min(q.y)), p(h.x.max(q.x), h.y.max(q.y)))))
}

/// Whether lines run along most of all four edges of what is drawn.
fn draws_its_sheet(page: &Page, low: P, high: P) -> bool {
    let (width, height) = (high.x - low.x, high.y - low.y);
    if width < 100.0 || height < 50.0 {
        return false;
    }
    // Along the top, the bottom, the left and the right edge.
    let mut along = [0.0; 4];
    for s in page.graphics().shapes() {
        let points = match s.kind {
            ShapeKind::Rect => vec![s.a, p(s.b.x, s.a.y), s.b, p(s.a.x, s.b.y), s.a],
            _ if s.pts.is_empty() => vec![s.a, s.b],
            _ => s.pts.clone(),
        };
        for pair in points.windows(2) {
            let (a, b) = (pair[0], pair[1]);
            let near = |a: f32, b: f32, edge: f32| (a - edge).abs() < 1.0 && (b - edge).abs() < 1.0;
            for (i, edge) in [low.y, high.y].into_iter().enumerate() {
                if near(a.y, b.y, edge) {
                    along[i] += (a.x - b.x).abs();
                }
            }
            for (i, edge) in [low.x, high.x].into_iter().enumerate() {
                if near(a.x, b.x, edge) {
                    along[2 + i] += (a.y - b.y).abs();
                }
            }
        }
    }
    along[..2].iter().all(|l| *l >= 0.6 * width) && along[2..].iter().all(|l| *l >= 0.6 * height)
}

/// The smallest paper, lying before upright, else the size itself.
fn paper(width: f32, height: f32) -> (f32, f32) {
    let sizes = PAPERS.iter().flat_map(|&(short, long)| [(long as f32, short as f32), (short as f32, long as f32)]);
    sizes.into_iter().find(|s| width <= s.0 + 1.0 && height <= s.1 + 1.0).unwrap_or((width.ceil(), height.ceil()))
}
