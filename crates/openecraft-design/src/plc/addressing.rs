//! Addresses of a whole station in one run (roadmap F10.4): the cards follow each other in the order of their racks,
//! inputs and outputs apart, without a gap. What a run changes and what stands against it is returned before it is kept.

use crate::plc_hw::{modules, point_counts, rack_cards, AddressArea, ModuleKind, Module, Scheme};
use crate::model::{natural_cmp, PlcCard, Project};
use crate::netlist::Netlist;
use super::Point;
use openecraft_i18n::{tr, tr_fmt};
use std::collections::BTreeSet;

/// Where a run begins, inputs and outputs each; none: at the first byte the cards have there now. Analog cards follow
/// the digital ones of their direction unless they get a start byte of their own.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Starts {
    pub digital: [Option<u32>; 2],
    pub analog: [Option<u32>; 2],
}

/// The start bytes of a card, inputs and outputs; none where it has no bytes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CardStart {
    pub card: String,
    pub before: [Option<u32>; 2],
    pub after: [Option<u32>; 2],
}

/// A point whose address a run changes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AddressChange {
    pub card: String,
    /// The symbol of the point and its channel in a module symbol.
    pub symbol: u64,
    pub channel: Option<usize>,
    pub terminal: String,
    pub before: String,
    pub after: String,
}

/// What a run does.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AddressRun {
    pub cards: Vec<CardStart>,
    pub points: Vec<AddressChange>,
    /// Points that keep their address because they are left out of addressing.
    pub kept: usize,
    /// What stands against it: it is not to be kept while there is any.
    pub conflicts: Vec<String>,
}

/// The cards of a station in the order they are addressed: rack by rack, then those on no rack.
fn station_cards(prj: &Project, station: u64) -> Vec<String> {
    let mut racks: Vec<_> = prj.plc.station_by_id(station).map(|s| s.racks.iter().collect()).unwrap_or_default();
    racks.sort_by(|a, b| natural_cmp(&a.number, &b.number));
    let mut out: Vec<String> = racks.iter().flat_map(|r| rack_cards(prj, r.id)).filter(|c| prj.plc_cards[c.as_str()].station == station).collect();
    let rest: Vec<String> = modules(prj, station).into_iter().map(|m| m.card).filter(|c| !out.contains(c)).collect();
    out.extend(rest);
    out
}

/// A card with words only in this direction, which start on an even byte.
fn is_analog(prj: &Project, m: &Module, input: bool) -> bool {
    let (points, digital, _) = point_counts(prj, &m.card)[usize::from(!input)];
    if points > 0 {
        return digital == 0;
    }
    m.description.as_ref().is_some_and(|d| d.kind == if input { ModuleKind::AnalogInput } else { ModuleKind::AnalogOutput })
}

