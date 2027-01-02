//! Controllers: addresses of their channels, the sensor or actuator each one is wired to, and their cards.

#[cfg(test)]
mod tests;

use crate::definitions::{passes_through, pins, Definitions, Pin};
use crate::eod::Value;
use crate::project::{End, EndKind, Function, Project, Props};
use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};

/// First number of the definitions of channels and of cards.
const CHANNEL: i64 = 300;
const CARD: i64 = 301;
/// What the connection point of a definition is for.
const SENSOR: i64 = 1;
const ACTUATOR: i64 = 2;
/// Properties of functions.
const ADDRESS: u16 = 20400;
const SYMBOLIC_ADDRESS: u16 = 20402;
const DATA_TYPE: u16 = 20405;
const CHANNEL_NAME: u16 = 20407;
const STATION: u16 = 20408;
const SLOT: u16 = 20411;
const DEVICE: u16 = 20416;
const CPU: u16 = 20433;
const DISABLED: u16 = 20438;
const NOT_FOLLOWED: u16 = 20196;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Signal {
    DigitalInput,
    DigitalOutput,
    AnalogInput,
    AnalogOutput,
}

impl Signal {
    /// By the signal type of a connection point.
    fn of(number: i64) -> Option<Signal> {
        [Signal::DigitalInput, Signal::DigitalOutput, Signal::AnalogInput, Signal::AnalogOutput].get(usize::try_from(number - 6).ok()?).copied()
    }

    pub fn is_input(self) -> bool {
        matches!(self, Signal::DigitalInput | Signal::AnalogInput)
    }
}

/// Where the address of a channel comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    Address,
    /// The names or the descriptions of its connection points: they are names of inputs or outputs.
    PinName,
    PinText,
}

/// What a channel is wired to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Target {
    /// The project says that it is not to be followed.
    Off,
    /// It is not known whether the channel is an input or an output.
    NoSignal,
    Nothing,
    /// The one sensor or actuator, or otherwise the last device on the way: its tag, and with the connection point.
    Device { tag: String, with_pin: String },
    /// Several sensors or actuators.
    Several(Vec<String>),
    /// The way ends at a function without a tag.
    Untagged(String),
}

/// A channel of a controller.
#[derive(Clone, Debug, PartialEq)]
pub struct Channel {
    pub address: Option<(String, Source)>,
    pub signal: Option<Signal>,
    /// The symbolic address written in the project.
    pub symbol: String,
    /// What it is wired to; not looked for when there is a symbolic address.
    pub target: Option<Target>,
    pub data_type: String,
    pub name: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Card {
    pub text: String,
    pub slot: String,
    pub station: String,
    pub device: String,
    pub cpu: String,
}

pub struct Plc<'a> {
    project: &'a Project,
    definitions: &'a Definitions,
    /// What the connections of an end lead to, with the text of that end.
    connected: HashMap<End, Vec<(End, &'a str)>>,
    /// Interruptions with the same tag are connected.
    same_tag: HashMap<&'a str, Vec<u32>>,
}

impl<'a> Plc<'a> {
    pub fn new(project: &'a Project, definitions: &'a Definitions) -> Plc<'a> {
        let mut plc = Plc { project, definitions, connected: HashMap::new(), same_tag: HashMap::new() };
        for (_, c) in project.connections.iter().filter(|(_, c)| c.readable) {
            let [Some(a), Some(b)] = c.ends else { continue };
            let [text_a, text_b] = c.texts.each_ref().map(|t| t.as_deref().unwrap_or_default());
            plc.connected.entry(a).or_default().push((b, text_b));
            plc.connected.entry(b).or_default().push((a, text_a));
        }
        for (id, p) in project.interruptions.iter().filter(|(_, p)| p.readable && !p.tag.is_empty()) {
            plc.same_tag.entry(p.tag.as_str()).or_default().push(id);
        }
        plc
    }

