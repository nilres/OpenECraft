//! The graphical form of the copper bars report: per bar its flat pattern (outline,
//! bend lines, holes and slots dimensioned from the start of the bar and from its lower
//! edge), its bent shape, profile, count and developed length, and its bends with
//! angle, direction and radius in the order they are made; and the bars placed in an
//! enclosure on its mounting layout.

use crate::manufacturing::bars::CopperBarExt;
use super::{Draw, Ink, VAnchor};
use crate::frame::PlotFrame;
use crate::geom::{p, P, R};
use crate::manufacturing::bars::{from_geometry_text, CopperBar, Flat, FlatBend};
use crate::manufacturing::num;
use crate::model::Project;
use crate::panel::{self, Enclosure, Face};
use crate::parts::vec3::{add, scale, V3};
use crate::report_blocks::{PageTable, BAR_DRAWINGS_PER_PAGE};
use crate::symbols::Anchor;
use crate::text::TextStyle;
use openecraft_i18n::{tr, tr_fmt};
use std::collections::BTreeSet;

/// Text size of the dimensions and labels (mm).
const TEXT: f32 = 2.2;

/// Column of the rows with the bar and its rules and the holes it takes over ([`crate::manufacturing::bars::geometry_text`]).
const GEOMETRY: usize = 9;

/// Draws the bars of the rows of a report page from the rows alone, so that a page
/// output to another project shows the bars of the project it comes from.
pub fn draw(d: &mut dyn Draw, t: &PageTable, frame: &PlotFrame) {
    let area = frame.area();
    let (x0, x1) = (area.min.x + 7.0, area.max.x - 7.0);
    d.text(p(x0, area.min.y + 9.0), &t.title, 6.0, Anchor::Left, VAnchor::Middle, Ink::Text);
    let top = area.min.y + 16.0;
    let band = (area.max.y - top) / t.rows.len().max(BAR_DRAWINGS_PER_PAGE) as f32;
    for (i, row) in t.rows.iter().enumerate() {
        let Some((b, rules, inherited)) = row.get(GEOMETRY).and_then(|g| from_geometry_text(g)) else { continue };
        let y = top + i as f32 * band;
        draw_bar(d, &b, &b.flat_with(&rules, &inherited), R { min: p(x0, y), max: p(x1, y + band - 4.0) });
    }
}

/// A bend with its angle, direction (flat-wise up out of the drawing of the flat bar or
/// down into it, edgewise towards its upper or lower edge), radius and place.
pub fn bend_text(fb: &FlatBend) -> String {
    let (n, a, r, at) = (fb.index + 1, num(fb.angle.abs()), num(fb.radius), num(fb.at));
    match (fb.edgewise, fb.angle >= 0.0) {
        (false, true) => tr_fmt!("B{}: {}° up, R {} mm, at {} mm", n, a, r, at),
        (false, false) => tr_fmt!("B{}: {}° down, R {} mm, at {} mm", n, a, r, at),
        (true, true) => tr_fmt!("B{}: {}° edgewise to the upper edge, R {} mm, at {} mm", n, a, r, at),
        (true, false) => tr_fmt!("B{}: {}° edgewise to the lower edge, R {} mm, at {} mm", n, a, r, at),
    }
}

/// Distinct values, ascending.
fn distinct(mut v: Vec<f32>) -> Vec<f32> {
    v.sort_by(f32::total_cmp);
    v.dedup_by(|a, b| (*a - *b).abs() < 0.05);
    v
}

