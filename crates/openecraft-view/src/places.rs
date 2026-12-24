//! The rows of the views of the places of a project that a symbol can stand for: the channels of
//! the PLC cards (root `plc_point`), the terminals of the strips (root `strip_terminal`) and the
//! pins of the plugs (root `plug_contact`), those without a symbol among them. Each list is made
//! with a fixed number of walks through the pages, whatever the number of cards, strips and plugs;
//! its names are read without the interpreter.

use openecraft_core::analysis::Analysis;
use openecraft_core::format_lang::Value;
use openecraft_core::model::{natural_cmp, Project};
use openecraft_core::plc::{self, address_key, AddressKey};
use openecraft_core::properties::{keep_device_symbols, Object};
use openecraft_core::strips::{self, ElementKind};
use openecraft_core::symbols::Func;
use openecraft_core::unplaced::{self, Unplaced};
use openecraft_core::plugs;
use openecraft_i18n::tr_fmt;
use std::collections::{BTreeSet, HashMap};

/// The value of a name among `names`, which stand in the order of `values`.
fn named<const N: usize>(names: [&str; N], text: &str, values: [&dyn Fn() -> Value; N]) -> Option<Value> {
    names.iter().position(|n| *n == text.trim()).map(|i| values[i]())
}

fn text(s: &str) -> Value {
    Value::Text(s.to_string())
}

/// A channel of a PLC card.
#[derive(Clone, Debug, PartialEq)]
pub enum PlcPoint {
    /// Placed in the schematic.
    Placed(Box<plc::Point>),
    /// A channel no symbol stands for.
    Free(Unplaced),
}

/// The names a view of PLC channels reads: card, address, designation, connection point, kind
/// (`DI`, `AO`, …), function text, connected devices, place and whether it is placed.
pub const CHANNEL_NAMES: [&str; 9] =
    ["channel.card", "channel.address", "channel.name", "channel.terminal", "channel.kind", "channel.text", "channel.connected", "channel.location", "channel.placed"];

impl PlcPoint {
    pub fn card(&self) -> &str {
        match self {
            PlcPoint::Placed(p) => &p.card,
            PlcPoint::Free(u) => &u.tag,
        }
    }

    pub fn address(&self) -> &str {
        match self {
            PlcPoint::Placed(p) => &p.address,
            PlcPoint::Free(u) => &u.label,
        }
    }

    fn point(&self) -> Option<&plc::Point> {
        match self {
            PlcPoint::Placed(p) => Some(p),
            PlcPoint::Free(_) => None,
        }
    }

    /// The page and the symbol of a placed one.
    pub fn place(&self) -> Option<(usize, u64)> {
        self.point().map(|p| (p.page, p.id))
    }

    /// The value of one of [`CHANNEL_NAMES`].
    pub(crate) fn value(&self, name: &str) -> Option<Value> {
        let of = |f: fn(&plc::Point) -> &str| text(self.point().map(f).unwrap_or_default());
        named(CHANNEL_NAMES, name, [
            &|| text(self.card()),
            &|| text(self.address()),
            &|| of(|p| &p.channel),
            &|| of(|p| &p.terminal),
            &|| of(|p| p.io_kind()),
            &|| of(|p| &p.function_text),
            &|| of(|p| &p.connected),
            &|| of(|p| &p.location),
            &|| Value::Bool(self.point().is_some()),
        ])
    }

    /// The title of its row: designation and connection point, address, kind and function text,
    /// then what is connected; `I0.3  –` for a free one.
    pub fn title(&self) -> String {
        let p = match self {
            PlcPoint::Placed(p) => p,
            PlcPoint::Free(u) => return format!("{}  –", u.label),
        };
        let kind = p.io_kind();
        let mut text = format!("{}  {kind}  {}", p.address, p.function_text);
        if p.channel == p.address && !p.channel.is_empty() {
            text = format!("{} ({})  {kind}  {}", p.channel, p.terminal, p.function_text);
        } else if !p.channel.is_empty() {
            text = format!("{} ({})  {text}", p.channel, p.terminal);
        }
        if !p.connected.is_empty() {
            text = format!("{text}  › {}", p.connected);
        }
        text
    }
}

/// The channels of the PLC cards of `prj`, card by card in address order: those placed, with what
/// the analysis `an` connects them to, and the free ones of the cards with a device description.
pub fn plc_points(prj: &Project, an: &Analysis) -> Vec<PlcPoint> {
    // Linked channels are read by the ids and tags of their symbols.
    let _kept = keep_device_symbols(prj);
    let placed = plc::points(prj, &an.netlist).into_iter().map(|p| PlcPoint::Placed(Box::new(p)));
    let mut all: Vec<(AddressKey, PlcPoint)> = placed.chain(unplaced::plc_channels(prj).into_iter().map(PlcPoint::Free)).map(|p| (address_key(p.address()), p)).collect();
    // The placed ones of an address stay before the free ones.
    all.sort_by(|(x, a), (y, b)| natural_cmp(a.card(), b.card()).then_with(|| a.card().cmp(b.card())).then_with(|| x.cmp(y)));
    all.into_iter().map(|(_, p)| p).collect()
}

