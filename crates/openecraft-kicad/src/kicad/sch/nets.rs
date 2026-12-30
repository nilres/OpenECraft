//! What KiCad joins by names: labels, power symbols, the pins of sheets and buses.
//!
//! Wires join at their ends, at a junction, at a pin and at a label; two that only cross do not. A label joins its
//! sheet, a global one and a power symbol the project, the pin of a sheet symbol the hierarchical label in that sheet.
//! The lines themselves are joined again by the project; here they matter for the name of each net.

use super::files::{style, unescape, Files, Sheet};
use super::{given, point, points, Turn};
use crate::sexpr::Sexpr;
use openecraft_import::model::Point;
use openecraft_parts::natural_cmp;
use std::collections::{HashMap, HashSet};

/// Coordinates to compare: 0.0001 mm.
pub(super) type Grid = (i64, i64);

pub(super) fn grid(p: Point) -> Grid {
    ((p.0 * 1e4).round() as i64, (p.1 * 1e4).round() as i64)
}

/// `p` lies on the line `a`–`b`.
pub(super) fn on(p: Grid, a: Grid, b: Grid) -> bool {
    let inside = |p: i64, a: i64, b: i64| (a.min(b)..=a.max(b)).contains(&p);
    let (dx, dy) = ((b.0 - a.0) as i128, (b.1 - a.1) as i128);
    inside(p.0, a.0, b.0) && inside(p.1, a.1, b.1) && 2 * (dx * (p.1 - a.1) as i128 - dy * (p.0 - a.0) as i128).abs() <= dx.abs().max(dy.abs()).max(1)
}

/// A name and where it holds.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(super) enum Key {
    Global(String),
    /// On the sheet of this path.
    Local(String, String),
    /// Between the sheet of this path and its symbol.
    Sheet(String, String),
}

impl Key {
    pub fn of_label(kind: &str, path: &str, name: String) -> Key {
        match kind {
            "global_label" => Key::Global(name),
            "label" => Key::Local(path.into(), name),
            _ => Key::Sheet(path.into(), name),
        }
    }

    /// The name of a net without a better one.
    pub fn text(&self) -> String {
        match self {
            Key::Global(name) => name.clone(),
            Key::Local(path, name) => if path == "/" { name.clone() } else { format!("{path}{name}") },
            // Only the pin of a sheet without the label: a local label of that name is another net.
            Key::Sheet(path, name) => format!("{path}{name} (sheet pin)"),
        }
    }
}

/// Which name of a net counts: the lowest rank, then the highest sheet.
type Name = (u8, usize, String);

#[derive(Default)]
pub(super) struct Groups(Vec<usize>);

impl Groups {
    pub fn add(&mut self) -> usize {
        self.0.push(self.0.len());
        self.0.len() - 1
    }

    pub fn root(&self, mut i: usize) -> usize {
        while self.0[i] != i {
            i = self.0[i];
        }
        i
    }

    pub fn join(&mut self, a: usize, b: usize) {
        let (a, b) = (self.root(a), self.root(b));
        let (mut i, top) = (a.max(b), a.min(b));
        while self.0[i] != top {
            i = std::mem::replace(&mut self.0[i], top);
        }
    }
}

/// A pin all units of a symbol draw: sheet, reference, number and place.
type SharedPin = (String, String, String, Grid);
/// The reference and number of a shared pin with each place it is drawn at.
type DrawnPin = ((String, String), Vec<(SharedPin, usize)>);

#[derive(Default)]
pub(super) struct Nets {
    groups: Groups,
    /// Lines and points as drawn, without names.
    drawn: Groups,
    /// What is drawn at a point of a sheet.
    places: HashMap<(String, Grid), usize>,
    keys: HashMap<Key, usize>,
    /// Names of the global labels and power symbols on each sheet, without those a bus only has among its members.
    global: HashSet<(String, String)>,
    names: Vec<(usize, Name)>,
    best: HashMap<usize, Name>,
    shared: Vec<(SharedPin, usize)>,
    /// Pins that are no connection point where they are drawn.
    left: HashSet<SharedPin>,
    /// Pins without a connection inside that a line passes.
    pub open: Vec<String>,
    /// Shared pins wired to several nets.
    pub torn: Vec<String>,
}

