//! Parts of the project and how many of them each device has.

use super::{is_representation, Import};
use crate::project::{Function, Part, PartRef};
use openecraft_import::model::LossKind;
use serde_json::{json, Map, Value};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

/// Categories of functions: the mounting plate and a part placed in a layout, terminals, contacts of a connector.
const PLATE: i64 = 7;
const PLACED_PART: i64 = 8;
const TERMINAL: i64 = 100;
const CONTACT: i64 = 101;
/// Property of the project: what it is for, and the value for a project of macros.
const PURPOSE: u16 = 10902;
const MACROS: &str = "2";

/// A device and the number of a part.
type Of<'a> = (&'a str, &'a str);

fn is(f: &Function, category: i64) -> bool {
    f.definition.0 == Some(category)
}

/// The plant of a tag and what follows it.
fn plant(tag: &str) -> (&str, &str) {
    if !tag.starts_with('=') {
        return ("", tag);
    }
    let i = [tag.find('+'), tag.find('-')].into_iter().flatten().min().unwrap_or(tag.len());
    tag.split_at(i)
}

/// Whether a plant may be the other one: it is not stated or one is a part of the other.
fn same_plant(layout: &str, plan: &str) -> bool {
    let below = |a: &str, b: &str| a.strip_prefix(b).is_some_and(|r| r.is_empty() || r.starts_with('.'));
    layout.is_empty() || below(layout, plan) || below(plan, layout)
}

/// The pieces of a part a function names, if it does.
fn pieces(f: &Function, number: &str) -> Option<u32> {
    let mut own = f.parts.iter().filter(|p| p.0 == number).map(|p| p.1).peekable();
    own.peek()?;
    Some(own.sum())
}

fn record(p: &Part) -> Value {
    let mut out = Map::new();
    for (key, v) in [("number", &p.number), ("type_number", &p.kind), ("order_number", &p.order_number), ("manufacturer", &p.manufacturer), ("description", &p.descriptions[0])] {
        out.insert(key.into(), v.as_str().into());
    }
    let mut note: Vec<&str> = Vec::new();
    for line in p.descriptions[1..].iter().map(|d| d.trim()) {
        if !line.is_empty() && line != p.descriptions[0].trim() && !note.contains(&line) {
            note.push(line);
        }
    }
    if !note.is_empty() {
        out.insert("note".into(), note.join("\n").into());
    }
    for (key, v) in [("width", p.width), ("height", p.height), ("depth", p.depth), ("weight", p.weight)] {
        if let Some(v) = v.filter(|&v| v != 0.0) {
            out.insert(key.into(), v.into());
        }
    }
    if !p.contents.is_empty() {
        out.insert("components".into(), p.contents.iter().map(|(number, n)| json!({ "number": number, "quantity": n })).collect());
    }
    // Accessories go with a device only once they are chosen there.
    if !p.accessories.is_empty() {
        let rows = p.accessories.iter().map(|a| json!({ "number": a.number, "variant": a.variant, "required": a.required, "kind": a.kind }));
        out.insert("source_data".into(), json!({ "eplan.accessories": rows.collect::<Value>() }));
    }
    Value::Object(out)
}

impl<'a> Import<'a> {
    pub(super) fn parts(&mut self) {
        let project = self.project;
        for p in &project.parts {
            self.out.parts.insert(p.number.clone(), record(p));
        }
        let without: Vec<&str> = project.parts.iter().filter(|p| p.order_number.trim().is_empty()).map(|p| p.number.as_str()).collect();
        for number in without {
            self.find(LossKind::Missing, "order number of a part", number);
        }
        let lists: BTreeMap<_, _> = project.accessory_lists.iter().map(|(name, rows)| (name.as_str(), rows.iter().map(|a| json!({ "number": a.number, "variant": a.variant })).collect::<Value>())).collect();
        if !lists.is_empty() {
            self.out.raw.insert("eplan:accessory_lists".into(), json!(lists));
        }
        self.pieces_of_devices();
        self.parts_without_reference();
        self.devices_of_layouts();
    }

