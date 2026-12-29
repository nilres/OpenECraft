//! The connection points joined with each other by connections, jumpers and terminals, neutral
//! and minus conductors left out.

use super::*;

/// The neutral pole of a switch or residual current device ("N", "N'").
pub(super) fn neutral_pole(s: &SymbolInst, pin: usize) -> bool {
    s.pins.get(pin).is_some_and(|x| x.trim().trim_end_matches('\'').eq_ignore_ascii_case("n"))
}

pub(super) struct Joined<'a> {
    prj: &'a Project,
    ends: HashMap<PinRef, Vec<PinRef>>,
    /// The cable each wire names, and the cables with a drawn or assigned connection.
    named: HashMap<(usize, u64), &'a str>,
    drawn: HashSet<&'a str>,
    /// The connection points of each busbar.
    bars: HashMap<&'a str, Vec<PinRef>>,
    /// The points of the terminal at each point of a piece of it, and the other way round.
    pieces: HashMap<PinRef, Vec<PinRef>>,
}

impl<'a> Joined<'a> {
    pub fn new(prj: &'a Project, conns: &[Connection]) -> Joined<'a> {
        let mut ends: HashMap<PinRef, Vec<PinRef>> = HashMap::new();
        // The neutral and the minus join every circuit: they do not lead to the loads of a cable.
        use crate::model::potentials::PotentialKind::{DcMinus, N};
        let neutral = |name: &str| matches!(crate::potentials::net_kind(prj, name), N | DcMinus);
        for k in conns.iter().filter(|k| !neutral(&k.net) && !neutral(&k.potential)) {
            ends.entry(k.a).or_default().push(k.b);
            ends.entry(k.b).or_default().push(k.a);
        }
        let wires = prj.pages.iter().enumerate().flat_map(|(pi, p)| p.wires.iter().map(move |w| (pi, w)));
        let named: HashMap<(usize, u64), &str> = wires.filter(|(_, w)| !w.cable.is_empty()).map(|(pi, w)| ((pi, w.id), w.cable.as_str())).collect();
        let rows = prj.cables.iter().filter(|c| c.core_rows.iter().any(|r| r.connection.is_some())).map(|c| c.tag.as_str());
        let drawn = named.values().copied().chain(rows).collect();
        let mut bars: HashMap<&str, Vec<PinRef>> = HashMap::new();
        for (page, sym, s) in prj.pages.iter().enumerate().filter(|(_, p)| prj.analysed(p)).flat_map(|(pi, p)| p.symbols.iter().enumerate().map(move |(si, s)| (pi, si, s))) {
            if !s.tag.is_empty() && prj.symbol(&s.sym).is_some_and(|d| s.func(&d) == Func::Busbar) {
                bars.entry(s.tag.as_str()).or_default().extend((0..s.pins.len()).map(|pin| PinRef { page, sym, pin }));
            }
        }
        Joined { prj, ends, named, drawn, bars, pieces: join_pieces(prj) }
    }

    /// The drawing does not tell which connections the cable has (`on`: those it is taken to
    /// have): a wire or a row of its cores names one and no connection does, or theirs run over wires of another cable.
    /// One between the source and the target the cable states (`place_installation`) is told.
    pub fn untraced(&self, cable: &Cable, on: &[&Connection]) -> bool {
        let tag = cable.tag.as_str();
        if on.is_empty() {
            return self.drawn.contains(tag);
        }
        let other = |w: &(usize, u64)| self.named.get(w).is_some_and(|c| *c != tag);
        let stated = |key: &str| cable.own(self.prj, key).filter(|t| !t.is_empty());
        let ends = stated("cable.source").zip(stated("cable.target"));
        let told = |k: &Connection| {
            let [a, b] = [k.a, k.b].map(|p| self.prj.pages[p.page].symbols[p.sym].tag.as_str());
            ends.as_ref().is_some_and(|(s, t)| (a == s.as_ref() && b == t.as_ref()) || (b == s.as_ref() && a == t.as_ref()))
        };
        on.iter().filter(|k| !crate::potentials::is_protective(self.prj, &k.net)).any(|k| k.wires.iter().any(other) && !told(k))
    }

    /// The connection points a connection leads to from `p`.
    pub fn next(&self, p: PinRef) -> &[PinRef] {
        self.ends.get(&p).map_or(&[], |v| v)
    }

    /// The points of the pieces of the distributed terminal `p` is a point of, or those of the terminal of a piece.
    pub fn pieces(&self, p: PinRef) -> &[PinRef] {
        self.pieces.get(&p).map_or(&[], |v| v)
    }

    /// The other connection points of the busbar `p` is one of.
    pub fn bar(&self, p: PinRef) -> &[PinRef] {
        let s = &self.prj.pages[p.page].symbols[p.sym];
        let busbar = || self.prj.symbol(&s.sym).is_some_and(|d| s.func(&d) == Func::Busbar);
        self.bars.get(s.tag.as_str()).filter(|_| busbar()).map_or(&[], |v| v)
    }
}

/// The points of terminals and their pieces that are one: as the netlist joins them, which keeps the pieces apart where
/// the sides of the terminals are.
fn join_pieces(prj: &Project) -> HashMap<PinRef, Vec<PinRef>> {
    let mut out: HashMap<PinRef, Vec<PinRef>> = HashMap::new();
    let pieces = prj.pieces();
    if pieces.is_empty() {
        return out;
    }
    for (page, sym, s) in prj.pages.iter().enumerate().filter(|(_, p)| prj.analysed(p)).flat_map(|(pi, p)| p.symbols.iter().enumerate().map(move |(si, s)| (pi, si, s))) {
        for &(piece_page, piece) in pieces.get(&s.id).into_iter().flatten() {
            for pin in 0..prj.pages[piece_page].symbols[piece].pins.len() {
                let Some(last) = s.pins.len().checked_sub(1) else { continue };
                let (own, there) = (PinRef { page, sym, pin: pin.min(last) }, PinRef { page: piece_page, sym: piece, pin });
                out.entry(own).or_default().push(there);
                out.entry(there).or_default().push(own);
            }
        }
    }
    out
}
