//! Writes a source as a project.
//!
//! The program joins connection points at one place, wires at their ends, and interruptions of one name. So a
//! placement whose points would lie on those of another net is moved where the source allows it, and a connection the
//! source does not draw gets a wire only on a way that touches no other net; else two interruptions stand for it.

mod connections;
mod junctions;
mod nets;
mod pages;
mod frames;
mod path;
mod records;
mod sheet;
mod targets;
mod tees;

use crate::model::{Connection, Definition, Function, Node, Placement, Point, Source};
use crate::union::Union;
use openecraft_core::geom::P;
use openecraft_core::model::{Page, Project};
use std::collections::{BTreeMap, HashMap};

/// A place on a sheet in hundredths of a millimetre, what the program tells places apart by.
pub(crate) type At = (i64, i64);

/// The symbol of an interruption that stands for a wire the source does not draw.
pub const INTERRUPTION: &str = "import_interruption";

/// Hundredths of a millimetre, a half to the even one as the decimal text of the number rounds.
pub(crate) fn hundredths(v: f64) -> i64 {
    let scaled = v * 100.0;
    if (scaled - scaled.floor() - 0.5).abs() > 1e-6 {
        return scaled.round() as i64;
    }
    (format!("{v:.2}").parse::<f64>().unwrap_or(v) * 100.0).round() as i64
}

pub(crate) fn at(q: Point) -> At {
    (hundredths(q.0), hundredths(q.1))
}

pub(crate) fn mm(v: i64) -> f64 {
    v as f64 / 100.0
}

pub(crate) fn place(q: At) -> P {
    P { x: mm(q.0) as f32, y: mm(q.1) as f32 }
}

pub(crate) fn key(q: P) -> At {
    ((f64::from(q.x) * 100.0).round() as i64, (f64::from(q.y) * 100.0).round() as i64)
}

/// The middle between two places.
fn middle(a: P, b: P) -> P {
    let half = |a: i64, b: i64| hundredths((mm(a) + mm(b)) / 2.0);
    let (a, b) = (key(a), key(b));
    place((half(a.0, b.0), half(a.1, b.1)))
}

/// `src` as a project, with what was written how.
pub fn project(src: &Source) -> Result<(Project, Counts), String> {
    let mut w = Writer::new(src);
    w.write_pages();
    let prj = w.records()?;
    Ok((prj, w.counts))
}

struct Placed<'a> {
    placement: &'a Placement,
    definition: Option<&'a Definition>,
}

/// What the source has and how it was written, by a short name.
pub type Counts = BTreeMap<&'static str, usize>;

/// An interruption at the one end of a connection whose other end is on no page.
struct Single {
    page: usize,
    symbol: usize,
    net: usize,
    /// The placement without a place.
    other: String,
}

pub(crate) struct Writer<'a> {
    src: &'a Source,
    next_id: u64,
    nets: Union<Node>,
    /// The placements in the order of the source.
    order: Vec<&'a str>,
    placed: HashMap<&'a str, Placed<'a>>,
    pub pages: Vec<Page>,
    /// The connection points with a place, in the order they got it.
    pins: Vec<Node>,
    /// The page of a connection point and its place there.
    pin_at: HashMap<Node, (usize, At)>,
    /// The page and the number of the symbol of a placement.
    symbol_of: HashMap<&'a str, (usize, usize)>,
    /// The connection of the source a wire draws.
    wire_source: HashMap<u64, String>,
    names: HashMap<usize, String>,
    /// What the project has no field for, by kind and object of the source.
    kept: BTreeMap<&'static str, serde_json::Map<String, serde_json::Value>>,
    singles: Vec<Single>,
    /// Data of connections of the source without a wire that could hold them, with the reason.
    pub without_wire: Vec<(&'static str, &'a Connection)>,
    pub counts: Counts,
    uses_interruption: bool,
}

impl<'a> Writer<'a> {
    pub fn new(src: &'a Source) -> Writer<'a> {
        let mut w = Writer {
            src,
            next_id: 1,
            nets: Union::default(),
            order: Vec::new(),
            placed: HashMap::new(),
            pages: Vec::new(),
            pins: Vec::new(),
            pin_at: HashMap::new(),
            symbol_of: HashMap::new(),
            wire_source: HashMap::new(),
            names: HashMap::new(),
            kept: BTreeMap::new(),
            singles: Vec::new(),
            without_wire: Vec::new(),
            counts: Counts::new(),
            uses_interruption: false,
        };
        w.source_nets();
        w
    }

    pub fn write_pages(&mut self) {
        self.write_sheets();
        self.write_connections();
        self.scope_singles();
        self.shape_junctions();
        if self.src.drawn_targets_by_net {
            self.follow_drawn_nets();
        }
    }

    fn id(&mut self) -> u64 {
        self.next_id += 1;
        self.next_id - 1
    }

    fn count(&mut self, what: &'static str) {
        *self.counts.entry(what).or_default() += 1;
    }

    fn definition(&self, placement: &str) -> Option<&'a Definition> {
        self.placed.get(placement).and_then(|p| p.definition)
    }

    fn is_interruption(&self, placement: &str) -> bool {
        self.definition(placement).is_some_and(|d| d.function == Function::Interruption)
    }

    /// Device and connection point as the source names them.
    fn point_name(&self, node: &Node) -> Option<(String, String)> {
        let Placed { placement, definition } = self.placed.get(node.0.as_str())?;
        let d = (*definition)?;
        if placement.tag.is_empty() || !has_tag(d.function) {
            return None;
        }
        if d.function == Function::Terminal {
            return Some((placement.tag.clone(), placement.label.clone()));
        }
        let own = placement.pin_names.get(node.1).map(|n| n.trim()).filter(|n| !n.is_empty());
        let name = own.or_else(|| d.pins.get(node.1).map(|q| q.name.as_str()).filter(|n| !n.is_empty()));
        Some((placement.tag.clone(), name.map_or_else(|| (node.1 + 1).to_string(), str::to_owned)))
    }
}

fn has_tag(f: Function) -> bool {
    !matches!(f, Function::Junction | Function::Potential | Function::Interruption | Function::Graphic)
}

#[cfg(test)]
mod tests;
