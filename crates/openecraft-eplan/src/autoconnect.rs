//! Connections of a project that has none: they follow from where the connection points of the symbols are, and
//! which way they point.
//!
//! From each point, in each direction it has, the nearest point on this line is its partner when it points back. Corners
//! and T-pieces lead on to their other points. A symbol that is not in the libraries may stand in between: nothing is
//! connected across it.

#[cfg(test)]
mod tests;

use crate::eod::{Prop, Record, Table};
use crate::graphics::place;
use crate::project::{symbol, Connection, End, EndKind, Project, Props, SymbolRef};
use crate::symbols::{own_points, Libraries, Pin};
use std::collections::{BTreeMap, HashMap, HashSet};

/// How far beside a line a point may be.
const NEAR: f64 = 0.01;
/// Directions of points with the way they go, y up; the opposite one has the other number.
const WAYS: [(i64, i64, f64, f64); 4] = [(1, 4, 0.0, 1.0), (2, 8, 1.0, 0.0), (4, 1, 0.0, -1.0), (8, 2, -1.0, 0.0)];
/// Kinds of pages that are evaluated: schematics with all wires and with one line.
const EVALUATED: [i64; 2] = [1, 2];
/// Library of the corners and T-pieces, and the symbol there that breaks a line.
const SPECIAL: &str = "special.sdb";
const BREAK: &str = "ACBP";
/// Corners and T-pieces a connection goes through, at most.
const WAY: usize = 500;

/// Classes of objects.
const POTENTIAL: u16 = 93;
const INTERRUPTION: u16 = 70;
const CONDUCTOR: u16 = 59;
const FUNCTIONS: [u16; 4] = [17, 88, 180, 183];
const JOINT: u16 = 42;
/// A line drawn between two places, with points of its own.
const LINE: u16 = 33;
const BUNDLES: [u16; 2] = [130, 131];
/// A branch at the end of another connection.
const BRANCH: u16 = 231;

/// A connection point on a page.
#[derive(Clone, Copy, Debug)]
struct Point {
    object: usize,
    /// Its number in the symbol.
    pin: usize,
    at: (f64, f64),
    direction: i64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Role {
    /// A connection ends here.
    End,
    /// A connection goes on to other points of the same symbol.
    Through,
    /// Nothing is connected.
    Break,
}

struct Object {
    class: u16,
    id: u32,
    role: Role,
    points: Vec<usize>,
}

/// What was found.
#[derive(Debug, Default)]
pub struct Found {
    pub connections: Vec<Connection>,
    /// The way of each of them on its page, from end to end.
    pub ways: Vec<Vec<(f64, f64)>>,
    /// Pages with symbols that are in no library, and how many.
    pub unknown: BTreeMap<u32, usize>,
    /// Lines not connected as such a symbol is in between.
    pub blocked: BTreeMap<u32, usize>,
}

/// A point that says something about the line it is on.
struct Definition {
    class: u16,
    id: u32,
    at: (f64, f64),
}

#[derive(Default)]
struct Sheet {
    objects: Vec<Object>,
    points: Vec<Point>,
    unknown: Vec<(f64, f64)>,
    definitions: Vec<Definition>,
}

/// The connections of the drawing.
pub fn connections(project: &Project, instances: &Table, libraries: &Libraries) -> Found {
    let mut sheets: BTreeMap<u32, Sheet> = BTreeMap::new();
    let mut points: HashMap<SymbolRef, Option<(Vec<Pin>, bool)>> = HashMap::new();
    let tables = ["Function", "IPoint", "Potential"].into_iter().filter_map(|t| project.tables.get(t));
    for r in tables.chain([instances]).flat_map(|t| &t.records) {
        let Some((page, at, p)) = placed(project, r) else { continue };
        let sheet = sheets.entry(page).or_default();
        if r.class == CONDUCTOR {
            sheet.definitions.push(Definition { class: r.class, id: r.id, at });
            continue;
        }
        if r.class == LINE {
            sheet.add(r, at, &line(own_points(p)), false);
            continue;
        }
        let wanted = symbol(p);
        if wanted.library.is_none() && wanted.symbol.is_none() {
            continue;
        }
        let known = points.entry(wanted).or_insert_with(|| {
            let v = libraries.variant(wanted)?;
            Some((libraries.points(v)?, libraries.all[v.library].name == SPECIAL && libraries.name(v) == BREAK))
        });
        let Some((pins, breaks)) = known else {
            sheet.unknown.push(at);
            continue;
        };
        sheet.add(r, at, pins, *breaks);
    }
    let mut out = Found::default();
    for (page, sheet) in sheets {
        sheet.connect(page, &mut out);
    }
    out
}

/// The page and the place of an object on an evaluated page.
fn placed<'a>(project: &Project, r: &'a Record) -> Option<(u32, (f64, f64), &'a [Prop])> {
    let p = r.props.as_deref()?;
    let page = p.named(0xEBF2)?;
    let kind = project.pages.get(page)?.kind.unwrap_or(1);
    EVALUATED.contains(&kind).then_some(())?;
    Some((page, place(p)?, p))
}

