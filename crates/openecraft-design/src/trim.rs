//! Trim tools for the graphics of a page (roadmap F02.8): cut off a section, change the length of an end, round or bevel a
//! corner. They work on lines, arcs, sectors, circles, ellipses, rectangles, polylines and polygons; splines neither cut
//! nor are cut.

use crate::geom::{dist_to_segment, p, P, R};
use crate::graphics::{self, segments::direction, turn_about};
use crate::model::page_groups::Group;
use crate::model::{LineEnd, Page, Project, Shape, ShapeKind};
use openecraft_i18n::{tr, tr_fmt};

/// Points nearer than this (mm) are one.
const NEAR: f32 = 0.01;

/// A straight way or an arc of an outline.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Piece {
    Line(P, P),
    /// From `from` round `c` by `sweep` degrees, counter-clockwise.
    Arc { c: P, from: P, sweep: f32 },
}

impl Piece {
    /// The point at the share `t` of its length.
    fn at(self, t: f32) -> P {
        match self {
            Piece::Line(a, b) => a + (b - a) * t,
            Piece::Arc { c, from, sweep } => turn_about(c, from, sweep * t),
        }
    }

    fn length(self) -> f32 {
        match self {
            Piece::Line(a, b) => a.dist(b),
            Piece::Arc { c, from, sweep } => c.dist(from) * sweep.abs().to_radians(),
        }
    }

    fn reversed(self) -> Piece {
        match self {
            Piece::Line(a, b) => Piece::Line(b, a),
            Piece::Arc { c, sweep, .. } => Piece::Arc { c, from: self.at(1.0), sweep: -sweep },
        }
    }

    /// The part between the shares `a` and `b`.
    fn part(self, a: f32, b: f32) -> Piece {
        match self {
            Piece::Line(..) => Piece::Line(self.at(a), self.at(b)),
            Piece::Arc { c, sweep, .. } => Piece::Arc { c, from: self.at(a), sweep: sweep * (b - a) },
        }
    }

    /// The share of its length at which it is nearest to `q`, and how far away that is.
    fn nearest(self, q: P) -> (f32, f32) {
        let t = match self {
            Piece::Line(a, b) => {
                let d = b - a;
                let l = d.x * d.x + d.y * d.y;
                if l > 0.0 { (((q.x - a.x) * d.x + (q.y - a.y) * d.y) / l).clamp(0.0, 1.0) } else { 0.0 }
            }
            Piece::Arc { c, from, sweep } => {
                let turned = direction(c, q) - direction(c, from);
                let turned = if sweep >= 0.0 { turned } else { -turned }.rem_euclid(360.0);
                match turned / sweep.abs() {
                    t if t <= 1.0 => t,
                    _ if q.dist(self.at(1.0)) < q.dist(from) => 1.0,
                    _ => 0.0,
                }
            }
        };
        (t, self.at(t).dist(q))
    }

    fn holds(self, q: P) -> bool {
        self.nearest(q).1 < NEAR
    }

    fn bounds(self) -> R {
        match self {
            Piece::Line(a, b) => R::from_points(a, b),
            Piece::Arc { c, from, .. } => R::from_points(c, c).expand(c.dist(from)),
        }
    }

    /// Its points for drawing.
    fn points(self) -> Vec<P> {
        let n = match self {
            Piece::Line(..) => 1,
            Piece::Arc { sweep, .. } => ((sweep.abs() / 5.0).ceil() as usize).max(2),
        };
        (0..=n).map(|i| self.at(i as f32 / n as f32)).collect()
    }
}

/// The outline of a shape in pieces, one after the other.
struct Path {
    pieces: Vec<Piece>,
    closed: bool,
    /// The pieces meet at corners, which bound a section; those of a circle and an ellipse do not.
    corners: bool,
}

