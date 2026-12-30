//! Devices with their parts, cables and terminal strips.

use super::wires::core_name;
use super::{device, terminal, Export, Named, FUNCTION, TERMINAL};
use openecraft_import::sort::natural;
use openecraft_import::union::Union;
use crate::manifest::Function;
use openecraft_import::model::{Cable, Core, LossKind, Strip};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet, HashSet};

/// Classes: conductor; accessory and item of the panel layout.
const CONDUCTOR: u32 = 59;
const ACCESSORY: u32 = 179;
const LAYOUT: u32 = 180;
/// Classes with parts for the bill of materials: those above, duct, busbar and rail.
const WITH_PARTS: [u32; 7] = [FUNCTION, CONDUCTOR, 173, 174, 178, ACCESSORY, LAYOUT];
/// Definition of a placed terminal; category of a shield.
const PLACED_TERMINAL: [u32; 3] = [8, 1, 3];
const SHIELD: u32 = 401;
const CABLE_LENGTH: i64 = 20257;

type Parts = BTreeMap<String, BTreeMap<String, u64>>;

/// A length with its unit, in metres.
fn metres(text: &str) -> Option<f64> {
    let text = text.trim();
    let end = text.find(|c: char| c.is_alphabetic())?;
    let unit = match &text[end..] {
        "m" => 1.0,
        "cm" => 0.01,
        "mm" => 0.001,
        _ => return None,
    };
    let number = text[..end].trim();
    let plain = number.starts_with(|c: char| c.is_ascii_digit()) && number.ends_with(|c: char| c.is_ascii_digit());
    Some(number.replace(',', ".").parse::<f64>().ok().filter(|_| plain)? * unit)
}

/// How many pieces a part of a conductor is: one if the source does not say.
fn pieces(text: &str) -> Option<u64> {
    if text.trim().is_empty() {
        return Some(1);
    }
    let n: f64 = text.trim().replace(',', ".").parse().ok()?;
    (n > 0.0 && n.fract() == 0.0 && n < 1e9).then_some(n as u64)
}

/// The numbers of the parts of a function, each once with how often it has it.
fn numbers(f: &Function) -> Vec<(&str, u64)> {
    let mut out: Vec<(&str, u64)> = Vec::new();
    for p in f.parts.iter().filter(|p| !p.number.is_empty()) {
        match out.iter_mut().find(|o| o.0 == p.number) {
            Some(o) => o.1 += 1,
            None => out.push((&p.number, 1)),
        }
    }
    out
}

fn different(values: &[String]) -> bool {
    values.iter().filter(|v| !v.is_empty()).collect::<BTreeSet<_>>().len() > 1
}

