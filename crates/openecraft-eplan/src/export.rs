//! An export archive (`.epdz`) as the content of a project, for [`openecraft_import`].
//!
//! The drawing of a page has the symbols and wires, the database what they are. Nothing joins the two but the number of
//! a function and the names of the ends of a connection (`-X1:3`): which end of a wire is which connection point follows
//! from the text beside it and from the list of connections. Where neither settles it, nothing is joined.

mod connections;
mod data;
mod devices;
mod names;
mod page;
mod spaces;
mod wires;
#[cfg(test)]
mod tests;

use crate::archive::Files;
use openecraft_import::union::Union;
use crate::manifest::{Function, Manifest};
use crate::report::Report;
use crate::svg::Id;
use openecraft_import::model::{Node, Source};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use wires::Ways;

/// Classes of objects.
const FUNCTION: u32 = 17;
const INTERRUPTION: u32 = 70;
/// Category of a terminal.
const TERMINAL: u32 = 100;
/// Points of a drawing that are nearer than this are one (mm).
const NEAR: f64 = 0.02;

/// A point of a drawing, in steps of [`NEAR`].
type Key = (i64, i64);
/// A device and the name of a connection point; for each point of a terminal its strip and its number.
type Named = (String, String);

fn key(p: [f64; 2]) -> Key {
    ((p[0] / NEAR).round() as i64, (p[1] / NEAR).round() as i64)
}

/// The content of an export archive.
pub fn read(bytes: &[u8], name: &str) -> Result<Source, String> {
    let files = Files::read(bytes)?;
    let manifest = Manifest::read(&files)?;
    let mut export = Export::new(&files, &manifest);
    export.out.name = [manifest.project_name.as_str(), name].into_iter().find(|n| !n.trim().is_empty()).unwrap_or("EPLAN").trim().to_string();
    export.run();
    Ok(export.finish())
}

/// The strip and the number of a terminal.
fn terminal(f: &Function) -> Option<Named> {
    let (strip, number) = f.tag.rsplit_once(':').filter(|_| f.class == FUNCTION && f.definition[0] == TERMINAL)?;
    Some((strip.to_string(), if f.terminal.is_empty() { number.to_string() } else { f.terminal.clone() }))
}

/// The device of a function, else its full tag.
fn device(f: &Function) -> &str {
    if f.device.is_empty() { &f.tag } else { &f.device }
}

/// Reads the names of the ends of connections.
struct Ends<'a> {
    devices: HashSet<&'a str>,
    terminals: HashSet<&'a str>,
}

impl Ends<'_> {
    /// The longest device the text begins with, and the connection point behind it.
    fn read(&self, end: &str) -> Named {
        let end = end.trim();
        let split = end.rmatch_indices(':').map(|(i, _)| (&end[..i], &end[i + 1..])).find(|(tag, _)| self.devices.contains(tag));
        let (tag, point) = split.or_else(|| end.split_once(':')).unwrap_or((end, ""));
        let first = point.split(':').next().unwrap_or_default();
        let is_terminal = self.terminals.contains(format!("{tag}:{first}").as_str());
        (tag.to_string(), if is_terminal { first } else { point }.to_string())
    }
}

/// An interruption with a wire.
struct Broken {
    page: usize,
    at: Key,
    label: String,
    /// Where it is, as the cross reference of another one names it.
    place: String,
    /// The cross reference it shows.
    shows: String,
}

/// The functions both ends of a connection are at, where names do not say it.
type Chosen = Option<[Option<String>; 2]>;

struct Export<'a> {
    files: &'a Files,
    m: &'a Manifest,
    out: Source,
    report: Report,
    by_id: HashMap<Id, usize>,
    by_row: HashMap<i64, usize>,
    /// The ends of each connection that has two.
    ends: Vec<Option<[Named; 2]>>,
    /// Names of connection points the connections have at each device, and the other ends at each point.
    listed: BTreeMap<String, BTreeSet<String>>,
    partners: HashMap<Named, Vec<Named>>,
    /// The names of `listed` no function has.
    only_listed: HashMap<String, BTreeSet<String>>,
    /// The net of a point by the connections.
    net_of: HashMap<Named, usize>,
    /// Names several terminals have, that no connection of the source joins, with their functions.
    ambiguous: BTreeMap<Named, BTreeSet<String>>,
    /// Definitions and frames by what they are made of.
    definitions: HashMap<String, String>,
    frames: HashMap<String, String>,
    /// Placements by the name of the connection point.
    places: BTreeMap<Named, Vec<Node>>,
    /// Sheet and place of each connection point.
    point_at: HashMap<Node, (usize, Key)>,
    /// What the drawing joins.
    joined: Union<Node>,
    labels: BTreeMap<String, Vec<Node>>,
    broken: Vec<Broken>,
    /// Joined connection points of terminals and the like on each sheet.
    bridges: HashMap<usize, Vec<(Key, Key)>>,
    ways: Vec<Ways>,
    /// Connections whose way is drawn, and those whose number is shown already.
    drawn: HashSet<usize>,
    numbered: HashSet<usize>,
    chosen: HashMap<usize, Chosen>,
}