/// The outline of `s`; none for a spline and for a kind of a later version.
fn path(s: &Shape) -> Option<Path> {
    if graphics::is_spline(s) {
        return None;
    }
    let arc = Piece::Arc { c: s.a, from: s.b, sweep: s.sweep };
    let made = match s.kind {
        ShapeKind::Other(_) => return None,
        ShapeKind::Circle => Path { pieces: vec![Piece::Arc { sweep: 360.0, c: s.a, from: s.b }], closed: true, corners: false },
        ShapeKind::Arc if s.pie => Path { pieces: vec![Piece::Line(s.a, s.b), arc, Piece::Line(arc.at(1.0), s.a)], closed: true, corners: true },
        ShapeKind::Arc => Path { pieces: vec![arc], closed: false, corners: true },
        ShapeKind::Polyline | ShapeKind::Polygon => {
            let bent = graphics::has_arcs(s);
            let n = s.pts.len();
            let closed = s.kind == ShapeKind::Polygon;
            let piece = |i: usize| {
                let (a, b) = (s.pts[i], s.pts[(i + 1) % n]);
                let sweep = if bent { s.arcs.get(i).copied().unwrap_or_default() } else { 0.0 };
                graphics::arc_centre(a, b, sweep).map_or(Piece::Line(a, b), |c| Piece::Arc { c, from: a, sweep })
            };
            Path { pieces: (0..if closed { n } else { n.saturating_sub(1) }).map(piece).collect(), closed, corners: true }
        }
        ShapeKind::Line | ShapeKind::Rect | ShapeKind::Ellipse => {
            let (pts, closed) = graphics::outline(s);
            let n = if closed { pts.len() } else { pts.len() - 1 };
            Path { pieces: (0..n).map(|i| Piece::Line(pts[i], pts[(i + 1) % pts.len()])).collect(), closed, corners: s.kind != ShapeKind::Ellipse }
        }
    };
    (!made.pieces.is_empty()).then_some(made)
}

/// An area the shape lies in, found without its outline.
fn rough_bounds(s: &Shape) -> R {
    let mut r = match s.kind {
        ShapeKind::Circle | ShapeKind::Arc => return R::from_points(s.a, s.a).expand(s.a.dist(s.b)),
        ShapeKind::Rect | ShapeKind::Ellipse if s.angle != 0.0 => {
            let c = (s.a + s.b) * 0.5;
            return R::from_points(c, c).expand(s.a.dist(s.b) / 2.0);
        }
        ShapeKind::Line | ShapeKind::Rect | ShapeKind::Ellipse => return R::from_points(s.a, s.b),
        _ => R::nothing(),
    };
    s.pts.iter().for_each(|q| r.extend(*q));
    // An arc leaves the area of its ends by its diameter at most.
    let bulge = s.arcs.iter().enumerate().filter(|(_, a)| **a != 0.0).filter_map(|(i, a)| {
        let (from, to) = (*s.pts.get(i)?, *s.pts.get((i + 1) % s.pts.len())?);
        Some(graphics::arc_centre(from, to, *a)?.dist(from) * 2.0)
    });
    let most = bulge.fold(0.0, f32::max);
    if r.is_valid() { r.expand(most) } else { r }
}

