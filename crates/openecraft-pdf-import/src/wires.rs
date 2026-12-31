//! Recognises the conductors on a page: which upright lines are drawn as conductors and where they
//! are joined.
//!
//! Conductors touching with an end are joined, those crossing without a dot are not. Lines closed to
//! boxes and tables are no conductors. What the drawing leaves open is reported and not joined: a
//! wrong connection is worse than a missing one.

use crate::page::{dist, round_to, within, Path, Point, Rect, Rgb, Segment, Text};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

/// Ends and dots this close are the same.
pub const TOUCH: f64 = 0.15;
/// Upright lines may be this much askew.
pub const SKEW: f64 = 0.05;
const MIN_LENGTH: f64 = 0.4;
const DOT: std::ops::RangeInclusive<f64> = 0.3..=2.0;
/// Farthest the text of a wire number stands from its wire, and its longest text.
const NUMBER_DISTANCE: f64 = 2.5;
const NUMBER_LENGTH: usize = 12;
/// Longest bevel at the corner of a conductor, and the shortest straight part next to it.
const BEVEL: f64 = 2.0;
/// Conductors drawn as single dashes: how many at least, the widest gap and how much their lengths differ.
const DASHES: usize = 3;
const DASH_GAP: f64 = 1.5;
const DASH: f64 = 4.0;
const DASH_EQUAL: f64 = 0.3;
const DASH_SPREAD: f64 = 0.4;
/// The gaps between dashes: how much they differ, and their least part of a dash.
const GAP_EQUAL: f64 = 0.3;
const GAP_LEAST: f64 = 0.15;
/// Longest solid part a dashed line begins with.
const SOLID: f64 = 6.0;
const CELL: f64 = 10.0;

pub fn r3(v: f64) -> f64 {
    round_to(v, 3)
}

/// Line widths as thousandths of a millimetre.
pub type Width = i64;

pub fn width_of(p: &Path) -> Option<Width> {
    p.stroke.as_ref().map(|s| (s.width * 1000.0).round() as Width)
}

pub type Paths<'a> = [(usize, &'a Path)];

/// Which way a conductor leaves its end.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Dir {
    Right,
    Left,
    Down,
    Up,
}

impl Dir {
    pub fn vector(self) -> Point {
        match self {
            Dir::Right => [1.0, 0.0],
            Dir::Left => [-1.0, 0.0],
            Dir::Down => [0.0, 1.0],
            Dir::Up => [0.0, -1.0],
        }
    }
}

/// An upright piece of a line.
#[derive(Clone, Debug)]
struct Piece {
    level: bool,
    /// Its place across, and from where to where it runs.
    at: f64,
    from: f64,
    to: f64,
    width: Width,
    color: Rgb,
    dash: Vec<f64>,
    paths: Vec<usize>,
}

impl Piece {
    fn new(a: Point, b: Point, level: bool, path: &Path, id: usize) -> Piece {
        let (k, q) = if level { (0, 1) } else { (1, 0) };
        let stroke = path.stroke.as_ref();
        Piece { level, at: (a[q] + b[q]) / 2.0, from: a[k].min(b[k]), to: a[k].max(b[k]), width: width_of(path).unwrap_or(0), color: stroke.map_or([0; 3], |s| s.color), dash: stroke.map_or(Vec::new(), |s| s.dash.clone()), paths: vec![id] }
    }

    fn a(&self) -> Point {
        self.point(self.from)
    }

    fn b(&self) -> Point {
        self.point(self.to)
    }

    fn point(&self, along: f64) -> Point {
        if self.level {
            [along, self.at]
        } else {
            [self.at, along]
        }
    }

    fn length(&self) -> f64 {
        self.to - self.from
    }

    fn along(&self, p: Point) -> (f64, f64) {
        if self.level {
            (p[0], p[1])
        } else {
            (p[1], p[0])
        }
    }

    fn holds(&self, p: Point) -> bool {
        let (q, l) = self.along(p);
        (l - self.at).abs() <= TOUCH && self.from - TOUCH <= q && q <= self.to + TOUCH
    }

    /// On it, but not at an end.
    fn inside(&self, p: Point) -> bool {
        let q = self.along(p).0;
        self.holds(p) && self.from + TOUCH < q && q < self.to - TOUCH
    }

    fn row(&self) -> i64 {
        (self.at / SKEW).round() as i64
    }
}

pub fn cell(p: Point) -> (i64, i64) {
    ((p[0] / TOUCH).round() as i64, (p[1] / TOUCH).round() as i64)
}

fn around((x, y): (i64, i64)) -> impl Iterator<Item = (i64, i64)> {
    (-1..=1).flat_map(move |dx| (-1..=1).map(move |dy| (x + dx, y + dy)))
}

/// The points of a segment; the corners of its extent for a circle, the centre first for an arc.
pub fn points(s: &Segment) -> Vec<Point> {
    match s {
        Segment::Line(a, b) | Segment::Rect(a, b) => vec![*a, *b],
        Segment::Circle { c, r } => vec![[c[0] - r, c[1] - r], [c[0] + r, c[1] + r]],
        Segment::Arc { c, a, b, .. } => vec![*c, *a, *b],
        Segment::Bezier(p) => p.to_vec(),
    }
}

/// Where the lines of other paths end.
pub struct Ends(HashMap<(i64, i64), HashSet<usize>>);

impl Ends {
    pub fn of(paths: &Paths) -> Ends {
        let mut out: HashMap<_, HashSet<usize>> = HashMap::new();
        for (id, p) in paths.iter().filter(|(_, p)| p.fill.is_none() && p.stroke.is_some()) {
            for q in p.segments.iter().map(points) {
                for r in [q[0], q[q.len() - 1]] {
                    out.entry(cell(r)).or_default().insert(*id);
                }
            }
        }
        Ends(out)
    }

    /// A path other than `own` ends at `p`.
    fn other(&self, p: Point, own: usize) -> bool {
        around(cell(p)).any(|c| self.0.get(&c).is_some_and(|ids| ids.iter().any(|i| *i != own)))
    }
}

