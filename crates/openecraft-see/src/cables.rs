//! The cables: those drawn with their cores, and those of installation plans, which are a symbol between two devices.

use openecraft_import::sort::natural;
use crate::pages::{Pages, DESCRIPTION};
use crate::tables::{number, text, Tables};
use crate::wiring::{cable_at_device, CABLE, CABLE_SYMBOL};
use openecraft_import::jet::Row;
use openecraft_import::model::{Cable, Connection, Core, LossKind};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

#[cfg(test)]
mod tests;

/// Texts of devices: length, type of cable, shield and the panel an installation device is fed from.
const LENGTH: i64 = 160_101;
const CABLE_TYPE: i64 = 160_200;
const SHIELD: i64 = 160_235;
const PANEL: i64 = 165_132;
/// Texts of the connection points of a core: its colour and cross-section, and the block they are drawn with.
const CORE_COLOUR: i64 = 160_220;
const CORE_SIZE: i64 = 160_230;
const BLOCK: i64 = 175_010;
/// The blocks of a cable drawn with a shield.
const SHIELD_BLOCKS: [&str; 2] = ["Shield (start)", "Shield (end)"];
/// Texts with the types of a device; each is one piece at it.
pub const TYPES: std::ops::Range<i64> = 160_040..160_050;

/// All types of a device, also several in one text.
pub fn types_of(t: &Tables, component: i64) -> Vec<String> {
    TYPES.flat_map(|id| t.component_text(component, id).split(';')).map(str::trim).filter(|s| !s.is_empty()).map(str::to_owned).collect()
}

/// A length as written: its digits, how many of them are decimals, and its unit.
#[derive(Clone, Copy, PartialEq, Debug)]
struct Length<'a> {
    digits: i128,
    decimals: u32,
    unit: &'a str,
}

impl Length<'_> {
    fn value(self) -> f64 {
        self.digits as f64 / 10f64.powi(self.decimals as i32)
    }
}

fn length(raw: &str) -> Option<Length<'_>> {
    const LONGEST: usize = 15;
    let raw = raw.trim();
    let end = raw.find(|c: char| !c.is_ascii_digit() && c != '.' && c != ',').unwrap_or(raw.len());
    let (written, unit) = (&raw[..end], raw[end..].trim());
    let (whole, part) = written.split_once(['.', ',']).map_or((written, None), |(a, b)| (a, Some(b)));
    let all_digits = |s: &str| !s.is_empty() && s.len() <= LONGEST && s.bytes().all(|b| b.is_ascii_digit());
    if !all_digits(whole) || !part.is_none_or(all_digits) || !["", "m", "M", "mm"].contains(&unit) {
        return None;
    }
    let part = part.unwrap_or_default();
    Some(Length { digits: format!("{whole}{part}").parse().ok()?, decimals: part.len() as u32, unit })
}

/// Whether lengths without a unit are millimetres in this project. That is so where the project writes at least two of
/// its lengths in both ways: `10121.95` and `10.12m`, or `6000` and `6.00m` at the same type. The metres have to be exact
/// enough not to fit by chance.
pub fn in_millimetres(t: &Tables) -> bool {
    let (mut metres, mut without) = (Vec::new(), Vec::new());
    for &component in t.components.keys() {
        let Some(l) = length(t.component_text(component, LENGTH)).filter(|l| l.digits != 0) else { continue };
        let types: HashSet<String> = types_of(t, component).into_iter().collect();
        match l.unit {
            "m" | "M" => metres.push((l, types)),
            "" => without.push((l, types)),
            _ => {}
        }
    }
    let mut proven = HashSet::new();
    for (w, of_w) in metres.iter().filter(|(w, _)| w.decimals >= 2 && w.digits >= 100) {
        for (v, of_v) in &without {
            let (n, d) = (v.digits * 10i128.pow(w.decimals), 10i128.pow(v.decimals + 3));
            if (2 * n + d) / (2 * d) == w.digits && (n != w.digits * d || !of_w.is_disjoint(of_v)) {
                proven.insert((w.digits, w.decimals));
            }
        }
    }
    let distinct: BTreeSet<i128> = proven.into_iter().map(|(n, d)| n * 10i128.pow(15 - d.min(15))).collect();
    distinct.len() >= 2
}

/// The length of a device as written, and in metres.
pub fn length_of(t: &Tables, component: i64, millimetres: bool) -> Option<(String, Option<f64>)> {
    let raw = t.component_text(component, LENGTH).trim();
    let metres = length(raw).and_then(|l| match l.unit {
        "mm" => Some(l.value() / 1000.0),
        "" => millimetres.then_some(l.value() / 1000.0),
        _ => Some(l.value()),
    });
    (!raw.is_empty()).then(|| (raw.to_owned(), metres))
}

