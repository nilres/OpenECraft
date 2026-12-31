//! 3D model view pages: an enclosure (or its line-up) with its parts in parallel
//! projections (front, back, sides, top or isometric) side by side at one scale, the
//! first view optionally cut open at a section plane or exploded, with hand dimensions
//! between points of the model and the overall dimensions of a view.

use super::*;
use crate::model::{Page, ViewPlace};
use crate::modelview::{flat, length, picture, thawed, Picture};

/// Room around the drawing for the title and the dimensions (mm on the page).
const LEFT: f32 = 25.0;
const RIGHT: f32 = 25.0;
const TOP: f32 = 14.0;
const BOTTOM: f32 = 22.0;
/// How far a dimension line stands off the points it measures.
const OFFSET: f32 = 6.0;
/// Room between two views, for the overall dimensions of a view and for its caption
/// (mm on the page).
const GAP: f32 = 10.0;
const DIM_ROOM: f32 = 16.0;
const CAPTION: f32 = 8.0;

/// One view as it is drawn: what it shows and its extent in view coordinates (mm, y
/// down), with and without the hand dimensions.
struct View {
    place: ViewPlace,
    picture: Picture,
    solid: R,
    bounds: R,
}

impl View {
    /// The overall dimensions are drawn: asked for, in a view along an axis.
    fn overall(&self) -> bool {
        self.place.overall && self.place.dir != ViewDir::Iso && self.solid.is_valid()
    }

    /// The room on the page beside and below the drawing (mm).
    fn room(&self) -> (f32, f32) {
        if self.overall() {
            (DIM_ROOM, DIM_ROOM + CAPTION)
        } else {
            (0.0, CAPTION)
        }
    }
}

pub(super) fn draw_page(d: &mut dyn Draw, prj: &Project, id: u64, page: &Page, frame: &crate::frame::PlotFrame) {
    let a = frame.area();
    let Some(e) = prj.layout.enclosures.iter().find(|e| e.id == id) else {
        let msg = tr("Enclosure not found - choose another one in the page properties");
        d.text(a.min + p(15.0, 25.0), msg, 4.0, Anchor::Left, VAnchor::Middle, Ink::Error);
        return;
    };
    let model = &page.model;
    let places = model.places();
    // A page with frozen views alone needs nothing of the layout.
    let scene = if places.iter().all(|v| v.frozen.is_some()) { Vec::new() } else { crate::export3d::lineup_sources(prj, e, model.lineup) };
    let mut damaged = false;
    let views: Vec<View> = places
        .into_iter()
        .enumerate()
        .map(|(i, place)| {
            let picture = match &place.frozen {
                Some(kept) => thawed(kept).unwrap_or_else(|| {
                    damaged = true;
                    Picture::default()
                }),
                None => picture(prj, &scene, model, i, &place),
            };
            let solid = picture.bounds();
            let mut bounds = solid;
            if i == 0 {
                for q in model.dimensions.iter().flat_map(|m| [m.a, m.b]) {
                    bounds.extend(flat(place.dir, q));
                }
            }
            View { place, picture, solid, bounds }
        })
        .collect();
    if damaged {
        d.text(a.min + p(15.0, 18.0), tr("The picture of a frozen view cannot be read: release the view or freeze it again"), 4.0, Anchor::Left, VAnchor::Middle, Ink::Error);
    }
    if views.iter().all(|v| !v.bounds.is_valid()) {
        d.text(a.min + p(15.0, 25.0), tr("Nothing to show in this model view"), 4.0, Anchor::Left, VAnchor::Middle, Ink::Text);
        return;
    }
    let space = R::from_points(p(a.min.x + LEFT, a.min.y + TOP), p(a.max.x - RIGHT, a.max.y - BOTTOM));
    let shown: Vec<usize> = (0..views.len()).filter(|&i| views[i].bounds.is_valid()).collect();
    let auto: Vec<usize> = shown.iter().copied().filter(|&i| views[i].place.at.is_none()).collect();
    let (needed, rows) = arrange(&views, if auto.is_empty() { &shown } else { &auto }, &space);
    let n = if page.scale > 1.0 { page.scale } else { drawing_scale((needed, 1.0), (1.0, 1.0)) };
    let k = 1.0 / n;
    // Where the top left corner of each drawing goes on the page.
    let mut corner: Vec<Option<P>> = views.iter().map(|_| None).collect();
    let row_h = |row: &[usize]| row.iter().map(|&i| views[i].bounds.height() * k).fold(0.0, f32::max);
    let row_room = |row: &[usize]| row.iter().map(|&i| views[i].room().1).fold(0.0, f32::max);
    if !auto.is_empty() {
        let total = rows.iter().map(|r| row_h(r) + row_room(r)).sum::<f32>() + GAP * (rows.len() - 1) as f32;
        let mut y = space.min.y + ((space.height() - total) / 2.0).max(0.0);
        for row in &rows {
            let width = row.iter().map(|&i| views[i].bounds.width() * k + views[i].room().0).sum::<f32>() + GAP * (row.len() - 1) as f32;
            let mut x = space.min.x + ((space.width() - width) / 2.0).max(0.0);
            let h = row_h(row);
            for &i in row {
                let b = &views[i].bounds;
                corner[i] = Some(p(x, y + (h - b.height() * k) / 2.0));
                x += b.width() * k + views[i].room().0 + GAP;
            }
            y += h + row_room(row) + GAP;
        }
    }
    for &i in shown.iter().filter(|&&i| views[i].place.at.is_some()) {
        let (b, at) = (&views[i].bounds, views[i].place.at.unwrap_or_default());
        corner[i] = Some(p(a.min.x + at[0] - b.width() * k / 2.0, a.min.y + at[1] - b.height() * k / 2.0));
    }
    for (i, v) in views.iter().enumerate() {
        if let Some(c) = corner[i] {
            draw_view(d, v, if i == 0 { Some(model) } else { None }, c, k);
        }
    }
    let names: Vec<&str> = match prj.layout.enclosures.iter().position(|x| x.id == e.id).filter(|_| model.lineup) {
        Some(ei) => crate::panel::lineup_of(&prj.layout, ei).into_iter().map(|i| prj.layout.enclosures[i].name.as_str()).collect(),
        None => vec![e.name.as_str()],
    };
    let title = format!("{} (1:{})", names.join(", "), n);
    d.text(p(a.min.x + 8.0, a.max.y - 7.0), &title, 3.0, Anchor::Left, VAnchor::Middle, Ink::Text);
}

