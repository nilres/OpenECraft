//! The rows of the views of the wire harnesses (root `harness_item`, roadmap 2.42 PR 11,
//! `docs/roadmap/plans/2-42-harness-design.md`): each harness with its connectors, wires,
//! protections, fixings and further parts, from its wires and its topology in the analysis.

use crate::places::{named, text, Keys};
use openecraft_core::analysis::Analysis;
use openecraft_core::format_lang::Value;
use openecraft_core::harness::{self, Wired};
use openecraft_core::index::Index;
use openecraft_core::model::{natural_cmp, Project};
use openecraft_core::netlist::ConnectionKey;
use openecraft_core::properties::Object;
use std::collections::{BTreeSet, HashMap};

/// What a row of a harness stands for, in the order listed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HarnessKind {
    /// The harness itself.
    Harness,
    Connector,
    Wire,
    Protection,
    Fixing,
    Part,
}

impl HarnessKind {
    /// Its name in `harness.kind`.
    pub fn key(self) -> &'static str {
        match self {
            HarnessKind::Harness => "harness",
            HarnessKind::Connector => "connector",
            HarnessKind::Wire => "wire",
            HarnessKind::Protection => "protection",
            HarnessKind::Fixing => "fixing",
            HarnessKind::Part => "part",
        }
    }
}

/// A harness or something of it.
#[derive(Clone, Debug, PartialEq)]
pub struct HarnessItem {
    /// The tag of the harness.
    pub harness: String,
    pub kind: HarnessKind,
    /// The device of a connector, the two ends of a wire, the name of a protection or a fixing, the
    /// part number of a further part.
    pub name: String,
    /// The description, the cable and core of a wire, the kind of a protection or a fixing.
    pub text: String,
    pub part: String,
    /// The segment of a protection or a fixing, the node of a further part.
    pub location: String,
    /// Wire number, colour and cross-section of a wire.
    pub number: String,
    pub color: String,
    pub cross_section: String,
    /// The length of a wire in mm; 0: not known.
    pub length: f32,
    /// The wires of a harness, the pins of a connector, the pieces of a further part.
    pub count: usize,
    /// What it is on the pages, as page and item: the symbols of a connector, the drawn wires of a
    /// wire, those running through the segments of a protection or a fixing.
    pub places: Vec<(usize, u64)>,
}

/// The names a view of harnesses reads: tag of the harness, kind (`harness`, `connector`, `wire`,
/// `protection`, `fixing`, `part`), designation, description, part number, place in the harness, wire
/// number, colour, cross-section, length in mm and count.
pub const HARNESS_NAMES: [&str; 11] = [
    "harness.tag",
    "harness.kind",
    "harness.name",
    "harness.text",
    "harness.part",
    "harness.location",
    "harness.number",
    "harness.color",
    "harness.cross_section",
    "harness.length",
    "harness.count",
];

impl HarnessItem {
    fn new(harness: &str, kind: HarnessKind, name: impl Into<String>) -> HarnessItem {
        HarnessItem {
            harness: harness.to_string(),
            kind,
            name: name.into(),
            text: String::new(),
            part: String::new(),
            location: String::new(),
            number: String::new(),
            color: String::new(),
            cross_section: String::new(),
            length: 0.0,
            count: 1,
            places: Vec::new(),
        }
    }

    /// The value of one of [`HARNESS_NAMES`].
    pub(crate) fn value(&self, name: &str) -> Option<Value> {
        named(HARNESS_NAMES, name, [
            &|| text(&self.harness),
            &|| text(self.kind.key()),
            &|| text(&self.name),
            &|| text(&self.text),
            &|| text(&self.part),
            &|| text(&self.location),
            &|| text(&self.number),
            &|| text(&self.color),
            &|| text(&self.cross_section),
            &|| if self.length > 0.0 { Value::Num(self.length.round() as f64) } else { Value::Empty },
            &|| Value::Num(self.count as f64),
        ])
    }

    /// The title of its row, without the harness but for the row of the harness itself.
    pub fn title(&self) -> String {
        let count = self.count.to_string();
        let parts: Vec<&str> = match self.kind {
            HarnessKind::Harness => vec![&self.name, &self.text],
            HarnessKind::Connector => return format!("{}  ({})", self.name, self.count),
            HarnessKind::Wire => vec![&self.number, &self.name, &self.color, &self.cross_section, &self.text],
            HarnessKind::Protection | HarnessKind::Fixing => vec![&self.name, &self.text, &self.location, &self.part],
            HarnessKind::Part => vec![&count, "×", &self.name, &self.text, &self.location],
        };
        parts.into_iter().filter(|p| !p.is_empty()).collect::<Vec<_>>().join("  ")
    }