/// The dots joining conductors.
fn dot(p: &Path) -> Option<Point> {
    p.fill?;
    let b = p.bounds()?;
    let (w, h) = (b[2] - b[0], b[3] - b[1]);
    let round = p.segments.iter().any(|s| matches!(s, Segment::Circle { .. } | Segment::Bezier(_) | Segment::Arc { .. }));
    (round && DOT.contains(&w) && (w - h).abs() <= 0.2 * w.max(h)).then(|| [(b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0])
}

pub fn is_dot(p: &Path) -> bool {
    dot(p).is_some()
}

/// The upright lines of all paths, and the dots.
fn candidates(paths: &Paths) -> (Vec<Piece>, Vec<(Point, usize)>) {
    let ends = Ends::of(paths);
    let (mut pieces, mut dots) = (Vec::new(), Vec::new());
    for (id, p) in paths {
        if p.fill.is_some() {
            dots.extend(dot(p).map(|d| (d, *id)));
            continue;
        }
        if p.stroke.is_none() {
            continue;
        }
        let segments = without_bevels(&p.segments, Some((&ends, *id)));
        // A path with a slant or a curve is part of a symbol, its straight parts too.
        if !upright(&segments) {
            continue;
        }
        for run in runs(&segments) {
            let least = if run.len() == 2 { MIN_LENGTH } else { TOUCH };
            for w in run.windows(2) {
                let (a, b) = (w[0], w[1]);
                let (dx, dy) = ((a[0] - b[0]).abs(), (a[1] - b[1]).abs());
                if dy <= SKEW && dx >= least {
                    pieces.push(Piece::new(a, b, true, p, *id));
                } else if dx <= SKEW && dy >= least {
                    pieces.push(Piece::new(a, b, false, p, *id));
                }
            }
        }
    }
    (pieces, dots)
}

/// Bevelled corners of a conductor made square. A short slant of 45° next to a straight line of the
/// same path becomes two upright lines over the corner; other slants stay as they are.
pub fn without_bevels(segments: &[Segment], ends: Option<(&Ends, usize)>) -> Vec<Segment> {
    let straight = |s: &Segment| matches!(s, Segment::Line(a, b) if ((a[0] - b[0]).abs() <= SKEW) != ((a[1] - b[1]).abs() <= SKEW));
    let lines: Vec<(usize, Point, Point)> = segments.iter().enumerate().filter_map(|(k, s)| if let (true, Segment::Line(a, b)) = (straight(s), s) { Some((k, *a, *b)) } else { None }).collect();
    let same = || segments.to_vec();
    if lines.is_empty() || lines.len() == segments.len() || segments.len() - lines.len() > 2 {
        return same();
    }
    let other = |p: Point| ends.is_some_and(|(e, own)| e.other(p, own));
    if lines.iter().map(|(_, a, b)| dist(*a, *b)).fold(0.0, f64::max) < BEVEL {
        // A small mark between pieces of conductors, where others end.
        let corners: BTreeSet<(i64, i64)> = segments.iter().flat_map(|s| { let q = points(s); [q[0], q[q.len() - 1]] }).map(|p| ((p[0] * 100.0).round() as i64, (p[1] * 100.0).round() as i64)).collect();
        if corners.iter().filter(|c| other([c.0 as f64 / 100.0, c.1 as f64 / 100.0])).count() < 2 {
            return same();
        }
    }
    let key = |p: Point| ((p[0] / SKEW).round() as i64, (p[1] / SKEW).round() as i64);
    let mut corners: Vec<_> = segments.iter().filter_map(|s| points(s).last().map(|p| key(*p))).collect();
    corners.extend(segments.first().map(|s| key(points(s)[0])));
    if corners.iter().collect::<HashSet<_>>().len() < corners.len() {
        return same(); // Comes back to itself: an outline.
    }
    let mut out: Vec<(Option<usize>, Segment)> = Vec::new();
    let mut cut: HashMap<usize, Segment> = HashMap::new();
    for (k, s) in segments.iter().enumerate() {
        let keep = (Some(k), s.clone());
        let Segment::Line(a, b) = s else {
            out.push(keep);
            continue;
        };
        let (dx, dy) = ((b[0] - a[0]).abs(), (b[1] - a[1]).abs());
        if straight(s) || dx.hypot(dy) > BEVEL || dx == 0.0 || dy == 0.0 || !(0.82..=1.22).contains(&(dx / dy)) {
            out.push(keep);
            continue;
        }
        let next = [(*a, *b), (*b, *a)].into_iter().find_map(|(e, o)| lines.iter().find(|(_, p, q)| dist(e, *p) <= SKEW || dist(e, *q) <= SKEW).map(|l| (e, o, *l)));
        let Some((e, o, (line, p, q))) = next else {
            out.push(keep);
            continue;
        };
        let upright = (p[0] - q[0]).abs() <= SKEW;
        let corner = if upright { [e[0], o[1]] } else { [o[0], e[1]] };
        let axis = usize::from(upright);
        if (p[axis].min(q[axis]) - SKEW..=p[axis].max(q[axis]) + SKEW).contains(&corner[axis]) {
            // The corner lies on the straight line: a branch from there.
            out.push((None, Segment::Line(corner, o)));
            if ends.is_some() && !other(e) {
                let to = |r: Point| if dist(r, e) <= SKEW { corner } else { r };
                cut.insert(line, Segment::Line(to(p), to(q)));
            }
        } else {
            out.push((None, Segment::Line(e, corner)));
            out.push((None, Segment::Line(corner, o)));
        }
    }
    out.into_iter().map(|(k, s)| k.and_then(|k| cut.remove(&k)).unwrap_or(s)).collect()
}

pub fn upright(segments: &[Segment]) -> bool {
    segments.iter().all(|s| matches!(s, Segment::Line(a, b) if (a[0] - b[0]).abs() <= SKEW || (a[1] - b[1]).abs() <= SKEW))
}

/// The lines of a path as runs of points. Some programs draw a conductor beyond its end and back;
/// it ends at the last point.
fn runs(segments: &[Segment]) -> Vec<Vec<Point>> {
    let mut out: Vec<Vec<Point>> = Vec::new();
    for s in segments {
        let Segment::Line(a, b) = s else { continue };
        match out.last_mut() {
            Some(run) if run.last().is_some_and(|l| dist(*l, *a) <= SKEW) => run.push(*b),
            _ => out.push(vec![*a, *b]),
        }
    }
    let back = |p: Point, q: Point, r: Point| {
        let (u, v) = ([q[0] - p[0], q[1] - p[1]], [r[0] - q[0], r[1] - q[1]]);
        (u[0] * v[1] - u[1] * v[0]).abs() <= SKEW * u[0].hypot(u[1]).max(v[0].hypot(v[1])).max(1.0) && u[0] * v[0] + u[1] * v[1] < 0.0
    };
    for run in &mut out {
        run.dedup_by(|b, a| dist(*a, *b) <= 1e-9);
        while run.len() >= 3 && back(run[run.len() - 3], run[run.len() - 2], run[run.len() - 1]) {
            run.remove(run.len() - 2);
        }
        while run.len() >= 3 && back(run[2], run[1], run[0]) {
            run.remove(1);
        }
    }
    out
}

/// Overlapping pieces of one path as one. Pieces meeting end to end stay apart: often there is a
/// connection point where they meet.
fn merged(pieces: Vec<Piece>) -> Vec<Piece> {
    let mut groups: BTreeMap<_, Vec<Piece>> = BTreeMap::new();
    for p in pieces {
        let dash: Vec<i64> = p.dash.iter().map(|v| (v * 1e4).round() as i64).collect();
        groups.entry((p.level, p.row(), p.paths[0], p.width, p.color, dash)).or_default().push(p);
    }
    let mut out: Vec<Piece> = Vec::new();
    for mut g in groups.into_values() {
        g.sort_by(|a, b| a.from.total_cmp(&b.from));
        let start = out.len();
        for p in g {
            match out[start..].last_mut() {
                Some(l) if p.from < l.to - TOUCH => l.to = l.to.max(p.to),
                _ => out.push(p),
            }
        }
    }
    out
}

/// The pieces by the squares of the sheet they pass, for looking up neighbours.
struct Grid(HashMap<(i64, i64), Vec<usize>>);

impl Grid {
    fn new(pieces: &[Piece]) -> Grid {
        let mut out: HashMap<_, Vec<usize>> = HashMap::new();
        for (k, p) in pieces.iter().enumerate() {
            for c in Grid::cells(p) {
                out.entry(c).or_default().push(k);
            }
        }
        Grid(out)
    }

    fn cells(p: &Piece) -> impl Iterator<Item = (i64, i64)> {
        let f = |v: f64| (v / CELL).floor() as i64;
        let (a, b) = (p.a(), p.b());
        let (y0, y1) = (f(a[1] - TOUCH), f(b[1] + TOUCH));
        (f(a[0] - TOUCH)..=f(b[0] + TOUCH)).flat_map(move |x| (y0..=y1).map(move |y| (x, y)))
    }

    fn at(&self, p: Point) -> &[usize] {
        self.0.get(&((p[0] / CELL).floor() as i64, (p[1] / CELL).floor() as i64)).map_or(&[], Vec::as_slice)
    }

    fn near(&self, p: &Piece) -> BTreeSet<usize> {
        Grid::cells(p).filter_map(|c| self.0.get(&c)).flatten().copied().collect()
    }
}

/// The line widths conductors are drawn with: the one whose lines meet most often, and wider ones
/// that meet as well.
fn conductor_widths(pieces: &[Piece]) -> BTreeSet<Width> {
    let mut by: BTreeMap<Width, Vec<Piece>> = BTreeMap::new();
    for p in pieces {
        by.entry(p.width).or_default().push(p.clone());
    }
    let mut score: Vec<(usize, f64, Width)> = Vec::new();
    for (w, list) in by {
        let grid = Grid::new(&list);
        let meet = list.iter().enumerate().flat_map(|(k, p)| [(k, p.a()), (k, p.b())]).filter(|(k, e)| grid.at(*e).iter().any(|j| j != k && list[*j].holds(*e))).count();
        score.push((meet, list.iter().map(Piece::length).sum(), w));
    }
    let Some(best) = score.iter().filter(|s| s.0 > 0).max_by(|a, b| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1))) else { return BTreeSet::new() };
    score.iter().filter(|s| s.2 >= best.2 - 1 && s.0 >= 2).map(|s| s.2).collect()
}