/// The scale the views need (real mm per mm on the page, not yet rounded) and their rows:
/// the number of rows that gives the largest drawing.
fn arrange(views: &[View], which: &[usize], space: &R) -> (f32, Vec<Vec<usize>>) {
    let mut best: Option<(f32, Vec<Vec<usize>>)> = None;
    for r in 1..=which.len().max(1) {
        let rows: Vec<Vec<usize>> = which.chunks(which.len().div_ceil(r).max(1)).map(<[usize]>::to_vec).collect();
        let mut needed = 0.0f32;
        for row in &rows {
            let real: f32 = row.iter().map(|&i| views[i].bounds.width()).sum();
            let room = row.iter().map(|&i| views[i].room().0).sum::<f32>() + GAP * (row.len() - 1) as f32;
            needed = needed.max(real / (space.width() - room).max(1.0));
        }
        let real: f32 = rows.iter().map(|row| row.iter().map(|&i| views[i].bounds.height()).fold(0.0, f32::max)).sum();
        let room = rows.iter().map(|row| row.iter().map(|&i| views[i].room().1).fold(0.0, f32::max)).sum::<f32>() + GAP * (rows.len() - 1) as f32;
        needed = needed.max(real / (space.height() - room).max(1.0));
        if best.as_ref().is_none_or(|b| needed < b.0) {
            best = Some((needed, rows));
        }
    }
    best.unwrap_or((1.0, Vec::new()))
}

/// One view with its top left corner at `corner`: the faces, the section lines and the
/// hand dimensions of the first view (`first`), the overall dimensions and the caption.
fn draw_view(d: &mut dyn Draw, v: &View, first: Option<&ModelView>, corner: P, k: f32) {
    let dir = v.place.dir;
    let page = |q: P| p(corner.x + (q.x - v.bounds.min.x) * k, corner.y + (q.y - v.bounds.min.y) * k);
    let place = |q: [f32; 3]| page(flat(dir, q));
    for (t, color) in &v.picture.faces {
        d.poly(&t.map(page), true, 0.05, Ink::Color(*color), true);
    }
    for c in &v.picture.cuts {
        d.line(page(c[0]), page(c[1]), 0.35, Ink::Line, false);
    }
    let mut caption = tr(dir.title()).to_string();
    if let Some(m) = first {
        for dim in &m.dimensions {
            draw_dimension(d, place(dim.a), place(dim.b), length(dim));
        }
        if let Some(s) = &m.section {
            caption = format!("{caption}, {}", tr_fmt!("section at {} = {} mm", s.axis.key(), s.at.round()));
        }
        if m.explode != 0.0 {
            caption = format!("{caption}, {}", tr("exploded"));
        }
    }
    if v.place.frozen.is_some() {
        caption = format!("{caption}, {}", tr("frozen"));
    }
    let s = v.solid;
    let bottom = page(p(s.min.x, v.bounds.max.y)).y;
    let mut below = bottom;
    if v.overall() {
        // The width below the view, the height (the depth in a top view) right of it.
        let (lo, hi) = (page(s.min), page(s.max));
        let base = bottom.max(hi.y);
        draw_dimension(d, p(hi.x, base), p(lo.x, base), s.width());
        draw_dimension(d, p(hi.x, lo.y), p(hi.x, hi.y), s.height());
        below = base + DIM_ROOM;
    }
    let mid = (page(v.bounds.min).x + page(v.bounds.max).x) / 2.0;
    d.text(p(mid, below + CAPTION / 2.0), &caption, 3.0, Anchor::Center, VAnchor::Middle, Ink::Text);
}

/// A dimension line standing off the measured points with extension lines, ticks and the
/// length beside it.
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
    let text = format!("{len:.0}");
    // Beside a line that runs up or down, above one that runs across.
    if nx.abs() > ny.abs() {
        let h = if nx > 0.0 { Anchor::Left } else { Anchor::Right };
        d.text(p(m.x + nx, m.y), &text, 2.5, h, VAnchor::Middle, Ink::Text);
    } else {
        d.text(p(m.x + nx, m.y + ny), &text, 2.5, Anchor::Center, if ny > 0.0 { VAnchor::Top } else { VAnchor::Bottom }, Ink::Text);
    }
}

#[cfg(test)]
mod tests;