/// The points in which two pieces cross or touch. Of two on one line or circle: the ends of `b` on `a`.
fn crossings(a: Piece, b: Piece) -> Vec<P> {
    let q = |x: f64, y: f64| p(x as f32, y as f32);
    let xy = |q: P| (f64::from(q.x), f64::from(q.y));
    let on_line = |from: P, to: P, c: P, r: f32| {
        // The foot of the centre on the line, and half the chord.
        let ((x, y), (tx, ty), (cx, cy)) = (xy(from), xy(to), xy(c));
        let (dx, dy) = (tx - x, ty - y);
        let len = dx.hypot(dy);
        if len < 1e-9 {
            return Vec::new();
        }
        let (dx, dy) = (dx / len, dy / len);
        let foot = (cx - x) * dx + (cy - y) * dy;
        let (fx, fy) = (x + dx * foot, y + dy * foot);
        let (away, r) = ((fx - cx).hypot(fy - cy), f64::from(r));
        if away > r + f64::from(NEAR) / 2.0 {
            return Vec::new();
        }
        let half = (r * r - away * away).max(0.0).sqrt();
        vec![q(fx - dx * half, fy - dy * half), q(fx + dx * half, fy + dy * half)]
    };
    let mut found = match (a, b) {
        (Piece::Line(a0, a1), Piece::Line(b0, b1)) => {
            let ((ax, ay), (ex, ey), (bx, by), (fx, fy)) = (xy(a0), xy(a1), xy(b0), xy(b1));
            let (ux, uy, vx, vy) = (ex - ax, ey - ay, fx - bx, fy - by);
            let det = ux * vy - uy * vx;
            if det.abs() <= 1e-6 * ux.hypot(uy) * vx.hypot(vy) {
                Vec::new()
            } else {
                let t = ((bx - ax) * vy - (by - ay) * vx) / det;
                vec![q(ax + ux * t, ay + uy * t)]
            }
        }
        (Piece::Line(from, to), Piece::Arc { c, from: on, .. }) | (Piece::Arc { c, from: on, .. }, Piece::Line(from, to)) => on_line(from, to, c, c.dist(on)),
        (Piece::Arc { c, from, .. }, Piece::Arc { c: d, from: on, .. }) => {
            let ((x, y), (dx, dy)) = (xy(c), xy(d));
            let (r, s) = (f64::from(c.dist(from)), f64::from(d.dist(on)));
            let (ux, uy) = (dx - x, dy - y);
            let l = ux.hypot(uy);
            let near = f64::from(NEAR) / 2.0;
            if l < 1e-6 || l > r + s + near || l < (r - s).abs() - near {
                Vec::new()
            } else {
                let along = (l * l + r * r - s * s) / (2.0 * l);
                let half = (r * r - along * along).max(0.0).sqrt();
                let (ux, uy) = (ux / l, uy / l);
                vec![q(x + ux * along - uy * half, y + uy * along + ux * half), q(x + ux * along + uy * half, y + uy * along - ux * half)]
            }
        }
    };
    found.retain(|q| b.holds(*q));
    found.extend([b.at(0.0), b.at(1.0)]);
    found.retain(|q| a.holds(*q));
    found
}

impl Path {
    /// The place on the path nearest to `q`: the number of the piece and the share of its length in one value.
    fn nearest(&self, q: P) -> (f32, f32) {
        let mut best = (0.0, f32::INFINITY);
        for (i, piece) in self.pieces.iter().enumerate() {
            let (t, d) = piece.nearest(q);
            if d < best.1 {
                best = (i as f32 + t, d);
            }
        }
        best
    }

    /// The places that bound a section, in order: its ends and corners and where it crosses `others` or itself.
    fn nodes(&self, others: &[Path]) -> Vec<f32> {
        let n = self.pieces.len();
        let mut v: Vec<f32> = Vec::new();
        if self.corners {
            v.extend((0..n + usize::from(!self.closed)).map(|i| i as f32));
        }
        for (i, piece) in self.pieces.iter().enumerate() {
            let own = self.pieces.iter().enumerate().filter(|(j, _)| self.corners && *j != i).map(|(_, o)| o);
            for q in own.chain(others.iter().flat_map(|o| &o.pieces)).flat_map(|o| crossings(*piece, *o)) {
                let (t, _) = piece.nearest(q);
                let len = piece.length();
                let u = i as f32 + if t * len < NEAR { 0.0 } else if (1.0 - t) * len < NEAR { 1.0 } else { t };
                v.push(if self.closed && u >= n as f32 { 0.0 } else { u });
            }
        }
        v.sort_by(f32::total_cmp);
        v.dedup_by(|b, a| (*b - *a) * self.pieces[(a.floor() as usize).min(n - 1)].length() < NEAR);
        v
    }

