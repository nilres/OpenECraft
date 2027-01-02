//! The functions of the project as symbols on its sheets.

use super::symbols::{Role, Wanted};
use super::{cables::CONDUCTOR, Import, TAG, TEXTS};
use crate::eod::{Prop, Value};
use crate::plc::{Channel, Signal, Source};
use crate::project::{Function, Props};
use crate::symbols::has_contact_image;
use openecraft_core::symbols::{ContactKind, PlcPoint};
use openecraft_import::model::{LossKind, Placement};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

/// Class of a box that is a part of a tag and no device.
const STRUCTURE_BOX: u16 = 0x58;
/// Categories of functions: boxes of devices and controllers, channels, cables, coils.
const BOXES: [i64; 2] = [301, 1303];
const CHANNEL: i64 = 300;
const CABLE: i64 = 400;
const COIL: i64 = 200;
/// The group of functions that are only drawn.
const DRAWN_ONLY: i64 = 98;
/// User properties: note, cross reference display and the tag.
const NOTE: u16 = 20045;
const XREF_DISPLAY: u16 = 20021;
const SHOWN_TAG: [i64; 2] = [20010, 20011];

fn contact(category: Option<i64>) -> Option<ContactKind> {
    match category? {
        201 => Some(ContactKind::No),
        202 => Some(ContactKind::Nc),
        203 | 204 => Some(ContactKind::Changeover),
        _ => None,
    }
}

pub(super) fn is_terminal(f: &Function) -> bool {
    crate::definitions::passes_through(f) && !f.terminal.name.is_empty()
}

/// The properties a function shows as texts: number and whether it is on a layer that is printed.
fn shown_properties<'p>(p: &'p [Prop], hidden: &'p impl Fn(Option<i64>) -> bool) -> impl Iterator<Item = (i64, bool)> + 'p {
    p.iter().filter(|q| q.id == 0xEA65).filter_map(move |q| match &q.value {
        Value::Object(53, o) => Some((o.int(0xED63)?, !hidden(o.int(0xEBFB)))),
        _ => None,
    })
}

/// A voltage without doubt: a number, its unit and at most one kind (`24 V`, `230 V AC`, `DC 24V`).
fn voltage(text: &str) -> Option<(String, &'static str)> {
    let text = text.to_uppercase();
    let mut rest = text.trim();
    let mut kinds = Vec::new();
    for kind in ["AC/DC", "AC", "DC"] {
        if let Some(r) = rest.strip_prefix(kind) {
            (rest, _) = (r.trim(), kinds.push(kind));
            break;
        }
    }
    for kind in ["AC/DC", "AC", "DC"] {
        if let Some(r) = rest.strip_suffix(kind) {
            (rest, _) = (r.trim(), kinds.push(kind));
            break;
        }
    }
    let number = rest.strip_suffix("VOLT").or_else(|| rest.strip_suffix('V'))?.trim();
    let plain = number.chars().all(|c| c.is_ascii_digit() || matches!(c, '.' | ',')) && number.starts_with(|c: char| c.is_ascii_digit()) && number.ends_with(|c: char| c.is_ascii_digit());
    let value: f64 = number.replace(',', ".").parse().ok().filter(|_| plain && kinds.len() < 2)?;
    Some((value.to_string(), kinds.first().copied().unwrap_or_default()))
}

