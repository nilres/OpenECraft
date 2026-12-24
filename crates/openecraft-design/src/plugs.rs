//! Plugs: pin order, the two sides of each pin (socket and pin side), unused pins
//! of the plug parts, counterpart plugs (E-08-098) and placement problems (pins placed
//! twice, more pins than the parts have, couplings that do not hold).

use openecraft_i18n::tr_fmt;
use crate::model::*;
use crate::netlist::{pin_designation, Netlist};
use crate::parts::FnKind;
use crate::symbols::{Func, PinKind};
pub use crate::model::plugs::{counterpart, coupled, Pin, PlugData};

fn pin_kind(prj: &Project, s: &SymbolInst) -> Option<PinKind> {
    match prj.symbol(&s.sym).map(|d| s.func(&d)) {
        Some(Func::Plug(k)) => Some(k),
        _ => None,
    }
}

/// Tags of all plugs.
pub fn plug_tags(prj: &Project) -> Vec<String> {
    let mut v: Vec<String> = prj
        .pages
        .iter()
        .filter(|p| prj.analysed(p))
        .flat_map(|p| p.symbols.iter())
        .filter(|s| pin_kind(prj, s).is_some() && !s.tag.is_empty())
        .map(|s| s.tag.clone())
        .collect();
    v.sort_by(|a, b| natural_cmp(a, b));
    v.dedup();
    v
}

/// Pin symbols of a plug in plug order: by the keys of their symbols ([`SymbolInst::sort_key`]),
/// a pin without one placed by designation among the keyed ones ([`terminal_order::sort`]),
/// then schematic order.
pub fn pins(prj: &Project, plug: &str) -> Vec<Pin> {
    let mut v = Vec::new();
    for (pi, pg) in prj.pages.iter().enumerate().filter(|(_, p)| prj.analysed(p)) {
        for (si, s) in pg.symbols.iter().enumerate() {
            if let (true, Some(kind)) = (s.tag == plug, pin_kind(prj, s)) {
                v.push(Pin { page: pi, sym: si, id: s.id, label: s.label.clone(), kind });
            }
        }
    }
    sort_pins(prj, &mut v);
    v
}

/// Sorts pins in plug order ([`pins`]).
fn sort_pins(prj: &Project, v: &mut Vec<Pin>) {
    terminal_order::sort(v, |p| prj.pages[p.page].symbols[p.sym].sort_key.as_str(), |p| &p.label, |a, b| natural_cmp(&a.label, &b.label).then((a.page, a.sym).cmp(&(b.page, b.sym))));
}

/// Gives the symbols of `order` (in their new order) the keys after a move of the `moved` ones.
fn store_order(prj: &mut Project, order: &[Pin], moved: &[bool]) {
    let keys: Vec<String> = order.iter().map(|p| prj.pages[p.page].symbols[p.sym].sort_key.clone()).collect();
    for (p, key) in order.iter().zip(terminal_order::keys_after_move(&keys, moved)) {
        prj.pages[p.page].symbols[p.sym].sort_key = key;
    }
}

/// Pin designations in plug order (each once).
pub fn designations(prj: &Project, plug: &str) -> Vec<String> {
    labels(&pins(prj, plug))
}

/// The designations of `pins` in their order (each once).
fn labels(pins: &[Pin]) -> Vec<String> {
    let mut v: Vec<String> = Vec::new();
    for p in pins {
        if !v.contains(&p.label) {
            v.push(p.label.clone());
        }
    }
    v
}

/// The designation of pin `pin` among `labels`: the one written so, else the one that is
/// so without the blanks around it.
fn find_pin<'a>(labels: &'a [String], pin: &str, plug: &str) -> Result<&'a String, String> {
    labels.iter().find(|l| *l == pin).or_else(|| labels.iter().find(|l| l.trim() == pin.trim())).ok_or_else(|| tr_fmt!("No pin {} on plug {}", pin, plug))
}

/// Moves pin `pin` before pin `before`, or to the end of the plug (`None`); nothing is
/// renumbered, and only the keys of the moved pin's symbols change (and those of pins without
/// a key, which keep their places). A pin is found by its designation as written, else by the
/// one without blanks around it.
pub fn move_pin(prj: &mut Project, plug: &str, pin: &str, before: Option<&str>) -> Result<(), String> {
    let mut labels = designations(prj, plug);
    let pin = find_pin(&labels, pin, plug)?.clone();
    let before = before.map(|b| find_pin(&labels, b, plug).cloned()).transpose()?;
    let i = labels.iter().position(|x| *x == pin).unwrap_or_default();
    let at = before.and_then(|b| labels.iter().position(|x| *x == b));
    if move_in_list(&mut labels, i, at) {
        let mut order = pins(prj, plug);
        order.sort_by_key(|p| labels.iter().position(|l| *l == p.label));
        let moved: Vec<bool> = order.iter().map(|p| p.label == pin).collect();
        store_order(prj, &order, &moved);
    }
    Ok(())
}