pub fn widths(paths: &Paths) -> BTreeSet<Width> {
    conductor_widths(&merged(candidates(paths).0))
}

/// What may stand between two pieces in a row, by its cells.
struct Marks {
    /// The edges of curves.
    round: HashSet<(i64, i64)>,
    /// The ends of slanted lines.
    slanted: HashSet<(i64, i64)>,
}

impl Marks {
    fn of(paths: &Paths) -> Marks {
        let mut out = Marks { round: HashSet::new(), slanted: HashSet::new() };
        for s in paths.iter().flat_map(|(_, p)| &p.segments) {
            match s {
                Segment::Circle { .. } | Segment::Arc { .. } | Segment::Bezier(_) => {
                    let b = s.bounds();
                    let m = [(b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0];
                    out.round.extend([[b[0], m[1]], [b[2], m[1]], [m[0], b[1]], [m[0], b[3]]].map(cell));
                }
                Segment::Line(a, b) if (a[0] - b[0]).abs() > SKEW && (a[1] - b[1]).abs() > SKEW => out.slanted.extend([cell(*a), cell(*b)]),
                _ => {}
            }
        }
        out
    }
}

/// The part of a row of pieces that is a dashed line for sure: short pieces as long as each other with equal gaps.
/// One end may be a short solid part; other longer pieces at the ends are lines of their own.
fn sure_dashes(chain: &[Piece], least: usize) -> Option<std::ops::Range<usize>> {
    let median = |mut v: Vec<f64>| {
        v.sort_by(f64::total_cmp);
        v[v.len() / 2]
    };
    let inner = if chain.len() > 2 { &chain[1..chain.len() - 1] } else { chain };
    let length = median(inner.iter().map(Piece::length).collect());
    let longer = |p: &Piece| p.length() > (1.0 + DASH_SPREAD) * length + TOUCH;
    let (first, last) = (&chain[0], &chain[chain.len() - 1]);
    let one = longer(first) != longer(last);
    let own = |p: &Piece| usize::from(longer(p) && !(one && p.length() <= SOLID));
    let part = own(first)..chain.len() - own(last);
    if length > DASH || part.len() < least || inner.iter().any(|p| (p.length() - length).abs() > DASH_SPREAD * length) {
        return None;
    }
    let gaps: Vec<f64> = chain[part.clone()].windows(2).map(|w| w[1].from - w[0].to).collect();
    let gap = median(gaps.clone());
    // The pattern may begin or end with a shorter gap.
    let equal = |(k, g): (usize, &f64)| (if k == 0 || k == gaps.len() - 1 { g - gap } else { (g - gap).abs() }) <= GAP_EQUAL.max(DASH_SPREAD * gap);
    (gap >= GAP_LEAST * length && gaps.iter().enumerate().all(equal)).then_some(part)
}

/// Conductors drawn as single dashes, each a path of its own, as one piece. Where something stands in a gap it is
/// none. Pieces that are no dashes for sure stay apart, with their gaps in `open`.
fn dashed(pieces: Vec<Piece>, marks: &Marks, open: &mut Vec<(Point, Width)>) -> Vec<Piece> {
    let grid = Grid::new(&pieces);
    let all = pieces.clone();
    let filled = |a: &Piece, b: &Piece| {
        let ends = [a.b(), b.a()];
        // The two sides of a box, as of a terminal, or of another symbol.
        let side = |p: Point| around(cell(p)).any(|c| marks.slanted.contains(&c)) || grid.at(p).iter().map(|k| &all[*k]).any(|q| q.level != a.level && q.holds(p));
        ends.into_iter().any(|p| around(cell(p)).any(|c| marks.round.contains(&c))) || b.from - a.to > 2.0 * TOUCH && ends.into_iter().all(side)
    };
    let mut order = Vec::new();
    let mut rows: HashMap<_, Vec<Piece>> = HashMap::new();
    for p in pieces {
        let key = (p.level, p.row(), p.width);
        rows.entry(key).or_insert_with(|| {
            order.push(key);
            Vec::new()
        })
        .push(p);
    }
    let mut out = Vec::new();
    for key in order {
        let mut row = rows.remove(&key).unwrap_or_default();
        row.sort_by(|a, b| a.from.total_cmp(&b.from));
        // Between the parts of a symbol that a dashed line joins there may be two at a time.
        let equal = row.len() > DASHES && row.iter().all(|p| p.length() <= DASH && (p.length() - row[0].length()).abs() <= DASH_EQUAL);
        let least = if equal { 2 } else { DASHES };
        let mut chain: Vec<Piece> = Vec::new();
        let mut finish = |chain: Vec<Piece>| {
            let part = if chain.len() < least { 0..0 } else { sure_dashes(&chain, least).unwrap_or(0..0) };
            if chain.len() >= least {
                let gaps = chain.windows(2).enumerate().filter(|(k, _)| !(part.contains(k) && part.contains(&(k + 1))));
                open.extend(gaps.map(|(_, w)| (w[0].point((w[0].to + w[1].from) / 2.0), w[0].width)));
            }
            if !part.is_empty() {
                let dashes = &chain[part.clone()];
                let mut whole = dashes[0].clone();
                whole.to = dashes[dashes.len() - 1].to;
                if whole.dash.is_empty() {
                    whole.dash = vec![round_to(dashes[dashes.len() / 2].length(), 2), round_to(dashes[1].from - dashes[0].to, 2)];
                }
                whole.paths = dashes.iter().flat_map(|p| p.paths.iter().copied()).collect::<BTreeSet<_>>().into_iter().collect();
                out.push(whole);
            }
            out.extend(chain.into_iter().enumerate().filter(|(k, _)| !part.contains(k)).map(|p| p.1));
        };
        for p in row {
            if chain.last().is_some_and(|l| !(p.from - l.to > 0.0 && p.from - l.to <= DASH_GAP + 0.005) || p.color != l.color || filled(l, &p)) {
                finish(std::mem::take(&mut chain));
            }
            chain.push(p);
        }
        finish(chain);
    }
    out
}

/// Where two pieces touch or cross.
fn meeting(s: &Piece, t: &Piece) -> Option<Point> {
    if s.level == t.level {
        if (s.at - t.at).abs() > TOUCH {
            return None;
        }
        return [s.a(), s.b()].into_iter().find(|p| dist(*p, t.a()) <= TOUCH || dist(*p, t.b()) <= TOUCH);
    }
    let (h, v) = if s.level { (s, t) } else { (t, s) };
    (h.from - TOUCH <= v.at && v.at <= h.to + TOUCH && v.from - TOUCH <= h.at && h.at <= v.to + TOUCH).then_some([v.at, h.at])
}

/// Groups of the things `0..n` joined with each other. The first of a group stands for it.
pub struct Union(openecraft_import::union::Union<usize>);

impl Union {
    pub fn new(n: usize) -> Union {
        let mut out = openecraft_import::union::Union::default();
        // Entered in this order, the set of each thing has its own number.
        (0..n).for_each(|k| assert_eq!(out.root(k), k));
        Union(out)
    }