/// The length of a cable in metres, 0 where it is not known.
fn cable_length(t: &Tables, p: &mut Pages, component: i64, tag: &str, millimetres: bool) -> f64 {
    let Some((raw, metres)) = length_of(t, component, millimetres) else { return 0.0 };
    let read = length(&raw);
    if read.is_some_and(|l| l.unit.is_empty()) {
        note(p, "see:cable_lengths_without_unit", tag, json!(raw));
    }
    if metres.is_none() {
        let why = if read.is_some() { "length of a cable without a unit, and nothing in the project says which: left empty" } else { "length of a cable that is no number: left empty" };
        p.find(LossKind::Missing, why, format!("{tag}: {raw}"));
    }
    metres.map_or(0.0, |m| (m * 1000.0).round() / 1000.0)
}

/// Keeps a value with the project, under a name and the tag it is of.
fn note(p: &mut Pages, name: &str, tag: &str, value: Value) {
    if let Value::Object(of) = p.out.raw.entry(name.into()).or_insert_with(|| json!({})) {
        of.insert(tag.into(), value);
    }
}

pub fn cables(t: &Tables, p: &mut Pages) {
    let millimetres = in_millimetres(t);
    let mut component_of: HashMap<String, i64> = HashMap::new();
    let mut twice = BTreeSet::new();
    for symbol in std::mem::take(&mut p.cables) {
        let (component, tag) = (symbol.component, symbol.tag);
        let [kind, of_cable] = [TYPES.start, CABLE_TYPE].map(|id| t.component_text(component, id).trim().to_owned());
        let first = *component_of.entry(tag.clone()).or_insert(component);
        if first != component && twice.insert((tag.clone(), first.min(component), first.max(component))) {
            p.find(LossKind::Ambiguous, "two cables of one tag: one cable, its cores used twice", tag.clone());
        }
        if !kind.is_empty() && !of_cable.is_empty() && kind != of_cable && p.out.raw.get("see:cable_types").and_then(|v| v.get(&tag)).is_none() {
            note(p, "see:cable_types", &tag, json!(of_cable));
            p.find(LossKind::Note, "cable with a type and another type of cable: the first is taken", format!("{tag}: {kind} / {of_cable}"));
        }
        if !p.out.cables.contains_key(&tag) {
            let length = cable_length(t, p, component, &tag, millimetres);
            let description = t.component_text(component, DESCRIPTION.into()).to_owned();
            p.out.cables.insert(tag.clone(), Cable { kind: if kind.is_empty() { of_cable } else { kind.clone() }, part: kind, length, description, ..Default::default() });
        }
        let mut cores: Vec<_> = symbol.cores.into_iter().collect();
        cores.sort_by_key(|(name, _)| natural(name));
        for (name, points) in cores {
            let mut core = Core { id: format!("{tag}:{name}"), name: name.clone(), ..Default::default() };
            for (at, id, field, why) in [
                (&mut core.color, CORE_COLOUR, "color", "core whose two ends have different colours: left empty"),
                (&mut core.cross_section, CORE_SIZE, "cross_section", "core whose two ends have different cross-sections: left empty"),
            ] {
                let values: BTreeSet<&str> = points.iter().map(|&c| t.connection_text(c, id)).filter(|v| !v.is_empty()).collect();
                if values.len() > 1 {
                    if p.open_cores.insert((tag.clone(), name.clone(), field)) {
                        p.find(LossKind::Ambiguous, why, format!("{tag}:{name}: {}", values.into_iter().collect::<Vec<_>>().join(" / ")));
                    }
                } else if let Some(v) = values.first() {
                    *at = (*v).to_owned();
                }
            }
            let cable = p.out.cables.get_mut(&tag).expect("added above");
            match cable.cores.iter_mut().find(|c| c.name == name) {
                Some(there) => {
                    for (at, v) in [(&mut there.color, core.color), (&mut there.cross_section, core.cross_section)] {
                        if at.is_empty() {
                            *at = v;
                        }
                    }
                }
                None => cable.cores.push(core),
            }
        }
    }
    shields(t, p);
}