/// Where the up and down buttons move the pin at `index` (in plug order): its designation
/// and the pin to put it before (`None`: the end); `None` when it cannot move that way.
pub fn step(prj: &Project, plug: &str, index: usize, up: bool) -> Option<(String, Option<String>)> {
    list_step(&designations(prj, plug), index, up)
}

/// Forgets the order: the pins lose their keys and are sorted by designation.
pub fn sort(prj: &mut Project, plug: &str) {
    for p in pins(prj, plug) {
        prj.pages[p.page].symbols[p.sym].sort_key.clear();
    }
}

/// Couples `plug` and `other` (E-08-098): each row holds the device id of the other, and their
/// pins of the same designation mate. A plug coupled to a third one before is uncoupled from it.
/// Refused for a tag that is no plug (a terminal strip, say) and for a plug with itself.
pub fn couple(prj: &mut Project, plug: &str, other: &str) -> Result<(), String> {
    let tags = plug_tags(prj);
    for t in [plug, other] {
        if !tags.iter().any(|x| x == t) {
            return Err(tr_fmt!("No plug {}", t));
        }
    }
    if plug == other {
        return Err(tr_fmt!("Plug {} cannot be its own counterpart", plug));
    }
    if prj.device_id(plug).is_none() || prj.device_id(other).is_none() {
        prj.sync_device_ids();
    }
    let ids = (prj.device_id(plug), prj.device_id(other));
    let (Some(a), Some(b)) = ids else {
        return Err(tr_fmt!("No plug {}", if ids.0.is_none() { plug } else { other }));
    };
    uncouple(prj, plug);
    uncouple(prj, other);
    prj.plugs.entry(plug.to_string()).or_default().mate = Some(b);
    prj.plugs.entry(other.to_string()).or_default().mate = Some(a);
    Ok(())
}

/// Uncouples `plug` from its counterpart, on both rows; the tag of the counterpart it had
/// (`None` also for one that is gone). Every row that names `plug` as its counterpart is
/// cleared, also that of a deleted plug.
pub fn uncouple(prj: &mut Project, plug: &str) -> Option<String> {
    let other = counterpart(prj, plug);
    let own = prj.device_id(plug);
    let tags: Vec<String> = prj.plugs.iter().filter(|(t, d)| t.as_str() == plug || (d.mate.is_some() && d.mate == own)).map(|(t, _)| t.clone()).collect();
    for tag in tags {
        if let Some(data) = prj.plugs.get_mut(&tag) {
            data.mate = None;
            if *data == PlugData::default() {
                prj.plugs.remove(&tag);
            }
        }
    }
    other
}

/// Number of pins of the plug's parts (the part with the most `Plug pin` functions,
/// as male and female housings each carry all pins); `None` without such parts.
pub fn capacity(prj: &Project, plug: &str) -> Option<usize> {
    let data = prj.devices.get(plug)?;
    data.parts
        .iter()
        .filter_map(|r| crate::parts::find_part(prj, None, &r.number))
        .map(|p| p.functions.iter().filter(|f| f.kind == FnKind::PlugPin).count())
        .filter(|n| *n > 0)
        .max()
}

/// One pin designation of a plug with what is connected on both sides.
#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub label: String,
    /// Placed symbols of this pin; empty for unused pins of the plug parts.
    pub pins: Vec<Pin>,
    /// Connection points wired to the socket side (female) and to the pin side (male).
    pub socket: String,
    pub pin: String,
    pub potential: String,
    pub location: String,
    pub function_text: String,
}

fn targets(prj: &Project, open: &Netlist, ends: &[(u64, usize)], own: &[(usize, usize)]) -> String {
    let mut v: Vec<String> = ends
        .iter()
        .filter_map(|e| open.pin_net.get(e))
        .flat_map(|&n| open.nets[n].pins.iter())
        .filter(|p| !own.contains(&(p.page, p.sym)))
        .map(|p| pin_designation(prj, *p))
        .collect();
    v.sort_by(|a, b| natural_cmp(a, b));
    v.dedup();
    v.join(", ")
}

/// Plug diagram rows: one per pin designation in plug order, then the unused pins of
/// the plug parts. `nl`: potentials, `open`: plug sides apart.
pub fn rows(prj: &Project, plug: &str, nl: &Netlist, open: &Netlist) -> Vec<Row> {
    let mates = mate(&coupled(prj), plug).map(|o| pins(prj, o)).unwrap_or_default();
    rows_of(prj, plug, &pins(prj, plug), &mates, nl, open)
}

