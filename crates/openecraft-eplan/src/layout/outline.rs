//! The rectangle of a mounting plate in the lines drawn for it.

use crate::symbols::Shape;
use std::collections::{HashMap, HashSet};

/// Left, bottom, right and top in mm of the cabinet, y up.
pub type Rect = [f64; 4];
type Point = (f64, f64);

/// Corners and edges at the same place, mm.
const NEAR: f64 = 1.0;
/// Lines this close to an edge belong to it: plates have edges bent by 0 to 3 mm.
const EDGE: f64 = 5.0;
/// How much of each edge has to be drawn: of an outline in a macro, of one drawn freely, and of three of a plate whose
/// size is dimensioned.
const DRAWN: f64 = 0.9;
const DRAWN_FREELY: f64 = 0.99;
const DRAWN_WITH_DIMENSIONS: f64 = 0.8;
/// How much smaller than its cabinet a plate drawn freely may be.
const OF_CABINET: std::ops::Range<f64> = 0.8..1.0;
/// Share of the devices that has to be on a plate whose size is dimensioned.
const ON_PLATE: f64 = 0.95;
/// Difference of a dimension from the size.
const DIMENSION: f64 = 0.01;
/// Gap in a chain of dimensions, mm.
const GAP: f64 = 0.5;

/// Why something drawn is not taken as a plate.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Refused {
    /// Neither a rectangle nor an outline has a corner at the origin.
    NothingAtOrigin,
    Ambiguous,
    LargerThanCabinet,
    /// Without the size of a cabinet there is nothing to compare it with.
    NoCabinet,
    /// The origin is in no macro and nothing drawn freely fits.
    NoMacro,
    FreeAmbiguous,
    FreeOddSize,
    /// The page has no origin of a plate.
    NoOrigin,
    /// The page shows doors or side walls.
    Views,
    /// Neither a cabinet nor an origin.
    NoCabinetNoOrigin,
}

/// What tells the size and place of a plate.
#[derive(Clone, Debug, PartialEq)]
pub enum Evidence {
    /// A rectangle with a corner at the origin.
    Rectangle,
    /// The outline of the macro, one in a larger macro and one drawn freely: how much of its edges is drawn at least.
    Outline(f64),
    OutlineInMacro(f64),
    FreeOutline(f64),
    /// The dimensions on the page: devices on it, all devices, and whether chains of dimensions tell width and height.
    Dimensions { devices: usize, of: usize, chains: [bool; 2] },
}

pub(super) fn contains(r: &Rect, p: Point) -> bool {
    r[0] <= p.0 && p.0 <= r[2] && r[1] <= p.1 && p.1 <= r[3]
}

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() <= NEAR
}

fn distance(a: Point, b: Point) -> f64 {
    (a.0 - b.0).hypot(a.1 - b.1)
}

pub(super) fn is_area(r: &Rect) -> bool {
    r[2] - r[0] > NEAR && r[3] - r[1] > NEAR
}

/// The box around lines and outlines.
pub(super) fn hull(shapes: &[Shape]) -> Option<Rect> {
    around(shapes.iter().flat_map(|s| match s {
        Shape::Line(l) => l.as_slice(),
        Shape::Path(l, _) => l,
        Shape::Arc { .. } => &[],
    }))
}

fn around<'a>(points: impl Iterator<Item = &'a Point>) -> Option<Rect> {
    let first = [f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY];
    let r = points.fold(first, |r, p| [r[0].min(p.0), r[1].min(p.1), r[2].max(p.0), r[3].max(p.1)]);
    (r[0] <= r[2]).then_some(r)
}