    /// The pieces from place `a` to place `b`; of a closed path `b` may lie one round further.
    fn section(&self, a: f32, b: f32) -> Vec<Piece> {
        let n = self.pieces.len();
        let mut v: Vec<Piece> = Vec::new();
        for i in a.floor() as usize..b.ceil() as usize {
            let (from, to) = ((a - i as f32).max(0.0), (b - i as f32).min(1.0));
            let part = self.pieces[i % n].part(from, to);
            if part.length() < NEAR {
                continue;
            }
            // The two parts of a circle about its start are one arc.
            match (v.last_mut(), part) {
                (Some(Piece::Arc { c, sweep, .. }), Piece::Arc { c: d, sweep: more, .. }) if *c == d && *sweep * more > 0.0 => *sweep += more,
                _ => v.push(part),
            }
        }
        v
    }
}

/// `s` with the open outline `pieces`; nothing for none.
fn opened(s: &Shape, pieces: &[Piece]) -> Option<Shape> {
    let mut n = Shape { pts: Vec::new(), arcs: Vec::new(), a: P::default(), b: P::default(), sweep: 0.0, angle: 0.0, pie: false, ..s.clone() };
    if graphics::shape_closed(s) {
        // Only its outline is left.
        (n.fill, n.no_stroke) = (false, false);
        (n.start_arrow, n.end_arrow) = (LineEnd::None, LineEnd::None);
    }
    match (pieces, matches!(s.kind, ShapeKind::Polyline | ShapeKind::Polygon)) {
        ([], _) => return None,
        ([Piece::Line(a, b)], false) => (n.kind, n.a, n.b) = (ShapeKind::Line, *a, *b),
        ([Piece::Arc { c, from, sweep }], false) => (n.kind, n.a, n.b, n.sweep) = (ShapeKind::Arc, *c, *from, *sweep),
        _ => {
            n.kind = ShapeKind::Polyline;
            n.pts = pieces.iter().map(|q| q.at(0.0)).chain(pieces.last().map(|q| q.at(1.0))).collect();
            n.arcs = pieces.iter().map(|q| if let Piece::Arc { sweep, .. } = q { *sweep } else { 0.0 }).collect();
            if !graphics::has_arcs(&n) {
                n.arcs.clear();
            }
        }
    }
    Some(n)
}

/// How far `q` is from the outline of `s`; none for a shape that is not trimmed.
pub fn distance(s: &Shape, q: P) -> Option<f32> {
    Some(path(s)?.nearest(q).1)
}

/// What cutting a section out of a shape does.
#[derive(Clone, Debug, PartialEq)]
pub struct Cut {
    /// The way of the section.
    pub section: Vec<P>,
    /// What is left: nothing, one open shape or two. Each has the id of the shape.
    pub rest: Vec<Shape>,
}

/// The section of `s` at `at`, between the nearest ends, corners and crossings with `others` on both sides, and what is
/// left without it. A circle nothing crosses twice is one section.
pub fn cut<'a>(s: &Shape, others: impl Iterator<Item = &'a Shape>, at: P) -> Option<Cut> {
    let whole = path(s)?;
    let mut area = R::nothing();
    whole.pieces.iter().for_each(|q| area.union(q.bounds()));
    let area = area.expand(NEAR);
    let others: Vec<Path> = others.filter(|o| o.id != s.id && rough_bounds(o).overlaps(&area)).filter_map(path).collect();
    let n = whole.pieces.len() as f32;
    let nodes = whole.nodes(&others);
    let (u, _) = whole.nearest(at);
    let after = nodes.iter().position(|v| *v > u).unwrap_or(nodes.len());
    let (from, to, rest) = if whole.closed {
        if nodes.len() < 2 {
            (0.0, n, Vec::new())
        } else {
            let from = if after > 0 { nodes[after - 1] } else { nodes[nodes.len() - 1] - n };
            let to = if after < nodes.len() { nodes[after] } else { nodes[0] + n };
            let (from, to) = if from < 0.0 { (from + n, to + n) } else { (from, to) };
            (from, to, vec![whole.section(to, from + n)])
        }
    } else {
        if nodes.len() < 2 {
            return Some(Cut { section: Vec::new(), rest: Vec::new() });
        }
        // The end belongs to the last section.
        let after = after.clamp(1, nodes.len() - 1);
        let (from, to) = (nodes[after - 1], nodes[after]);
        (from, to, vec![whole.section(0.0, from), whole.section(to, n)])
    };
    let mut section: Vec<P> = whole.section(from, to).into_iter().flat_map(Piece::points).collect();
    section.dedup();
    let mut left: Vec<Shape> = Vec::new();
    for (i, pieces) in rest.iter().enumerate() {
        let Some(mut part) = opened(s, pieces) else { continue };
        // An arrow stays at the end it was at.
        if !whole.closed {
            *(if i == 0 { &mut part.end_arrow } else { &mut part.start_arrow }) = LineEnd::None;
        }
        left.push(part);
    }
    Some(Cut { section, rest: left })
}

