//! Tells the pages with circuits from lists, terminal diagrams and layouts: only circuits have wires.
//!
//! One page alone often does not say it, three straight wires look like a table. So the whole document
//! decides: wires cross or meet in dots on the sheets of a circuit or go on at another place and hardly ever
//! on others, and a section of the bookmarks holds sheets of one kind. Lines at the same place on half of the pages belong to the form.

use crate::page::Document;
use crate::symbols::Drawing;
use crate::wires::{Doubt, NodeKind, Wiring};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

/// Crossings, lines that go on at another place or dots where conductors meet that show a circuit, and tables that show
/// none.
const CROSSINGS: usize = 2;
const REFERENCES: usize = 2;
const DOTS: usize = 3;
const TABLES: usize = 20;
/// Pages of a section with crossings: their least number and share.
const SECTION: usize = 2;
const SECTION_SHARE: f64 = 0.15;
/// A line of the form: on how many pages it stands at one place.
const FORM_SHARE: f64 = 0.5;
const FORM_LEAST: usize = 5;
const SAME_SHEET: f64 = 5.0;
const DEPTH: usize = 8;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Circuit,
    /// It has wires, but nothing shows that it is a circuit.
    Unclear,
    Other,
}

#[derive(Default)]
struct Branch {
    level: usize,
    pages: BTreeSet<usize>,
    children: Vec<usize>,
}

/// The section each page is in: the highest level of bookmarks that shares out the pages. Bookmarks
/// for each single page say nothing, then sheets of one size make a section.
fn sections(doc: &Document) -> HashMap<usize, usize> {
    let mut all: Vec<Branch> = Vec::new();
    let (mut top, mut stack) = (Vec::new(), Vec::<usize>::new());
    for b in &doc.bookmarks {
        while stack.last().is_some_and(|k| all[*k].level >= b.level) {
            stack.pop();
        }
        let k = all.len();
        all.push(Branch { level: b.level, pages: BTreeSet::new(), children: Vec::new() });
        match stack.last() {
            Some(&p) => all[p].children.push(k),
            None => top.push(k),
        }
        stack.push(k);
        if let Some(page) = b.page {
            for &p in &stack {
                all[p].pages.insert(page);
            }
        }
    }
    let filled = |keys: &[usize]| keys.iter().copied().filter(|k| !all[*k].pages.is_empty()).collect::<Vec<_>>();
    let mut level = filled(&top);
    for _ in 0..DEPTH {
        let mut seen = HashSet::new();
        if level.len() >= 2 && level.iter().flat_map(|k| &all[*k].pages).all(|p| seen.insert(*p)) {
            if level.iter().any(|k| all[*k].pages.len() > 1) {
                return level.iter().flat_map(|k| all[*k].pages.iter().map(move |p| (*p, *k))).collect();
            }
            let mut sizes: Vec<[f64; 2]> = Vec::new();
            return doc.pages.iter().enumerate().map(|(p, page)| {
                let k = sizes.iter().position(|s| (s[0] - page.width).abs() <= SAME_SHEET && (s[1] - page.height).abs() <= SAME_SHEET).unwrap_or_else(|| {
                    sizes.push([page.width, page.height]);
                    sizes.len() - 1
                });
                (p, k)
            }).collect();
        }
        let Some(next) = level.iter().map(|k| filled(&all[*k].children)).find(|c| c.len() >= 2) else { return HashMap::new() };
        level = next;
    }
    HashMap::new()
}

type Place = [i64; 4];

fn places(w: &Wiring, net: usize) -> Vec<Place> {
    let place = |k: &usize| {
        let l = &w.wires[*k];
        let [a, b] = [l.a, l.b].map(|p| p.map(|v| v.round_ties_even() as i64));
        let (a, b) = (a.min(b), a.max(b));
        [a[0], a[1], b[0], b[1]]
    };
    w.nets[net].wires.iter().map(place).collect()
}