/// Closed rectangles along the axes: outlines with four corners, and four lines that make one.
pub(super) fn rectangles(shapes: &[Shape]) -> Vec<Rect> {
    let mut out = Vec::new();
    for s in shapes {
        let Shape::Path(points, true) = s else { continue };
        let mut points = points.as_slice();
        if points.len() > 1 && distance(points[0], points[points.len() - 1]) <= NEAR {
            points = &points[..points.len() - 1];
        }
        let straight = |k: usize| near(points[k].0, points[(k + 1) % 4].0) || near(points[k].1, points[(k + 1) % 4].1);
        if points.len() == 4 && (0..4).all(straight) {
            out.extend(around(points.iter()).filter(is_area));
        }
    }
    // Lines as start, end and where they are. A grid finds those close to another one: pages have thousands of them.
    let (mut level, mut upright) = (Vec::new(), Vec::new());
    for s in shapes {
        let Shape::Line([a, b]) = s else { continue };
        if near(a.1, b.1) {
            level.push([a.0.min(b.0), a.0.max(b.0), a.1]);
        }
        if near(a.0, b.0) {
            upright.push([a.1.min(b.1), a.1.max(b.1), a.0]);
        }
    }
    for lines in [&mut level, &mut upright] {
        lines.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        lines.dedup();
    }
    let level_grid = Grid::new(level.iter().map(|l| (l[0], l[1])));
    let upright_grid = Grid::new(upright.iter().map(|l| (l[2], l[0])));
    let is_upright = |x: f64, from: f64, to: f64| upright_grid.around(x, from).any(|i| near(upright[i][2], x) && near(upright[i][0], from) && near(upright[i][1], to));
    for (i, a) in level.iter().enumerate() {
        for b in level_grid.around(a[0], a[1]).filter(|&j| j > i).map(|j| level[j]) {
            if !near(a[0], b[0]) || !near(a[1], b[1]) || near(a[2], b[2]) {
                continue;
            }
            let (low, high) = (a[2].min(b[2]), a[2].max(b[2]));
            if is_upright(a[0], low, high) && is_upright(a[1], low, high) {
                out.push([a[0], low, a[1], high]);
            }
        }
    }
    let mut seen = HashSet::new();
    out.retain(|r| seen.insert(r.map(|v| (v + 0.0).to_bits())));
    out
}

/// Numbers of points by the cell they are in; those near to one are in its cell or the ones around it.
struct Grid(HashMap<(i64, i64), Vec<usize>>);

impl Grid {
    fn cell(v: f64) -> i64 {
        (v / (2.0 * NEAR)).floor() as i64
    }

    fn new(points: impl Iterator<Item = Point>) -> Grid {
        let mut cells: HashMap<_, Vec<_>> = HashMap::new();
        for (i, p) in points.enumerate() {
            cells.entry((Grid::cell(p.0), Grid::cell(p.1))).or_default().push(i);
        }
        Grid(cells)
    }

    fn around(&self, x: f64, y: f64) -> impl Iterator<Item = usize> + '_ {
        let (x, y) = (Grid::cell(x), Grid::cell(y));
        let cells = (-1..=1).flat_map(move |i| (-1..=1).map(move |j| (x.saturating_add(i), y.saturating_add(j))));
        cells.filter_map(|c| self.0.get(&c)).flatten().copied()
    }
}

/// The straight lines of all shapes.
fn segments(shapes: &[Shape]) -> Vec<[Point; 2]> {
    let mut out = Vec::new();
    for s in shapes {
        match s {
            Shape::Line(l) => out.push(*l),
            Shape::Path(l, closed) => {
                out.extend(l.windows(2).map(|w| [w[0], w[1]]));
                if *closed && l.len() > 2 {
                    out.push([l[l.len() - 1], l[0]]);
                }
            }
            Shape::Arc { .. } => {}
        }
    }
    out
}

/// How much of the bottom, right, top and left edge of a rectangle is drawn, from 0 to 1.
fn drawn(segments: &[[Point; 2]], r: &Rect) -> [f64; 4] {
    let edge = |level: bool, at: f64, from: f64, to: f64| {
        let mut parts: Vec<(f64, f64)> = segments
            .iter()
            .filter_map(|&[p, q]| {
                let (p, q) = if level { ((p.1, p.0), (q.1, q.0)) } else { (p, q) };
                let on_edge = near(p.0, q.0) && ((p.0 + q.0) / 2.0 - at).abs() <= EDGE;
                let part = (p.1.min(q.1).max(from), p.1.max(q.1).min(to));
                (on_edge && part.1 > part.0).then_some(part)
            })
            .collect();
        parts.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        let (mut length, mut end) = (0.0, from);
        for (a, b) in parts {
            if b > end {
                length += b - a.max(end);
                end = b;
            }
        }
        if to > from {
            length / (to - from)
        } else {
            0.0
        }
    };
    [edge(true, r[1], r[0], r[2]), edge(false, r[2], r[1], r[3]), edge(true, r[3], r[0], r[2]), edge(false, r[0], r[1], r[3])]
}