/// A terminal of a terminal strip, or a spare one.
#[derive(Clone, Debug, PartialEq)]
pub struct StripTerminal {
    pub strip: String,
    /// What the strip calls it.
    pub label: String,
    /// The designations of the levels of its block, ` / ` between them.
    pub levels: String,
    /// The page and the symbol of its first placement.
    pub place: Option<(usize, u64)>,
    /// Not in the schematic.
    pub spare: bool,
}

/// The names a view of terminals reads: strip, designation (all levels of a block), whether it is
/// a spare one.
pub const TERMINAL_NAMES: [&str; 3] = ["strip.tag", "strip.terminal", "strip.spare"];

impl StripTerminal {
    /// The value of one of [`TERMINAL_NAMES`].
    pub(crate) fn value(&self, name: &str) -> Option<Value> {
        named(TERMINAL_NAMES, name, [&|| text(&self.strip), &|| text(&self.levels), &|| Value::Bool(self.spare)])
    }

    pub fn title(&self) -> String {
        if self.spare {
            tr_fmt!("{} (spare)", self.levels)
        } else {
            self.levels.clone()
        }
    }
}

/// The terminals and spare terminals of the strips of `prj`, strip by strip in rail order.
pub fn strip_terminals(prj: &Project) -> Vec<StripTerminal> {
    let tags = strips::strip_tags(prj);
    let _kept = strips::keep_strips(prj, &tags.iter().map(String::as_str).collect::<BTreeSet<&str>>());
    let table = prj.symbol_table();
    let mut places: HashMap<(&str, &str), (usize, u64)> = HashMap::new();
    for (pi, pg) in prj.pages.iter().enumerate() {
        for s in pg.symbols.iter().filter(|s| table.get(&s.sym).is_some_and(|d| s.func(&d) == Func::Terminal)) {
            places.entry((&s.tag, &s.label)).or_insert((pi, s.id));
        }
    }
    let mut out = Vec::new();
    for tag in &tags {
        for e in strips::strip_layout(prj, tag) {
            let (label, spare) = match &e.kind {
                ElementKind::Terminal(l) => (l.clone(), false),
                ElementKind::Spare(l) => (l.clone(), true),
                _ => continue,
            };
            let place = if spare { None } else { places.get(&(tag.as_str(), label.as_str())).copied() };
            let levels = if e.levels.is_empty() { label.clone() } else { e.designations().join(" / ") };
            out.push(StripTerminal { strip: tag.clone(), label, levels, place, spare });
        }
    }
    out
}

/// A pin of a plug, or an unused one of its parts.
#[derive(Clone, Debug, PartialEq)]
pub struct PlugContact {
    pub plug: String,
    pub label: String,
    /// The connection points wired to its socket side, then those of its pin side.
    pub connected: String,
    /// The page and the symbol of its first placement; none for an unused pin.
    pub place: Option<(usize, u64)>,
}

/// The names a view of plug pins reads: plug, designation, connected connection points and whether
/// it is placed.
pub const CONTACT_NAMES: [&str; 4] = ["plug.tag", "plug.pin", "plug.connected", "plug.placed"];

impl PlugContact {
    /// The value of one of [`CONTACT_NAMES`].
    pub(crate) fn value(&self, name: &str) -> Option<Value> {
        named(CONTACT_NAMES, name, [&|| text(&self.plug), &|| text(&self.label), &|| text(&self.connected), &|| Value::Bool(self.place.is_some())])
    }

    pub fn title(&self) -> String {
        if self.place.is_none() {
            tr_fmt!("{} (unused)", self.label)
        } else if self.connected.is_empty() {
            self.label.clone()
        } else {
            format!("{}  › {}", self.label, self.connected)
        }
    }
}

/// The pins of the plugs of `prj` with what the analysis `an` connects them to, plug by plug in
/// plug order, each followed by the unused pins of its parts.
pub fn plug_contacts(prj: &Project, an: &Analysis) -> Vec<PlugContact> {
    let contact = |plug: &str, r: plugs::Row| {
        let connected = [r.socket.as_str(), r.pin.as_str()].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" | ");
        PlugContact { plug: plug.to_string(), label: r.label, connected, place: r.pins.first().map(|p| (p.page, p.id)) }
    };
    plugs::all_rows(prj, &an.netlist, &an.open).into_iter().flat_map(|(plug, rows)| rows.into_iter().map(move |r| contact(&plug, r)).collect::<Vec<_>>()).collect()
}

/// Gives the objects of the rows of places by their keys ([`Object::Place`]); the second place of
/// one name (an address used twice) has `#2` after it.
#[derive(Default)]
pub(crate) struct Keys(HashMap<String, usize>);

impl Keys {
    pub(crate) fn object(&mut self, kind: &str, tag: &str, name: &str) -> Object {
        let key = format!("{kind}:{tag}:{name}");
        let n = self.0.entry(key.clone()).or_default();
        *n += 1;
        Object::Place(if *n > 1 { format!("{key}#{n}") } else { key })
    }
}

#[cfg(test)]
mod tests;
