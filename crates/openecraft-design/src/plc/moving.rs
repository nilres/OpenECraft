//! Moving inputs and outputs to other points of the PLC cards (roadmap F10.5): what a function is (its place in the
//! drawing with the wires, symbolic address and function text) stays together and becomes another point of a card, with
//! the designation, the address and the channel data of that point.

use super::{kept_point, not_addressed, points, safety_pairs, safety_signal, unplaced_points, Point};
use crate::model::plc_hw::{signal_functions, CardPoint, PointGroup};
use crate::model::released::Refusal;
use crate::model::{natural_cmp, Project};
use crate::netlist::Netlist;
use crate::parts::FnKind;
use openecraft_i18n::{tr, tr_fmt};
use std::collections::{BTreeMap, BTreeSet};

/// The values of a symbol that say what the point of the card is, not what is connected to it.
const OF_THE_POINT: [&str; 6] = ["plc.channel_designation", "plc.signal_type", "plc.signal_range", "plc.data_type", "plc.subdevice", "plc.not_addressed"];

/// A point of a card: drawn, kept without a symbol, or offered by the function templates of the card's part.
#[derive(Clone, Debug, PartialEq)]
pub struct Place {
    pub card: String,
    pub designation: String,
    pub address: String,
    pub channel: String,
    /// The signal type, e.g. DI or F-DI; what is moved keeps it. A point marked as fail-safe has that of one: F-DI.
    pub signal: String,
    pub symbolic: String,
    pub text: String,
    /// The symbol of the point, if it is drawn.
    pub symbol: Option<u64>,
    group: PointGroup,
    /// A subdevice addresses it or it is left out of addressing, which only a drawn point holds.
    special: bool,
    data: CardPoint,
    template: u32,
}

impl Place {
    /// Nothing is assigned to the point.
    pub fn is_free(&self) -> bool {
        self.symbol.is_none() && self.symbolic.trim().is_empty() && self.text.trim().is_empty()
    }

    /// The point as it is typed and shown, `-A1:3`; one without a designation by its address, `-A1:I0.3`.
    pub fn name(&self) -> String {
        format!("{}:{}", self.card, if self.designation.is_empty() { &self.address } else { &self.designation })
    }

    /// The point is one of a safety card: only such a point takes a fail-safe input or output.
    pub fn is_fail_safe(&self) -> bool {
        safety_signal(&self.signal)
    }

    /// Whether what is at one of the points can be at the other.
    pub fn takes(&self, other: &Place) -> bool {
        let drawn = |a: &Place, b: &Place| a.symbol.is_some() || !b.special;
        self.signal == other.signal && self.group == other.group && drawn(self, other) && drawn(other, self)
    }
}

/// Why what is at one of the points cannot be at the other.
fn unlike(a: &Place, b: &Place) -> String {
    match (a.is_fail_safe(), b.is_fail_safe()) {
        (true, false) => tr_fmt!("{} is fail-safe and {} is not: a fail-safe input or output needs a point of a safety card (signal type F-DI or F-DO)", a.name(), b.name()),
        (false, true) => tr_fmt!("{} is fail-safe and {} is not: a fail-safe input or output needs a point of a safety card (signal type F-DI or F-DO)", b.name(), a.name()),
        _ => tr_fmt!("{} and {} are not points of the same kind", a.name(), b.name()),
    }
}

/// The signal type of a fail-safe point: `DI` as `F-DI`.
fn fail_safe_signal(signal: &str) -> String {
    signal.split('/').map(|t| if safety_signal(t) { t.to_string() } else { format!("F-{t}") }).collect::<Vec<_>>().join("/")
}

/// The signal type a point has: the one given, else by what its symbol is.
fn signal(given: &str, input: bool, analog: bool) -> String {
    let names: Vec<String> = given.split('/').map(|t| t.trim().to_ascii_uppercase()).filter(|t| !t.is_empty()).collect();
    if signal_functions(given).is_empty() {
        return match (input, analog) {
            (true, false) => "DI",
            (false, false) => "DO",
            (true, true) => "AI",
            (false, true) => "AO",
        }.into();
    }
    names.join("/")
}