/// The shapes of a page that are shown on the screen.
pub fn shown<'a>(prj: &'a Project, page: &'a Page) -> impl Iterator<Item = &'a Shape> + 'a {
    page.graphics().shapes().iter().filter(|s| graphics::shown(prj, &s.layer, false))
}

fn shape(prj: &Project, page_i: usize, id: u64) -> Result<&Shape, String> {
    prj.pages[page_i].graphics().shapes().iter().find(|s| s.id == id).ok_or_else(|| tr_fmt!("No shape with id {}", id))
}

/// Puts `new` in the place of the shape `id` of the page: the first of them keeps the id, the others get new ones and are
/// in its group too. Returns the ids.
fn replace(prj: &mut Project, page_i: usize, id: u64, mut new: Vec<Shape>) -> Vec<u64> {
    for s in new.iter_mut().skip(1) {
        s.id = prj.new_id();
    }
    let ids: Vec<u64> = new.iter().map(|s| s.id).collect();
    let page = &mut prj.pages[page_i];
    let shapes = page.graphics_mut().shapes_mut();
    if let Some(i) = shapes.iter().position(|s| s.id == id) {
        shapes.splice(i..=i, new);
    }
    if ids.len() > 1 {
        join_group(&mut page.groups, id, &ids[1..]);
    }
    ids
}

/// Adds the items `new` to the group the item `of` is directly in.
fn join_group(groups: &mut [Group], of: u64, new: &[u64]) {
    for g in groups {
        if g.items.contains(&of) {
            g.items.extend(new);
        } else {
            join_group(&mut g.groups, of, new);
        }
    }
}

/// Cuts the section at `at` off the shape `id` ([`cut`]); returns the ids of what is left, none when the shape is gone.
pub fn cut_off(prj: &mut Project, page_i: usize, id: u64, at: P) -> Result<Vec<u64>, String> {
    let s = shape(prj, page_i, id)?;
    let done = cut(s, shown(prj, &prj.pages[page_i]), at).ok_or_else(|| tr("Splines cannot be trimmed").to_string())?;
    Ok(replace(prj, page_i, id, done.rest))
}

// ---------------------------------------------------------------- length

/// An end of an open shape.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum End {
    Start,
    End,
}

/// The way to an end of a line, an arc or an open polyline, along which the end can be moved.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stretch(Piece);

impl Stretch {
    /// The way to `end` of `s`; none for a closed shape and a spline.
    pub fn of(s: &Shape, end: End) -> Option<Stretch> {
        let way = path(s).filter(|w| !w.closed)?;
        Some(Stretch(match end {
            End::Start => way.pieces[0].reversed(),
            End::End => way.pieces[way.pieces.len() - 1],
        }))
    }

    /// The end as it is.
    pub fn end(self) -> P {
        self.0.at(1.0)
    }

    /// The way made longer by `by` mm (below 0: shorter); none where nothing would be left of it, and for an arc of a full
    /// turn or more.
    fn changed(self, by: f32) -> Option<Piece> {
        let len = self.0.length();
        let new = len + by;
        if !(new.is_finite() && new >= NEAR && len > 0.0) {
            return None;
        }
        Some(match self.0 {
            Piece::Line(a, b) => Piece::Line(a, a + (b - a) * (new / len)),
            Piece::Arc { c, from, sweep } => {
                let sweep = sweep * (new / len);
                if sweep.abs() >= 360.0 {
                    return None;
                }
                Piece::Arc { c, from, sweep }
            }
        })
    }