    pub fn find(&mut self, k: usize) -> usize {
        self.0.root(k)
    }

    /// The later group goes into the earlier one, so that its first thing stays.
    pub fn join(&mut self, a: usize, b: usize) {
        let (a, b) = (self.find(a), self.find(b));
        self.0.join(a.max(b), a.min(b));
    }
}

type Meetings = Vec<Vec<(usize, Point)>>;

/// Takes away pieces of `ids` with a loose end until none is left; `held` says which ends something
/// else holds, `counts` which others do.
fn trimmed(ids: &[usize], pieces: &[Piece], meet: &Meetings, held: &[[bool; 2]], fixed: impl Fn(usize) -> bool, counts: impl Fn(usize, usize) -> bool) -> BTreeSet<usize> {
    let mut live: BTreeSet<usize> = ids.iter().copied().collect();
    loop {
        let loose: Vec<usize> = live
            .iter()
            .copied()
            .filter(|&i| !fixed(i))
            .filter(|&i| [pieces[i].a(), pieces[i].b()].into_iter().enumerate().any(|(m, end)| !held[i][m] && !meet[i].iter().any(|(j, p)| live.contains(j) && counts(i, *j) && dist(end, *p) <= TOUCH)))
            .collect();
        if loose.is_empty() {
            return live;
        }
        for i in loose {
            live.remove(&i);
        }
    }
}

/// The connected parts of `live` that enclose at least two meshes: tables, title blocks, frames.
fn meshes(live: &BTreeSet<usize>, pieces: &[Piece], meet: &Meetings) -> Vec<Vec<usize>> {
    let mut union = Union::new(pieces.len());
    for &i in live {
        for (j, _) in meet[i].iter().filter(|(j, _)| live.contains(j)) {
            union.join(i, *j);
        }
    }
    let mut parts: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for &i in live {
        parts.entry(union.find(i)).or_default().push(i);
    }
    parts.into_values().filter(|ids| {
        if ids.len() < 4 {
            return false;
        }
        let on = |i: usize| -> HashSet<(i64, i64)> { [pieces[i].a(), pieces[i].b()].into_iter().chain(meet[i].iter().filter(|(j, _)| live.contains(j)).map(|m| m.1)).map(cell).collect() };
        let points: Vec<_> = ids.iter().map(|i| on(*i)).collect();
        let corners: HashSet<_> = points.iter().flatten().collect();
        let edges: usize = points.iter().map(|p| p.len() - 1).sum();
        edges + 1 >= corners.len() + 2
    }).collect()
}

/// The paths of tables, title blocks and frames drawn as wide as conductors: lines without a loose
/// end. Where they have several colours, thin lines held only by those of another colour are
/// conductors ending on a box.
fn tables(pieces: &[Piece], all: &[Piece]) -> Vec<Vec<usize>> {
    let grid = Grid::new(pieces);
    let mut meet: Meetings = vec![Vec::new(); pieces.len()];
    for (i, p) in pieces.iter().enumerate() {
        for j in grid.near(p).into_iter().filter(|j| *j > i) {
            if let Some(at) = meeting(p, &pieces[j]) {
                meet[i].push((j, at));
                meet[j].push((i, at));
            }
        }
    }
    let own: HashSet<Width> = pieces.iter().map(|p| p.width).collect();
    let others: Vec<Piece> = all.iter().filter(|p| !own.contains(&p.width)).cloned().collect();
    let grid = Grid::new(&others);
    let held: Vec<[bool; 2]> = pieces.iter().map(|p| [p.a(), p.b()].map(|e| grid.at(e).iter().any(|k| others[*k].holds(e)))).collect();
    let every: Vec<usize> = (0..pieces.len()).collect();
    let live = trimmed(&every, pieces, &meet, &held, |_| false, |_, _| true);
    // All connected parts, those with a single mesh too: one in several colours may fall apart.
    let mut union = Union::new(pieces.len());
    for &i in &live {
        for (j, _) in meet[i].iter().filter(|(j, _)| live.contains(j)) {
            union.join(i, *j);
        }
    }
    let mut parts: BTreeMap<usize, BTreeSet<usize>> = BTreeMap::new();
    for &i in &live {
        parts.entry(union.find(i)).or_default().insert(i);
    }
    let mut out = Vec::new();
    for ids in parts.into_values() {
        let first = pieces[ids.first().copied().unwrap_or_default()].color;
        if ids.iter().all(|i| pieces[*i].color == first) {
            out.extend(meshes(&ids, pieces, &meet));
            continue;
        }
        let thin = ids.iter().map(|i| pieces[*i].width).min().unwrap_or(0);
        let thick = ids.iter().map(|i| pieces[*i].width).max().unwrap_or(0);
        let rest = if thin >= thick - 1 { ids } else { trimmed(&ids.into_iter().collect::<Vec<_>>(), pieces, &meet, &held, |i| pieces[i].width > thin + 1, |i, j| pieces[i].color == pieces[j].color) };
        out.extend(meshes(&rest, pieces, &meet));
    }
    out.into_iter().map(|ids| ids.into_iter().flat_map(|i| pieces[i].paths.iter().copied()).collect()).collect()
}

/// The closed rectangle a path draws with four lines.
fn rectangle(p: &Path) -> Option<Rect> {
    let r = p.bounds()?;
    let [Segment::Line(a, _), Segment::Line(..), Segment::Line(..), Segment::Line(_, b)] = p.segments[..] else { return None };
    let corner = |p: Point| (0..2).all(|k| (p[k] - r[k]).abs().min((p[k] - r[k + 2]).abs()) <= SKEW);
    let sides = p.segments.iter().filter_map(Segment::ends);
    (upright(&p.segments) && dist(a, b) <= TOUCH && sides.clone().all(|(a, b)| corner(a) && corner(b) && dist(a, b) > TOUCH)).then_some(r)
}

/// The line goes from one side of the rectangle to the other and ends there.
fn divides(p: &Piece, r: Rect) -> bool {
    let k = usize::from(!p.level);
    (p.from - r[k]).abs() <= TOUCH && (p.to - r[k + 2]).abs() <= TOUCH && r[1 - k] + TOUCH < p.at && p.at < r[3 - k] - TOUCH
}

/// The pieces that make a closed rectangle four by four.
fn boxes(pieces: &[Piece]) -> HashSet<usize> {
    let level: Vec<usize> = (0..pieces.len()).filter(|k| pieces[*k].level).collect();
    let steep: Vec<usize> = (0..pieces.len()).filter(|k| !pieces[*k].level).collect();
    let near = |a: f64, b: f64| (a - b).abs() <= TOUCH;
    let mut out = HashSet::new();
    for (n, &i) in level.iter().enumerate() {
        for &j in &level[n + 1..] {
            let (p, q) = (&pieces[i], &pieces[j]);
            if !near(p.from, q.from) || !near(p.to, q.to) || (p.at - q.at).abs() < 1.0 {
                continue;
            }
            let (top, bottom) = (p.at.min(q.at), p.at.max(q.at));
            let side = |x: f64| steep.iter().copied().find(|k| near(pieces[*k].at, x) && near(pieces[*k].from, top) && near(pieces[*k].to, bottom));
            if let (Some(l), Some(r)) = (side(p.from), side(p.to)) {
                out.extend([i, j, l, r]);
            }
        }
    }
    out
}

/// Pairs of paths running on top of each other for a while: the drawing does not show which goes where.
fn overlaid(pieces: &[Piece]) -> HashSet<(usize, usize)> {
    let mut rows: HashMap<(bool, i64), Vec<&Piece>> = HashMap::new();
    for p in pieces {
        rows.entry((p.level, p.row())).or_default().push(p);
    }
    let mut out = HashSet::new();
    for mut row in rows.into_values() {
        row.sort_by(|a, b| a.from.total_cmp(&b.from));
        for (k, s) in row.iter().enumerate() {
            for t in row[k + 1..].iter().take_while(|t| t.from < s.to - TOUCH) {
                if s.paths.iter().any(|p| t.paths.contains(p)) || (s.at - t.at).abs() > SKEW {
                    continue;
                }
                for &a in &s.paths {
                    for &b in &t.paths {
                        out.insert((a.min(b), a.max(b)));
                    }
                }
            }
        }
    }
    out
}

/// The end of a curve, the way it goes on from there, and whether that is only roughly so.
type CurveEnd = (Point, Point, bool);

fn curve_ends(paths: &Paths) -> HashMap<(i64, i64), Vec<CurveEnd>> {
    let mut out: HashMap<_, Vec<_>> = HashMap::new();
    let mut add = |end: Point, to: Point, rough: bool| {
        if dist(end, to) > 1e-6 {
            out.entry(cell(end)).or_default().push((end, [to[0] - end[0], to[1] - end[1]], rough));
        }
    };
    for s in paths.iter().flat_map(|(_, p)| &p.segments) {
        match s {
            Segment::Bezier(p) => {
                add(p[0], p[1], false);
                add(p[3], p[2], false);
            }
            Segment::Arc { c, a, b, r, start, end } => {
                let (sin, cos) = ((start + end) / 2.0).to_radians().sin_cos();
                let middle = [c[0] + r * cos, c[1] + r * sin];
                add(*a, middle, true);
                add(*b, middle, true);
            }
            _ => {}
        }
    }
    out
}

/// What the drawing leaves open or shows in a way that is not taken over.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Doubt {
    /// Whether lines are joined here is not clear; they are not.
    Connection,
    /// Several texts could be the number of a wire.
    Number,
    /// A conductor ends without anything there.
    OpenEnd,
    /// Lines drawn like conductors that lead nowhere stay graphics.
    Graphics,
    /// Lines inside the box of a device that may be conductors.
    InBox,
    /// Lines that enclose several areas, as in a table.
    Table,
}