    fn record(&self, function: u32) -> &'a [crate::eod::Prop] {
        self.project.tables.get("Function").and_then(|t| t.get(function)?.props.as_deref()).unwrap_or_default()
    }

    /// What a connection point of a function is for: as said by the function itself, otherwise by its definition.
    pub fn pin(&self, function: u32, index: usize) -> Option<Pin> {
        let own = pins(self.record(function));
        let f = self.project.functions.get(function)?;
        let pins = if own.is_empty() { self.definitions.all.get(&f.definition)? } else { &own };
        if let Some(p) = pins.get(index).filter(|p| p.name != "n" && p.name != "z") {
            return Some(p.clone());
        }
        // Definitions for any number of connection points: `n` is each one, `z` the last one.
        let named = |n: &str| pins.iter().find(|p| p.name == n);
        named("z").filter(|_| index + 1 == f.pins.len()).or_else(|| named("n")).cloned()
    }

    pub fn signal(&self, function: u32, index: usize) -> Option<Signal> {
        if let Some(s) = self.pin(function, index).and_then(|p| Signal::of(p.signal?)) {
            return Some(s);
        }
        match self.project.functions.get(function)?.definition {
            (Some(CHANNEL), Some(1), Some(n)) => Signal::of(n + 4),
            _ => None,
        }
    }

    pub fn address(&self, function: u32) -> Option<(String, Source)> {
        let f = self.project.functions.get(function)?;
        let p = self.record(function);
        let address = self.field(p, ADDRESS);
        if !address.is_empty() {
            return Some((address, Source::Address));
        }
        let names: Vec<&str> = f.pins.iter().map(String::as_str).filter(|n| !n.is_empty()).collect();
        let texts: Vec<&str> = p.iter().filter(|p| p.id == 0xEB1A).filter_map(|p| if let Value::Text(t) = &p.value { Some(t.trim()) } else { None }).filter(|t| !t.is_empty()).collect();
        [(names.join(" "), Source::PinName), (texts.join(" "), Source::PinText)].into_iter().find(|(n, _)| is_channel_name(n))
    }

    /// A property of a function in the language of the project.
    fn field(&self, p: &[crate::eod::Prop], id: u16) -> String {
        self.project.text(p.fields(0xEA6B).text(id)).trim().to_string()
    }

    /// What a channel is wired to: over connections, through terminals, interruptions with the same tag and devices that
    /// pass a channel on, up to a sensor for an input and an actuator for an output.
    pub fn target(&self, function: u32, index: usize) -> Target {
        let fields = self.record(function).fields(0xEA6B);
        if fields.text(DISABLED) == "1" || fields.text(NOT_FOLLOWED) == "1" {
            return Target::Off;
        }
        let Some(signal) = self.signal(function, index) else { return Target::NoSignal };
        let wanted = if signal.is_input() { SENSOR } else { ACTUATOR };
        let start = End { kind: EndKind::Function, id: function, pin: index as i64 };
        let (mut seen, mut open) = (HashSet::from([start]), VecDeque::from([start]));
        let mut found: BTreeMap<String, String> = BTreeMap::new();
        let mut last: Option<(String, String, bool)> = None;
        while let Some(from) = open.pop_front() {
            for &(end, text) in self.connected.get(&from).into_iter().flatten() {
                if !seen.insert(end) {
                    continue;
                }
                let at = |pin: i64| End { pin, ..end };
                if end.kind == EndKind::Interruption {
                    let tag = self.project.interruptions.get(end.id).map(|p| p.tag.as_str()).unwrap_or_default();
                    let others = self.same_tag.get(tag).into_iter().flatten().flat_map(|&id| [0, 1].map(|pin| End { id, pin, ..end }));
                    open.extend(std::iter::once(at(1 - end.pin)).chain(others).filter(|&e| seen.insert(e)));
                    continue;
                }
                let Some(f) = self.project.functions.get(end.id).filter(|f| end.kind == EndKind::Function && f.readable) else { continue };
                let index = usize::try_from(end.pin).unwrap_or(usize::MAX);
                let name = f.pins.get(index).map(String::as_str).unwrap_or_default();
                let tag = text.strip_suffix(name).and_then(|t| t.strip_suffix(':')).filter(|_| !name.is_empty()).unwrap_or(text);
                let pin = self.pin(end.id, index);
                if pin.as_ref().and_then(|p| p.signal) == Some(wanted) {
                    // All that can be reached: the order of the connections must not decide.
                    found.entry(tag.to_string()).or_insert_with(|| text.to_string());
                    continue;
                }
                last = Some((tag.to_string(), text.to_string(), !f.tag.trim().is_empty()));
                let on = match pin {
                    None if passes_through(f) => self.passed_on(f, index),
                    pin => pin.and_then(|p| p.target).filter(|&t| t > 0).map(|t| t - 1).into_iter().collect(),
                };
                open.extend(on.into_iter().map(at).filter(|&e| seen.insert(e)));
            }
        }
        if found.len() > 1 {
            return Target::Several(found.into_keys().collect());
        }
        match (found.pop_first().filter(|(tag, _)| !tag.is_empty()), last) {
            (Some((tag, with_pin)), _) => Target::Device { tag, with_pin },
            (None, Some((tag, with_pin, true))) if !tag.is_empty() => Target::Device { tag, with_pin },
            (None, Some((tag, with_pin, false))) if !tag.is_empty() => Target::Untagged(with_pin),
            _ => Target::Nothing,
        }
    }

    fn passed_on(&self, f: &Function, index: usize) -> Vec<i64> {
        self.definitions.through(f).into_iter().filter(|g| g.contains(&index)).flatten().filter(|&i| i != index).map(|i| i as i64).collect()
    }

    pub fn channel(&self, function: u32) -> Option<Channel> {
        self.project.functions.get(function).filter(|f| f.readable && f.definition.0 == Some(CHANNEL))?;
        let p = self.record(function);
        let symbol = self.field(p, SYMBOLIC_ADDRESS);
        Some(Channel {
            address: self.address(function),
            signal: self.signal(function, 0),
            target: symbol.is_empty().then(|| self.target(function, 0)),
            symbol,
            data_type: p.fields(0xEA6B).text(DATA_TYPE).to_string(),
            name: self.field(p, CHANNEL_NAME),
        })
    }

    /// The cards by their tags: those with a box of their own and those of channels with an address.
    pub fn cards(&self) -> BTreeMap<&'a str, Card> {
        let mut out: BTreeMap<&str, Card> = BTreeMap::new();
        for (id, f) in self.project.functions.iter().filter(|(_, f)| f.readable && !f.tag.is_empty()) {
            let is_box = f.definition.0 == Some(CARD);
            if !(is_box || f.definition.0 == Some(CHANNEL) && self.address(id).is_some()) {
                continue;
            }
            let card = out.entry(f.tag.as_str()).or_default();
            if !is_box {
                continue;
            }
            let first = |to: &mut String, text: String| {
                if to.is_empty() {
                    *to = text;
                }
            };
            first(&mut card.text, f.text.clone());
            // Only the box that is the main function counts.
            if f.main {
                let (fields, tag) = (self.record(id).fields(0xEA6B), self.record(id).fields(0xEAF6));
                let field = |id: u16| fields.get(id).or(tag.get(id)).unwrap_or_default();
                let text = |id: u16| self.project.text(field(id)).trim().to_string();
                // 0 is what every box has that was not given one.
                first(&mut card.slot, Some(field(SLOT).trim()).filter(|s| *s != "0").unwrap_or_default().to_string());
                first(&mut card.station, text(STATION));
                first(&mut card.device, text(DEVICE));
                first(&mut card.cpu, text(CPU));
            }
        }
        out
    }
}

/// Whether a text begins like the name of an input or output: `DI 1`, `Q0.3`, `IN2`, `E1`.
fn is_channel_name(text: &str) -> bool {
    let upper: Vec<char> = text.chars().take(4096).map(|c| c.to_ascii_uppercase()).collect();
    let number_behind = |n: usize| upper[n..].iter().find(|c| !c.is_whitespace()).is_some_and(char::is_ascii_digit);
    match upper[..] {
        ['D' | 'A', 'I' | 'O' | 'Q' | 'E', ..] | ['I', 'N', ..] if number_behind(2) => true,
        ['O', 'U', 'T', ..] => number_behind(3),
        ['I' | 'O' | 'Q' | 'E' | 'A', ..] => number_behind(1),
        _ => false,
    }
}