/// The nets of each page that are lines of the form only.
fn form_nets(drawings: &[Option<Drawing>]) -> Vec<HashSet<usize>> {
    let pages = drawings.iter().flatten().count();
    let nets: Vec<Vec<(usize, Vec<Place>)>> = drawings.iter().map(|d| d.iter().flat_map(|d| (0..d.wiring.nets.len()).filter(|n| d.wiring.nets[*n].real).map(|n| (n, places(&d.wiring, n)))).collect()).collect();
    if pages < FORM_LEAST {
        return vec![HashSet::new(); drawings.len()];
    }
    let mut count: HashMap<Place, usize> = HashMap::new();
    for page in &nets {
        for p in page.iter().flat_map(|n| &n.1).collect::<HashSet<_>>() {
            *count.entry(*p).or_default() += 1;
        }
    }
    let least = (FORM_SHARE * pages as f64).max(FORM_LEAST as f64);
    nets.into_iter().map(|page| page.into_iter().filter(|(_, places)| places.iter().all(|p| count[p] as f64 >= least)).map(|n| n.0).collect()).collect()
}

#[derive(Clone, Copy, Default)]
struct Signs {
    wires: usize,
    crossings: usize,
    dots: usize,
    tables: usize,
    references: usize,
}

impl Signs {
    fn of(d: &Drawing, form: &HashSet<usize>) -> Signs {
        let w = &d.wiring;
        let real = |n: usize| w.nets[n].real && !form.contains(&n);
        Signs {
            wires: (0..w.nets.len()).filter(|n| real(*n)).map(|n| w.nets[n].wires.len()).sum(),
            crossings: w.crossings.iter().filter(|c| c.1.iter().all(|k| real(w.net_of[*k]))).count(),
            dots: w.nodes.iter().filter(|n| n.kind == NodeKind::Dot).count(),
            tables: w.findings.iter().filter(|f| f.doubt == Doubt::Table).count(),
            references: d.interruptions.iter().filter(|i| !i.target.trim_matches([' ', '/']).is_empty()).count(),
        }
    }

    fn circuit(&self) -> bool {
        (self.crossings >= CROSSINGS || self.references >= REFERENCES || self.dots >= DOTS) && self.tables < TABLES && self.wires > 0
    }
}

/// Decides for each page and takes the wires away from those without a circuit, and those of the form.
pub fn decide(doc: &Document, drawings: &mut [Option<Drawing>]) -> Vec<Kind> {
    let form = form_nets(drawings);
    let signs: Vec<Option<Signs>> = drawings.iter().zip(&form).map(|(d, f)| d.as_ref().map(|d| Signs::of(d, f))).collect();
    let sections = sections(doc);
    let mut members: BTreeMap<Option<usize>, Vec<Signs>> = BTreeMap::new();
    for (p, s) in signs.iter().enumerate() {
        if let Some(s) = s {
            members.entry(sections.get(&p).copied()).or_default().push(*s);
        }
    }
    let circuits: BTreeSet<Option<usize>> = members.iter().filter(|(section, all)| {
        let wired = all.iter().filter(|s| s.wires > 0).count();
        let sure = all.iter().filter(|s| s.circuit()).count();
        // Without sections one page with wires is enough when it is the only one.
        let least = if section.is_none() { SECTION.min(wired) } else { SECTION };
        sure >= least && sure as f64 >= SECTION_SHARE * wired as f64
    }).map(|s| *s.0).collect();
    signs.iter().enumerate().zip(drawings).map(|((p, s), d)| {
        let (Some(s), Some(d)) = (s, d) else { return Kind::Other };
        let section = sections.get(&p).copied();
        let own = s.crossings > 0 || s.dots > 0;
        let kind = if circuits.contains(&section) && s.references > 0 {
            // Lists have no arrows at the ends of their lines.
            Kind::Circuit
        } else if s.wires == 0 {
            Kind::Other
        } else if s.tables >= TABLES {
            if own { Kind::Unclear } else { Kind::Other }
        } else if circuits.contains(&section) {
            Kind::Circuit
        } else if s.circuit() || own && members[&section].len() == 1 {
            Kind::Unclear
        } else {
            Kind::Other
        };
        if kind == Kind::Other {
            d.dropped = s.wires;
        }
        let w = &mut d.wiring;
        for n in 0..w.nets.len() {
            if w.nets[n].real && (kind != Kind::Circuit || form[p].contains(&n)) {
                w.nets[n].real = false;
                for k in w.nets[n].wires.clone() {
                    w.wires[k].graphic = true;
                }
            }
        }
        kind
    }).collect()
}