fn least(shares: [f64; 4]) -> f64 {
    shares.into_iter().fold(f64::INFINITY, f64::min)
}

/// The one rectangle with its lower left corner at the origin and all edges drawn to this share.
fn outline_at(shapes: &[Shape], origin: Point, share: f64) -> Result<Option<(Rect, f64)>, Refused> {
    let segments = segments(shapes);
    let line = |level: bool| {
        segments.iter().filter_map(move |&[p, q]| {
            let (p, q) = if level { ((p.1, p.0), (q.1, q.0)) } else { (p, q) };
            (near(p.0, q.0) && !near(p.1, q.1)).then_some([p.0, p.1.min(q.1), p.1.max(q.1)])
        })
    };
    let close = |a: f64, b: f64| (a - b).abs() <= EDGE;
    let left = line(false).filter(|v| close(v[0], origin.0) && close(v[1], origin.1));
    let Some([_, low, high]) = left.fold(None, |best: Option<[f64; 3]>, v| best.filter(|b| b[2] - b[1] >= v[2] - v[1]).or(Some(v))) else { return Ok(None) };
    let sorted = |mut l: Vec<f64>| {
        l.sort_by(f64::total_cmp);
        l.dedup();
        l
    };
    let rights = sorted(line(false).filter(|v| v[0] > origin.0 + EDGE && close(v[1], low) && close(v[2], high)).map(|v| v[0]).collect());
    let tops = sorted(line(true).filter(|v| close(v[0], high)).map(|v| v[0]).collect());
    let mut found: Vec<(Rect, f64)> = Vec::new();
    for &right in &rights {
        for &top in &tops {
            let r = [origin.0, origin.1, right, top];
            found.extend(Some((r, least(drawn(&segments, &r)))).filter(|f| f.1 >= share));
        }
    }
    // Double lines on an edge are the same rectangle: the outer one.
    let inner = |r: &Rect| found.iter().any(|(o, _)| close(r[2], o[2]) && close(r[3], o[3]) && (o[2], o[3]) > (r[2], r[3]));
    let outer: Vec<&(Rect, f64)> = found.iter().filter(|(r, _)| !inner(r)).collect();
    match outer[..] {
        [] => Ok(None),
        [one] => Ok(Some(*one)),
        _ => Err(Refused::Ambiguous),
    }
}

fn smaller(r: &Rect, cabinet: Point) -> Result<(), Refused> {
    if r[2] - r[0] < cabinet.0 && r[3] - r[1] < cabinet.1 {
        Ok(())
    } else {
        Err(Refused::LargerThanCabinet)
    }
}

/// The plate drawn by the macro whose origin is there: the rectangle with a corner at it, otherwise the outline with
/// the lower left corner at it. It has to fit into the cabinet.
pub(super) fn plate_of_macro(shapes: &[Shape], origin: Point, cabinet: Option<Point>) -> Result<(Rect, Evidence), Refused> {
    let hull = hull(shapes);
    let at_origin = |r: &Rect| [(r[0], r[1]), (r[2], r[1]), (r[2], r[3]), (r[0], r[3])].iter().any(|&c| distance(c, origin) <= NEAR);
    let mut found: Vec<Rect> = rectangles(shapes).into_iter().filter(at_origin).collect();
    if found.len() > 1 {
        // The one around all that is drawn.
        found.retain(|r| hull.is_some_and(|h| r.iter().zip(h).all(|(&a, b)| near(a, b))));
        if found.len() != 1 {
            return Err(Refused::Ambiguous);
        }
    }
    let of_all = || {
        let r = hull.filter(|h| is_area(h) && distance((h[0], h[1]), origin) <= NEAR)?;
        Some((r, least(drawn(&segments(shapes), &r)))).filter(|f| f.1 >= DRAWN)
    };
    let (r, evidence) = if let Some(&r) = found.first() {
        (r, Evidence::Rectangle)
    } else if let Some((r, share)) = of_all() {
        (r, Evidence::Outline(share))
    } else {
        let (r, share) = outline_at(shapes, origin, DRAWN)?.ok_or(Refused::NothingAtOrigin)?;
        (r, Evidence::OutlineInMacro(share))
    };
    smaller(&r, cabinet.ok_or(Refused::NoCabinet)?)?;
    Ok((r, evidence))
}

