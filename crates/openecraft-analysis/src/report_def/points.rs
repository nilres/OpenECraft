//! The rows of the roots on connection points and cable cores: what is connected at each
//! terminal, plug pin and device connection point, and at the ends of each core.

use super::{text_value, DerivedRows, Target};
use crate::reports::{cable_connections, loc_str, sorted_cables};
use openecraft_core::format_lang::Value;
use openecraft_core::index::Index;
use openecraft_core::model::{PageKind, Project};
use openecraft_core::netlist::{pin_designation, Connection, PinRef};
use openecraft_core::properties::DerivedKind;
use openecraft_core::symbols::{Func, PinKind};
use openecraft_i18n::tr;
use std::collections::HashMap;

type Cells = Vec<(&'static str, Value)>;

/// The rows of connection points: one for each connection there, or one without a target.
struct Points<'a> {
    prj: &'a Project,
    /// The connections at each connection point with their other end, in the order of the connection list.
    at: HashMap<PinRef, Vec<(PinRef, &'a Connection)>>,
    rows: Vec<(Cells, Target)>,
}

impl<'a> Points<'a> {
    fn new(prj: &'a Project, conns: &'a [Connection]) -> Self {
        let mut at: HashMap<PinRef, Vec<(PinRef, &Connection)>> = HashMap::new();
        for c in conns {
            at.entry(c.a).or_default().push((c.b, c));
            if c.a != c.b {
                at.entry(c.b).or_default().push((c.a, c));
            }
        }
        Points { prj, at, rows: Vec::new() }
    }

    /// The rows of one connection point with the cells `lead`; `sides` are its pins, each with the
    /// name of its side.
    fn push(&mut self, lead: &Cells, sides: &[(PinRef, &str)]) {
        let prj = self.prj;
        let target = |pin: PinRef| Some((pin.page, prj.pages[pin.page].symbols[pin.sym].id));
        let before = self.rows.len();
        for (pin, side) in sides {
            for (other, c) in self.at.get(pin).into_iter().flatten() {
                let mut cells = lead.clone();
                cells.extend([
                    ("side", text_value(side)),
                    ("target", text_value(&pin_designation(prj, *other))),
                    ("number", text_value(&c.number)),
                    ("cable", text_value(&c.cable)),
                    ("core", text_value(&c.core)),
                    ("color", text_value(&c.color)),
                    ("cross_section", text_value(&c.cross_section)),
                    ("page", text_value(&loc_str(prj, other.page, prj.pages[other.page].symbols[other.sym].pos))),
                ]);
                self.rows.push((cells, target(*pin)));
            }
        }
        if self.rows.len() == before {
            let mut cells = lead.clone();
            cells.extend(["side", "target", "number", "cable", "core", "color", "cross_section", "page"].map(|k| (k, Value::Empty)));
            self.rows.push((cells, sides.first().and_then(|(p, _)| target(*p))));
        }
    }

    fn rows(self, kind: DerivedKind) -> DerivedRows {
        DerivedRows { kind: Some(kind), rows: self.rows, ..DerivedRows::default() }
    }
}

impl DerivedRows {
    /// The terminals of the strips with the connections on their external and internal side:
    /// `strip`, `terminal`, `side`, `target`, `number`, `cable`, `core`, `color`,
    /// `cross_section` and `page` (of the target). A terminal with nothing connected has one row
    /// without a side and a target.
    pub fn terminals(prj: &Project, conns: &[Connection]) -> Self {
        let mut points = Points::new(prj, conns);
        for strip in openecraft_core::strips::strip_tags(prj) {
            for term in openecraft_core::strips::terminals(prj, &strip) {
                let def = prj.symbol(&prj.pages[term.page].symbols[term.sym].sym);
                let side = |bottom: bool, name: &'static str| {
                    let pins = def.as_ref().map_or(vec![usize::from(bottom)], |d| d.side_pins(bottom));
                    pins.into_iter().map(move |pin| (PinRef { page: term.page, sym: term.sym, pin }, name))
                };
                let sides: Vec<_> = side(false, tr("External")).chain(side(true, tr("Internal"))).collect();
                points.push(&vec![("strip", text_value(&strip)), ("terminal", text_value(&term.key))], &sides);
            }
        }
        points.rows(DerivedKind::Terminal)
    }

    /// The pins of the plugs with the connections on their socket and pin side: `plug`, `pin` and
    /// the cells of [`DerivedRows::terminals`] from `side` on.
    pub fn plug_pins(prj: &Project, conns: &[Connection]) -> Self {
        let plugs = openecraft_core::plugs::plug_tags(prj);
        let mut points = Points::new(prj, if plugs.is_empty() { &[] } else { conns });
        for plug in plugs {
            let pins = openecraft_core::plugs::pins(prj, &plug);
            for label in openecraft_core::plugs::designations(prj, &plug) {
                let mut sides = Vec::new();
                for p in pins.iter().filter(|p| p.label == label) {
                    let pin = |pin| PinRef { page: p.page, sym: p.sym, pin };
                    match p.kind {
                        PinKind::Pair => sides.extend([(pin(0), tr("Socket side")), (pin(1), tr("Pin side"))]),
                        PinKind::Female => sides.push((pin(0), tr("Socket side"))),
                        PinKind::Male => sides.push((pin(0), tr("Pin side"))),
                    }
                }
                points.push(&vec![("plug", text_value(&plug)), ("pin", text_value(&label))], &sides);
            }
        }
        points.rows(DerivedKind::PlugPin)
    }

    /// The connection points of the devices (main and auxiliary functions, PLC points; no terminals
    /// and plugs) with their connections: `device`, `point`, `function` (the name of its symbol) and
    /// the cells of [`DerivedRows::terminals`] from `side` (empty here) on.
    pub fn connection_points(prj: &Project, idx: &Index, conns: &[Connection]) -> Self {
        let mut points = Points::new(prj, conns);
        let mut of_tag: HashMap<&str, Vec<(usize, usize)>> = HashMap::new();
        for (page, pg) in prj.pages.iter().enumerate().filter(|(_, p)| p.kind == PageKind::Schematic) {
            for (sym, s) in pg.symbols.iter().enumerate() {
                of_tag.entry(&s.tag).or_default().push((page, sym));
            }
        }
        for tag in idx.sorted_tags() {
            for &(page, sym) in of_tag.get(tag.as_str()).into_iter().flatten() {
                let Some(def) = prj.symbol(&prj.pages[page].symbols[sym].sym) else { continue };
                if matches!(def.func, Func::Terminal | Func::Plug(_) | Func::Overview | Func::Potential | Func::Interruption) {
                    continue;
                }
                for pin in 0..def.pins.len() {
                    let at = PinRef { page, sym, pin };
                    let full = pin_designation(prj, at);
                    let point = full.strip_prefix(tag.as_str()).map_or(full.as_str(), |p| p.trim_start_matches(':'));
                    points.push(&vec![("device", text_value(tag)), ("point", text_value(point)), ("function", text_value(tr(def.name)))], &[(at, "")]);
                }
            }
        }
        points.rows(DerivedKind::ConnectionPoint)
    }

    /// The cores of the cables with both ends: `cable`, `type`, `length` (a number in metres, empty
    /// when not set), `source`, `core`, `target`, `number`, `potential` (`Reserve` in the language
    /// of the run for a reserve core), `cross_section` and `reserve` (`true` or empty).
    pub fn cores(prj: &Project, conns: &[Connection]) -> Self {
        let mut of_cable: HashMap<&str, Vec<&Connection>> = HashMap::new();
        for c in conns.iter().filter(|c| !c.cable.is_empty()) {
            of_cable.entry(&c.cable).or_default().push(c);
        }
        let mut rows = Vec::new();
        for cable in sorted_cables(prj) {
            let used = cable_connections(prj, of_cable.get(cable.tag.as_str()).into_iter().flatten().copied(), &cable.tag);
            // The length as it is written: 12.3, not the nearest f64 of the f32.
            let length = if cable.length > 0.0 { Value::parse(&cable.length.to_string()) } else { Value::Empty };
            let mut cores = cable.core_list();
            for c in &used {
                if !cores.contains(&c.core) {
                    cores.push(c.core.clone());
                }
            }
            for core in cores {
                let mut push = |source: &str, target: &str, number: &str, potential: &str, cross_section: &str, reserve: bool, leads: Target| {
                    let cells: Cells = vec![
                        ("cable", text_value(&cable.tag)),
                        ("type", text_value(&cable.cable_type)),
                        ("length", length.clone()),
                        ("source", text_value(source)),
                        ("core", text_value(&core)),
                        ("target", text_value(target)),
                        ("number", text_value(number)),
                        ("potential", text_value(potential)),
                        ("cross_section", text_value(if cross_section.is_empty() { &cable.cross_section } else { cross_section })),
                        ("reserve", text_value(if reserve { "true" } else { "" })),
                    ];
                    rows.push((cells, leads));
                };
                let mut reserve = true;
                for c in used.iter().filter(|c| c.core == core) {
                    reserve = false;
                    let leads = Some((c.a.page, prj.pages[c.a.page].symbols[c.a.sym].id));
                    push(&pin_designation(prj, c.a), &pin_designation(prj, c.b), &c.number, &c.net, &c.cross_section, false, leads);
                }
                if reserve {
                    push("", "", "", tr("Reserve"), "", true, None);
                }
            }
        }
        DerivedRows { kind: Some(DerivedKind::CableCore), rows, ..DerivedRows::default() }
    }
}