/// Addresses the cards of the station `station` one after the other; with `remote` the remote stations of the
/// controller follow it, by device number. The project is changed: with conflicts the caller is to drop the change.
pub fn address_station(prj: &mut Project, station: u64, remote: bool, starts: &Starts) -> Result<AddressRun, String> {
    let head = prj.plc.station_by_id(station).ok_or_else(|| tr("Choose a PLC station").to_string())?;
    let mut stations = vec![head];
    if remote {
        let mut devices: Vec<_> = prj.plc.stations.iter().filter(|s| s.controller == station && s.id != station).collect();
        devices.sort_by(|a, b| a.device_number.cmp(&b.device_number).then_with(|| natural_cmp(&a.name, &b.name)));
        stations.extend(devices);
    }
    if let Some(s) = stations.iter().find(|s| s.scheme == Scheme::Rockwell) {
        return Err(tr_fmt!("The addresses of station {} count from the slot of a card: there is no start byte to give", s.name));
    }
    let in_run: Vec<Module> = stations.iter().flat_map(|s| {
        let mut all = modules(prj, s.id);
        station_cards(prj, s.id).into_iter().filter_map(|c| all.iter().position(|m| m.card == c).map(|i| all.swap_remove(i))).collect::<Vec<_>>()
    }).collect();
    if in_run.is_empty() {
        return Err(tr_fmt!("Station {} has no PLC cards", head.name));
    }
    let mut run = AddressRun::default();
    let sizes = |m: &Module| [m.input_bytes, m.output_bytes];
    run.cards = in_run.iter().map(|m| {
        let now = [m.input_start, m.output_start];
        CardStart { card: m.card.clone(), before: std::array::from_fn(|d| (sizes(m)[d] > 0).then_some(now[d])), after: [None; 2] }
    }).collect();
    for d in 0..2 {
        let first = run.cards.iter().filter_map(|c| c.before[d]).min().unwrap_or(0);
        let mut next = starts.digital[d].unwrap_or(first);
        let mut next_analog = starts.analog[d];
        for (c, m) in run.cards.iter_mut().zip(&in_run).filter(|(c, _)| c.before[d].is_some()) {
            let analog = is_analog(prj, m, d == 0);
            let at = if analog { next_analog.as_mut().unwrap_or(&mut next) } else { &mut next };
            if analog {
                if starts.analog[d] == Some(*at) && *at % 2 != 0 {
                    run.conflicts.push(tr_fmt!("Card {} does not fit at byte {}: its words start on an even byte", m.card, at));
                }
                *at = at.checked_next_multiple_of(2).unwrap_or(u32::MAX);
            }
            c.after[d] = Some(*at);
            *at = at.checked_add(sizes(m)[d]).ok_or_else(|| tr_fmt!("Card {} does not fit behind byte {}", m.card, at))?;
        }
    }
    let points = |prj: &Project| super::points(prj, &Netlist::build(prj, true));
    let cards: BTreeSet<String> = run.cards.iter().map(|c| c.card.clone()).collect();
    let before: Vec<Point> = points(prj).into_iter().filter(|p| cards.contains(&p.card)).collect();
    let excluded = |prj: &Project, p: &Point| super::not_addressed(prj, &prj.pages[p.page].symbols[p.sym]);
    run.kept = before.iter().filter(|p| excluded(prj, p)).count();
    for c in &run.cards {
        let old = prj.plc_cards.get(c.card.as_str()).cloned().unwrap_or_default();
        let mut data = old.clone();
        match c.after {
            [Some(i), o] => (data.start_byte, data.output_byte) = (i, o.filter(|o| *o != i)),
            [None, Some(o)] => (data.start_byte, data.output_byte) = (o, None),
            [None, None] => {}
        }
        let size = in_run.iter().find(|m| m.card == c.card).map(sizes).unwrap_or_default();
        move_words(prj, &c.card, &old, &data, size);
        super::set_card(prj, &c.card, data);
        super::readdress(prj, &c.card);
    }
    let after = points(prj);
    for p in &before {
        let Some(now) = after.iter().find(|q| (q.id, q.channel_index) == (p.id, p.channel_index)).filter(|q| q.address != p.address) else { continue };
        run.points.push(AddressChange { card: p.card.clone(), symbol: p.id, channel: p.channel_index, terminal: p.terminal.clone(), before: p.address.clone(), after: now.address.clone() });
    }
    conflicts(prj, &cards, &mut run.conflicts);
    Ok(run)
}

/// Moves the words beside digital points with their card, which [`super::readdress`] leaves as they are.
fn move_words(prj: &mut Project, card: &str, old: &PlcCard, new: &PlcCard, size: [u32; 2]) {
    let symbols = prj.symbol_table();
    for (d, input) in [true, false].into_iter().enumerate() {
        let (from, to) = (old.start(input), new.start(input));
        if from == to || super::single_points(prj, &symbols, card, input, false).is_empty() {
            continue;
        }
        for (pi, si) in super::single_points(prj, &symbols, card, input, true) {
            let s = &prj.pages[pi].symbols[si];
            let Some((prefix, byte)) = crate::plc_hw::parse_word_address(&crate::plc_hw::standard(prj, card, &s.label)).filter(|(_, b)| (from..from.saturating_add(size[d])).contains(b)) else { continue };
            if !super::not_addressed(prj, s) {
                let at = byte - from + to;
                let own = crate::plc_hw::own_prefix(&prefix) || crate::plc_hw::address_schemes::of_card(prj, card).is_none();
                prj.pages[pi].symbols[si].label = if own { format!("{prefix}{at}") } else { crate::plc_hw::word_at(prj, card, input, at) };
            }
        }
    }
}

/// The areas of the cards `cards` that meet one of another card of their address space, and the addresses used twice.
fn conflicts(prj: &Project, cards: &BTreeSet<String>, out: &mut Vec<String>) {
    let all: Vec<(String, Module)> = prj.plc.stations.iter().flat_map(|s| {
        let domain = crate::plc_hw::domain(prj, s);
        modules(prj, s.id).into_iter().map(move |m| (domain.clone(), m))
    }).collect();
    let meet = |a: &[AddressArea], b: &[AddressArea]| a.iter().find(|a| b.iter().any(|b| a.overlaps(b))).copied();
    for (i, (domain, a)) in all.iter().enumerate() {
        for (_, b) in all[i + 1..].iter().filter(|(o, b)| o == domain && (cards.contains(&a.card) || cards.contains(&b.card))) {
            if let Some(area) = meet(&a.areas, &b.areas) {
                out.push(tr_fmt!("Cards {} and {} share addresses from {}", a.card, b.card, area));
            }
        }
    }
    for (address, points) in super::duplicate_addresses(prj, &Netlist::build(prj, true)) {
        if points.iter().any(|p| cards.contains(&p.card)) {
            let mut names: Vec<&str> = points.iter().map(|p| p.card.as_str()).collect();
            names.sort_unstable();
            names.dedup();
            out.push(tr_fmt!("Address {} is used {} times ({})", address, points.len(), names.join(", ")));
        }
    }
}

#[cfg(test)]
mod tests;
