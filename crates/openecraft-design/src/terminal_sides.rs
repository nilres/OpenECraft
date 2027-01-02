//! The external side of the terminals of a strip by where the connected devices are (roadmap F08.3).

use crate::model::*;
use crate::netlist::{Connection, PinRef};
use crate::{rules, strips};
use std::collections::{HashMap, HashSet};

/// The terminals of a strip whose external side the locations of the connected devices decide.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ByLocation {
    /// The ids of those that have it the other way round now ([`strips::swap_sides`]).
    pub swap: Vec<u64>,
    /// The keys of those where the locations say nothing: no location, or devices of another one at neither side or both.
    pub open: Vec<String>,
}

/// Which terminals of `strip` have a device of another location at one side only, their pieces included: that side is the
/// external one. Only what is connected directly counts, jumpers do not. `conns`: the connections of the project.
pub fn by_location(prj: &Project, conns: &[Connection], strip: &str) -> ByLocation {
    let list = strips::terminals(prj, strip);
    let pieces = prj.pieces();
    let drawn = |t: &strips::Terminal| std::iter::once((t.page, t.sym)).chain(pieces.get(&t.id).into_iter().flatten().copied()).collect::<Vec<_>>();
    // The other ends by the symbols of the strip: the connections are gone through once.
    let own: HashSet<(usize, usize)> = list.iter().flat_map(drawn).collect();
    let mut ends: HashMap<(usize, usize), Vec<(usize, PinRef)>> = HashMap::new();
    for (at, other) in conns.iter().filter(|c| c.joint.is_empty()).flat_map(|c| [(c.a, c.b), (c.b, c.a)]) {
        if own.contains(&(at.page, at.sym)) {
            ends.entry((at.page, at.sym)).or_default().push((at.pin, other));
        }
    }
    let mut out = ByLocation::default();
    for t in list {
        let places = drawn(&t);
        let home = rules::location(prj, PinRef { page: t.page, sym: t.sym, pin: 0 });
        let away = |bottom: bool| {
            !home.is_empty()
                && places.iter().any(|at| {
                    let Some(ends) = ends.get(at) else { return false };
                    let pins = prj.symbol(&prj.pages[at.0].symbols[at.1].sym).map_or(vec![usize::from(bottom)], |d| d.side_pins(bottom));
                    let far = |other: &PinRef| {
                        let location = rules::location(prj, *other);
                        !places.contains(&(other.page, other.sym)) && !location.is_empty() && location != home
                    };
                    ends.iter().any(|(pin, other)| pins.contains(pin) && far(other))
                })
        };
        match (away(false), away(true)) {
            (above, below) if above == below => out.open.push(t.key),
            (_, below) if below != strips::external_below(prj, &prj.pages[t.page].symbols[t.sym]) => out.swap.push(t.id),
            _ => {}
        }
    }
    out
}