#[derive(Clone, Debug)]
pub struct Finding {
    pub doubt: Doubt,
    pub at: Point,
    pub text: String,
}

#[derive(Clone, Debug)]
pub struct Wire {
    pub a: Point,
    pub b: Point,
    pub width: Width,
    pub color: Rgb,
    pub dashed: bool,
    pub paths: Vec<usize>,
    pub number: Option<String>,
    /// The texts showing its number.
    pub texts: Vec<usize>,
    /// Drawn like a conductor, but none.
    pub graphic: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NodeKind {
    Corner,
    Straight,
    Branch,
    Dot,
}

#[derive(Clone, Debug)]
pub struct Node {
    pub at: Point,
    pub kind: NodeKind,
    pub wires: Vec<usize>,
}

/// A loose end of a wire.
#[derive(Clone, Copy, Debug)]
pub struct End {
    pub wire: usize,
    pub at: Point,
    /// From the end into the wire.
    pub dir: Dir,
}

#[derive(Clone, Debug)]
pub struct Net {
    pub wires: Vec<usize>,
    pub ends: Vec<Point>,
    /// Taken over as an electrical net.
    pub real: bool,
}

#[derive(Clone, Debug, Default)]
pub struct Wiring {
    pub wires: Vec<Wire>,
    pub nodes: Vec<Node>,
    /// Where wires cross without being joined, and these wires.
    pub crossings: Vec<(Point, Vec<usize>)>,
    pub ends: Vec<End>,
    pub nets: Vec<Net>,
    pub net_of: Vec<usize>,
    pub findings: Vec<Finding>,
}

/// Recognises the wires among `paths` in the line widths `widths`, those in `without` left out.
pub fn recognise(all: &Paths, texts: &[Text], widths: &BTreeSet<Width>, without: &HashSet<usize>) -> Wiring {
    let mut out = Wiring::default();
    let (every, mut dots) = candidates(all);
    let mut raw: Vec<Piece> = every.iter().filter(|p| !without.contains(&p.paths[0])).cloned().collect();
    dots.retain(|d| !without.contains(&d.1));
    // The sides of outlines with rounded corners are no conductors.
    let curves = curve_ends(all);
    if !curves.is_empty() {
        let bends = |end: Point, inner: Point| {
            let l = [end[0] - inner[0], end[1] - inner[1]];
            around(cell(end)).filter_map(|c| curves.get(&c)).flatten().any(|(p, t, rough)| {
                let n = l[0].hypot(l[1]) * t[0].hypot(t[1]);
                dist(*p, end) <= TOUCH && n > 0.0 && (l[0] * t[0] + l[1] * t[1]) / n > if *rough { 0.3 } else { 0.98 }
            })
        };
        raw.retain(|p| !(bends(p.a(), p.b()) && bends(p.b(), p.a())));
    }
    let plain = |list: &[Piece]| -> Vec<Piece> { list.iter().filter(|p| widths.contains(&p.width) && p.dash.len() < 4).cloned().collect() };
    let (marks, mut open) = (Marks::of(all), Vec::new());
    let lines = dashed(merged(raw.clone()), &marks, &mut open);
    // A line drawn a trace beside the others may fill the gap.
    let filled = |at: Point| lines.iter().any(|l| crate::labels::from_line(at, l.a(), l.b()) <= SKEW);
    for (at, _) in open.iter().filter(|o| widths.contains(&o.1) && !filled(o.0)) {
        out.findings.push(Finding { doubt: Doubt::Connection, at: at.map(r3), text: "Pieces of lines in a row may be a dashed conductor; they are not connected".to_string() });
    }
    let mut st = plain(&lines);
    // The ends as drawn: where ends from both directions meet at a crossing, it is not clear.
    let mut drawn: HashMap<(i64, i64), [bool; 2]> = HashMap::new();
    for p in raw.iter().filter(|p| widths.contains(&p.width)) {
        for e in [p.a(), p.b()] {
            drawn.entry(cell(e)).or_default()[usize::from(p.level)] = true;
        }
    }
    let grids = if without.is_empty() {
        tables(&st, &lines)
    } else {
        // Conductors between devices enclose areas together with their outlines, a table is divided within its frame.
        let whole = merged(every.clone());
        let other = |p: &&Piece| p.paths.iter().any(|i| !without.contains(i));
        let outlines: Vec<Rect> = all.iter().filter(|p| without.contains(&p.0)).filter_map(|p| rectangle(p.1)).filter(|r| !whole.iter().filter(other).any(|p| divides(p, *r))).collect();
        // Cells of a table have a whole side in common.
        let corners = |r: &Rect| [[r[0], r[1]], [r[2], r[1]], [r[0], r[3]], [r[2], r[3]]];
        let cell = |r: &Rect| outlines.iter().any(|o| corners(r).iter().filter(|p| corners(o).iter().any(|q| dist(**p, *q) <= TOUCH)).count() == 2);
        let outlines: Vec<Rect> = outlines.iter().filter(|r| !cell(r)).copied().collect();
        let devices: HashSet<usize> = all.iter().filter(|p| without.contains(&p.0)).filter(|p| p.1.bounds().is_some_and(|b| outlines.iter().any(|r| within(b, *r, TOUCH)))).map(|p| p.0).collect();
        let whole = dashed(merged(every.into_iter().filter(|p| !devices.contains(&p.paths[0])).collect()), &marks, &mut Vec::new());
        tables(&plain(&whole), &whole)
    };
    for paths in grids {
        let paths: HashSet<usize> = paths.into_iter().collect();
        let at = all.iter().filter(|p| paths.contains(&p.0)).filter_map(|p| p.1.bounds()).reduce(crate::page::union).unwrap_or_default();
        st.retain(|p| !p.paths.iter().any(|q| paths.contains(q)));
        out.findings.push(Finding { doubt: Doubt::Table, at: [r3(at[0]), r3(at[1])], text: "Lines as wide as conductors enclosing several areas (a table, frame or strip) are not taken over as conductors".to_string() });
    }
    let boxed = boxes(&st);
    let mut k = 0;
    st.retain(|_| {
        k += 1;
        !boxed.contains(&(k - 1))
    });
    let shared = overlaid(&st);
    let mut path_ends: HashMap<usize, HashSet<(i64, i64)>> = HashMap::new();
    let mut style_ends: [HashSet<(i64, i64)>; 2] = Default::default();
    for p in &st {
        for e in [p.a(), p.b()].map(cell) {
            for q in &p.paths {
                path_ends.entry(*q).or_default().insert(e);
            }
            style_ends[usize::from(!p.dash.is_empty())].insert(e);
        }
    }
    // Cut at the dots and branches: then wires are joined at their ends only.
    let cuts: Vec<Point> = dots.iter().map(|d| d.0).chain(st.iter().flat_map(|p| [p.a(), p.b()])).collect();
    let mut by_cell: HashMap<(i64, i64), Vec<Point>> = HashMap::new();
    for c in &cuts {
        by_cell.entry(((c[0] / CELL).floor() as i64, (c[1] / CELL).floor() as i64)).or_default().push(*c);
    }
    let mut parts = Vec::new();
    for p in &st {
        let mut at: Vec<f64> = Grid::cells(p).filter_map(|c| by_cell.get(&c)).flatten().filter(|c| p.inside(**c)).map(|c| p.along(*c).0).collect();
        at.extend([p.from, p.to]);
        at.sort_by(f64::total_cmp);
        at.dedup();
        parts.extend(at.windows(2).filter(|w| w[1] - w[0] >= TOUCH).map(|w| Piece { from: w[0], to: w[1], ..p.clone() }));
    }
    let st = parts;
    out.wires = st.iter().map(|p| Wire { a: p.a().map(r3), b: p.b().map(r3), width: p.width, color: p.color, dashed: !p.dash.is_empty(), paths: p.paths.clone(), number: None, texts: Vec::new(), graphic: false }).collect();

    let near = |c: (i64, i64), set: &HashSet<(i64, i64)>| around(c).any(|c| set.contains(&c));
    let mut told: HashSet<(bool, usize, usize)> = HashSet::new();
    let mut may_join = |i: usize, j: usize, p: Point, findings: &mut Vec<Finding>| {
        let c = cell(p);
        let mut doubt = |pair: (bool, usize, usize), text: &str| {
            if told.insert(pair) {
                findings.push(Finding { doubt: Doubt::Connection, at: p.map(r3), text: text.to_string() });
            }
        };
        if st[i].dash.is_empty() != st[j].dash.is_empty() && !(near(c, &style_ends[0]) && near(c, &style_ends[1])) {
            // A conductor ending on a dashed line: the edge of a location box, not a branch.
            doubt((true, i.min(j), i.max(j)), "A solid and a dashed line meet without a dot; they are not connected");
            return false;
        }
        let pairs: Vec<(usize, usize)> = st[i].paths.iter().flat_map(|a| st[j].paths.iter().map(move |b| (*a.min(b), *a.max(b)))).filter(|p| shared.contains(p)).collect();
        let ends = |q: usize| path_ends.get(&q).is_some_and(|e| near(c, e));
        if pairs.iter().all(|(a, b)| ends(*a) && ends(*b)) {
            return true;
        }
        for (a, b) in pairs {
            doubt((false, a, b), "Wires lie on top of each other; they are not connected here");
        }
        false
    };

    // Ends and dots at one place.
    let marks: Vec<(Point, Option<usize>)> = st.iter().enumerate().flat_map(|(k, p)| [(p.a(), Some(k)), (p.b(), Some(k))]).chain(dots.iter().map(|d| (d.0, None))).collect();
    let mut cells: HashMap<(i64, i64), Vec<usize>> = HashMap::new();
    for (n, m) in marks.iter().enumerate() {
        cells.entry(cell(m.0)).or_default().push(n);
    }
    let mut same = Union::new(marks.len());
    for (n, m) in marks.iter().enumerate() {
        for o in around(cell(m.0)).filter_map(|c| cells.get(&c)).flatten() {
            if *o > n && dist(marks[*o].0, m.0) <= TOUCH {
                same.join(n, *o);
            }
        }
    }
    let mut places: BTreeMap<usize, (BTreeSet<usize>, bool)> = BTreeMap::new();
    for (n, m) in marks.iter().enumerate() {
        let place = places.entry(same.find(n)).or_default();
        match m.1 {
            Some(k) => {
                place.0.insert(k);
            }
            None => place.1 = true,
        }
    }
    let mut places: Vec<(Point, Vec<usize>, bool)> = places.into_iter().map(|(n, (ids, dot))| (marks[n].0, ids.into_iter().collect(), dot)).collect();
    places.sort_by(|a, b| a.0[1].total_cmp(&b.0[1]).then(a.0[0].total_cmp(&b.0[0])));
    let dir = |p: &Piece, at: Point| {
        let from = (p.along(at).0 - p.from).abs() <= TOUCH;
        match (p.level, from) {
            (true, true) => Dir::Right,
            (true, false) => Dir::Left,
            (false, true) => Dir::Down,
            (false, false) => Dir::Up,
        }
    };
    let unclear = "Ends of wires meet at a crossing without a dot; they are not connected";
    let mut union = Union::new(st.len());
    for (p, ids, dot) in places {
        let at = p.map(r3);
        if ids.is_empty() {
            out.findings.push(Finding { doubt: Doubt::Connection, at, text: "A dot without the end of a wire".to_string() });
            continue;
        }
        if ids.len() == 1 && !dot {
            out.ends.push(End { wire: ids[0], at, dir: dir(&st[ids[0]], p) });
            continue;
        }
        if !dot && ids.iter().map(|i| dir(&st[*i], p)).collect::<HashSet<_>>().len() == 4 {
            // Drawn like a crossing: only the straight pairs are joined.
            for level in [true, false] {
                let row: Vec<usize> = ids.iter().copied().filter(|i| st[*i].level == level).collect();
                for w in row.windows(2) {
                    union.join(w[0], w[1]);
                }
            }
            out.crossings.push((at, ids));
            out.findings.push(Finding { doubt: Doubt::Connection, at, text: unclear.to_string() });
            continue;
        }
        for (n, &i) in ids.iter().enumerate() {
            for &j in &ids[n + 1..] {
                if dot || may_join(i, j, p, &mut out.findings) {
                    union.join(i, j);
                }
            }
        }
        let kind = match ids.len() {
            _ if dot => NodeKind::Dot,
            2 if st[ids[0]].level == st[ids[1]].level => NodeKind::Straight,
            2 => NodeKind::Corner,
            _ => NodeKind::Branch,
        };
        out.nodes.push(Node { at, kind, wires: ids });
    }

    let grid = Grid::new(&st);
    for (i, h) in st.iter().enumerate().filter(|p| p.1.level) {
        for (j, v) in grid.near(h).into_iter().map(|j| (j, &st[j])).filter(|p| !p.1.level) {
            let p = [v.at, h.at];
            if h.inside(p) && v.inside(p) {
                out.crossings.push((p.map(r3), vec![i, j]));
                if drawn.get(&cell(p)) == Some(&[true, true]) {
                    out.findings.push(Finding { doubt: Doubt::Connection, at: p.map(r3), text: unclear.to_string() });
                }
            }
        }
    }

    let mut nets: BTreeMap<usize, usize> = BTreeMap::new();
    for i in 0..st.len() {
        let root = union.find(i);
        let n = *nets.entry(root).or_insert_with(|| {
            out.nets.push(Net { wires: Vec::new(), ends: Vec::new(), real: true });
            out.nets.len() - 1
        });
        out.nets[n].wires.push(i);
        out.net_of.push(n);
    }
    for e in &out.ends {
        out.nets[out.net_of[e.wire]].ends.push(e.at);
    }
    numbers(texts, &st, &mut out);
    out
}

/// Gives the wires their numbers: a short text along exactly one wire next to it. A wire with
/// different ones gets none.
fn numbers(texts: &[Text], st: &[Piece], out: &mut Wiring) {
    let mut found: BTreeMap<usize, BTreeMap<String, Vec<usize>>> = BTreeMap::new();
    for (id, t) in texts.iter().enumerate() {
        let s = t.text.trim();
        if s.is_empty() || s.chars().count() > NUMBER_LENGTH || s.contains(' ') || s.starts_with(['-', '=', '+', ':', '/']) || !t.sure {
            continue;
        }
        let (sin, cos) = t.angle.to_radians().sin_cos();
        let m = [t.at[0] + cos * t.width / 2.0 + sin * t.size * 0.35, t.at[1] + sin * t.width / 2.0 - cos * t.size * 0.35];
        let level = if sin.abs() < 0.02 {
            true
        } else if cos.abs() < 0.02 {
            false
        } else {
            continue;
        };
        let mut fits = st.iter().enumerate().filter(|(_, p)| {
            let (along, across) = p.along(m);
            let d = (across - p.at).abs();
            p.level == level && p.from - 0.5 <= along && along <= p.to + 0.5 && d > 0.0 && d <= NUMBER_DISTANCE
        });
        if let (Some((k, _)), None) = (fits.next(), fits.next()) {
            found.entry(k).or_default().entry(s.to_string()).or_default().push(id);
        }
    }
    for (k, by) in found {
        let w = &mut out.wires[k];
        if by.len() == 1 {
            for (s, ids) in by {
                w.number = Some(s);
                w.texts = ids;
            }
            continue;
        }
        let list = by.into_keys().collect::<Vec<_>>().join(", ");
        let at = [r3((w.a[0] + w.b[0]) / 2.0), r3((w.a[1] + w.b[1]) / 2.0)];
        out.findings.push(Finding { doubt: Doubt::Number, at, text: format!("A wire with several numbers; none is taken over: {list}") });
    }
}

/// The extent of a net, to hundredths of a millimetre.
pub fn extent(n: &Net, wires: &[Wire]) -> crate::page::Rect {
    crate::page::bounds(n.wires.iter().flat_map(|k| [wires[*k].a, wires[*k].b])).unwrap_or_default().map(|v| round_to(v, 2))
}

#[cfg(test)]
mod tests;