/// The names of a net are written with `/` between the sheets only.
fn escaped(name: &str) -> String {
    name.replace('/', "{slash}")
}

impl Nets {
    pub fn of(files: &Files, sheets: &[Sheet]) -> Nets {
        let mut out = Nets::default();
        let aliases: HashMap<&str, Vec<&str>> = files.trees().flat_map(|t| t.children("bus_alias")).filter_map(|a| Some((a.arg(0)?, a.child("members")?.args().iter().filter_map(Sexpr::text).collect()))).collect();
        for sheet in sheets {
            out.sheet(files, sheet, &aliases);
        }
        // A label with the name of a global net on its sheet is at that net.
        let local: Vec<(usize, usize)> = out.keys.iter().filter_map(|(k, &i)| match k {
            Key::Local(path, name) if out.global.contains(&(path.clone(), name.clone())) => Some((i, *out.keys.get(&Key::Global(name.clone()))?)),
            _ => None,
        }).collect();
        local.into_iter().for_each(|(a, b)| out.groups.join(a, b));
        for (node, name) in std::mem::take(&mut out.names) {
            let root = out.groups.root(node);
            let better = out.best.get(&root).is_none_or(|b| (name.0, name.1).cmp(&(b.0, b.1)).then_with(|| natural_cmp(&name.2, &b.2)).then_with(|| name.2.cmp(&b.2)).is_lt());
            if better {
                out.best.insert(root, name);
            }
        }
        out.share();
        out
    }

    fn node(&mut self) -> usize {
        self.drawn.add();
        self.groups.add()
    }

    fn key(&mut self, key: Key) -> usize {
        if let Some(&i) = self.keys.get(&key) {
            return i;
        }
        let i = self.node();
        self.keys.insert(key, i);
        i
    }

    fn draw(&mut self, a: usize, b: usize) {
        self.groups.join(a, b);
        self.drawn.join(a, b);
    }

    fn named(&mut self, key: Key, rank: u8, sheet: &Sheet, name: &str) {
        let global = matches!(key, Key::Global(_));
        let node = self.key(key);
        self.names.push((node, (rank, sheet.path.matches('/').count(), if global { escaped(name) } else { sheet.path.clone() + &escaped(name) })));
    }

    /// A hierarchical label is the label of that name on its sheet too.
    fn hierarchical(&mut self, sheet: &Sheet, name: &str) {
        let (a, b) = (self.key(Key::Sheet(sheet.path.clone(), name.into())), self.key(Key::Local(sheet.path.clone(), name.into())));
        self.groups.join(a, b);
    }