fn drawn(prj: &Project, p: &Point) -> Place {
    let s = &prj.pages[p.page].symbols[p.sym];
    let kind = signal(&p.signal_type, p.input, p.analog_type.is_some());
    let kind = if p.fail_safe { fail_safe_signal(&kind) } else { kind };
    let own = |key: &str| s.own(prj, key).map(|v| v.trim().to_string()).unwrap_or_default();
    let mut data = kept_point(prj, &p.card, &p.terminal).cloned().unwrap_or_default();
    data.designation.clone_from(&p.terminal);
    data.address.clone_from(&p.address);
    data.channel.clone_from(&p.channel);
    data.signal_type.clone_from(&kind);
    data.signal_range.clone_from(&p.signal_range);
    if !own("plc.data_type").is_empty() {
        data.data_type = own("plc.data_type");
    }
    Place {
        card: p.card.clone(),
        designation: p.terminal.clone(),
        address: p.address.clone(),
        channel: p.channel.clone(),
        signal: kind,
        symbolic: p.symbolic.clone(),
        text: p.function_text.clone(),
        symbol: Some(p.id),
        group: p.group,
        special: p.subdevice != 0 || not_addressed(prj, s),
        data,
        template: s.template,
    }
}

fn unplaced(card: &str, p: &CardPoint, template: u32) -> Place {
    Place {
        card: card.to_string(),
        designation: p.designation.trim().to_string(),
        address: p.address.clone(),
        channel: p.channel.clone(),
        signal: signal(&p.signal_type, true, false),
        symbolic: p.symbolic.clone(),
        text: p.comment.clone(),
        symbol: None,
        group: PointGroup::Io,
        special: false,
        data: p.clone(),
        template,
    }
}

/// The points of all cards inputs and outputs can be moved from and to, by card and designation. The channels of
/// complete module symbols are none: their wires end at the module.
pub fn places(prj: &Project) -> Vec<Place> {
    // What is connected to the points is not asked for.
    let mut out: Vec<Place> = points(prj, &Netlist::default()).iter().filter(|p| p.channel_index.is_none() && !p.card.is_empty() && !prj.pages[p.page].symbols[p.sym].is_placement()).map(|p| drawn(prj, p)).collect();
    out.extend(unplaced_points(prj).into_iter().map(|(card, p)| unplaced(card, p, 0)));
    // The templates of the parts no point fills yet.
    let known: BTreeSet<(String, String)> = out.iter().map(|p| (p.card.clone(), p.designation.clone())).collect();
    let cards: BTreeSet<&str> = known.iter().map(|k| k.0.as_str()).chain(prj.plc_cards.keys().map(|c| c.as_str())).collect();
    for card in cards {
        for (number, t) in crate::parts::open_templates(prj, None, card) {
            let designation = t.pins.trim().to_string();
            let (input, analog) = match t.kind {
                FnKind::PlcInput => (true, false),
                FnKind::PlcOutput => (false, false),
                FnKind::PlcAnalogInput => (true, true),
                FnKind::PlcAnalogOutput => (false, true),
                _ => continue,
            };
            if designation.is_empty() || designation.contains(' ') || known.contains(&(card.to_string(), designation.clone())) {
                continue;
            }
            let data = CardPoint { designation, channel: t.channel, signal_type: signal(&t.signal_type, input, analog), signal_range: t.signal_range, data_type: t.data_type, ..Default::default() };
            out.push(unplaced(card, &data, number));
        }
    }
    out.sort_by(|a, b| natural_cmp(&a.card, &b.card).then_with(|| natural_cmp(&a.designation, &b.designation)));
    out
}

/// What a move does to one function.
#[derive(Clone, Debug, PartialEq)]
pub struct Moved {
    pub symbol: Option<u64>,
    pub symbolic: String,
    pub text: String,
    /// The points, `-A1:3`, and their addresses.
    pub from: String,
    pub from_address: String,
    pub to: String,
    pub to_address: String,
}

/// The place `text` names: card and designation (`-A1:3`), or an address only one point has.
fn find(places: &[Place], text: &str) -> Result<usize, String> {
    let text = text.trim();
    let by = |fits: &dyn Fn(&Place) -> bool| places.iter().enumerate().filter(|(_, p)| fits(p)).map(|(i, _)| i).collect::<Vec<_>>();
    let plain = |a: &str| a.trim().trim_start_matches('%').to_ascii_uppercase();
    let mut found = by(&|p| p.name() == text);
    if found.is_empty() {
        found = by(&|p| !p.address.trim().is_empty() && plain(&p.address) == plain(text));
    }
    match found[..] {
        [i] => Ok(i),
        [] => Err(tr_fmt!("No PLC connection point {} that can be moved", text)),
        _ => Err(tr_fmt!("Several PLC connection points are {}", text)),
    }
}