    fn part_without_data(&mut self, number: &str) {
        if !self.out.parts.contains_key(number) {
            self.out.parts.insert(number.into(), json!({ "number": number }));
            self.find(LossKind::Missing, "data of a part, the project has its number only", number);
        }
    }

    /// Different main functions of a device with one part are different pieces, and so is each terminal. All other
    /// functions repeat the part.
    fn pieces_of_devices(&mut self) {
        let project = self.project;
        let unreadable = project.part_refs.iter().filter(|r| !r.readable).count();
        self.find_some(LossKind::Missing, "part at a function that is not readable", unreadable, "");
        let refs: Vec<(&'a PartRef, Option<(u32, &'a Function)>)> = project.part_refs.iter().filter(|r| r.readable && !r.number.is_empty()).map(|r| {
            (r, r.function.and_then(|id| Some((id, project.functions.get(id).filter(|f| f.readable)?))))
        }).collect();
        let tagged = || refs.iter().filter_map(|(r, f)| f.filter(|(_, f)| !f.tag.is_empty()).map(|(id, f)| (*r, id, f)));

        // The plants of the devices in the plan by the rest of their tag and their part.
        let mut in_plan: HashMap<Of, BTreeSet<&str>> = HashMap::new();
        // Parts at functions of the plan, and those terminals have that are no additional ones.
        let mut stated: HashSet<Of> = HashSet::new();
        let mut terminals: HashSet<(Of, &str)> = HashSet::new();
        for (r, _, f) in tagged().filter(|t| !t.2.only_3d) {
            let (plant, rest) = plant(&f.tag);
            in_plan.entry((rest, &r.number)).or_default().insert(plant);
            if !is(f, PLACED_PART) {
                stated.insert((&f.tag, &r.number));
            }
            if is(f, TERMINAL) && f.terminal.additional != Some(true) {
                terminals.insert(((&f.tag, &r.number), &f.terminal.name));
            }
        }