    fn sheet(&mut self, files: &Files, sheet: &Sheet, aliases: &HashMap<&str, Vec<&str>>) {
        let mut lines: Vec<(Grid, Grid, usize)> = Vec::new();
        // What is at a point, without the lines that only pass it.
        let mut at: HashMap<Grid, Vec<usize>> = HashMap::new();
        for wire in sheet.tree.children("wire") {
            for w in points(wire).windows(2) {
                let (a, b, node) = (grid(w[0]), grid(w[1]), self.node());
                lines.push((a, b, node));
                at.entry(a).or_default().push(node);
                at.entry(b).or_default().push(node);
            }
        }
        for p in sheet.tree.children("junction").filter_map(|j| point(j.child("at"))) {
            let node = self.node();
            at.entry(grid(p)).or_default().push(node);
        }
        for (rank, kind) in ["global_label", "label", "hierarchical_label"].into_iter().enumerate() {
            for e in sheet.tree.children(kind) {
                let (Some(written), Some(p)) = (e.arg(0), point(e.child("at"))) else { continue };
                let name = unescape(written);
                if is_bus(&name) {
                    continue;
                }
                if rank == 2 {
                    self.hierarchical(sheet, &name);
                }
                if rank == 0 {
                    self.global.insert((sheet.path.clone(), name.clone()));
                }
                let key = Key::of_label(kind, &sheet.path, name);
                let node = self.node();
                let named = self.key(key.clone());
                self.groups.join(node, named);
                self.named(key, rank as u8, sheet, written);
                at.entry(grid(p)).or_default().push(node);
            }
        }
        let library = files.library(sheet);
        let mut open: Vec<(SharedPin, usize)> = Vec::new();
        for e in sheet.tree.children("symbol") {
            let (Some(lib), Some(turn)) = (library.of(e), Turn::of(e)) else { continue };
            let reference = files.reference(e, sheet);
            let (jumpers, mut numbered) = (lib.joined_pins(), Vec::new());
            for pin in lib.pins(reference.unit, style(e)) {
                let (node, p) = (self.node(), grid(turn.sheet(turn.local(pin.at))));
                if pin.open() && !lib.power {
                    open.push(((sheet.path.clone(), reference.name.clone(), pin.number.into(), p), node));
                    continue;
                }
                at.entry(p).or_default().push(node);
                if !jumpers.is_empty() {
                    numbered.push((pin.number, node));
                }
                let global = if lib.power { lib.power_net(&pin, &reference.value, sheet) } else { given(Some(pin.name)).filter(|_| pin.supply()) };
                if let Some(name) = global {
                    self.global.insert((sheet.path.clone(), name.into()));
                    let i = self.key(Key::Global(name.into()));
                    self.groups.join(node, i);
                    self.names.push((i, (0, 0, name.into())));
                }
                if pin.unit == 0 && !lib.power {
                    self.shared.push(((sheet.path.clone(), reference.name.clone(), pin.number.into(), p), node));
                }
            }
            for group in jumpers {
                let nodes: Vec<usize> = numbered.iter().filter(|(n, _)| group.contains(n)).map(|n| n.1).collect();
                nodes.windows(2).for_each(|w| self.groups.join(w[0], w[1]));
            }
        }
        for e in sheet.tree.children("sheet") {
            let path = sheet.below(e);
            for pin in e.children("pin") {
                let (Some(name), Some(p)) = (pin.arg(0).map(unescape), point(pin.child("at"))) else { continue };
                if is_bus(&name) {
                    continue;
                }
                let node = self.node();
                let key = self.key(Key::Sheet(path.clone(), name));
                self.groups.join(node, key);
                at.entry(grid(p)).or_default().push(node);
            }
        }
        for (&p, nodes) in &at {
            self.places.insert((sheet.path.clone(), p), nodes[0]);
            nodes[1..].iter().for_each(|&n| self.draw(nodes[0], n));
        }
        for &(a, b, line) in &lines {
            for (&p, nodes) in &at {
                if on(p, a, b) {
                    self.draw(line, nodes[0]);
                }
            }
        }
        // A line that only passes a pin without a connection inside does not lead to it.
        for (pin, node) in open {
            if let Some(here) = at.get_mut(&pin.3) {
                here.push(node);
            } else if lines.iter().any(|&(a, b, _)| on(pin.3, a, b)) {
                self.open.push(format!("-{}:{}", pin.1, pin.2));
                self.left.insert(pin);
            } else {
                at.insert(pin.3, vec![node]);
            }
        }
        // Whatever is at the mark of an open pin is not wired by it, but the pin is where KiCad has it.
        for p in sheet.tree.children("no_connect").filter_map(|n| point(n.child("at"))) {
            if let Some(&n) = at.get(&grid(p)).and_then(|n| n.first()) {
                let mark = self.node();
                self.draw(n, mark);
            }
        }
        self.buses(sheet, aliases);
    }