/// The channel the point `i` belongs to, its points in order; the point alone without a channel designation.
fn channel(places: &[Place], i: usize) -> Vec<usize> {
    let p = &places[i];
    if p.channel.trim().is_empty() {
        return vec![i];
    }
    (0..places.len()).filter(|&k| places[k].card == p.card && places[k].channel.trim() == p.channel.trim()).collect()
}

/// The points moved and where to, each once; `channels`: with the other points of their channels.
fn pairs(places: &[Place], moves: &[(String, String)], channels: bool) -> Result<BTreeMap<usize, usize>, String> {
    let mut out = BTreeMap::new();
    for (from, to) in moves {
        let (from, to) = (find(places, from)?, find(places, to)?);
        let (sources, targets) = if channels { (channel(places, from), channel(places, to)) } else { (vec![from], vec![to]) };
        let free = targets.iter().filter(|&&t| places[t].is_free()).count();
        if sources.len() != targets.len() || (channels && free != 0 && free != targets.len()) {
            return Err(tr_fmt!("The channels of {} and {} do not match: they need the same points in the same order, all of them free or all in use", places[from].name(), places[to].name()));
        }
        for (s, t) in sources.into_iter().zip(targets) {
            if !places[s].takes(&places[t]) {
                return Err(unlike(&places[s], &places[t]));
            }
            if out.insert(s, t).is_some_and(|old| old != t) {
                return Err(tr_fmt!("{} is moved to two points", places[s].name()));
            }
        }
    }
    let mut taken = BTreeSet::new();
    if let Some(t) = out.values().find(|t| !taken.insert(**t)) {
        return Err(tr_fmt!("Two points are moved to {}", places[*t].name()));
    }
    out.retain(|s, t| s != t);
    Ok(out)
}

/// Moves what is at the first point of each of `moves` to the second one, all at once, so that points can also move
/// up by one. A target in use is refused, with `swap` its function goes to the point left free. The project is
/// changed: with an error the caller is to drop the change.
pub fn move_points(prj: &mut Project, moves: &[(String, String)], channels: bool, swap: bool) -> Result<Vec<Moved>, String> {
    let places = places(prj);
    let mut next = pairs(&places, moves, channels)?;
    if let Some((s, _)) = next.iter().find(|(s, _)| places[**s].is_free()) {
        return Err(tr_fmt!("Nothing is assigned to {}", places[*s].name()));
    }
    // A target nothing leaves gives what it has to the beginning of its chain.
    let before: BTreeMap<usize, usize> = next.iter().map(|(s, t)| (*t, *s)).collect();
    for end in before.keys().filter(|t| !next.contains_key(t)).copied().collect::<Vec<_>>() {
        if !places[end].is_free() && !swap {
            return Err(tr_fmt!("{} is in use: free it, or exchange the two points", places[end].name()));
        }
        let mut head = end;
        while let Some(p) = before.get(&head) {
            head = *p;
        }
        if !places[end].takes(&places[head]) {
            return Err(unlike(&places[end], &places[head]));
        }
        next.insert(end, head);
    }
    let ids: BTreeSet<u64> = next.keys().filter_map(|i| places[*i].symbol).collect();
    let on: Vec<u64> = prj.pages.iter().filter(|pg| pg.symbols.iter().any(|s| ids.contains(&s.id) || ids.contains(&s.function))).map(|pg| pg.id).collect();
    let refusal = Refusal::of(prj, on);
    if !refusal.is_empty() {
        return Err(refusal.refuse());
    }
    // The connection points and values of the drawn points before anything changes.
    let mut held: BTreeMap<usize, (Vec<String>, Vec<String>)> = BTreeMap::new();
    for s in prj.pages.iter().flat_map(|pg| &pg.symbols).filter(|s| ids.contains(&s.id)) {
        let Some(i) = places.iter().position(|p| p.symbol == Some(s.id)) else { continue };
        // A point that is fail-safe by its mark alone says so in its signal type, for the function that comes to it.
        let value = |key: &&str| match s.own(prj, key).map(|v| v.into_owned()).unwrap_or_default() {
            v if *key == "plc.signal_type" && places[i].is_fail_safe() && !safety_signal(&v) => places[i].signal.clone(),
            v => v,
        };
        held.insert(i, (s.pins.clone(), OF_THE_POINT.iter().map(value).collect()));
    }
    let mut out = Vec::new();
    for (&from, &to) in &next {
        let (source, target) = (&places[from], &places[to]);
        put(prj, source, target, held.get(&from), held.get(&to))?;
        if !source.is_free() {
            out.push(Moved {
                symbol: source.symbol,
                symbolic: source.symbolic.clone(),
                text: source.text.clone(),
                from: source.name(),
                from_address: source.address.clone(),
                to: target.name(),
                to_address: target.address.clone(),
            });
        }
    }
    Ok(out)
}

