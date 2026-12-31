//! The PLC address schemes of the library (roadmap F10.4): which ones a project has, their changes, and the addresses
//! that follow a change of them or of the scheme a station names.

use super::{address_schemes, convert, parse_address, parse_word_address, scheme_of, standard, word_at, Scheme};
use crate::model::address_schemes::{AddressScheme, KIND};
use crate::model::plc_hw::bindings;
use crate::model::Project;
use openecraft_i18n::tr_fmt;
use std::collections::{BTreeMap, HashMap};

/// The schemes of the project and its standards, by name.
pub fn all(prj: &Project) -> Vec<&AddressScheme> {
    let mut all = prj.resolved_items(KIND, |s| s.address_scheme);
    all.sort_by(|a, b| a.name.cmp(&b.name));
    all
}

/// The names of the stations that use the scheme `name`.
pub fn stations_with(prj: &Project, name: &str) -> Vec<String> {
    prj.plc.stations.iter().filter(|s| s.address_scheme == name).map(|s| s.name.clone()).collect()
}

/// Adds the scheme to the project's own or replaces the one of its name; the addresses of the stations that use it
/// follow. Returns the number of changed addresses.
pub fn set(prj: &mut Project, scheme: AddressScheme) -> Result<usize, String> {
    scheme.check()?;
    if Scheme::parse(&scheme.name).is_some() {
        return Err(tr_fmt!("{} is the name of a built-in address scheme", scheme.name));
    }
    prj.refuse_shadowed(KIND, &scheme.name)?;
    let held = Held::new(prj);
    match prj.address_schemes.iter_mut().find(|s| s.name == scheme.name) {
        Some(own) => *own = scheme,
        None => prj.address_schemes.push(scheme),
    }
    Ok(held.show(prj))
}

/// Removes the project's own scheme `name`, which no station uses.
pub fn remove(prj: &mut Project, name: &str) -> Result<(), String> {
    prj.refuse_shadowed(KIND, name)?;
    let at = prj.address_schemes.iter().position(|s| s.name == name).ok_or_else(|| tr_fmt!("The project has no address scheme {}", name))?;
    let stations = stations_with(prj, name);
    if !stations.is_empty() {
        return Err(tr_fmt!("The address scheme {} is used by the stations {}: choose another one there first", name, stations.join(", ")));
    }
    prj.address_schemes.remove(at);
    prj.drop_general_pin(KIND, name);
    Ok(())
}

/// Where an address is written: at a point's symbol, a channel of a module symbol, a point kept without a symbol.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Place {
    Symbol(u64),
    Channel(u64, usize),
    Kept(usize),
}

/// The addresses of the cards whose stations have a scheme of the library, written in the built-in format while the
/// schemes change: only the scheme that wrote an address can read it. [`Held::show`] writes them again.
pub struct Held {
    /// The cards and the schemes they had.
    before: BTreeMap<String, AddressScheme>,
    /// Card, place and address of those as they were.
    addresses: Vec<(String, Place, String)>,
}

fn of_cards(prj: &Project) -> BTreeMap<String, AddressScheme> {
    prj.plc_cards.keys().filter_map(|c| Some((c.clone(), address_schemes::of_card(prj, c)?.clone()))).collect()
}

/// The addresses of the cards `of`.
fn addresses(prj: &Project, of: &BTreeMap<String, AddressScheme>) -> Vec<(String, Place, String)> {
    let symbols = prj.symbol_table();
    let mut out = Vec::new();
    for s in prj.pages.iter().flat_map(|p| &p.symbols).filter(|s| of.contains_key(s.tag.as_str()) && crate::plc::is_plc(&symbols, s)) {
        if symbols.get(&s.sym).is_some_and(|d| d.plc_channels.is_empty()) {
            out.push((s.tag.to_string(), Place::Symbol(s.id), s.label.clone()));
        }
    }
    for (pi, si, index) in bindings::placed(prj) {
        let s = &prj.pages[pi].symbols[si];
        if of.contains_key(s.tag.as_str()) {
            out.push((s.tag.to_string(), Place::Channel(s.id, index), bindings::value(prj, s.id, index, "address").unwrap_or_default()));
        }
    }
    for card in of.keys() {
        let kept = prj.plc_cards.get(card.as_str()).into_iter().flat_map(|c| c.points.iter().enumerate());
        out.extend(kept.map(|(i, p)| (card.clone(), Place::Kept(i), p.address.clone())));
    }
    out
}