impl Export<'_> {
    pub(super) fn parts(&mut self) {
        // Functions on a sheet have their parts there.
        let placed: HashSet<(String, String)> = self.out.pages.iter().flat_map(|p| &p.placements).filter(|q| !q.parts.is_empty() && !q.function.is_empty()).map(|q| (q.function.clone(), q.tag.clone())).collect();
        let mut at_device: Parts = BTreeMap::new();
        let mut on_sheet: BTreeSet<(String, String)> = BTreeSet::new();
        // Pieces of the terminals of a strip: as placed in the layout, and as functions.
        let mut of_strip: BTreeMap<(String, String), [u64; 2]> = BTreeMap::new();
        let mut terminals: BTreeSet<(String, String)> = BTreeSet::new();
        for f in &self.m.functions {
            self.records(f);
            let tag = match f.class {
                FUNCTION | ACCESSORY | LAYOUT => device(f),
                _ => continue,
            };
            if tag.is_empty() || f.interruption {
                continue;
            }
            let of_terminal = matches!(f.definition[0], TERMINAL | 101);
            let whole = if f.device.is_empty() && of_terminal { tag.rsplit_once(':').map_or(tag, |t| t.0) } else { tag };
            let device = self.out.devices.entry(whole.to_string()).or_default();
            if f.main && !f.device.is_empty() && !f.text.is_empty() && device.description.is_empty() {
                device.description.clone_from(&f.text);
            }
            let is_terminal = f.class == FUNCTION && f.definition[0] == TERMINAL;
            let is_placed = f.class == LAYOUT && f.definition == PLACED_TERMINAL;
            for (i, (number, count)) in numbers(f).into_iter().enumerate() {
                let of = (tag.to_string(), number.to_string());
                if is_terminal || is_placed {
                    if is_terminal && i == 0 && f.parts[0].number == number {
                        terminals.insert(of.clone());
                    }
                    of_strip.entry(of).or_default()[usize::from(is_terminal)] += count;
                } else if placed.contains(&(format!("F{}", f.row), tag.to_string())) {
                    on_sheet.insert(of);
                } else {
                    let n = at_device.entry(of.0).or_default().entry(of.1).or_default();
                    *n = count.max(*n);
                }
            }
        }
        // Each terminal is in the source twice, as a function and as placed in the layout. Only there the accessories
        // are too, so that is the quantity; without a layout it is that of the functions.
        for (of, [placed, functions]) in of_strip {
            *at_device.entry(of.0).or_default().entry(of.1).or_default() += if placed > 0 { placed } else { functions };
        }
        // A part of the device would replace the sum of the sheets.
        for (tag, number) in on_sheet.iter().filter(|of| !terminals.contains(of)) {
            if let Some(parts) = at_device.get_mut(tag) {
                parts.remove(number);
            }
        }
        self.placed_more_often(&mut at_device, &terminals);
        for (tag, parts) in at_device {
            let device = self.out.devices.entry(tag.clone()).or_default();
            device.totals = parts.keys().filter(|n| terminals.contains(&(tag.clone(), n.to_string()))).cloned().collect();
            device.parts = parts.into_iter().map(|(number, n)| (number, n.into())).collect();
        }
    }

    /// The parts of a function as records of the project, and those that are at no device.
    fn records(&mut self, f: &Function) {
        let tag = device(f);
        for p in f.parts.iter().filter(|p| !p.number.is_empty()) {
            let maker = p.number.split_once('.').map_or("", |n| n.0);
            self.out.parts.entry(p.number.clone()).or_insert_with(|| json!({ "number": p.number, "order_number": p.order_number, "type_number": "", "manufacturer": maker, "description": p.name }));
            if !matches!(p.variant.trim(), "" | "1") {
                self.report.find(LossKind::Missing, "variant of a part", format!("{tag}: {} {}", p.number, p.variant.trim()));
            }
            if !WITH_PARTS.contains(&f.class) {
                self.report.find(LossKind::Missing, "part of an object that is no device", format!("{tag} {}", p.number));
            }
            if f.class != CONDUCTOR {
                if !matches!(p.count.trim(), "" | "1") {
                    self.report.find(LossKind::Different, "quantity of a part, counted as one piece", format!("{tag}: {} × {}", p.count.trim(), p.number));
                }
                continue;
            }
            match pieces(&p.count) {
                Some(n) => self.out.loose_parts.push((p.number.clone(), n.into(), format!("conductor {} {tag}", f.number).trim().to_string())),
                None => self.report.find(LossKind::Missing, "part of a conductor with a quantity that is not readable", format!("{tag}: {} × {}", p.count.trim(), p.number)),
            }
        }
    }

    /// Each item of the layout is a piece: more of them than the device has parts are the quantity.
    fn placed_more_often(&self, at_device: &mut Parts, terminals: &BTreeSet<(String, String)>) {
        let mut placed: BTreeMap<(&str, &str), u64> = BTreeMap::new();
        let mut main: BTreeMap<(&str, &str), u64> = BTreeMap::new();
        for f in self.m.functions.iter().filter(|f| !device(f).is_empty()) {
            let to = match f.class {
                LAYOUT if f.definition != PLACED_TERMINAL => &mut placed,
                FUNCTION if f.main && !matches!(f.definition[0], 8 | TERMINAL) => &mut main,
                ACCESSORY => &mut main,
                _ => continue,
            };
            for (number, n) in numbers(f) {
                *to.entry((device(f), number)).or_default() += n;
            }
        }
        for ((tag, number), n) in placed {
            if terminals.contains(&(tag.to_string(), number.to_string())) {
                continue;
            }
            let known = at_device.get(tag).and_then(|p| p.get(number)).copied();
            if known.or(main.get(&(tag, number)).copied()).is_some_and(|known| n > known) {
                at_device.entry(tag.to_string()).or_default().insert(number.to_string(), n);
            }
        }
    }

    pub(super) fn cables(&mut self) {
        let m = self.m;
        let mut connections: BTreeMap<&str, Vec<usize>> = BTreeMap::new();
        for (i, c) in m.connections.iter().enumerate().filter(|(i, c)| !c.cable.is_empty() && self.ends[*i].is_some()) {
            connections.entry(&c.cable).or_default().push(i);
        }
        let mut shields: BTreeMap<&str, BTreeSet<&str>> = BTreeMap::new();
        for f in m.functions.iter().filter(|f| f.definition[0] == SHIELD) {
            let of = shields.entry(device(f)).or_default();
            of.extend(f.points.iter().map(String::as_str));
            if f.points.is_empty() {
                of.insert("");
            }
        }
        let tags: BTreeSet<&str> = m.cables.keys().map(String::as_str).chain(connections.keys().copied()).collect();
        let none = Default::default();
        for tag in tags {
            let c = m.cables.get(tag).unwrap_or(&none);
            let mut cable = Cable { kind: c.kind.clone(), cross_section: c.section_text.clone(), part: c.part.clone(), shielded: shields.get(tag).filter(|s| s.len() == 1).map(|_| true), ..Default::default() };
            for (row, name) in c.core_objects.iter().zip(&c.cores) {
                let f = &m.functions[self.by_row[row]];
                let name = core_name(name);
                let parts: Vec<&str> = f.parts.iter().map(|p| p.number.as_str()).filter(|n| !n.is_empty()).collect();
                if !parts.is_empty() {
                    cable.values.insert(format!("core.{name}.part"), parts.join("; ").into());
                }
                if name.contains('#') {
                    self.report.find(LossKind::Ambiguous, "several conductors of a cable with one name, kept apart as name, name#2 …", format!("{tag}: {name}"));
                }
                cable.cores.push(Core { id: format!("K{row}"), name, color: f.colour.clone(), ..Default::default() });
            }
            for &i in connections.get(tag).into_iter().flatten() {
                let [color, cross_section, _, name] = self.values(i);
                if !name.is_empty() && !cable.cores.iter().any(|k| k.name == name) {
                    cable.cores.push(Core { id: format!("C{}", m.connections[i].row), name, color, cross_section });
                }
            }
            for (row, cores) in &c.open {
                self.report.find(LossKind::Ambiguous, "connection at one of several conductors of one color: the source does not say which one", format!("{tag}: {}", cores.join(", ")));
                let of = m.connections.iter().find(|c| c.row == *row);
                let text = |get: fn(&crate::manifest::Connection) -> &String| of.map(get).cloned().unwrap_or_default();
                let open = json!({ "cable": tag, "color": text(|c| &c.colour), "cores": cores, "from": text(|c| &c.from), "to": text(|c| &c.to) });
                self.raw("eplan:conductors_not_clear")[format!("C{row}")] = open;
            }
            self.definitions_of(tag, &c.definitions, &mut cable);
            self.out.cables.insert(tag.to_string(), cable);
        }
    }

    /// The length of a cable, and what several definitions of it say in different ways.
    fn definitions_of(&mut self, tag: &str, rows: &[i64], cable: &mut Cable) {
        let definitions: Vec<&Function> = rows.iter().map(|row| &self.m.functions[self.by_row[row]]).collect();
        let values = |id: i64| definitions.iter().map(|f| f.properties.trimmed(id)).collect::<Vec<_>>();
        let lengths: Vec<String> = values(CABLE_LENGTH).into_iter().filter(|l| !l.is_empty()).collect::<BTreeSet<_>>().into_iter().collect();
        match &lengths[..] {
            [] => {}
            [one] => match metres(one) {
                Some(length) => cable.length = length,
                None => self.report.find(LossKind::Missing, "length of a cable in a unit that is not known", format!("{tag}: {one}")),
            },
            all => self.report.find(LossKind::Ambiguous, "different lengths of a cable, none taken over", format!("{tag}: {}", all.join(" / "))),
        }
        let parts = definitions.iter().map(|f| f.parts.first().map(|p| p.number.clone()).unwrap_or_default()).collect();
        let stated = [("type", values(20040)), ("cores", values(20042)), ("cross_section", values(20043)), ("part", parts)];
        let stated: serde_json::Map<String, Value> = stated.into_iter().filter(|(_, v)| different(v)).map(|(k, v)| (k.to_string(), v.into())).collect();
        if !stated.is_empty() {
            self.report.find(LossKind::Ambiguous, "definitions of a cable with different values, those of the first taken over", format!("{tag}: {}", stated.keys().cloned().collect::<Vec<_>>().join(", ")));
            self.raw("eplan:cable_definitions")[tag] = stated.into();
        }
    }

    /// Something to keep with the project, by its name.
    fn raw(&mut self, name: &str) -> &mut Value {
        self.out.raw.entry(name.to_string()).or_insert_with(|| json!({}))
    }

    pub(super) fn strips(&mut self) {
        let m = self.m;
        for (tag, terminals) in &m.strips {
            let mut joined: Union<String> = Union::default();
            let mut names: BTreeSet<&String> = BTreeSet::new();
            let bridges: Vec<_> = m.bridges.iter().filter(|b| b.strip == *tag).collect();
            let mut members: Vec<Vec<String>> = Vec::new();
            for b in &bridges {
                let [x, y] = &b.terminals;
                let is_ambiguous = |n: &String| self.ambiguous.contains_key(&(tag.clone(), n.clone()));
                if is_ambiguous(x) || is_ambiguous(y) {
                    // Of several terminals with one name the drawing says which one. One of wire is a connection already.
                    if let Some(ids) = self.terminals_of(b.connection).filter(|_| !b.wire) {
                        members.push(ids.to_vec());
                    }
                    continue;
                }
                joined.join(x, y);
                names.extend([x, y]);
            }
            let mut groups: BTreeMap<usize, Vec<String>> = BTreeMap::new();
            for n in names {
                groups.entry(joined.root(n)).or_default().push(n.clone());
            }
            let mut groups: Vec<Vec<String>> = groups.into_values().collect();
            for g in &mut groups {
                g.sort_by_cached_key(|n| natural(n));
            }
            groups.sort_by_cached_key(|g| natural(&g[0]));
            let mut strip = Strip { terminals: terminals.clone(), ..Default::default() };
            strip.terminals.sort_by_cached_key(|n| natural(n));
            for (i, g) in groups.iter().enumerate() {
                let kinds: BTreeSet<bool> = bridges.iter().filter(|b| g.contains(&b.terminals[0]) && g.contains(&b.terminals[1])).map(|b| b.wire).collect();
                if kinds == BTreeSet::from([true]) {
                    strip.jumper_kinds.insert(i, "Wire".into());
                }
            }
            strip.jumpers = groups;
            strip.jumper_symbols = members;
            strip.ambiguous_names = strip.terminals.iter().filter(|n| self.ambiguous.contains_key(&(tag.clone(), n.to_string()))).cloned().collect();
            self.out.strips.insert(tag.clone(), strip);
        }
        let on_sheet: HashSet<Named> = self.out.pages.iter().flat_map(|p| &p.placements).map(|q| (q.tag.clone(), q.label.clone())).collect();
        let missing: Vec<Named> = m.functions.iter().filter_map(terminal).filter(|t| !on_sheet.contains(t)).collect::<BTreeSet<_>>().into_iter().collect();
        for (strip, number) in missing {
            self.report.find(LossKind::Missing, "terminal that is on no sheet, in the order of its strip only", format!("{strip}:{number}"));
        }
    }

    /// The symbols of the two terminals a bridge joins, where the drawing says it.
    fn terminals_of(&self, connection: usize) -> Option<[String; 2]> {
        let row = format!("C{}", self.m.connections[connection].row);
        let c = self.out.connections.iter().find(|c| c.id == row)?;
        Some([c.a.0.clone(), c.b.0.clone()]).filter(|ids| ids.iter().all(|id| !id.starts_with('?')))
    }
}