impl<'a> Export<'a> {
    fn new(files: &'a Files, m: &'a Manifest) -> Export<'a> {
        let read = Ends {
            devices: m.functions.iter().map(|f| f.device.as_str()).filter(|d| !d.is_empty()).collect(),
            terminals: m.functions.iter().filter(|f| terminal(f).is_some()).map(|f| f.tag.as_str()).collect(),
        };
        let ends: Vec<_> = m.connections.iter().map(|c| (!c.from.trim().is_empty() && !c.to.trim().is_empty()).then(|| [read.read(&c.from), read.read(&c.to)])).collect();
        let mut listed: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
        let mut partners: HashMap<Named, Vec<Named>> = HashMap::new();
        let mut nets: Union<Named> = Union::default();
        let mut own: HashMap<&Named, usize> = HashMap::new();
        for [a, b] in ends.iter().flatten() {
            nets.join(a, b);
            if a == b {
                *own.entry(a).or_default() += 1;
            }
            for (x, y) in [(a, b), (b, a)].into_iter().filter(|p| !p.0.1.is_empty()) {
                listed.entry(x.0.clone()).or_default().insert(x.1.clone());
                partners.entry(x.clone()).or_default().push(y.clone());
            }
        }
        let net_of = ends.iter().flatten().flatten().map(|n| (n.clone(), nets.root(n))).collect();
        let mut only_listed: HashMap<String, BTreeSet<String>> = listed.iter().map(|(d, n)| (d.clone(), n.clone())).collect();
        let mut functions: BTreeMap<Named, BTreeSet<String>> = BTreeMap::new();
        for f in &m.functions {
            if let Some(names) = only_listed.get_mut(&f.device) {
                f.points.iter().for_each(|p| {
                    names.remove(p);
                });
            }
            if let Some(t) = terminal(f) {
                functions.entry(t).or_default().insert(format!("F{}", f.row));
            }
        }
        only_listed.retain(|_, names| !names.is_empty());
        functions.retain(|name, of| of.len() > 1 && own.get(name).copied().unwrap_or_default() < of.len() - 1);
        Export {
            files,
            m,
            // The source draws no point where wires meet and does not say which way they lead there: its connections do.
            out: Source { format: "epdz".into(), parts_by_function: true, tees_from_connections: true, confirmed_tees_only: true, ..Default::default() },
            report: Report::default(),
            by_id: m.functions.iter().enumerate().map(|(i, f)| ((f.class, f.number), i)).collect(),
            by_row: m.functions.iter().enumerate().map(|(i, f)| (f.row, i)).collect(),
            ends,
            listed,
            partners,
            only_listed,
            net_of,
            ambiguous: functions,
            definitions: HashMap::new(),
            frames: HashMap::new(),
            places: BTreeMap::new(),
            point_at: HashMap::new(),
            joined: Union::default(),
            labels: BTreeMap::new(),
            broken: Vec::new(),
            bridges: HashMap::new(),
            ways: Vec::new(),
            drawn: HashSet::new(),
            numbered: HashSet::new(),
            chosen: HashMap::new(),
        }
    }

    fn run(&mut self) {
        self.pages();
        for nodes in self.labels.values() {
            nodes[1..].iter().for_each(|n| self.joined.join(&nodes[0], n));
        }
        self.names_across_sheets();
        self.ways_across_sheets();
        self.connections();
        self.potentials();
        self.parts();
        self.cables();
        self.strips();
        self.spaces();
        self.data();
    }

    fn finish(mut self) -> Source {
        self.out.losses = self.report.losses();
        self.out
    }

    /// The object of a group of a drawing.
    fn function(&self, id: Id) -> Option<&'a Function> {
        self.by_id.get(&id).map(|&i| &self.m.functions[i])
    }

    /// The function a placement shows.
    fn shown(&self, node: &Node) -> String {
        let page = self.point_at.get(node).map(|at| at.0);
        page.and_then(|p| self.out.pages[p].placements.iter().find(|q| q.id == node.0)).map(|q| q.function.clone()).filter(|f| !f.is_empty()).unwrap_or_else(|| node.0.clone())
    }
}