    /// The members of buses that are drawn together are one net each: by their place in a vector (`D[0..7]`), by
    /// their name in a group (`USB{DP DM}`).
    fn buses(&mut self, sheet: &Sheet, aliases: &HashMap<&str, Vec<&str>>) {
        let lines: Vec<(Grid, Grid)> = sheet.tree.children("bus").flat_map(|b| points(b).windows(2).map(|w| (grid(w[0]), grid(w[1]))).collect::<Vec<_>>()).collect();
        let mut buses = Groups::default();
        for (i, &(a, b)) in lines.iter().enumerate() {
            buses.add();
            for (j, &(c, d)) in lines[..i].iter().enumerate() {
                if on(a, c, d) || on(b, c, d) || on(c, a, b) || on(d, a, b) {
                    buses.join(i, j);
                }
            }
        }
        // The members at each bus with their nets, and whether a label names them.
        type Members = Vec<(Member, Key)>;
        let mut at: HashMap<usize, (Vec<Members>, bool)> = HashMap::new();
        let bus = |p: Option<Point>| p.and_then(|p| lines.iter().position(|&(a, b)| on(grid(p), a, b))).map(|i| buses.root(i));
        for (rank, kind) in ["global_label", "label", "hierarchical_label"].into_iter().enumerate() {
            for e in sheet.tree.children(kind) {
                let Some(all) = e.arg(0).and_then(|n| members(&unescape(n), aliases)) else { continue };
                let found = bus(point(e.child("at")));
                let all: Members = all.into_iter().map(|(m, name)| {
                    if rank == 2 {
                        self.hierarchical(sheet, &name);
                    }
                    let key = Key::of_label(kind, &sheet.path, name.clone());
                    if rank == 2 || found.is_some() {
                        self.named(key.clone(), rank as u8, sheet, &name);
                        // The labels at the wires of a bus have the names of its members, whatever kind they are.
                        let (a, b) = (self.key(key.clone()), self.key(Key::Local(sheet.path.clone(), name)));
                        self.groups.join(a, b);
                    }
                    (m, key)
                }).collect();
                if let Some(i) = found {
                    let known = at.entry(i).or_default();
                    known.0.push(all);
                    known.1 = true;
                }
            }
        }
        for e in sheet.tree.children("sheet") {
            let path = sheet.below(e);
            for pin in e.children("pin") {
                let Some(all) = pin.arg(0).and_then(|n| members(&unescape(n), aliases)) else { continue };
                if let Some(i) = bus(point(pin.child("at"))) {
                    at.entry(i).or_default().0.push(all.into_iter().map(|(m, name)| (m, Key::Sheet(path.clone(), name))).collect());
                }
            }
        }
        // Two buses may have members of one name from different sheets: the name alone does not join them.
        let mut offered: HashMap<String, usize> = HashMap::new();
        for (all, _) in at.values().filter(|b| !b.1) {
            let names: HashSet<&String> = all.iter().flatten().filter_map(|(_, k)| if let Key::Sheet(_, name) = k { Some(name) } else { None }).collect();
            names.into_iter().for_each(|n| *offered.entry(n.clone()).or_default() += 1);
        }
        for (mut all, labelled) in at.into_values() {
            if !labelled {
                // The pins of the sheets name the members on this sheet.
                let own: Vec<Members> = all.iter().map(|m| m.iter().filter_map(|(m, k)| match k {
                    Key::Sheet(_, name) if offered[name] == 1 => Some((m.clone(), Key::Local(sheet.path.clone(), name.clone()))),
                    _ => None,
                }).collect()).collect();
                for (_, key) in own.iter().flatten() {
                    if let Key::Local(_, name) = key {
                        self.named(key.clone(), 3, sheet, name);
                    }
                }
                all.extend(own);
            }
            let mut first: HashMap<Member, usize> = HashMap::new();
            for (member, key) in all.into_iter().flatten() {
                let i = self.key(key);
                let j = *first.entry(member).or_insert(i);
                self.groups.join(i, j);
            }
        }
    }

    /// A pin all units draw is one connection point: where a wire leads to it, else where it is drawn first.
    fn share(&mut self) {
        let mut size: HashMap<usize, usize> = HashMap::new();
        for i in 0..self.drawn.0.len() {
            *size.entry(self.drawn.root(i)).or_default() += 1;
        }
        let mut pins: Vec<DrawnPin> = Vec::new();
        let mut index: HashMap<(String, String), usize> = HashMap::new();
        for (pin, node) in std::mem::take(&mut self.shared) {
            let of = (pin.1.clone(), pin.2.clone());
            let i = *index.entry(of.clone()).or_insert_with(|| {
                pins.push((of, Vec::new()));
                pins.len() - 1
            });
            pins[i].1.push((pin, node));
        }
        for ((reference, number), drawn) in pins {
            let wired: Vec<bool> = drawn.iter().map(|(_, n)| size[&self.drawn.root(*n)] > 1).collect();
            let nets: HashSet<usize> = drawn.iter().zip(&wired).filter(|d| *d.1).map(|((_, n), _)| self.groups.root(*n)).collect();
            if nets.len() > 1 {
                self.torn.push(format!("-{reference}:{number}"));
            }
            let any = !nets.is_empty();
            let left: Vec<SharedPin> = drawn.into_iter().zip(wired).enumerate().filter(|(i, (_, wired))| if any { !wired } else { *i > 0 }).map(|(_, ((pin, _), _))| pin).collect();
            self.left.extend(left);
        }
    }