/// The two ends of a drawn line. Those of a level one point away from each other, though the file says up and down; at a
/// slanted one nothing else is known.
fn line(mut points: Vec<Pin>) -> Vec<Pin> {
    if let [a, b] = &mut points[..] {
        let (x, y) = (b.pos.0 - a.pos.0, b.pos.1 - a.pos.1);
        if y.abs() <= NEAR && x.abs() > NEAR {
            (a.direction, b.direction) = if x > 0.0 { (8, 2) } else { (2, 8) };
        }
    }
    points
}

impl Sheet {
    fn add(&mut self, r: &Record, at: (f64, f64), pins: &[Pin], breaks: bool) {
        let object = self.objects.len();
        let mut points = Vec::new();
        for (pin, p) in pins.iter().enumerate().filter(|(_, p)| p.direction != 0) {
            points.push(self.points.len());
            self.points.push(Point { object, pin, at: (at.0 + p.pos.0, at.1 + p.pos.1), direction: p.direction });
        }
        let role = match r.class {
            _ if breaks => Role::Break,
            JOINT | LINE | BRANCH => Role::Through,
            POTENTIAL if points.len() > 1 => Role::Through,
            _ => Role::End,
        };
        if r.class == POTENTIAL {
            self.definitions.push(Definition { class: r.class, id: r.id, at });
        }
        self.objects.push(Object { class: r.class, id: r.id, role, points });
    }

    /// The point a line from this one leads to.
    fn partner(&self, from: usize, way: (i64, i64, f64, f64)) -> Option<Result<usize, ()>> {
        let (a, (_, back, ux, uy)) = (&self.points[from], way);
        let along = |x: f64, y: f64| (x - a.at.0) * ux + (y - a.at.1) * uy;
        let beside = |x: f64, y: f64| ((x - a.at.0) * uy - (y - a.at.1) * ux).abs() > NEAR;
        let mut best: Option<(f64, usize)> = None;
        for (i, b) in self.points.iter().enumerate().filter(|(_, b)| b.object != a.object) {
            let (d, faces) = (along(b.at.0, b.at.1), b.direction & back != 0);
            // A point at the same place is on every line: only one that points back counts.
            if d < -NEAR || beside(b.at.0, b.at.1) || (d.abs() <= NEAR && !faces) {
                continue;
            }
            // Of several at one place one that points back, and of these a bundle: it is put on the end of its lines.
            let rank = |i: usize| (self.points[i].direction & back != 0, BUNDLES.contains(&self.objects[self.points[i].object].class));
            let better = best.is_none_or(|(e, j)| d < e - NEAR || ((d - e).abs() <= NEAR && rank(i) > rank(j)));
            if better {
                best = Some((d, i));
            }
        }
        let (d, i) = best?;
        let b = &self.points[i];
        if b.direction & back == 0 || self.objects[b.object].role == Role::Break {
            return None;
        }
        let between = |&(x, y): &(f64, f64)| !beside(x, y) && (NEAR..d - NEAR).contains(&along(x, y));
        Some(if self.unknown.iter().any(between) { Err(()) } else { Ok(i) })
    }