impl<'a> Import<'a> {
    pub(super) fn functions(&mut self) {
        let (mut unreadable, mut layout) = (0, 0);
        let shows = self.devices_with_a_shown_tag();
        // The oldest function of a device comes first.
        let mut functions: Vec<(u32, &'a Function)> = self.project.functions.iter().collect();
        functions.sort_by_key(|f| f.0);
        for (id, f) in functions {
            if !f.readable {
                unreadable += 1;
                continue;
            }
            if f.only_3d {
                layout += 1;
                continue;
            }
            if [STRUCTURE_BOX, CONDUCTOR].contains(&f.class) {
                continue;
            }
            self.device_values(id, f);
            let sheet = f.page.and_then(|p| self.sheets.get(&p).copied());
            let (Some(sheet), Some(pos)) = (sheet, f.pos) else {
                self.without_place(id, f, sheet.is_some());
                continue;
            };
            let props = self.function_props(id);
            let mut role = self.role(f);
            if f.definition.1 == Some(DRAWN_ONLY) && f.tag.is_empty() && role != Role::Terminal {
                role = Role::Graphic;
            }
            if role == Role::Main && self.has_contact_image(f, props) {
                role = Role::Coil;
            }
            let channel = self.plc.channel(id).filter(|_| role != Role::Terminal);
            // Supply and bus connection points of a card are no channels.
            let used = channel.as_ref().filter(|c| f.definition.1 == Some(1) && (c.address.is_some() || c.signal.is_some()));
            if let Some(c) = used {
                let point = c.signal.map(|s| match s {
                    Signal::DigitalInput => PlcPoint::DigitalInput,
                    Signal::DigitalOutput => PlcPoint::DigitalOutput,
                    Signal::AnalogInput => PlcPoint::AnalogInput,
                    Signal::AnalogOutput => PlcPoint::AnalogOutput,
                });
                let mut with_signal = (0..f.pins.len()).filter(|&i| self.plc.pin(id, i).and_then(|p| p.signal).is_some_and(|s| (6..=9).contains(&s)));
                role = Role::Channel(point, with_signal.next().filter(|_| with_signal.next().is_none()));
            }
            let frame = f.frame.filter(|[x0, y0, x1, y1]| x1 - x0 >= 0.5 && y1 - y0 >= 0.5);
            let frame = frame.filter(|_| f.definition.0.is_some_and(|c| BOXES.contains(&c)) && matches!(role, Role::Main | Role::Coil | Role::Contact(_) | Role::Auxiliary));
            let mut auxiliary = false;
            if frame.is_some() {
                // A box with a tag of the structure only is no device.
                (role, auxiliary) = if f.tag.contains('-') { (Role::Box, !matches!(role, Role::Main | Role::Coil)) } else { (Role::Graphic, false) };
                if role == Role::Graphic {
                    self.find_some(LossKind::GraphicOnly, "part of a box without the name of a device", f.part_numbers.len(), self.place(f));
                }
            }
            // The line across the wires of a cable has its length at the function.
            let line = f.frame.filter(|[x0, y0, x1, y1]| f.definition.0 == Some(CABLE) && (x0 == x1) != (y0 == y1));
            let frame = frame.or(line);
            let joined = if matches!(role, Role::Box | Role::Channel(..)) { None } else { self.definitions.joined(f) };
            let pins = self.shown_pins(id, f);
            let show_tag = (!f.tag.is_empty() && !shows(id, f)).then_some(false);
            let definition = self.definition(&Wanted { symbol: f.symbol, scale: self.drawn_scale(f.page), role, pins, joined, frame, show_tag });
            let movable = self.out.definitions[&definition].replacement;
            if movable {
                self.find(LossKind::GraphicOnly, "symbol that is not in the project or has too few connection points, drawn as a box", self.place(f));
            }
            let mut q = Placement {
                id: format!("F{id}"),
                definition,
                at: self.on_sheet(pos, f.page),
                tag: f.tag.clone(),
                function_text: f.text.clone(),
                main: Some(f.main),
                auxiliary,
                movable,
                ..Default::default()
            };
            if [TEXTS, TAG].iter().find_map(|&list| props.fields(list).get(XREF_DISPLAY).map(|t| t.trim().to_string())).as_deref() == Some("1") {
                q.values.insert("function.xref_display".into(), "Never".into());
            }
            if let Some(c) = &channel {
                if !c.name.trim().is_empty() {
                    q.values.insert("import.eplan.channel_designation".into(), c.name.trim().into());
                }
            }
            if let Some(c) = used {
                self.channel_values(&mut q, c);
            }
            if role == Role::Terminal {
                q.label = f.terminal.name.clone();
                q.pin_names = f.pins.iter().take(pins).map(|n| n.trim().to_string()).collect();
                q.replaced_pin_names = (0..q.pin_names.len()).filter(|&i| q.pin_names[i].is_empty()).collect();
                q.terminal_pin_names = true;
            } else {
                q.pin_names = self.pin_names(id, f, pins);
                let plug = self.plug(id, f);
                if !plug.is_empty() {
                    // Points of the same name at several plugs of a device are different ones.
                    for n in &mut q.pin_names {
                        *n = if n.strip_prefix('-') == Some(plug.as_str()) { plug.clone() } else { format!("{plug}:{n}") };
                    }
                }
            }
            let placements = &mut self.out.pages[sheet].placements;
            self.placed.insert(q.id.clone(), (sheet, placements.len()));
            placements.push(q);
        }
        self.find_some(LossKind::Missing, "function that is not readable", unreadable, "");
        self.find_some(LossKind::Note, "part placed in the 3D layout only", layout, "");
    }

    fn role(&self, f: &Function) -> Role {
        if is_terminal(f) {
            Role::Terminal
        } else if f.main {
            Role::Main
        } else {
            contact(f.definition.0).map_or(Role::Auxiliary, Role::Contact)
        }
    }

    fn has_contact_image(&self, f: &Function, props: &[Prop]) -> bool {
        has_contact_image(props) || f.symbol.symbol.is_some() && self.libraries.variant(f.symbol).is_some_and(|v| self.libraries.has_contact_image(v))
    }

    /// Whether the tag of a function is to be seen at it: the program shows it by a text of the function. Where a
    /// device has it once on a sheet, its other functions there go without.
    fn devices_with_a_shown_tag(&self) -> impl Fn(u32, &Function) -> bool + use<'a> {
        let hidden = |layer| self.graphics.is_hidden(layer);
        let (mut texts, mut without) = (HashSet::new(), HashSet::new());
        let mut on_sheet = HashSet::new();
        for (id, f) in self.project.functions.iter().filter(|(_, f)| f.readable && f.pos.is_some()) {
            let shown: Vec<(i64, bool)> = shown_properties(self.function_props(id), &hidden).collect();
            if !shown.is_empty() && !shown.iter().any(|(n, printed)| *printed && SHOWN_TAG.contains(n)) {
                without.insert(id);
            }
            if shown.iter().any(|&s| s == (SHOWN_TAG[0], true)) {
                texts.insert(id);
                on_sheet.insert((f.page, f.tag.clone()));
            }
        }
        let mut boxes: HashMap<_, Vec<(u32, [f64; 4])>> = HashMap::new();
        for (id, f) in self.project.functions.iter().filter(|(id, _)| !without.contains(id)) {
            let frame = f.frame.filter(|_| !f.tag.is_empty() && f.definition.0.is_some_and(|c| BOXES.contains(&c)));
            if let (Some([x0, y0, x1, y1]), Some((x, y))) = (frame, f.pos) {
                boxes.entry((f.page, f.tag.as_str())).or_default().push((id, [x + x0, y + y0, x + x1, y + y1]));
            }
        }
        // What stands in the box of its own device has the tag of the box.
        let in_box = move |id: u32, f: &Function| {
            let (Some(at), Some(of_device)) = (f.pos, boxes.get(&(f.page, f.tag.as_str()))) else { return false };
            of_device.iter().any(|&(b, [x0, y0, x1, y1])| b != id && (x0..=x1).contains(&at.0) && (y0..=y1).contains(&at.1))
        };
        move |id, f| !without.contains(&id) && (f.main || !in_box(id, f)) && (texts.contains(&id) || !on_sheet.contains(&(f.page, f.tag.clone())))
    }

