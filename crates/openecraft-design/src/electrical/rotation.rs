//! The phase sequence at the three-phase motors: which phases reach U, V and W through the
//! switches, contactors and protective devices, each taken as closed.

use super::{conductor_partner, is_protective, net_kind, passes_current, through_partner};
use crate::functions::kind_of;
use crate::model::*;
use crate::netlist::Netlist;
use crate::potentials::PotentialKind;
use openecraft_parts::FnKind;
use std::collections::{BTreeSet, HashSet};

/// A motor that turns backwards with every contactor closed.
#[derive(Clone, Debug, PartialEq)]
pub struct Reversed {
    pub tag: String,
    /// The potentials at U, V and W.
    pub phases: [String; 3],
    /// Page index and symbol id.
    pub target: (usize, u64),
}

/// The three-phase motors whose phases arrive in the order of anticlockwise rotation (L1-L3-L2) and are not
/// exchanged by a contactor: a reversing starter brings two phases to a winding, and such a motor is left out,
/// as is one behind a converter or a soft starter, whose phases are not those of the mains.
pub fn reversed_motors(prj: &Project, nl: &Netlist) -> Vec<Reversed> {
    let mut out = Vec::new();
    for (page, pg) in prj.pages.iter().enumerate().filter(|(_, p)| prj.analysed(p)) {
        for s in pg.symbols.iter().filter(|s| !s.tag.is_empty() && kind_of(prj, s) == Some(FnKind::Motor3)) {
            let phase = |winding: char| -> Option<String> {
                let pin = s.pins.iter().position(|p| matches!(p.trim().strip_prefix(winding), Some("" | "1")))?;
                let mut found = phases_at(prj, nl, *nl.pin_net.get(&(s.id, pin))?).into_iter();
                found.next().filter(|_| found.next().is_none())
            };
            let (Some(u), Some(v), Some(w)) = (phase('U'), phase('V'), phase('W')) else { continue };
            let (Some(a), Some(b), Some(c)) = (number(&u), number(&v), number(&w)) else { continue };
            if matches!((a, b, c), (1, 3, 2) | (3, 2, 1) | (2, 1, 3)) {
                out.push(Reversed { tag: s.tag.clone(), phases: [u, v, w], target: (page, s.id) });
            }
        }
    }
    out
}

/// The number of a phase by its name: 2 for `L2` and `1L2`.
fn number(name: &str) -> Option<u8> {
    let digit = name.trim().strip_suffix(['1', '2', '3'])?;
    digit.ends_with(['L', 'l']).then(|| name.trim().as_bytes()[digit.len()] - b'0')
}

/// The phase potentials that reach net `from`.
fn phases_at(prj: &Project, nl: &Netlist, from: usize) -> BTreeSet<String> {
    let (mut todo, mut seen, mut out) = (vec![from], HashSet::new(), BTreeSet::new());
    while let Some(n) = todo.pop() {
        if !seen.insert(n) {
            continue;
        }
        let net = &nl.nets[n];
        if net.named && net_kind(prj, &net.name) == PotentialKind::L {
            out.insert(net.name.clone());
            continue;
        }
        for p in &net.pins {
            let s = &prj.pages[p.page].symbols[p.sym];
            if !passes_current(prj, s) && !is_protective(prj, s) && conductor_partner(prj, s, p.pin).is_none() {
                continue;
            }
            todo.extend(through_partner(prj, s, p.pin).and_then(|j| nl.pin_net.get(&(s.id, j))));
        }
    }
    out
}
