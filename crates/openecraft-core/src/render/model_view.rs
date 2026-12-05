//! 3D model view pages: an enclosure with its parts in a parallel projection (front,
//! side, top or isometric), optionally cut open at a section plane or exploded, with
//! hand dimensions between points of the model.

use super::*;
use crate::modelview::{length, project, shown};

/// Room around the drawing for the title and the dimensions (mm on the page).
const LEFT: f32 = 25.0;
const RIGHT: f32 = 25.0;
const TOP: f32 = 14.0;
const BOTTOM: f32 = 22.0;
/// How far a dimension line stands off the points it measures.
const OFFSET: f32 = 6.0;

pub(super) fn draw_page(d: &mut dyn Draw, prj: &Project, id: u64, view: &ModelView, frame: &crate::frame::PlotFrame) {
    let a = frame.area();
    let Some(e) = prj.layout.enclosures.iter().find(|e| e.id == id) else {
        let msg = tr("Enclosure not found - choose another one in the page properties");
        d.text(a.min + p(15.0, 25.0), msg, 4.0, Anchor::Left, VAnchor::Middle, Ink::Error);
        return;
    };
    let solids = crate::export3d::enclosure_solids(prj, e);
    let parts = shown(&solids, view);
    let at = |q: [f32; 3]| project(view.dir, q);
    let flat = |q: [f32; 3]| {
        let v = at(q);
        p(v[0], -v[1])
    };
    let mut pts: Vec<P> = parts.iter().flat_map(|s| s.triangles.iter().flatten()).map(|q| flat(*q)).collect();
    pts.extend(view.dimensions.iter().flat_map(|m| [m.a, m.b]).map(flat));
    if pts.is_empty() {
        d.text(a.min + p(15.0, 25.0), tr("Nothing to show in this model view"), 4.0, Anchor::Left, VAnchor::Middle, Ink::Text);
        return;
    }
    let bounds = pts.iter().fold(R::from_points(pts[0], pts[0]), |mut b, q| {
        b.extend(*q);
        b
    });
    let space = (a.max.x - a.min.x - LEFT - RIGHT, a.max.y - a.min.y - TOP - BOTTOM);
    let n = drawing_scale(((bounds.max.x - bounds.min.x).max(1.0), (bounds.max.y - bounds.min.y).max(1.0)), space);
    let k = 1.0 / n;
    let centre = p(a.min.x + LEFT + space.0 / 2.0, a.min.y + TOP + space.1 / 2.0);
    let mid = bounds.center();
    let page = |q: [f32; 3]| {
        let v = flat(q);
        p(centre.x + (v.x - mid.x) * k, centre.y + (v.y - mid.y) * k)
    };
    // Painter's algorithm, furthest first; a face is lit the more it faces the viewer.
    let mut faces: Vec<(f32, [P; 3], [u8; 3])> = Vec::new();
    for s in &parts {
        for t in &s.triangles {
            let v = t.map(at);
            let u = [v[1][0] - v[0][0], v[1][1] - v[0][1], v[1][2] - v[0][2]];
            let w = [v[2][0] - v[0][0], v[2][1] - v[0][1], v[2][2] - v[0][2]];
            let nz = (u[0] * w[1] - u[1] * w[0]).abs();
            let len = ((u[1] * w[2] - u[2] * w[1]).powi(2) + (u[2] * w[0] - u[0] * w[2]).powi(2) + nz * nz).sqrt();
            let light = if len > 0.0 { 0.55 + 0.45 * nz / len } else { 1.0 };
            faces.push(((v[0][2] + v[1][2] + v[2][2]) / 3.0, t.map(page), s.color.map(|c| (c as f32 * light) as u8)));
        }
    }
    faces.sort_by(|x, y| x.0.total_cmp(&y.0));
    for (_, pts, color) in &faces {
        d.poly(pts, true, 0.05, Ink::Color(*color), true);
    }
    for c in parts.iter().flat_map(|s| &s.cuts) {
        d.line(page(c[0]), page(c[1]), 0.35, Ink::Line, false);
    }
    for m in &view.dimensions {
        draw_dimension(d, page(m.a), page(m.b), length(m));
    }
    let mut title = format!("{} - {} (1:{})", e.name, tr(view.dir.title()), n);
    if let Some(s) = &view.section {
        title = format!("{title}, {}", tr_fmt!("section at {} = {} mm", s.axis.key(), s.at.round()));
    }
    if view.explode != 0.0 {
        title = format!("{title}, {}", tr("exploded"));
    }
    d.text(p(a.min.x + 8.0, a.max.y - 7.0), &title, 3.0, Anchor::Left, VAnchor::Middle, Ink::Text);
}

/// A dimension line standing off the measured points with extension lines, ticks and the
/// length above it.
fn draw_dimension(d: &mut dyn Draw, a: P, b: P, len: f32) {
    let (dx, dy) = (b.x - a.x, b.y - a.y);
    let l = dx.hypot(dy);
    let (nx, ny) = if l > 0.01 { (dy / l, -dx / l) } else { (0.0, -1.0) };
    let (a2, b2) = (p(a.x + nx * OFFSET, a.y + ny * OFFSET), p(b.x + nx * OFFSET, b.y + ny * OFFSET));
    for (from, to) in [(a, a2), (b, b2)] {
        d.line(from, p(to.x + nx * 1.5, to.y + ny * 1.5), 0.13, Ink::Frame, false);
        d.line(p(to.x - nx - ny, to.y - ny + nx), p(to.x + nx + ny, to.y + ny - nx), 0.25, Ink::Frame, false);
    }
    d.line(a2, b2, 0.18, Ink::Frame, false);
    let m = p((a2.x + b2.x) / 2.0, (a2.y + b2.y) / 2.0);
    d.text(p(m.x + nx, m.y + ny), &format!("{len:.0}"), 2.5, Anchor::Center, VAnchor::Bottom, Ink::Text);
}

#[cfg(test)]
mod tests;