    /// Technical data, note and coil voltage of the main function for its device.
    fn device_values(&mut self, id: u32, f: &Function) {
        if !f.main || f.tag.is_empty() {
            return;
        }
        let note = self.project.text(self.function_props(id).fields(TEXTS).text(NOTE)).trim().to_string();
        let coil = f.coil_voltage.as_str();
        let mut values = vec![("device.technical", f.data.clone()), ("device.note", note)];
        if f.definition.0 == Some(COIL) && !coil.is_empty() {
            match voltage(coil) {
                Some((volts, kind)) => values.extend([("device.coil_voltage", volts), ("device.coil_voltage_kind", kind.to_string())]),
                None => self.find(LossKind::Ambiguous, "coil voltage that is no single number, not taken over", format!("{}: {coil}", f.tag)),
            }
        }
        values.retain(|v| !v.1.is_empty());
        if values.is_empty() && f.text.is_empty() {
            return;
        }
        let device = self.out.devices.entry(f.tag.clone()).or_default();
        if device.description.is_empty() {
            device.description.clone_from(&f.text);
        }
        for (name, value) in values {
            device.values.entry(name.into()).or_insert_with(|| value.into());
        }
    }

    /// A function that is only in the lists of the program.
    fn without_place(&mut self, id: u32, f: &Function, has_sheet: bool) {
        if f.page.is_some() && f.has_place {
            let text = if has_sheet { "function whose place is not readable" } else { "function on a sheet that is not there" };
            self.find(LossKind::Missing, text, self.place(f));
        }
        if f.definition.0 == Some(CHANNEL) && f.definition.1 == Some(1) {
            if let Some((address, Source::Address)) = self.plc.address(id) {
                self.find(LossKind::Note, "channel of a controller that is not placed in the source", format!("{} {address}", f.tag));
            }
        }
    }