    /// Where the end is with the way `by` mm longer.
    pub fn at(self, by: f32) -> Option<P> {
        self.changed(by).map(|q| q.at(1.0))
    }

    /// By how much the way gets longer when its end goes to the place nearest to `q`.
    pub fn by(self, q: P) -> f32 {
        let len = self.0.length();
        match self.0 {
            Piece::Line(a, b) if len > 0.0 => ((q.x - a.x) * (b.x - a.x) + (q.y - a.y) * (b.y - a.y)) / len - len,
            Piece::Line(..) => 0.0,
            Piece::Arc { c, from, sweep } => {
                let turned = direction(c, q) - direction(c, from);
                let turned = if sweep >= 0.0 { turned } else { -turned }.rem_euclid(360.0);
                turned.to_radians() * c.dist(from) - len
            }
        }
    }

    /// The crossing with one of `others` on the way or beyond its end that is nearest to `q`, within `reach`.
    pub fn crossing<'a>(self, others: impl Iterator<Item = &'a Shape>, q: P, reach: f32) -> Option<P> {
        let near = R::from_points(q, q).expand(reach);
        let endless = match self.0 {
            Piece::Line(a, b) => {
                let len = a.dist(b);
                if len <= 0.0 {
                    return None;
                }
                Piece::Line(a, a + (b - a) * ((a.dist(q) + reach + len) / len))
            }
            Piece::Arc { c, from, .. } => Piece::Arc { c, from, sweep: 360.0 },
        };
        let found = others.filter(|o| rough_bounds(o).overlaps(&near)).filter_map(path).flat_map(|o| o.pieces).flat_map(|o| crossings(endless, o));
        found.filter(|x| x.dist(q) <= reach).min_by(|a, b| a.dist(q).total_cmp(&b.dist(q)))
    }
}

/// `s` with its `end` moved by `by` mm along its way; none where that cannot be ([`Stretch`]).
pub fn stretched(s: &Shape, end: End, by: f32) -> Option<Shape> {
    let mut way = path(s).filter(|w| !w.closed)?;
    let new = Stretch::of(s, end)?.changed(by)?;
    match end {
        End::Start => way.pieces[0] = new.reversed(),
        End::End => *way.pieces.last_mut()? = new,
    }
    opened(s, &way.pieces)
}

/// Makes the line, arc or open polyline `id` longer at one end by `by` mm (below 0: shorter).
pub fn change_length(prj: &mut Project, page_i: usize, id: u64, end: End, by: f32) -> Result<(), String> {
    let s = shape(prj, page_i, id)?;
    if Stretch::of(s, end).is_none() {
        return Err(tr("Only lines, arcs and open polylines have an end to move").to_string());
    }
    let new = stretched(s, end, by).ok_or_else(|| tr("Nothing would be left of the line, or the arc would close").to_string())?;
    replace(prj, page_i, id, vec![new]);
    Ok(())
}

// ---------------------------------------------------------------- corners

/// What becomes of a corner.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Rounding {
    /// An arc of a radius.
    Fillet,
    /// A straight line between two points a width away from the corner.
    Chamfer,
}

/// A corner between two straight ways: of one shape, or where the ends of two shapes meet.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Corner {
    pub at: P,
    /// The shapes of the two ways and where the ways come from; the first leads to the corner.
    ids: [u64; 2],
    far: [P; 2],
}