/// The rows of every plug by tag, each as [`rows`] gives them: the pages are read once for all plugs.
pub fn all_rows(prj: &Project, nl: &Netlist, open: &Netlist) -> Vec<(String, Vec<Row>)> {
    let mut by_plug: std::collections::HashMap<&str, Vec<Pin>> = std::collections::HashMap::new();
    for (pi, pg) in prj.pages.iter().enumerate().filter(|(_, p)| prj.analysed(p)) {
        for (si, s) in pg.symbols.iter().enumerate() {
            if let Some(kind) = pin_kind(prj, s) {
                by_plug.entry(s.tag.as_str()).or_default().push(Pin { page: pi, sym: si, id: s.id, label: s.label.clone(), kind });
            }
        }
    }
    by_plug.values_mut().for_each(|v| sort_pins(prj, v));
    let coupled = coupled(prj);
    let of = |plug: &str| by_plug.get(plug).map(Vec::as_slice).unwrap_or_default();
    plug_tags(prj)
        .into_iter()
        .map(|plug| {
            let rows = rows_of(prj, &plug, of(&plug), mate(&coupled, &plug).map(of).unwrap_or_default(), nl, open);
            (plug, rows)
        })
        .collect()
}

/// The plug coupled with `plug` both ways, of the pairs `coupled`: its pins mate with those of the same designation.
fn mate<'a>(coupled: &'a [(String, String)], plug: &str) -> Option<&'a str> {
    coupled.iter().find_map(|(a, b)| if a == plug { Some(b.as_str()) } else if b == plug { Some(a.as_str()) } else { None })
}

/// [`rows`] of a plug with the pins `all` and those of its counterpart (`mates`), both in plug order.
fn rows_of(prj: &Project, plug: &str, all: &[Pin], mates: &[Pin], nl: &Netlist, open: &Netlist) -> Vec<Row> {
    let own: Vec<(usize, usize)> = all.iter().chain(mates).map(|p| (p.page, p.sym)).collect();
    let mut out = Vec::new();
    for label in labels(all) {
        let pins: Vec<Pin> = all.iter().filter(|p| p.label == label).cloned().collect();
        let (mut socket, mut pin) = (Vec::new(), Vec::new());
        for p in pins.iter().chain(mates.iter().filter(|p| p.label == label)) {
            match p.kind {
                PinKind::Pair => {
                    socket.push((p.id, 0));
                    pin.push((p.id, 1));
                }
                PinKind::Female => socket.push((p.id, 0)),
                PinKind::Male => pin.push((p.id, 0)),
            }
        }
        let first = &prj.pages[pins[0].page].symbols[pins[0].sym];
        let mut locations: Vec<String> = pins.iter().map(|p| crate::frame::reference(prj, p.page, prj.pages[p.page].symbols[p.sym].pos)).collect();
        locations.dedup();
        out.push(Row {
            socket: targets(prj, open, &socket, &own),
            pin: targets(prj, open, &pin, &own),
            potential: nl.pin_net.get(&(first.id, 0)).map(|&n| crate::potentials::name_at(prj, nl, n)).unwrap_or_default(),
            location: locations.join(", "),
            function_text: crate::text::function_text(prj, pins[0].page, first).replace('\n', " "),
            label,
            pins,
        });
    }
    if let Some(n) = capacity(prj, plug) {
        for i in 1..=n {
            let label = i.to_string();
            if !out.iter().any(|r| r.label == label) {
                out.push(Row { label, pins: Vec::new(), socket: String::new(), pin: String::new(), potential: String::new(), location: String::new(), function_text: "spare".into() });
            }
        }
    }
    out
}

/// Placement problems of all plugs: (message, jump target).
pub fn problems(prj: &Project) -> Vec<(String, Option<(usize, u64)>)> {
    let mut v = Vec::new();
    for plug in plug_tags(prj) {
        let all = pins(prj, &plug);
        let mut labels: Vec<&str> = Vec::new();
        for p in &all {
            if labels.contains(&p.label.as_str()) {
                continue;
            }
            labels.push(&p.label);
            let same: Vec<&Pin> = all.iter().filter(|x| x.label == p.label).collect();
            let males = same.iter().filter(|x| x.kind != PinKind::Female).count();
            let females = same.iter().filter(|x| x.kind != PinKind::Male).count();
            if males > 1 || females > 1 {
                let target = same.get(1).map(|x| (x.page, x.id));
                v.push((tr_fmt!("{}: pin {} placed {} times", plug, p.label, males.max(females)), target));
            }
        }
        if let Some(n) = capacity(prj, &plug).filter(|n| labels.len() > *n) {
            let target = all.first().map(|x| (x.page, x.id));
            v.push((tr_fmt!("{}: {} pins used, the plug parts have {}", plug, labels.len(), n), target));
        }
    }
    let tags = plug_tags(prj);
    // The row of a deleted plug is left out: its counterpart reports it.
    for plug in prj.plugs.iter().filter(|(t, d)| d.mate.is_some() && tags.contains(*t)).map(|(t, _)| t) {
        let target = pins(prj, plug).first().map(|x| (x.page, x.id));
        match counterpart(prj, plug) {
            Some(other) if !tags.contains(&other) => v.push((tr_fmt!("{}: counterpart {} is no plug", plug, other), target)),
            Some(other) if prj.plugs.get(&other).and_then(|d| d.mate) != prj.device_id(plug) => {
                v.push((tr_fmt!("{}: counterpart {} is not coupled back", plug, other), target))
            }
            Some(_) => {}
            None => v.push((tr_fmt!("{}: the counterpart plug no longer exists", plug), target)),
        }
    }
    v
}