    fn channel_values(&mut self, q: &mut Placement, c: &Channel) {
        use crate::plc::Target;
        // Names of inputs and outputs at connection points are no addresses.
        match &c.address {
            Some((address, Source::Address)) => {
                q.label.clone_from(address);
                q.values.insert("function.plc_address[1]".into(), address.as_str().into());
            }
            Some((address, Source::PinText)) => {
                q.values.insert("function.pin_descriptions".into(), address.as_str().into());
            }
            _ => {}
        }
        let found = match &c.target {
            Some(Target::Device { tag, .. }) => tag.as_str(),
            Some(Target::Several(tags)) => {
                self.find(LossKind::Ambiguous, "channel of a controller with several sensors or actuators, without a symbolic address", format!("{}: {}", q.tag, tags.join(", ")));
                ""
            }
            _ => "",
        };
        for (name, value) in [("plc.symbolic", if c.symbol.is_empty() { found } else { c.symbol.as_str() }), ("plc.data_type", c.data_type.as_str())] {
            if !value.is_empty() {
                q.values.insert(name.into(), value.into());
            }
        }
    }

    /// How many connection points the symbol of a function has. Those that the drawn symbol does not have and no
    /// connection ends at are left out; those of a terminal are shown at another one of the same name.
    fn shown_pins(&mut self, id: u32, f: &Function) -> usize {
        let n = f.pins.len();
        let ends: BTreeSet<usize> = self.connected.get(&id).map(|c| c.keys().copied().collect()).unwrap_or_default();
        if n == 0 {
            // A function without connection points gets those the connections name.
            return ends.last().map_or(0, |last| last + 1);
        }
        let Some((_, at)) = self.variant(f.symbol) else { return n };
        let k = at.len();
        if k >= n || (0..k).any(|i| at[..i].contains(&at[i])) {
            return n;
        }
        let beyond: Vec<usize> = ends.range(k..).copied().collect();
        if !beyond.is_empty() {
            if !crate::definitions::passes_through(f) {
                return n;
            }
            // Otherwise at one it is joined with inside the terminal.
            let through = self.definitions.through(f);
            let joined = |i: usize| through.iter().find(|g| g.contains(&i))?.iter().copied().find(|&j| j < k);
            let shown_at = |i: usize| f.pins.get(i).filter(|name| !name.is_empty()).and_then(|name| f.pins[..k].iter().position(|p| p == name)).or((k == 1).then_some(0)).or_else(|| joined(i));
            let Some(at) = beyond.iter().map(|&i| shown_at(i)).collect::<Option<Vec<_>>>() else { return n };
            self.redirected.extend(beyond.iter().map(|&i| (id, i)).zip(at));
        }
        if !crate::definitions::passes_through(f) {
            self.find_some(LossKind::Note, "connection point without a wire that the symbol does not show, left out", n - k - beyond.len(), self.place(f));
        }
        k
    }

