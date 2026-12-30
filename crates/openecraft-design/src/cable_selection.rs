//! Automatic selection of cable parts (roadmap F09.9): the first part of the preselection list
//! ([`CableSelection`]) with enough cores for the connections of a cable and its spares.

use crate::cablegen::{is_protective_core, protective};
use crate::model::cable_selection::{CableChoice, CableSelection};
use crate::model::connection::ConnectionKey;
use crate::model::*;
use crate::netlist::Connection;
use crate::parts::Part;
use crate::production::cross_section_mm2;
use std::collections::{BTreeMap, BTreeSet, HashSet};

/// What a cable needs of its part.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Need {
    /// Cores for the connections that are no protective conductors.
    pub cores: usize,
    /// Protective conductors.
    pub protective: usize,
    /// Cores to leave free.
    pub spares: usize,
    pub cross_section: Option<f32>,
    /// The highest voltage of its potentials, in volts.
    pub voltage: Option<f32>,
    /// Some of its potentials have no voltage defined: `voltage` may be too low.
    pub voltage_open: bool,
}

/// What could not be compared because the data is missing.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Open {
    CrossSection,
    Voltage,
}

/// The part found for a cable.
#[derive(Clone, Debug, PartialEq)]
pub struct Found {
    pub part: Part,
    pub need: Need,
    pub open: BTreeSet<Open>,
}

/// A candidate: the part and the highest voltage it is taken for (0: not limited or not known).
struct Candidate {
    part: Part,
    voltage: f32,
}

fn cores(p: &Part) -> (usize, usize) {
    let names: Vec<&str> = p.tech_value("Cores").unwrap_or_default().split_whitespace().collect();
    let pe = names.iter().filter(|n| is_protective_core(n)).count();
    (names.len() - pe, pe)
}

fn section(p: &Part) -> Option<f32> {
    p.tech_value("Cross-section").and_then(cross_section_mm2)
}

/// The needs of the cable `c`; `conns`: the connections of the project.
pub fn need(prj: &Project, conns: &[Connection], c: &Cable, spares: u32, spares_from: u32) -> Need {
    let on: Vec<&Connection> = conns.iter().filter(|k| k.cable == c.tag && k.joint.is_empty()).collect();
    // A core on two connections and a connection drawn twice count once.
    let mut live: BTreeSet<(String, Option<ConnectionKey>)> = BTreeSet::new();
    let mut pe: BTreeSet<(String, Option<ConnectionKey>)> = BTreeSet::new();
    for k in &on {
        let core = (k.core.clone(), k.core.is_empty().then_some(k.key));
        if protective(prj, k) { pe.insert(core) } else { live.insert(core) };
    }
    // A row whose connection is not drawn now keeps its core.
    for r in c.core_rows.iter().filter(|r| r.connection.is_some()) {
        let core = (r.name.clone(), None);
        if !live.contains(&core) && !pe.contains(&core) {
            if is_protective_core(&r.name) { pe.insert(core) } else { live.insert(core) };
        }
    }
    let mut need = Need { cores: live.len(), protective: pe.len(), cross_section: cross_section_mm2(&c.cross_section), ..Default::default() };
    let used = need.cores + need.protective;
    need.spares = if used >= spares_from as usize { spares as usize } else { 0 };
    for k in on.iter().filter(|k| !protective(prj, k)) {
        let given = [&k.potential, &k.net].into_iter().find_map(|n| prj.potential(n)).and_then(|p| crate::sizing::parse_voltage(&p.voltage));
        match given {
            Some(v) => need.voltage = Some(need.voltage.map_or(v, |u: f32| u.max(v))),
            None => need.voltage_open = true,
        }
    }
    need
}

/// The part for `need` among the parts of `list` in their order; without a list the cable parts of
/// the project and the catalog, the nearest cross-section and then the fewest cores first.
pub fn find(prj: &Project, need: &Need, list: &[CableChoice]) -> Option<Found> {
    let catalog = crate::parts::catalog();
    let mut all: Vec<Candidate> = if list.is_empty() {
        let mut parts: Vec<Part> = crate::parts::group_choices(&prj.parts, None, "Cables").into_iter().cloned().collect();
        parts.sort_by_key(|p| cores(p).0 + cores(p).1);
        if need.cross_section.is_some() {
            parts.retain(|p| section(p).is_some());
            parts.sort_by(|p, q| section(p).unwrap_or_default().total_cmp(&section(q).unwrap_or_default()));
        }
        parts.into_iter().map(|part| Candidate { voltage: crate::units::cable_rating(&part.voltage).unwrap_or(0.0), part }).collect()
    } else {
        let part = |n: &str| prj.parts.iter().chain(catalog.iter()).find(|p| p.number == n && p.group == "Cables").cloned();
        list.iter().filter_map(|c| {
            let part = part(&c.part)?;
            let voltage = if c.max_voltage > 0.0 { c.max_voltage } else { crate::units::cable_rating(&part.voltage).unwrap_or(0.0) };
            Some(Candidate { part, voltage })
        }).collect()
    };
    let total = need.cores + need.protective + need.spares;
    all.retain(|c| {
        let (n, pe) = cores(&c.part);
        // A protective core never carries another conductor.
        n >= need.cores && pe >= need.protective && n + pe >= total.max(1)
            // Never a thinner cable or one for a lower voltage than the one planned.
            && need.cross_section.zip(section(&c.part)).is_none_or(|(planned, own)| own >= planned)
            && (c.voltage <= 0.0 || need.voltage.is_none_or(|u| c.voltage >= u))
    });
    // Without a protective conductor a cable without one first.
    if need.protective == 0 && all.iter().any(|c| cores(&c.part).1 == 0) {
        all.retain(|c| cores(&c.part).1 == 0);
    }
    // Of the voltages that suffice the lowest; one without a limit comes last.
    if need.voltage.is_some() && list.iter().any(|c| c.max_voltage > 0.0) {
        let rank = |c: &Candidate| if c.voltage > 0.0 { c.voltage } else { f32::MAX };
        all.sort_by(|a, b| rank(a).total_cmp(&rank(b)));
    }
    let c = all.into_iter().next()?;
    let mut open = BTreeSet::new();
    if need.cross_section.is_none() || section(&c.part).is_none() {
        open.insert(Open::CrossSection);
    }
    if need.voltage.is_none() || need.voltage_open || c.voltage <= 0.0 {
        open.insert(Open::Voltage);
    }
    Some(Found { part: c.part, need: need.clone(), open })
}