fn draw_bar(d: &mut dyn Draw, b: &CopperBar, f: &Flat, r: R) {
    let header = tr_fmt!("{} ({}): Cu {} x {} mm, {} pieces, developed length {} mm", b.name, b.enclosure, num(b.width), num(b.thickness), b.count.max(1), num(f.length));
    d.text(p(r.min.x, r.min.y + 2.0), &header, 3.5, Anchor::Left, VAnchor::Middle, Ink::Text);
    // The flat bar on the left, room for the dimensions across it at its start.
    let left = r.min.x + 14.0;
    let flat_w = r.width() * 0.62 - 14.0;
    let k = (flat_w / f.length.max(1.0)).min(r.height() * 0.3 / b.width.max(1.0));
    let upper = r.min.y + 14.0;
    let at = |x: f32, across: f32| p(left + x * k, upper + (b.width / 2.0 - across) * k);
    let (lower, end) = (upper + b.width * k, left + f.length * k);
    d.rect(p(left, upper), p(end, lower), 0.35, Ink::Line, false);
    d.line(p(left - 2.0, at(0.0, 0.0).y), p(end + 2.0, at(0.0, 0.0).y), 0.13, Ink::Frame, true);
    for fb in &f.bends {
        let x = left + fb.at * k;
        d.line(p(x, upper - 2.0), p(x, lower + 2.0), 0.25, Ink::Line, true);
        d.text(p(x, upper - 2.5), &format!("B{}", fb.index + 1), TEXT, Anchor::Center, VAnchor::Bottom, Ink::Text);
    }
    for h in &f.holes {
        let c = at(h.at, h.across);
        let rr = (h.diameter / 2.0 * k).max(0.3);
        let half = (h.slot - h.diameter).max(0.0) / 2.0 * k;
        if half > 0.0 {
            // A slot: two half circles joined.
            let arc = |cx: f32, from: f32| (0..=8).map(move |i| {
                let a = (from + 22.5 * i as f32).to_radians();
                p(cx + rr * a.cos(), c.y - rr * a.sin())
            });
            let pts: Vec<P> = arc(c.x + half, -90.0).chain(arc(c.x - half, 90.0)).collect();
            d.poly(&pts, true, 0.25, Ink::Line, false);
        } else {
            d.circle(c, rr, 0.25, Ink::Line, false);
        }
        let arm = rr + 0.8;
        d.line(p(c.x - half - arm, c.y), p(c.x + half + arm, c.y), 0.13, Ink::Frame, false);
        d.line(p(c.x, c.y - arm), p(c.x, c.y + arm), 0.13, Ink::Frame, false);
        let size = if half > 0.0 { format!("{} x {}", num(h.diameter), num(h.slot)) } else { format!("Ø{}", num(h.diameter)) };
        // A hole taken over from another bar has the name of that bar.
        let size = if h.from.is_empty() { size } else { format!("{size} ({})", h.from) };
        d.text(p(c.x + half + rr * 0.7 + 0.3, c.y - rr * 0.7 - 0.3), &size, 1.6, Anchor::Left, VAnchor::Bottom, Ink::Text);
    }
    // Ordinate dimensions from the start of the bar below it (holes, slots and bends),
    // and from its lower edge left of it (the holes across it).
    let xs = distinct([0.0, f.length].into_iter().chain(f.holes.iter().map(|h| h.at)).chain(f.bends.iter().map(|fb| fb.at)).collect());
    let step = 2.6f32.min((end - left + 20.0) / xs.len() as f32).max(1.2);
    let mut last = f32::MIN;
    for v in xs {
        let px = left + v * k;
        let lx = px.max(last + step);
        last = lx;
        d.line(p(px, lower + 2.5), p(px, lower + 4.5), 0.13, Ink::Frame, false);
        d.line(p(px, lower + 4.5), p(lx, lower + 6.5), 0.13, Ink::Frame, false);
        let style = TextStyle { angle: 90.0, ..TextStyle::plain(TEXT.min(0.85 * step), Anchor::Right, VAnchor::Middle) };
        d.styled_text(p(lx, lower + 7.0), &num(v), &style, Ink::Text);
    }
    let ys = distinct([0.0, b.width].into_iter().chain(f.holes.iter().map(|h| b.width / 2.0 + h.across)).collect());
    let mut last = f32::MAX;
    for v in ys {
        let py = lower - v * k;
        let ly = py.min(last - 2.6);
        last = ly;
        d.line(p(left - 0.8, py), p(left - 3.0, py), 0.13, Ink::Frame, false);
        d.line(p(left - 3.0, py), p(left - 5.0, ly), 0.13, Ink::Frame, false);
        d.text(p(left - 5.5, ly), &num(v), TEXT, Anchor::Right, VAnchor::Middle, Ink::Text);
    }
    // The bent shape, its bends and the problems right of it.
    let side = r.min.x + r.width() * 0.66;
    shape(d, b, R { min: p(side, r.min.y + 6.0), max: p(r.max.x, r.min.y + r.height() * 0.55) });
    let mut y = r.min.y + r.height() * 0.55 + 4.0;
    let mut line = |d: &mut dyn Draw, text: &str, ink: Ink| {
        d.text(p(side, y), text, TEXT, Anchor::Left, VAnchor::Middle, ink);
        y += TEXT * 1.5;
    };
    for fb in &f.bends {
        line(d, &bend_text(fb), Ink::Text);
    }
    if f.sequence.len() > 1 {
        let order: Vec<String> = f.sequence.iter().map(|&i| format!("B{}", f.bends[i].index + 1)).collect();
        line(d, &tr_fmt!("Bending order: {}", order.join(", ")), Ink::Text);
    }
    if f.holes.iter().any(|h| !h.from.is_empty()) {
        line(d, tr("Holes with the name of a copper bar are taken over from it"), Ink::Text);
    }
    for problem in &f.problems {
        line(d, problem, Ink::Error);
    }
}

