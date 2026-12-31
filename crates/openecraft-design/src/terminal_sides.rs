//! The external side of the terminals of a strip by where the connected devices are (roadmap F08.3).

use crate::model::*;
use crate::netlist::{Connection, PinRef};
use crate::{rules, strips};

/// The terminals of `strip` whose external side the locations of the connected devices decide.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ByLocation {
    /// The ids of those that have it the other way round now ([`strips::swap_sides`]).
    pub swap: Vec<u64>,
    /// The keys of those where the locations say nothing: no location, or devices of another one at neither side or both.
    pub open: Vec<String>,
}

/// Which terminals of `strip` have a device of another location at one side only: that side is the external one. Only
/// what is connected directly counts, jumpers do not. `conns`: the connections of the project.
pub fn by_location(prj: &Project, conns: &[Connection], strip: &str) -> ByLocation {
    let mut out = ByLocation::default();
    let pieces = prj.pieces();
    for t in strips::all_terminals(prj, strip) {
        let away = |bottom: bool| {
            let side = |page: usize, sym: usize| prj.symbol(&prj.pages[page].symbols[sym].sym).map_or(vec![usize::from(bottom)], |d| d.side_pins(bottom));
            // The terminal and its pieces.
            let drawn: Vec<(usize, usize)> = std::iter::once((t.page, t.sym)).chain(pieces.get(&t.id).into_iter().flatten().copied()).collect();
            let at = |p: PinRef| drawn.contains(&(p.page, p.sym)) && side(p.page, p.sym).contains(&p.pin);
            let home = rules::location(prj, PinRef { page: t.page, sym: t.sym, pin: 0 });
            let ends = conns.iter().filter(|c| c.joint.is_empty()).flat_map(|c| [(c.a, c.b), (c.b, c.a)]);
            let mut far = ends.filter(|(own, _)| at(*own)).map(|(_, other)| rules::location(prj, other));
            !home.is_empty() && far.any(|l| !l.is_empty() && l != home)
        };
        if t.page == strips::OFF_PAGE {
            out.open.push(t.key);
            continue;
        }
        match (away(false), away(true)) {
            (above, below) if above == below => out.open.push(t.key),
            (_, below) if below != strips::external_below(prj, strips::symbol_of(prj, &t)) => out.swap.push(t.id),
            _ => {}
        }
    }
    out
}
