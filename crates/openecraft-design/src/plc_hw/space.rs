//! The address space of the PLCs (roadmap F10.5): the areas the cards of a controller and its remote stations use, the
//! addresses taken in them and the free ones. Nothing is stored: an address is free again when its point is gone.

use super::{domain, modules, parse_address, parse_word_address, standard, word_width, Module, Scheme};
use crate::model::plc_hw::bindings;
use crate::model::{natural_cmp, Project};
use std::collections::BTreeMap;
use std::ops::Range;

/// The setting of the project that gives new points and cards the free addresses between the others.
pub const REUSE: &str = "project.plc_reuse_addresses";

/// Whether a new point or card takes a free address between the others ([`REUSE`]); else the one behind them.
pub fn reuses(prj: &Project) -> bool {
    crate::properties::get(prj, &crate::properties::Object::Project, REUSE) == "true"
}

/// The setting of the project that places PLC points without an address: they get theirs when their card or station is
/// addressed.
pub const MANUAL: &str = "project.plc_manual_addresses";

/// Whether points are placed without an address ([`MANUAL`]).
pub fn placed_without(prj: &Project) -> bool {
    crate::properties::get(prj, &crate::properties::Object::Project, MANUAL) == "true"
}

/// An area of an address space in one direction: that of a card, or a free one between them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Span {
    /// The controller, else the station the addresses belong to; empty: the cards without a station.
    pub space: String,
    pub input: bool,
    /// Empty: no card has these bytes.
    pub card: String,
    pub bytes: Range<u32>,
    /// Its bits; an area may end within a byte.
    pub bits: u32,
    /// Those that have an address, a word with all of its own.
    pub taken: u32,
}

impl Span {
    pub fn free(&self) -> u32 {
        self.bits.saturating_sub(self.taken)
    }
}

/// Where an address counts: direction, and whether in the analog area some PLCs have apart (`AIW0` beside `I0.0`).
type Region = (bool, bool);

/// The region of the word addresses with `prefix`.
pub(super) fn region(prefix: &str) -> Option<Region> {
    let letters = prefix.trim_start_matches('%').to_ascii_uppercase();
    // `AW` is the German `QW`; `PIW` is the word of the periphery at the same address.
    Some(match letters.trim_end_matches(['B', 'W', 'D', 'L']) {
        "I" | "E" | "PI" | "PE" => (true, false),
        "Q" | "A" | "PQ" | "PA" => (false, false),
        "AI" => (true, true),
        "AQ" => (false, true),
        _ => return None,
    })
}

/// The bits an address in the built-in format takes, counted from byte 0; none for a Rockwell address, which counts
/// from its slot, and for a text that is no address.
fn bits(address: &str) -> Option<Taken> {
    if let Some(a) = parse_address(address).filter(|a| a.slot.is_none()) {
        let at = u64::from(a.byte) * 8 + u64::from(a.bit);
        return Some(((a.input, false), at..at + 1));
    }
    let (prefix, byte) = parse_word_address(address)?;
    let at = u64::from(byte) * 8;
    Some((region(&prefix)?, at..at + u64::from(word_width(&prefix)) * 8))
}

type Taken = (Region, Range<u64>);

/// The addresses of the points of every card with their direction: placed ones, channels of modules, and those a card
/// keeps without a symbol.
fn taken(prj: &Project) -> BTreeMap<String, Vec<Taken>> {
    let symbols = prj.symbol_table();
    let mut out = BTreeMap::<String, Vec<_>>::new();
    let mut add = |card: &str, address: &str| {
        if let Some(b) = bits(&standard(prj, card, address)) {
            out.entry(card.to_string()).or_default().push(b);
        }
    };
    for s in prj.pages.iter().flat_map(|p| &p.symbols).filter(|s| !s.is_placement() && crate::plc::is_plc(&symbols, s)) {
        if symbols.get(&s.sym).is_some_and(|d| d.plc_channels.is_empty()) {
            add(&s.tag, &s.label);
        }
    }
    for (pi, si, index) in bindings::placed(prj) {
        let s = &prj.pages[pi].symbols[si];
        add(&s.tag, &bindings::value(prj, s.id, index, "address").unwrap_or_default());
    }
    for (card, data) in prj.plc_cards.iter() {
        data.points.iter().for_each(|p| add(card, &p.address));
    }
    out
}