/// The corners of a shape, and its straight ends as (end, where the way comes from).
fn corners(s: &Shape) -> (Vec<Corner>, Vec<(P, P)>) {
    let Some(way) = path(s).filter(|w| w.corners) else { return Default::default() };
    let n = way.pieces.len();
    let pairs = if way.closed { n } else { n - 1 };
    let inner = (0..pairs).filter_map(|i| match (way.pieces[i], way.pieces[(i + 1) % n]) {
        (Piece::Line(a, at), Piece::Line(_, b)) if s.kind != ShapeKind::Arc => Some(Corner { at, ids: [s.id; 2], far: [a, b] }),
        _ => None,
    });
    let mut ends = Vec::new();
    if !way.closed {
        if let Piece::Line(a, b) = way.pieces[0] {
            ends.push((a, b));
        }
        if let Piece::Line(a, b) = way.pieces[n - 1] {
            ends.push((b, a));
        }
    }
    (inner.collect(), ends)
}

/// The corner of `shapes` nearest to `q`, within `reach`. Where the ends of more than two shapes meet: that of the two
/// nearest to `q`.
pub fn corner_at<'a>(shapes: impl Iterator<Item = &'a Shape>, q: P, reach: f32) -> Option<Corner> {
    let near = R::from_points(q, q).expand(reach);
    let mut found: Vec<Corner> = Vec::new();
    let mut ends: Vec<(u64, P, P)> = Vec::new();
    for s in shapes.filter(|s| rough_bounds(s).overlaps(&near)) {
        let (inner, open) = corners(s);
        found.extend(inner.into_iter().filter(|c| c.at.dist(q) <= reach));
        ends.extend(open.into_iter().filter(|(at, _)| at.dist(q) <= reach).map(|(at, far)| (s.id, at, far)));
    }
    ends.sort_by(|a, b| dist_to_segment(q, a.1, a.2).total_cmp(&dist_to_segment(q, b.1, b.2)));
    for (i, a) in ends.iter().enumerate() {
        if let Some(b) = ends[i + 1..].iter().find(|b| b.0 != a.0 && b.1.dist(a.1) < NEAR) {
            found.push(Corner { at: a.1, ids: [a.0, b.0], far: [a.2, b.2] });
            break;
        }
    }
    found.into_iter().min_by(|a, b| a.at.dist(q).total_cmp(&b.at.dist(q)))
}

/// What rounding a corner makes: the shapes it changes, by their ids, and the line or arc added between two shapes.
#[derive(Clone, Debug, PartialEq)]
pub struct Rounded {
    pub changed: Vec<Shape>,
    pub added: Option<Shape>,
}

impl Corner {
    /// Whether it is the corner of one shape.
    fn inner(&self) -> bool {
        self.ids[0] == self.ids[1]
    }

    /// The corner as an arc of the radius `size` or a chamfer of the width `size` (mm); an error where it has no room.
    pub fn rounded(&self, page: &Page, how: Rounding, size: f32) -> Result<Rounded, String> {
        let [a, b] = self.far;
        let (la, lb) = (a.dist(self.at), b.dist(self.at));
        let between = (direction(self.at, a) - direction(self.at, b)).rem_euclid(360.0);
        let angle = if between > 180.0 { 360.0 - between } else { between };
        if la < NEAR || lb < NEAR || !(0.5..=179.5).contains(&angle) {
            return Err(tr("The lines make no corner there").to_string());
        }
        if !size.is_finite() || size < NEAR {
            return Err(tr("The radius or width must be above 0").to_string());
        }
        let slope = if how == Rounding::Fillet { (angle / 2.0).to_radians().tan() } else { 1.0 };
        // Two corners of one shape may share a side; a line of its own must not vanish.
        let room = la.min(lb) - if self.inner() { 0.0 } else { NEAR };
        let back = size / slope;
        if back > room + NEAR / 10.0 {
            return Err(tr_fmt!("The corner has no room for that: at most {} mm", (room * slope * 100.0).floor() / 100.0));
        }
        let ends = [self.at + (a - self.at) * (back / la), self.at + (b - self.at) * (back / lb)];
        let sweep = match how {
            Rounding::Chamfer => 0.0,
            // The way a – corner – b turns by the rest to half a turn.
            Rounding::Fillet if between < 180.0 => 180.0 - angle,
            Rounding::Fillet => angle - 180.0,
        };
        let of = |id: u64| page.graphics().shapes().iter().find(|s| s.id == id).ok_or_else(|| tr_fmt!("No shape with id {}", id));
        if self.inner() {
            let changed = vec![self.within(of(self.ids[0])?, ends, sweep)];
            return Ok(Rounded { changed, added: None });
        }
        let changed = [0, 1].map(|i| Ok::<Shape, String>(self.shortened(of(self.ids[i])?, ends[i])));
        let [first, second] = changed;
        let (first, second) = (first?, second?);
        let mut added = Shape { id: 0, kind: ShapeKind::Line, a: ends[0], b: ends[1], pts: Vec::new(), arcs: Vec::new(), start_arrow: LineEnd::None, end_arrow: LineEnd::None, ..first.clone() };
        if let Some(c) = graphics::arc_centre(ends[0], ends[1], sweep) {
            (added.kind, added.a, added.b, added.sweep) = (ShapeKind::Arc, c, ends[0], sweep);
        }
        Ok(Rounded { changed: vec![first, second], added: Some(added) })
    }