/// Writes the addresses at their places.
fn write(prj: &mut Project, addresses: &[(String, Place, String)]) {
    let mut labels = HashMap::new();
    for (card, place, text) in addresses {
        match *place {
            Place::Symbol(id) => _ = labels.insert(id, text),
            Place::Channel(id, index) => _ = bindings::set(prj, id, index, "address", text),
            Place::Kept(i) => {
                if let Some(p) = prj.plc_cards.get_mut(card.as_str()).and_then(|c| c.points.get_mut(i)) {
                    p.address = text.clone();
                }
            }
        }
    }
    for page in prj.pages.iter_mut().filter(|p| p.symbols.iter().any(|s| labels.contains_key(&s.id))) {
        for s in &mut page.symbols {
            if let Some(text) = labels.get(&s.id) {
                s.label = text.to_string();
            }
        }
    }
}

/// An address in the built-in format as the scheme of the station of `card` writes it.
pub(crate) fn shown(prj: &Project, card: &str, text: &str) -> String {
    let scheme = scheme_of(prj, card);
    if scheme == Scheme::Rockwell {
        return text.into();
    }
    if let Some(a) = parse_address(text).filter(|a| a.slot.is_none()) {
        return address_schemes::of_card(prj, card).and_then(|s| s.bit(a.input, a.byte, a.bit)).unwrap_or_else(|| scheme.format(a.input, a.byte, a.bit, 0));
    }
    match parse_word_address(text) {
        Some((prefix, byte)) if !super::own_prefix(&prefix) => word_at(prj, card, matches!(prefix.trim_start_matches('%').chars().next(), Some('I' | 'i' | 'E' | 'e')), byte),
        _ => text.into(),
    }
}

impl Held {
    pub fn new(prj: &mut Project) -> Held {
        let before = of_cards(prj);
        let addresses = addresses(prj, &before);
        let plain: Vec<_> = addresses.iter().map(|(card, place, text)| (card.clone(), *place, standard(prj, card, text).into_owned())).collect();
        write(prj, &plain);
        Held { before, addresses }
    }

    /// Writes the addresses in the schemes the stations have now. Returns the number of changed addresses.
    pub fn show(self, prj: &mut Project) -> usize {
        let now = of_cards(prj);
        let (alike, was): (Vec<_>, Vec<_>) = self.addresses.into_iter().partition(|(card, ..)| self.before.get(card) == now.get(card));
        write(prj, &alike);
        let mut touched: BTreeMap<String, AddressScheme> = now.iter().chain(&self.before).map(|(c, s)| (c.clone(), s.clone())).collect();
        touched.retain(|c, _| self.before.get(c) != now.get(c));
        let plain = addresses(prj, &touched);
        convert(prj, &|card| touched.contains_key(card));
        let kept: Vec<_> = plain.iter().filter(|(_, p, _)| matches!(p, Place::Kept(_))).map(|(card, p, text)| (card.clone(), *p, shown(prj, card, text))).collect();
        write(prj, &kept);
        // An address a scheme wrote counts as changed against what it was, not against the built-in format between.
        let was: HashMap<_, _> = was.iter().map(|(card, place, text)| ((card.as_str(), *place), text)).collect();
        addresses(prj, &touched).iter().zip(&plain).filter(|((card, place, new), (_, _, text))| was.get(&(card.as_str(), *place)).copied().unwrap_or(text) != new).count()
    }
}

#[cfg(test)]
mod tests;