/// How many bits of `area` the addresses of a card take in one direction, each once: those of the analog area only where
/// the card has no others.
fn count(taken: &[Taken], input: bool, area: Range<u64>) -> u32 {
    let analog = !taken.iter().any(|(r, _)| *r == (input, false));
    let mut parts: Vec<Range<u64>> = taken.iter().filter(|(r, _)| *r == (input, analog)).map(|(_, r)| r.start.max(area.start)..r.end.min(area.end)).filter(|r| r.start < r.end).collect();
    parts.sort_by_key(|r| r.start);
    let (mut end, mut n) = (0, 0);
    for r in parts {
        n += r.end.saturating_sub(r.start.max(end));
        end = end.max(r.end);
    }
    n as u32
}

/// The address spaces of the project by name, inputs before outputs, each from byte 0: the areas of the cards and the
/// free ones before and between them. Rockwell stations have none, their addresses count from the slot.
pub fn spans(prj: &Project) -> Vec<Span> {
    let taken = taken(prj);
    let of_card = |card: &str| taken.get(card).map(Vec::as_slice).unwrap_or_default();
    let mut spaces = BTreeMap::<String, Vec<Module>>::new();
    for st in prj.plc.stations.iter().filter(|s| s.scheme != Scheme::Rockwell) {
        spaces.entry(domain(prj, st)).or_default().extend(modules(prj, st.id));
    }
    spaces.entry(String::new()).or_default().extend(modules(prj, 0));
    let mut spaces: Vec<_> = spaces.into_iter().collect();
    spaces.sort_by(|a, b| a.0.is_empty().cmp(&b.0.is_empty()).then_with(|| natural_cmp(&a.0, &b.0)));
    let mut out = Vec::new();
    for (space, modules) in spaces {
        for input in [true, false] {
            let areas = modules.iter().flat_map(|m| m.areas.iter().filter(|a| a.input() == input).map(|a| (m.card.as_str(), a.bits())));
            let mut areas: Vec<(&str, Range<u64>)> = areas.filter(|(_, r)| r.start < r.end).collect();
            areas.sort_by(|a, b| (a.1.start, a.1.end).cmp(&(b.1.start, b.1.end)).then_with(|| natural_cmp(a.0, b.0)));
            let mut end = 0;
            for (card, area) in areas {
                let bytes = (area.start / 8) as u32..area.end.div_ceil(8) as u32;
                if bytes.start > end {
                    out.push(Span { space: space.clone(), input, card: String::new(), bytes: end..bytes.start, bits: (bytes.start - end) * 8, taken: 0 });
                }
                end = end.max(bytes.end);
                out.push(Span { space: space.clone(), input, card: card.into(), bits: (area.end - area.start) as u32, taken: count(of_card(card), input, area), bytes });
            }
        }
    }
    out
}

/// The first byte of a free area of `size` bytes between the cards in one direction, on an even byte with `analog`; none: there is no such gap. All address spaces count, a new card is on no station yet.
pub(super) fn gap(prj: &Project, input: bool, size: u32, analog: bool) -> Option<u32> {
    let cards = prj.plc.stations.iter().filter(|s| s.scheme != Scheme::Rockwell).map(|s| s.id).chain([0]);
    let areas = cards.flat_map(|id| modules(prj, id)).flat_map(|m| m.areas).filter(|a| a.input() == input).map(|a| a.bits());
    let points = taken(prj).into_values().flatten().filter(|(r, _)| *r == (input, false)).map(|(_, r)| r);
    let mut used: Vec<Range<u32>> = areas.chain(points).map(|r| (r.start / 8) as u32..r.end.div_ceil(8) as u32).collect();
    used.sort_by_key(|r| r.start);
    let mut at = 0;
    for r in used {
        if r.start >= at && r.start - at >= size {
            return Some(at);
        }
        at = at.max(r.end);
        if analog {
            at = at.next_multiple_of(2);
        }
    }
    None
}

/// The first address of `size` bits in `of` from the bit `from`, in steps of its size, that no point of `card` has.
pub(super) fn first_free(prj: &Project, card: &str, of: Region, from: u64, size: u64) -> u64 {
    let taken = taken(prj).remove(card).unwrap_or_default();
    let used: Vec<Range<u64>> = taken.into_iter().filter(|(r, _)| *r == of).map(|(_, r)| r).collect();
    let mut at = from;
    while used.iter().any(|r| r.start < at + size && at < r.end) {
        at += size;
    }
    at
}

#[cfg(test)]
mod tests;