    /// `s` with the straight end at the corner moved to `to`.
    fn shortened(&self, s: &Shape, to: P) -> Shape {
        let mut s = s.clone();
        let n = s.pts.len();
        let (start, end) = if s.kind == ShapeKind::Line { (s.a, s.b) } else { (s.pts[0], s.pts[n - 1]) };
        let at_start = start.dist(self.at) < end.dist(self.at);
        match (s.kind == ShapeKind::Line, at_start) {
            (true, true) => s.a = to,
            (true, false) => s.b = to,
            (false, true) => s.pts[0] = to,
            (false, false) => s.pts[n - 1] = to,
        }
        *(if at_start { &mut s.start_arrow } else { &mut s.end_arrow }) = LineEnd::None;
        s
    }

    /// `s` with the points `ends` instead of its corner, and between them an arc of `sweep` degrees or a line. A rectangle
    /// becomes a polygon.
    fn within(&self, s: &Shape, ends: [P; 2], sweep: f32) -> Shape {
        let mut s = s.clone();
        if s.kind == ShapeKind::Rect {
            let pts = graphics::outline(&s).0;
            s = Shape { kind: ShapeKind::Polygon, pts, angle: 0.0, a: P::default(), b: P::default(), ..s };
        }
        let closed = s.kind == ShapeKind::Polygon;
        let n = s.pts.len();
        s.arcs.resize(n, 0.0);
        // A polyline may pass a point twice.
        let of = |i: usize| s.pts[i].dist(self.at) + s.pts[(i + n - 1) % n].dist(self.far[0]) + s.pts[(i + 1) % n].dist(self.far[1]);
        let i = (0..n).min_by(|a, b| of(*a).total_cmp(&of(*b))).unwrap_or_default();
        s.pts.splice(i..=i, ends);
        s.arcs.insert(i, sweep);
        // A side used up by its corners is gone.
        let mut k = 0;
        while k < s.pts.len() && s.pts.len() > 2 {
            let next = (k + 1) % s.pts.len();
            if (closed || next > 0) && s.pts[k].dist(s.pts[next]) < NEAR {
                s.arcs.remove(k);
                s.pts.remove(if next > 0 { next } else { k });
            } else {
                k += 1;
            }
        }
        while s.arcs.last() == Some(&0.0) {
            s.arcs.pop();
        }
        s
    }
}

/// Rounds or bevels `corner` of the page; returns the ids of the shapes changed and added.
pub fn round_corner(prj: &mut Project, page_i: usize, corner: &Corner, how: Rounding, size: f32) -> Result<Vec<u64>, String> {
    let done = corner.rounded(&prj.pages[page_i], how, size)?;
    let mut ids = Vec::new();
    let last = done.changed.len() - 1;
    let mut added = done.added;
    for (i, s) in done.changed.into_iter().enumerate() {
        let id = s.id;
        let new = [Some(s), if i == last { added.take() } else { None }].into_iter().flatten().collect();
        ids.extend(replace(prj, page_i, id, new));
    }
    Ok(ids)
}

#[cfg(test)]
mod tests;
