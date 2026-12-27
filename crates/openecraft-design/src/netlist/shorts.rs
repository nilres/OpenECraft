//! What joins potentials that belong apart: the wires, symbols and jumpers of a short circuit in the wiring.

use super::{Net, Netlist};
use crate::model::*;
use crate::potentials::short_names;
use crate::symbols::Func;
use std::collections::{BTreeMap, BTreeSet};

/// Something of the drawing that joins potentials.
#[derive(Clone, Debug, PartialEq)]
pub enum Joint {
    /// Page index and wire ID.
    Wire(usize, u64),
    /// Page index and symbol ID.
    Symbol(usize, u64),
    /// The strip and the index of the link in its jumpers.
    Jumper(String, usize),
}

/// Potentials joined by the wiring.
#[derive(Clone, Debug, PartialEq)]
pub struct Short {
    /// The names of the potentials, sorted.
    pub potentials: Vec<String>,
    /// Each of these joins the potentials alone: without any one of them they are apart, each with devices of
    /// its own where the wiring allows it. When `together`, the potentials are joined in more than one way, and
    /// they are only apart without all of these.
    pub joints: Vec<Joint>,
    pub together: bool,
}

/// The short circuits between potentials in the wiring of the project, those the check of the devices reports
/// ([`short_names`]); terminals and their jumpers count as closed.
pub fn shorts(prj: &Project) -> Vec<Short> {
    let nl = Netlist::build(prj, true);
    let found = nl.nets.iter().enumerate().map(|(i, net)| (i, short_names(prj, net)));
    found.filter(|(_, names)| !names.is_empty()).map(|(i, names)| joints_of(prj, &nl, i, names.into_iter().map(String::from).collect())).collect()
}

fn is_potential(prj: &Project, s: &SymbolInst) -> bool {
    prj.symbol(&s.sym).is_some_and(|d| s.func(&d) == Func::Potential)
}

fn joints_of(prj: &Project, nl: &Netlist, index: usize, names: BTreeSet<String>) -> Short {
    let net = &nl.nets[index];
    // The other pages have no part in the net: without them each try is quick.
    let pages: BTreeSet<usize> = net.pins.iter().map(|p| p.page).chain(net.wires.iter().map(|w| w.0)).collect();
    let mut small = prj.clone();
    for (_, page) in small.pages.iter_mut().enumerate().filter(|(i, _)| !pages.contains(i)) {
        page.symbols.clear();
        page.wires.clear();
    }
    let mut all: Vec<Joint> = net.wires.iter().map(|&(page, id)| Joint::Wire(page, id)).collect();
    let mut points: BTreeMap<u64, usize> = BTreeMap::new();
    for ((id, _), _) in nl.connection_point_net.iter().filter(|(_, &n)| n == index) {
        *points.entry(*id).or_default() += 1;
    }
    let mut strips = BTreeSet::new();
    for &page in &pages {
        for s in &prj.pages[page].symbols {
            let Some(&n) = points.get(&s.id) else { continue };
            if prj.strips.contains_key(&s.tag) {
                strips.insert(s.tag.clone());
            }
            let joins_pages = prj.symbol(&s.sym).is_some_and(|d| matches!(s.func(&d), Func::Interruption | Func::Plug(_)));
            if (n > 1 || joins_pages) && !is_potential(prj, s) {
                all.push(Joint::Symbol(page, s.id));
            }
        }
    }
    // Last first, so that taking several out leaves the indices of the others.
    all.extend(strips.iter().flat_map(|tag| (0..prj.strips[tag].links.len()).rev().map(|i| Joint::Jumper(tag.clone(), i))));
    let potentials = names.iter().cloned().collect();
    let tried: Vec<(&Joint, Parting)> = all.iter().map(|j| (j, without(&small, &names, &[j]))).collect();
    let of = |wanted: fn(Parting) -> bool| tried.iter().filter(|(_, p)| wanted(*p)).map(|(j, _)| (*j).clone()).collect::<Vec<Joint>>();
    // The wire from a potential to its first device parts them too, but is seldom the mistake.
    let between = of(|p| p == Parting::WithDevices);
    if !between.is_empty() {
        return Short { potentials, joints: between, together: false };
    }
    // Several ways: put back what is not needed to keep the potentials apart.
    let mut out: Vec<&Joint> = tried.iter().filter(|(_, p)| *p == Parting::Joined).map(|(j, _)| *j).collect();
    if without(&small, &names, &out) != Parting::Joined {
        for j in out.clone() {
            let rest: Vec<&Joint> = out.iter().copied().filter(|k| *k != j).collect();
            if without(&small, &names, &rest) != Parting::Joined {
                out = rest;
            }
        }
        if without(&small, &names, &out) == Parting::WithDevices {
            return Short { potentials, joints: out.into_iter().cloned().collect(), together: true };
        }
    }
    Short { potentials, joints: of(|p| p != Parting::Joined), together: false }
}

/// How potentials are without some of what joins them.
#[derive(Clone, Copy, PartialEq)]
enum Parting {
    /// Still a short circuit.
    Joined,
    /// No short circuit, one of them without a device.
    Bare,
    /// No short circuit, each with a device.
    WithDevices,
}

fn without(prj: &Project, names: &BTreeSet<String>, joints: &[&Joint]) -> Parting {
    let mut prj = prj.clone();
    for j in joints {
        match j {
            Joint::Wire(page, id) => prj.pages[*page].wires.retain(|w| w.id != *id),
            Joint::Symbol(page, id) => prj.pages[*page].symbols.retain(|s| s.id != *id),
            Joint::Jumper(strip, i) => {
                if let Some(s) = prj.strips.get_mut(strip) {
                    s.links.remove(*i);
                }
            }
        }
    }
    let nl = Netlist::build(&prj, true);
    let nets: Vec<&Net> = nl.nets.iter().filter(|n| n.labels.iter().any(|l| names.contains(&l.0))).collect();
    if nets.iter().any(|n| !short_names(&prj, n).is_empty()) {
        return Parting::Joined;
    }
    let device = |net: &&Net| net.pins.iter().any(|p| !matches!(prj.symbol(&prj.pages[p.page].symbols[p.sym].sym).map(|d| d.func), Some(Func::Potential | Func::Interruption)));
    let named = names.iter().all(|name| nets.iter().any(|n| n.labels.iter().any(|l| l.0 == *name)));
    if named && nets.iter().all(device) { Parting::WithDevices } else { Parting::Bare }
}

#[cfg(test)]
mod tests;