/// The safety channel pairs of `before` whose points are no longer together on one channel in `after`, `-A1:F0`: a point
/// moved alone leaves the other one behind.
pub fn parted(before: &Project, after: &Project) -> Vec<String> {
    let [old, new] = [before, after].map(|prj| points(prj, &Netlist::default()));
    let kept: Vec<BTreeSet<u64>> = safety_pairs(&new).into_values().map(|v| v.iter().map(|p| p.id).collect()).collect();
    let apart = safety_pairs(&old).into_iter().filter(|(_, v)| !kept.iter().any(|k| v.iter().all(|p| k.contains(&p.id))));
    apart.map(|((card, channel), _)| format!("{card}:{channel}")).collect()
}

/// The connection points of a drawn point and its values of [`OF_THE_POINT`].
type Held = (Vec<String>, Vec<String>);

/// Puts the function of `source` at the point `target`; `own` and `there` are what their symbols had.
fn put(prj: &mut Project, source: &Place, target: &Place, own: Option<&Held>, there: Option<&Held>) -> Result<(), String> {
    if target.designation.is_empty() && source.symbol.is_none() {
        return Err(tr_fmt!("The point of {} at {} has no designation: a card keeps no such point", target.card, target.address));
    }
    let card = prj.plc_cards.entry(target.card.clone()).or_default();
    let kept = card.points.iter().position(|p| p.designation.trim() == target.designation);
    let Some(id) = source.symbol else {
        let data = CardPoint { symbolic: source.symbolic.clone(), comment: source.text.clone(), ..target.data.clone() };
        match kept {
            Some(i) => card.points[i] = data,
            None => card.points.push(data),
        }
        return Ok(());
    };
    // The channel data stays there for the symbol; what was assigned goes with it.
    if let Some(i) = kept {
        card.points[i].symbolic.clear();
        card.points[i].comment.clear();
    }
    let mut pins = own.map(|o| o.0.clone()).unwrap_or_default();
    match there {
        Some((there, _)) if there.len() == pins.len() => pins.clone_from(there),
        None if pins.len() <= 1 => pins = vec![target.designation.clone()],
        _ => return Err(tr_fmt!("{} and {} do not have the same number of connection points", source.name(), target.name())),
    }
    for s in prj.pages.iter_mut().flat_map(|pg| &mut pg.symbols).filter(|s| s.id == id || s.function == id) {
        if s.tag != target.card {
            s.set_tag(target.card.clone());
        }
        if s.id == id {
            s.pins.clone_from(&pins);
            s.label.clone_from(&target.address);
            s.template = target.template;
        }
    }
    for (i, key) in OF_THE_POINT.iter().enumerate() {
        let new = there.map_or("", |t| t.1[i].as_str());
        if own.is_some_and(|o| o.1[i] != new) {
            prj.put_function_value(id, key, new);
        }
    }
    Ok(())
}

/// Reads the moves of a list of points and one of targets, separated by commas.
pub fn moves(from: &str, to: &str) -> Result<Vec<(String, String)>, String> {
    let list = |text: &str| text.split(',').map(str::trim).filter(|t| !t.is_empty()).map(String::from).collect::<Vec<_>>();
    let (from, to) = (list(from), list(to));
    if from.is_empty() || from.len() != to.len() {
        return Err(tr("Name as many targets as points to move").to_string());
    }
    Ok(from.into_iter().zip(to).collect())
}

#[cfg(test)]
mod tests;