    /// The names of the connection points of a function that is no terminal.
    fn pin_names(&mut self, id: u32, f: &'a Function, n: usize) -> Vec<String> {
        if f.pins.is_empty() {
            // Those of the texts of the connections, otherwise none that looks like a real one.
            return (0..n).map(|i| {
                let names = self.connected.get(&id).and_then(|c| c.get(&i)).cloned().unwrap_or_default();
                let mut count: BTreeMap<&str, usize> = BTreeMap::new();
                names.iter().for_each(|&name| *count.entry(name).or_default() += 1);
                let most = count.values().max().copied();
                names.iter().find(|&&name| count.get(name).copied() == most).map(|t| t.to_string()).unwrap_or_else(|| self.unnamed(f, id, i))
            }).collect();
        }
        (0..n).map(|i| match f.pins[i].as_str() {
            "" if self.is_ambiguous(&f.tag, i) => self.unnamed(f, id, i),
            "" => (i + 1).to_string(),
            name => name.to_string(),
        }).collect()
    }

    /// Whether the number of a connection point without a name is the name of another one of the device, or several
    /// of its functions have none at this place.
    fn is_ambiguous(&self, tag: &str, i: usize) -> bool {
        let functions = || self.by_tag.get(tag).into_iter().flatten().filter_map(|&id| self.project.functions.get(id));
        let number = (i + 1).to_string();
        functions().any(|f| f.pins.contains(&number)) || !tag.is_empty() && functions().filter(|f| !super::is_representation(f) && f.pins.get(i).is_some_and(|n| n.is_empty())).nth(1).is_some()
    }

    /// `?1` for a connection point without a name, another one for each of a device: given for the whole device in
    /// the order of its functions.
    fn unnamed(&mut self, f: &'a Function, id: u32, i: usize) -> String {
        let tag = f.tag.as_str();
        if !self.unnamed.contains_key(tag) {
            let mut without: Vec<(u32, usize)> = Vec::new();
            for &id in self.by_tag.get(tag).into_iter().flatten() {
                let Some(g) = self.project.functions.get(id) else { continue };
                if g.pins.is_empty() {
                    without.extend(self.connected.get(&id).into_iter().flatten().filter(|(_, names)| names.is_empty()).map(|(&i, _)| (id, i)));
                } else {
                    without.extend((0..g.pins.len()).filter(|&i| g.pins[i].is_empty()).map(|i| (id, i)));
                }
            }
            without.sort_unstable();
            let mut names = HashMap::new();
            let mut taken = HashSet::new();
            for (id, i) in without {
                let number = (i + 1..).find(|n| taken.insert(*n)).unwrap_or(i + 1);
                names.insert((id, i), format!("?{number}"));
            }
            self.unnamed.insert(tag, names);
        }
        self.unnamed[tag].get(&(id, i)).cloned().unwrap_or_else(|| format!("?{id}.{}", i + 1))
    }

    /// The plug the connection points of a function are at. Where it has none, the texts of its connections name it
    /// (`tag:plug:point`), if all name the same; they also say whether the interface of a bus belongs to it.
    pub(super) fn plug(&self, id: u32, f: &Function) -> String {
        let own = f.plug.trim().trim_start_matches('-');
        let bus = f.bus.trim().trim_start_matches('-');
        if !own.is_empty() && bus.is_empty() || f.tag.is_empty() {
            return own.to_string();
        }
        let named: BTreeSet<&str> = self.plug_texts.get(&id).into_iter().flatten().filter_map(|&(i, text)| {
            let (plug, name) = text.strip_prefix(f.tag.as_str())?.strip_prefix(':')?.rsplit_once(':')?;
            let point = f.pins.get(i).map_or("", String::as_str);
            let fits = point == name.trim() || point.is_empty() && !own.is_empty();
            Some(plug.trim().trim_start_matches('-')).filter(|p| fits && !p.is_empty())
        }).collect();
        match named.first() {
            Some(plug) if named.len() == 1 && (own.is_empty() || *plug == format!("{bus}-{own}")) => plug.to_string(),
            _ => own.to_string(),
        }
    }
}

#[cfg(test)]
mod tests;