    fn connect(&self, page: u32, out: &mut Found) {
        if !self.unknown.is_empty() {
            out.unknown.insert(page, self.unknown.len());
        }
        let mut lines: HashMap<usize, Vec<usize>> = HashMap::new();
        for (i, p) in self.points.iter().enumerate().filter(|(_, p)| self.objects[p.object].role != Role::Break) {
            for way in WAYS.into_iter().filter(|w| p.direction & w.0 != 0) {
                match self.partner(i, way) {
                    Some(Ok(j)) => {
                        for (a, b) in [(i, j), (j, i)] {
                            let to = lines.entry(a).or_default();
                            if !to.contains(&b) {
                                to.push(b);
                            }
                        }
                    }
                    Some(Err(())) => *out.blocked.entry(page).or_default() += 1,
                    None => {}
                }
            }
        }
        let mut known: HashSet<(usize, usize)> = HashSet::new();
        for i in (0..self.points.len()).filter(|&i| self.objects[self.points[i].object].role == Role::End) {
            let mut ways: Vec<Vec<usize>> = vec![vec![i]];
            let mut seen: HashSet<usize> = HashSet::new();
            let mut steps = 0;
            while let Some(way) = ways.pop() {
                let from = way[way.len() - 1];
                for &to in lines.get(&from).into_iter().flatten().filter(|&&to| !way.contains(&to)) {
                    let target = &self.points[to];
                    let mut way = way.clone();
                    way.push(to);
                    if self.objects[target.object].role == Role::End {
                        if to != i && known.insert((i.min(to), i.max(to))) {
                            out.connections.push(self.connection(page, &way));
                            out.ways.push(way.iter().map(|&p| self.points[p].at).collect());
                        }
                        continue;
                    }
                    steps += 1;
                    if !seen.insert(to) || steps > WAY {
                        continue;
                    }
                    for next in self.leads_to(to) {
                        let mut way = way.clone();
                        way.push(next);
                        ways.push(way);
                    }
                }
            }
        }
    }

    /// The points of a corner, T-piece or crossing a line that comes to this one goes on from: the first point is the
    /// source of the others.
    fn leads_to(&self, point: usize) -> Vec<usize> {
        let points = &self.objects[self.points[point].object].points;
        let Some(i) = points.iter().position(|&p| p == point) else { return Vec::new() };
        let to: &[usize] = match (points.len(), i) {
            (2, 0) => &[1],
            (2, 1) => &[0],
            (3, 0) => &[1, 2],
            (3, _) => &[0],
            (4, 0) => &[1, 2],
            (4, 1) => &[0, 3],
            (4, 2) => &[0],
            (4, 3) => &[1],
            _ => &[],
        };
        to.iter().map(|&k| points[k]).collect()
    }

    fn end(&self, point: usize) -> End {
        let p = &self.points[point];
        let o = &self.objects[p.object];
        let kind = match o.class {
            POTENTIAL => EndKind::Potential,
            INTERRUPTION => EndKind::Interruption,
            c if FUNCTIONS.contains(&c) => EndKind::Function,
            c => EndKind::Other(c),
        };
        End { kind, id: o.id, pin: p.pin as i64 }
    }

    /// The connection along these points, with what the points on it say.
    fn connection(&self, page: u32, way: &[usize]) -> Connection {
        let mut out = Connection { readable: true, page: Some(page), ends: [self.end(way[0]), self.end(way[way.len() - 1])].map(Some), ..Default::default() };
        for line in way.windows(2).filter(|l| self.points[l[0]].object != self.points[l[1]].object) {
            let (a, b) = (self.points[line[0]].at, self.points[line[1]].at);
            for d in self.definitions.iter().filter(|d| on(d.at, a, b)) {
                let all = if d.class == CONDUCTOR { &mut out.conductors } else { &mut out.points };
                if !all.contains(&d.id) {
                    all.push(d.id);
                }
            }
        }
        for e in out.ends.iter().flatten().filter(|e| e.kind == EndKind::Potential) {
            if !out.points.contains(&e.id) {
                out.points.push(e.id);
            }
        }
        out.conductor = out.conductors.first().copied();
        out
    }
}

/// Whether a point is on the line between two others or at one of them.
fn on(p: (f64, f64), a: (f64, f64), b: (f64, f64)) -> bool {
    let inside = |p: f64, a: f64, b: f64| (a.min(b) - NEAR..=a.max(b) + NEAR).contains(&p);
    let length = (b.0 - a.0).hypot(b.1 - a.1).max(1.0);
    inside(p.0, a.0, b.0) && inside(p.1, a.1, b.1) && ((b.0 - a.0) * (p.1 - a.1) - (b.1 - a.1) * (p.0 - a.0)).abs() <= NEAR * length
}