    /// Whether the pin of all units is a connection point where it is drawn at `at`.
    pub fn carries(&self, path: &str, reference: &str, number: &str, at: Point) -> bool {
        self.left.is_empty() || !self.left.contains(&(path.into(), reference.into(), number.into(), grid(at)))
    }

    /// The name KiCad gives the net.
    pub fn name(&self, key: &Key) -> Option<String> {
        self.best.get(&self.groups.root(*self.keys.get(key)?)).map(|n| n.2.clone())
    }

    /// The lines and points drawn together with what is at `at`.
    pub fn drawn_at(&self, path: &str, at: Point) -> Option<usize> {
        self.places.get(&(path.into(), grid(at))).map(|&n| self.drawn.root(n))
    }

    pub fn joined(&self, a: &Key, b: &Key) -> bool {
        matches!((self.keys.get(a), self.keys.get(b)), (Some(&a), Some(&b)) if self.groups.root(a) == self.groups.root(b))
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
enum Member {
    Place(usize),
    Name(String),
}

/// `D[0..7]` as its names, from the lowest: `D[7..0]` is the same bus.
fn vector(name: &str) -> Option<Vec<String>> {
    /// More lines than any bus has.
    const MOST: u32 = 4096;
    let (prefix, range) = name.strip_suffix(']')?.rsplit_once('[')?;
    let (a, b) = range.split_once("..")?;
    let digits = |s: &str| if !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit()) { s.parse::<u32>().ok() } else { None };
    let (a, b) = (digits(a)?, digits(b)?);
    if a.abs_diff(b) >= MOST {
        return None;
    }
    Some((a.min(b)..=a.max(b)).map(|i| format!("{prefix}{i}")).collect())
}

/// The prefix and the content of `USB{DP DM}`; `~{RST}`, `V_{CC}` and `X^{2}` are written that way for their looks,
/// `${VALUE}` and `@{1+2}` are worked out.
fn group(name: &str) -> Option<(&str, &str)> {
    if !name.ends_with('}') {
        return None;
    }
    let mut depth = 0;
    for (i, c) in name.char_indices().rev() {
        depth += i32::from(c == '}') - i32::from(c == '{');
        if depth == 0 {
            return (!name[..i].ends_with(['_', '^', '~', '$', '@'])).then(|| (&name[..i], &name[i + 1..name.len() - 1]));
        }
    }
    None
}

/// A name of several nets.
pub(super) fn is_bus(name: &str) -> bool {
    vector(name).is_some() || group(name).is_some()
}

/// The members of a bus with their names; `None` for the name of a single net.
fn members(name: &str, aliases: &HashMap<&str, Vec<&str>>) -> Option<Vec<(Member, String)>> {
    if let Some(all) = vector(name) {
        return Some(all.into_iter().enumerate().map(|(i, n)| (Member::Place(i), n)).collect());
    }
    let (prefix, content) = group(name)?;
    let words = content.split(|c: char| c.is_whitespace() || c == ',').filter(|w| !w.is_empty());
    let names = words.flat_map(|w| aliases.get(w).cloned().unwrap_or_else(|| vec![w])).flat_map(|w| vector(w).unwrap_or_else(|| vec![w.to_owned()]));
    Some(names.map(|n| { let full = if prefix.is_empty() { n.clone() } else { format!("{prefix}.{n}") }; (Member::Name(n), full) }).collect())
}