        // The pieces by function; `None` for the contacts of a connector, that are one.
        let mut found: BTreeMap<Of, BTreeMap<Option<u32>, u32>> = BTreeMap::new();
        let mut order: Vec<Of> = Vec::new();
        let mut totals: HashSet<Of> = HashSet::new();
        // The pieces main functions name that are drawn as a representation only.
        let mut represented: BTreeMap<Of, u32> = BTreeMap::new();
        let mut loose: HashSet<(u32, &str)> = HashSet::new();
        for &(r, f) in &refs {
            let number = r.number.as_str();
            let at = f.filter(|(_, f)| !f.tag.is_empty());
            if let Some((_, f)) = at.filter(|(_, f)| f.only_3d) {
                let (own, rest) = plant(&f.tag);
                match in_plan.get(&(rest, number)).map_or(0, |p| p.iter().filter(|p| same_plant(own, p)).count()) {
                    0 => {}
                    1 => continue,
                    _ => {
                        self.find(LossKind::Ambiguous, "part placed in the 3D layout that belongs to several devices of the plan, not counted", format!("{}: {number}", f.tag));
                        continue;
                    }
                }
            }
            self.part_without_data(number);
            let Some((id, f)) = at else {
                match f {
                    None => self.find(LossKind::Missing, "part at a function that is not readable", number),
                    Some((id, f)) if loose.insert((id, number)) => {
                        let own = pieces(f, number).or((is(f, PLACED_PART) && !f.only_3d).then_some(1));
                        match own {
                            Some(n) => self.out.loose_parts.push((number.into(), n.into(), format!("Function {id}"))),
                            None => self.find(LossKind::Missing, "part at a function without a tag that does not name how many", number),
                        }
                    }
                    Some(_) => {}
                }
                continue;
            };
            let key: Of = (&f.tag, number);
            if !order.contains(&key) {
                order.push(key);
            }
            let terminal = is(f, TERMINAL);
            if terminal && f.terminal.additional == Some(true) {
                if terminals.contains(&(key, &f.terminal.name)) {
                    continue;
                }
                self.find(LossKind::Note, "part at an additional terminal only, counted there", format!("{}:{}", f.tag, f.terminal.name));
            }
            let shown_again = is_representation(f);
            if is(f, CONTACT) {
                found.entry(key).or_default().insert(None, 1);
            } else if is(f, PLACED_PART) && !f.only_3d && !stated.contains(&key) && !shown_again {
                found.entry(key).or_default().insert(Some(id), pieces(f, number).unwrap_or(1));
            } else if (f.main || terminal) && !shown_again {
                // The first part is the terminal itself, the others go with it.
                if terminal && f.part_numbers.first().is_none_or(|p| p == number) {
                    totals.insert(key);
                }
                found.entry(key).or_default().insert(Some(id), pieces(f, number).unwrap_or(1));
            } else if let Some(n) = pieces(f, number).filter(|_| f.main && !f.only_3d) {
                let most = represented.entry(key).or_default();
                *most = (*most).max(n);
            }
        }
        let macros = self.info(PURPOSE).trim() == MACROS;
        for key in order {
            let of = found.get(&key);
            let count = match of {
                Some(of) if of.contains_key(&None) => 1,
                Some(of) => {
                    let placed = |id: &Option<u32>| id.and_then(|id| project.functions.get(id)).is_some_and(|f| is(f, PLACED_PART));
                    // A terminal and its place in the layout are one piece.
                    let skip = totals.contains(&key) && !of.keys().all(placed);
                    let own = of.iter().filter(|(id, _)| !skip || !placed(id)).map(|(_, n)| *n);
                    // One tag in several macros is not one device.
                    if macros { own.max().unwrap_or(1) } else { own.sum() }
                }
                None => represented.get(&key).copied().unwrap_or_else(|| {
                    self.find(LossKind::Note, "part at auxiliary functions only, counted once", format!("{}: {}", key.0, key.1));
                    1
                }),
            };
            let device = self.out.devices.entry(key.0.into()).or_default();
            device.parts.push((key.1.into(), count.into()));
            if totals.contains(&key) {
                device.totals.push(key.1.into());
            }
        }
    }

    /// The parts list of the source has only the parts with a reference; of the others the project gets the data.
    fn parts_without_reference(&mut self) {
        let project = self.project;
        let referred: HashSet<(u32, &str)> = project.part_refs.iter().filter(|r| r.readable).filter_map(|r| Some((r.function?, r.number.as_str()))).collect();
        for (id, f) in project.functions.iter().filter(|(_, f)| f.readable) {
            for number in &f.part_numbers {
                let at_device = self.out.devices.get(&f.tag).is_some_and(|d| d.parts.iter().any(|p| p.0 == *number));
                if !at_device && !referred.contains(&(id, number)) {
                    self.find(LossKind::Note, "part named at a function, but not in the parts list of the source", self.place(f));
                    self.part_without_data(number);
                }
            }
        }
    }

    /// Devices that are in a layout only, without a part: known by their tag.
    fn devices_of_layouts(&mut self) {
        let project = self.project;
        let shown: HashSet<&str> = self.out.pages.iter().filter(|p| p.kind != "Graphic").flat_map(|p| &p.placements).map(|q| q.tag.as_str()).collect();
        let only_in_layout = |f: &&(u32, &Function)| is(f.1, PLATE) || is(f.1, PLACED_PART);
        let mut by_tag: BTreeMap<&str, Vec<(u32, &Function)>> = BTreeMap::new();
        for (id, f) in project.functions.iter() {
            let placed = f.page.is_some_and(|p| self.sheets.contains_key(&p)) && f.pos.is_some();
            if f.readable && !f.tag.is_empty() && !f.only_3d && f.class != super::cables::CONDUCTOR && placed && !shown.contains(f.tag.as_str()) && !self.out.devices.contains_key(&f.tag) {
                by_tag.entry(&f.tag).or_default().push((id, f));
            }
        }
        for (tag, functions) in by_tag {
            if functions.iter().filter(only_in_layout).count() == functions.len() {
                self.out.devices.insert(tag.into(), Default::default());
                self.find(LossKind::Note, "device in a layout only, without a part of the parts list", tag);
            } else if functions.iter().any(|f| f.1.definition.0.is_some()) {
                self.find(LossKind::Missing, "device on sheets with graphics only", tag);
            }
        }
    }
}