/// Gives the cable the part; its connections keep their cores where the part has them, a
/// protective conductor goes on a protective core and no other connection on one.
pub fn apply(prj: &mut Project, conns: &[Connection], tag: &str, part: &Part) {
    let Some(index) = prj.cables.iter().position(|c| c.tag == tag) else { return };
    if !prj.parts.iter().any(|p| p.number == part.number) {
        crate::parts::add_part(prj, part.clone());
    }
    let pe: HashSet<ConnectionKey> = conns.iter().filter(|k| k.cable == tag && protective(prj, k)).map(|k| k.key).collect();
    crate::ops::apply_project_cable_part(prj, index, part);
    prj.cables[index].fit_core_rows();
    sort_protective(prj, index, &pe);
}

/// Exchanges the connections of core rows so that those of `pe` are on protective cores and the
/// others are not, as far as the cable has cores for it.
fn sort_protective(prj: &mut Project, index: usize, pe: &HashSet<ConnectionKey>) {
    let names = prj.cables[index].core_list();
    let carried: BTreeMap<String, ConnectionKey> = prj.cables[index].core_rows.iter().filter(|r| names.contains(&r.name)).filter_map(|r| Some((r.name.clone(), r.connection?))).collect();
    let mut now = carried.clone();
    let wrong = |name: &String, key: &ConnectionKey| is_protective_core(name) != pe.contains(key);
    while let Some((name, key)) = now.iter().find(|(n, k)| wrong(n, k)).map(|(n, k)| (n.clone(), *k)) {
        let side = |n: &&String| is_protective_core(n) == pe.contains(&key);
        // A free core of the right kind, else one that is wrong as well.
        let to = names.iter().filter(side).find(|n| !now.contains_key(*n)).or_else(|| names.iter().filter(side).find(|n| now.get(*n).is_some_and(|k| wrong(n, k))));
        let Some(to) = to.cloned() else { break };
        now.remove(&name);
        if let Some(other) = now.insert(to, key) {
            now.insert(name, other);
        }
    }
    if now == carried {
        return;
    }
    for r in &mut prj.cables[index].core_rows {
        if carried.contains_key(&r.name) {
            r.connection = None;
        }
    }
    for (name, key) in now {
        let id = if prj.cables[index].core_row(&name).is_some() { 0 } else { prj.new_id() };
        if let Some(r) = prj.cables[index].core_row_mut(&name, || id) {
            r.connection = Some(key);
        }
    }
}

/// The cables a run of the project looks at.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Range {
    /// Only these; empty: all.
    pub only: BTreeSet<String>,
    /// Those made by hand too, not only the generated ones.
    pub manual: bool,
}

/// What a run does with a cable.
#[derive(Clone, Debug, PartialEq)]
pub struct Choice {
    pub tag: String,
    pub need: Need,
    /// `None`: no part fits.
    pub found: Option<Found>,
}

/// The parts for the cables of `range` that carry a connection, except those whose part is
/// chosen by hand only ([`Cable::manual_part`]) and those a released page shows.
pub fn plan(prj: &Project, conns: &[Connection], set: &CableSelection, range: &Range) -> Vec<Choice> {
    let taken = |c: &&Cable| {
        (range.only.is_empty() || range.only.contains(&c.tag)) && (range.manual || c.generated || !range.only.is_empty())
            && !c.manual_part && c.bus.is_none() && c.media.is_cable() && crate::ops::cable_released(prj, c.id).is_empty()
    };
    prj.cables.iter().filter(taken).filter_map(|c| {
        let need = need(prj, conns, c, set.spares, set.spares_from);
        (need.cores + need.protective > 0).then(|| Choice { tag: c.tag.clone(), found: find(prj, &need, &set.list), need })
    }).collect()
}