/// The bent bar's middle line in an oblique view (along the start of the bar to the
/// right, up out of its flat drawing upwards, across it to the back), fitted into `r`,
/// with the outer length of each segment; a dot marks its start.
fn shape(d: &mut dyn Draw, b: &CopperBar, r: R) {
    let (mut at, mut along, mut across, mut up): (V3, V3, V3, V3) = ([0.0; 3], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]);
    let mut pts = vec![at];
    for (i, len) in b.segments.iter().enumerate() {
        at = add(at, scale(along, *len));
        pts.push(at);
        if let Some(bend) = b.bends.get(i) {
            let (s, c) = bend.angle.to_radians().sin_cos();
            let other = if bend.edgewise { &mut across } else { &mut up };
            let turned = add(scale(along, c), scale(*other, s));
            *other = add(scale(*other, c), scale(along, -s));
            along = turned;
        }
    }
    let view: Vec<(f32, f32)> = pts.iter().map(|q| (q[0] + 0.45 * q[1], q[2] + 0.3 * q[1])).collect();
    let (lo, hi) = view.iter().fold(((f32::MAX, f32::MAX), (f32::MIN, f32::MIN)), |(l, h), q| ((l.0.min(q.0), l.1.min(q.1)), (h.0.max(q.0), h.1.max(q.1))));
    let k = (r.width() / (hi.0 - lo.0).max(1.0)).min(r.height() / (hi.1 - lo.1).max(1.0));
    let page: Vec<P> = view.iter().map(|q| p(r.min.x + (q.0 - lo.0) * k, r.max.y - (q.1 - lo.1) * k)).collect();
    d.poly(&page, false, 0.7, Ink::Line, false);
    d.circle(page[0], 0.8, 0.25, Ink::Line, true);
    // The outer length of each segment at its middle.
    for (w, len) in page.windows(2).zip(&b.segments) {
        let mid = p((w[0].x + w[1].x) / 2.0, (w[0].y + w[1].y) / 2.0 - 1.0);
        d.text(mid, &num(*len), TEXT, Anchor::Center, VAnchor::Bottom, Ink::Text);
    }
}

/// Draws the copper bars placed on a face of an enclosure as seen from the front of the
/// face: filled, with their edges and the lines where the bends start and end. `tf`
/// turns face coordinates into page coordinates.
pub fn draw_placed(d: &mut dyn Draw, prj: &Project, e: &Enclosure, face: Face, tf: &dyn Fn(f32, f32) -> P, selected: &BTreeSet<u64>, problems: &BTreeSet<u64>) {
    let m = &prj.layout.manufacturing;
    let to = |q: V3| {
        let f = panel::point_on_face(e, face, q);
        tf(f[0], f[1])
    };
    for b in m.bars.iter().filter(|b| b.enclosure == e.name && b.place.as_ref().is_some_and(|pl| pl.face == face)) {
        let ink = if selected.contains(&b.id) {
            Ink::Selected
        } else if problems.contains(&b.id) {
            Ink::Error
        } else {
            Ink::Line
        };
        for pieces in panel::copper::placed(e, b, &m.bar_rules) {
            let ends: Vec<[P; 4]> = pieces.iter().flat_map(|piece| [piece[0], piece[piece.len() - 1]]).map(|s| s.corners(b.width, b.thickness).map(to)).collect();
            let all: Vec<[P; 4]> = pieces.iter().flatten().map(|s| s.corners(b.width, b.thickness).map(to)).collect();
            for piece in &pieces {
                for w in piece.windows(2) {
                    let (a, c) = (w[0].corners(b.width, b.thickness).map(to), w[1].corners(b.width, b.thickness).map(to));
                    for i in 0..4 {
                        let j = (i + 1) % 4;
                        d.poly(&[a[i], a[j], c[j], c[i]], true, 0.0, Ink::Fill, true);
                    }
                    d.poly(&a, true, 0.0, Ink::Fill, true);
                }
            }
            for i in 0..4 {
                d.poly(&all.iter().map(|c| c[i]).collect::<Vec<_>>(), false, 0.2, ink, false);
            }
            for c in &ends {
                d.poly(c, true, 0.15, ink, false);
            }
        }
    }
}

#[cfg(test)]
mod tests;