    /// Its key: a wire is known by its ends, a part by its number.
    pub(crate) fn object(&self, keys: &mut Keys) -> Object {
        let name = if self.kind == HarnessKind::Harness { "" } else { &self.name };
        keys.object(&format!("harness_{}", self.kind.key()), &self.harness, name)
    }
}

/// The harnesses of `prj` by their tags, each followed by its connectors, wires, protections, fixings and
/// further parts, with the wires and the topology of the analysis `an`.
pub fn harness_items(prj: &Project, idx: &Index, an: &Analysis) -> Vec<HarnessItem> {
    if prj.harnesses.is_empty() {
        return Vec::new();
    }
    // The drawn wires of a connection; of one without, the symbols of its ends. Parallel cores share the key.
    let drawn: HashMap<(ConnectionKey, String, String), Vec<(usize, u64)>> = an
        .connections
        .iter()
        .filter(|c| !c.harness.is_empty())
        .map(|c| {
            let ends = || [c.a, c.b].into_iter().filter_map(|p| Some((p.page, prj.pages.get(p.page)?.symbols.get(p.sym)?.id))).collect();
            ((c.key, c.cable.clone(), c.core.clone()), if c.wires.is_empty() { ends() } else { c.wires.to_vec() })
        })
        .collect();
    let symbols = |tag: &str| -> Vec<(usize, u64)> {
        idx.devices.get(tag).map(|d| [&d.mains, &d.auxs, &d.others].into_iter().flatten().map(|l| (l.page, l.sym_id)).collect()).unwrap_or_default()
    };
    let mut sorted: Vec<_> = prj.harnesses.iter().collect();
    sorted.sort_by(|a, b| natural_cmp(&a.tag, &b.tag));
    let mut out = Vec::new();
    for h in sorted {
        let (wires, topology) = (an.harness_wires(prj, h), an.harness_topology(prj, h));
        let places = |of: &[usize]| -> Vec<(usize, u64)> {
            let all: BTreeSet<(usize, u64)> = of.iter().filter_map(|&i| wires.get(i)).filter_map(|w| drawn.get(&(w.key, w.cable.clone(), w.core.clone()))).flatten().copied().collect();
            all.into_iter().collect()
        };
        let along = |segments: Vec<usize>| places(&segments.into_iter().flat_map(|s| topology.segments[s].wires.iter().copied()).collect::<Vec<_>>());
        let all: Vec<usize> = (0..wires.len()).collect();
        let item = |kind, name: &str| HarnessItem::new(&h.tag, kind, name);
        out.push(HarnessItem { text: h.description.clone(), part: h.part.clone(), count: wires.len(), places: places(&all), ..item(HarnessKind::Harness, &h.tag) });
        for c in harness::connectors(&wires) {
            out.push(HarnessItem { count: c.pins.len(), places: symbols(&c.device), ..item(HarnessKind::Connector, &c.device) });
        }
        for (i, w) in wires.iter().enumerate() {
            let core = [w.cable.as_str(), w.core.as_str()].into_iter().filter(|t| !t.is_empty()).collect::<Vec<_>>().join(":");
            out.push(HarnessItem {
                text: core,
                number: w.number.clone(),
                color: w.color.clone(),
                cross_section: w.cross_section.clone(),
                length: w.length,
                places: places(&[i]),
                ..item(HarnessKind::Wire, &format!("{} – {}", harness::joined(&w.from), harness::joined(&w.to)))
            });
        }
        for p in &h.protections {
            out.push(HarnessItem { text: p.kind.title().into(), part: p.part.clone(), location: topology.segment_name(&p.segment), places: along(topology.covered(&p.segment)), ..item(HarnessKind::Protection, &p.name) });
        }
        for f in &h.fixings {
            let segment = topology.segment_index(&f.segment).into_iter().collect();
            out.push(HarnessItem { text: f.kind.title().into(), part: f.part.clone(), location: topology.segment_name(&f.segment), places: along(segment), ..item(HarnessKind::Fixing, &f.name) });
        }
        for p in &h.parts {
            let connectors = topology.node_index(&p.node).map(|n| topology.nodes[n].connectors.iter().flat_map(|c| symbols(c)).collect()).unwrap_or_default();
            out.push(HarnessItem { text: p.description.clone(), part: p.part.clone(), location: topology.node_name(&p.node), count: p.count as usize, places: connectors, ..item(HarnessKind::Part, &p.part) });
        }
    }
    out
}

#[cfg(test)]
mod tests;