/// The plate drawn without a macro: the frame of the sheet and other boxes may have a corner there too.
pub(super) fn plate_drawn_freely(shapes: &[Shape], origin: Point, cabinet: Option<Point>) -> Result<(Rect, Evidence), Refused> {
    let cabinet = cabinet.ok_or(Refused::NoCabinet)?;
    let (r, share) = outline_at(shapes, origin, DRAWN_FREELY).map_err(|_| Refused::FreeAmbiguous)?.ok_or(Refused::NoMacro)?;
    smaller(&r, cabinet)?;
    if !(OF_CABINET.contains(&((r[2] - r[0]) / cabinet.0)) && OF_CABINET.contains(&((r[3] - r[1]) / cabinet.1))) {
        return Err(Refused::FreeOddSize);
    }
    Ok((r, Evidence::FreeOutline(share)))
}

/// Whether dimensions follow each other from one edge to the other without a gap.
fn chain(from: f64, to: f64, mut parts: Vec<(f64, f64)>) -> bool {
    parts.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let Some(&(_, mut end)) = parts.first().filter(|p| (p.0 - from).abs() <= EDGE) else { return false };
    for &(a, b) in &parts[1..] {
        if a > end + GAP {
            return false;
        }
        end = end.max(b);
    }
    (end - to).abs() <= EDGE
}

/// A plate of which neither the cabinet nor the origin is known: the only group of shapes, otherwise the only rectangle,
/// around the devices with dimensions from edge to edge.
pub(super) fn plate_with_dimensions(groups: &[Vec<Shape>], rectangles: &[Rect], dimensions: &[[Point; 2]], devices: &[Point]) -> Option<(Rect, Evidence)> {
    let inside = |r: &Rect| devices.iter().filter(|&&d| contains(r, d)).count();
    let enough = |r: &Rect| is_area(r) && inside(r) as f64 >= ON_PLATE * devices.len() as f64;
    let mut found: Vec<(Rect, [f64; 4])> = groups.iter().filter_map(|g| Some((hull(g).filter(enough)?, g))).map(|(r, g)| (r, drawn(&segments(g), &r))).collect();
    if found.is_empty() {
        // The frame of a sheet must not take the place of a group.
        found = rectangles.iter().filter(|r| enough(r)).map(|r| (*r, [1.0; 4])).collect();
    }
    let ([(r, shares)], false) = (&found[..], devices.is_empty()) else { return None };
    let along = |level: bool| {
        let (from, to) = if level { (r[0], r[2]) } else { (r[1], r[3]) };
        let turn = |p: Point| if level { (p.1, p.0) } else { p };
        let (mut whole, mut parts) = (false, Vec::new());
        for &[a, b] in dimensions {
            let ((across_a, a), (across_b, b)) = (turn(a), turn(b));
            // One without any extent is a level one.
            if (across_a - across_b).abs() > 1e-6 || !level && (a - b).abs() <= 1e-6 {
                continue;
            }
            let (a, b) = (a.min(b), a.max(b));
            whole |= (a - from).abs() <= EDGE && (b - to).abs() <= EDGE && (b - a - (to - from)).abs() <= DIMENSION * (to - from);
            if from - EDGE <= a && b <= to + EDGE {
                parts.push((a, b));
            }
        }
        whole.then_some(false).or_else(|| chain(from, to, parts).then_some(true))
    };
    let chains = [along(true)?, along(false)?];
    (shares.iter().filter(|&&s| s >= DRAWN_WITH_DIMENSIONS).count() >= 3).then(|| (*r, Evidence::Dimensions { devices: inside(r), of: devices.len(), chains }))
}