/// A core whose connection points say nothing gets the values of its connection. Those that are the default of the
/// kind of signal are kept with the project as such.
pub fn core_of_connection(t: &Tables, cable: Option<&mut Cable>, name: &str, r: &Row, c: &Connection, open: &HashSet<(String, String, &'static str)>, raw: &mut BTreeMap<String, Value>) {
    let Some(core) = cable.and_then(|c| c.cores.iter_mut().find(|c| c.name == name)) else { return };
    let signal = |n: i64| t.signals.iter().find(|s| number(s, "Counter") == n);
    let signal = signal(number(r, "Signal")).or_else(|| signal(1));
    let tag = core.id.strip_suffix(&format!(":{name}")).unwrap_or(&core.id).to_owned();
    for (at, v, field, column) in [(&mut core.color, &c.color, "color", "DefaultWireColor"), (&mut core.cross_section, &c.cross_section, "cross_section", "DefaultWireSize")] {
        if v.is_empty() || !at.is_empty() || open.contains(&(tag.clone(), name.to_owned(), field)) {
            continue;
        }
        at.clone_from(v);
        if signal.is_some_and(|s| text(s, column).trim().replace(',', ".") == v.replace(',', ".")) {
            let kept = raw.entry("see:cores_like_signal_default".into()).or_insert_with(|| json!({}));
            kept[&core.id][field] = json!(v);
        }
    }
}

/// A cable drawn with the symbol of a shield has one. Which ends are connected the source does not say; a shield in
/// another place, as in the description of the type, is reported only.
fn shields(t: &Tables, p: &mut Pages) {
    let mut written: Vec<String> = t.component_texts.keys().map(|&c| (c, t.component_text(c, SHIELD).trim())).filter(|(_, s)| !s.is_empty()).map(|(c, s)| format!("{}: {s}", t.called(c))).collect();
    written.sort();
    for place in written {
        p.find(LossKind::Note, "text on the shield of a cable, whose meaning is not known", place);
    }
    let mut blocks: BTreeMap<(String, i64), BTreeSet<&str>> = BTreeMap::new();
    let mut of_tag: BTreeMap<String, BTreeSet<i64>> = BTreeMap::new();
    for (&counter, r) in &t.connections {
        let component = number(r, "CompCounter");
        if number(r, "ObjectType") != CABLE || !t.components.contains_key(&component) {
            continue;
        }
        let tag = t.tag(component);
        if !tag.is_empty() {
            of_tag.entry(tag.clone()).or_default().insert(component);
        }
        let block = t.connection_text(counter, BLOCK);
        if SHIELD_BLOCKS.contains(&block) {
            blocks.entry((tag, component)).or_default().insert(block);
        }
    }
    for ((tag, component), found) in blocks {
        match p.out.cables.get_mut(&tag).filter(|_| found.len() == SHIELD_BLOCKS.len() && of_tag[&tag].len() == 1) {
            Some(cable) => {
                cable.shielded = Some(true);
                p.find(LossKind::Note, "cable drawn with a shield: the source does not say which ends are connected", tag);
            }
            None => p.find(LossKind::Ambiguous, "symbol of a shield at one end of a cable only, or at several cables of one tag: not taken", t.called(component)),
        }
    }
    let descriptions: HashMap<String, String> = t.types.iter().map(|r| (text(r, "Type").trim().to_owned(), text(r, "Description").trim().to_owned())).collect();
    for (tag, components) in of_tag {
        let found: BTreeSet<&str> = components.iter().flat_map(|&c| types_of(t, c)).filter_map(|kind| descriptions.get(&kind)).map(String::as_str).filter(|d| {
            let d = d.to_lowercase();
            ["shield", "schirm", "scherm", "screen"].iter().any(|w| d.contains(w))
        }).collect();
        if !found.is_empty() {
            p.find(LossKind::Note, "shield in the description of the type of a cable only: not taken", format!("{tag}: {}", found.into_iter().collect::<Vec<_>>().join(" / ")));
        }
    }
}

/// The cables of installation plans: a symbol between two devices, without cores. Their cross-section is that of their
/// connections where all name one.
pub fn installation_cables(t: &Tables, p: &mut Pages, all: &mut [Connection]) {
    let millimetres = in_millimetres(t);
    let mut of: BTreeMap<i64, Vec<usize>> = BTreeMap::new();
    for (i, r) in t.targets.iter().enumerate() {
        for c in ["ConnectionCounter", "TargetCounter"].into_iter().filter_map(|column| t.connections.get(&number(r, column))) {
            let component = number(c, "CompCounter");
            if number(c, "ObjectType") == CABLE_SYMBOL && t.components.contains_key(&component) {
                of.entry(component).or_default().push(i);
            }
        }
    }
    let mut made = Vec::new();
    for (component, connections) in of {
        let tag = t.tag(component);
        if tag.is_empty() || p.out.cables.contains_key(&tag) {
            p.find(LossKind::Missing, "cable of an installation plan without a tag of its own: no cable", t.called(component));
            continue;
        }
        let length = cable_length(t, p, component, &tag, millimetres);
        let sizes: BTreeSet<&str> = connections.iter().map(|&i| all[i].cross_section.as_str()).filter(|s| !s.is_empty()).collect();
        let cross_section = if sizes.len() == 1 { sizes.into_iter().next().unwrap_or_default().to_owned() } else { String::new() };
        p.out.cables.insert(tag.clone(), Cable { kind: t.component_text(component, TYPES.start).trim().to_owned(), length, cross_section, description: t.component_text(component, DESCRIPTION.into()).to_owned(), ..Default::default() });
        for i in connections {
            all[i].source.insert("see.cable".into(), tag.clone().into());
        }
        made.push((tag, component));
    }
    made.sort_by_key(|(tag, _)| natural(tag));
    cable_ends(t, p, &made);
}

/// The devices at the two ends of the cables of installation plans. Which of them feeds the other the project has only
/// where the source says so: one names the other as its panel.
fn cable_ends(t: &Tables, p: &mut Pages, made: &[(String, i64)]) {
    let with_points: BTreeSet<i64> = t.connections.values().map(|r| number(r, "CompCounter")).collect();
    let mut of_tag: HashMap<String, usize> = HashMap::new();
    for &c in with_points.iter().filter(|c| t.components.contains_key(c)) {
        *of_tag.entry(t.tag(c)).or_default() += 1;
    }
    type Ends<V> = HashMap<(i64, i64), BTreeSet<V>>;
    let (mut devices, mut lengths, mut connected): (Ends<i64>, Ends<String>, HashSet<i64>) = Default::default();
    for r in &t.targets {
        let end = |column: &str| t.connections.get(&number(r, column));
        let (Some(a), Some(b)) = (end("ConnectionCounter"), end("TargetCounter")) else { continue };
        let is_cable = |c: &Row| number(c, "ObjectType") == CABLE_SYMBOL;
        let (cable, device) = match (is_cable(a), is_cable(b)) {
            (true, false) => (a, b),
            (false, true) => (b, a),
            _ => continue,
        };
        let at = (number(cable, "CompCounter"), number(cable, "ConnectionNumber"));
        devices.entry(at).or_default().insert(number(device, "CompCounter"));
        if cable_at_device(t, r) {
            connected.insert(at.0);
            let length = text(r, "WireLength").trim().to_owned();
            if !length.is_empty() {
                lengths.entry(at).or_default().insert(length);
            }
        }
    }
    let one = |end: Option<&BTreeSet<i64>>| end.filter(|e| e.len() == 1).and_then(|e| e.first().copied());
    for (tag, component) in made {
        if let [Some(a), Some(b)] = [0, 1].map(|n| lengths.get(&(*component, n)).filter(|l| l.len() == 1).and_then(|l| l.first())) {
            if a != b {
                p.find(LossKind::Note, "cable of an installation plan with two parts of different length: that of the cable is taken", format!("{tag}: {a}, {b}"));
            }
        }
        let [Some(a), Some(b)] = [0, 1].map(|n| one(devices.get(&(*component, n)))) else {
            p.find(LossKind::Ambiguous, "cable of an installation plan without exactly one device at each end: ends not taken", tag.clone());
            continue;
        };
        let (tag_a, tag_b) = (t.tag(a), t.tag(b));
        if [&tag_a, &tag_b].iter().any(|t| t.is_empty() || of_tag.get(*t).is_none_or(|n| *n != 1)) {
            p.find(LossKind::Ambiguous, "cable of an installation plan at a device without a tag of its own: ends not taken", tag.clone());
            continue;
        }
        let [(panel_a, name_a), (panel_b, name_b)] = [a, b].map(|c| (t.component_text(c, PANEL).trim(), text(&t.components[&c], "Name").trim().to_owned()));
        let of_a = !panel_a.is_empty() && panel_a == name_b;
        let of_b = !panel_b.is_empty() && panel_b == name_a;
        let cable = p.out.cables.get_mut(tag).expect("made before");
        let ways = match (of_a, of_b) {
            (true, false) => Some((&tag_b, &tag_a)),
            (false, true) => Some((&tag_a, &tag_b)),
            _ => None,
        };
        if let Some((from, to)) = ways {
            cable.values.insert("cable.source".into(), from.as_str().into());
            cable.values.insert("cable.target".into(), to.as_str().into());
        }
        cable.source.insert("import.see.cable_start".into(), tag_a.as_str().into());
        cable.source.insert("import.see.cable_end".into(), tag_b.as_str().into());
        if ways.is_none() {
            p.find(LossKind::Note, "cable of an installation plan whose source and target the source does not name: its ends are properties of the cable", tag.clone());
        }
    }
    let symbols: BTreeSet<i64> = t.connections.values().filter(|c| number(c, "ObjectType") == CABLE_SYMBOL).map(|c| number(c, "CompCounter")).collect();
    for c in symbols.into_iter().filter(|c| !connected.contains(c) && t.components.contains_key(c)) {
        p.find(LossKind::Missing, "symbol of a cable in an installation plan at no device: no cable", t.called(c));
    }
}
