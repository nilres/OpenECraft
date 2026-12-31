//! Import of the properties of an IFC file onto the devices of the open project (roadmap
//! F21.11, `docs/architecture/bim.md`): elements are found by their GlobalId first (that of our
//! own export, or the one a former import kept as a foreign key of the system [`SYSTEM`]) and
//! by the device tag only when the ID is not known, so a device renamed since is found again.
//! A property of the file fills the property of the project that has its name, or the one the
//! parameter `map` names. No device is created: most elements of a building are none of ours.

use openecraft_core::analysis::Analysis;
use openecraft_core::interchange::{Action, FieldChange, Kind, Matched, Proposal, Row};
use openecraft_core::model::Project;
use openecraft_core::parts::{parse_ifc_properties, IfcElement, IfcProperty};
use openecraft_core::properties::{self, DataType, Object, PropDef};
use openecraft_core::{objectid, params::Args, tables};
use openecraft_i18n::{lang, tr, tr_fmt};
use std::collections::{BTreeMap, BTreeSet, HashMap};

/// The system of the foreign keys: GlobalIds of other programs.
pub const SYSTEM: &str = "ifc";

/// The property our own export writes the device tag to.
const TAG: (&str, &str) = ("OpenECraft_Part", "DeviceTag");

/// The most values the preview says it could not take, one sentence each.
const REFUSED: usize = 50;

const GUID_CHARS: &[u8; 64] = b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz_$";

/// The UUID a GlobalId of 22 characters stands for; `None` for another text.
fn uuid(global_id: &str) -> Option<String> {
    if global_id.len() != 22 {
        return None;
    }
    let digits = global_id.bytes().map(|b| GUID_CHARS.iter().position(|c| *c == b)).collect::<Option<Vec<_>>>()?;
    // The first character holds two bits.
    let value = (digits[0] < 4).then(|| digits.iter().fold(0u128, |v, d| v << 6 | *d as u128))?;
    let h = format!("{value:032x}");
    Some(format!("{}-{}-{}-{}-{}", &h[..8], &h[8..12], &h[12..16], &h[16..20], &h[20..]))
}

/// `Set.Name` or `Name` against a property of the file, without case.
fn names(text: &str, (set, name): &(String, String)) -> bool {
    text.eq_ignore_ascii_case(name) || text.split_once('.').is_some_and(|(s, n)| s.eq_ignore_ascii_case(set) && n.eq_ignore_ascii_case(name))
}

/// The parameter `map`: `Set.Name=property key`, separated by semicolons (the command line
/// separates its options by commas).
fn mapping(prj: &Project, a: &Args) -> Result<Vec<(String, String)>, String> {
    let mut out = Vec::new();
    for entry in a.str("map").unwrap_or_default().split(';').map(str::trim).filter(|e| !e.is_empty()) {
        let (from, key) = entry.rsplit_once('=').map(|(f, k)| (f.trim(), k.trim())).filter(|(f, k)| !f.is_empty() && !k.is_empty()).ok_or_else(|| tr_fmt!("{} is no assignment of the form Set.Name=property", entry))?;
        properties::valid_key(prj, key).ok_or_else(|| tr_fmt!("Unknown property: {}", key))?;
        out.push((from.to_string(), key.to_string()));
    }
    Ok(out)
}

/// The property each property of the file fills. A name that several properties of the project
/// have fills none.
fn assigned(prj: &Project, elements: &[IfcElement], map: &[(String, String)]) -> BTreeMap<(String, String), String> {
    let fits = |d: &PropDef| d.settable() && !d.deprecated && d.indices == 0 && !d.is_list();
    let mut by_name: HashMap<String, Vec<&str>> = HashMap::new();
    for d in properties::all_defs(prj).filter(|d| fits(d) && !d.builtin) {
        for name in BTreeSet::from([d.name.to_lowercase(), d.key.to_lowercase()]) {
            by_name.entry(name).or_default().push(&d.key);
        }
    }
    let mut out = BTreeMap::new();
    for name in elements.iter().flat_map(|e| e.properties.keys()).collect::<BTreeSet<_>>() {
        let key = match map.iter().find(|(from, _)| names(from, name)) {
            Some((_, key)) => Some(key.as_str()),
            None => by_name.get(&name.1.to_lowercase()).filter(|k| k.len() == 1).map(|k| k[0]),
        };
        if let Some(key) = key {
            out.insert(name.clone(), key.to_string());
        }
    }
    out
}

/// The text a value of the file is entered as: with its unit, and with the decimal sign the
/// language reads a quantity in.
fn entered(d: &PropDef, v: &IfcProperty) -> Result<String, String> {
    if v.unknown_unit && d.ty == DataType::Quantity {
        return Err(tr("the file does not state its unit, or one that is not read").to_string());
    }
    let number = if d.ty == DataType::Quantity && lang().decimal_comma() { v.value.replace('.', ",") } else { v.value.clone() };
    Ok(match (d.ty, v.unit.is_empty()) {
        // A whole or real number has no unit of its own.
        (DataType::Integer | DataType::Real, _) | (_, true) => number,
        _ => format!("{number} {}", v.unit),
    })
}

/// What the file would change, device by device.
pub fn propose(prj: &Project, _: &Analysis, bytes: &[u8], a: &Args) -> Result<Proposal, String> {
    let (elements, not_read) = parse_ifc_properties(bytes)?;
    let map = mapping(prj, a)?;
    let assigned = assigned(prj, &elements, &map);
    let tag_property = a.str("tag").map(str::trim).filter(|t| !t.is_empty());
    let mut out = Proposal { system: SYSTEM.into(), ..Default::default() };
    // The objects our own export names an element by: a device, or its place in the layout.
    let mut own: HashMap<u64, &str> = prj.names.iter().map(|(t, id)| (*id, t.as_str())).collect();
    let known: HashMap<u64, &str> = own.clone();
    for e in &prj.layout.enclosures {
        own.extend(std::iter::once((e.id, e.device_tag.as_str())).chain(e.items.iter().map(|i| (i.id, i.tag.as_str()))).filter(|(_, t)| !t.is_empty()));
    }
    let mut after = prj.clone();
    let mut seen: HashMap<String, usize> = HashMap::new();
    let mut unmatched = 0;
    let mut refused: Vec<String> = Vec::new();
    for e in &elements {
        let values: Vec<(&str, &IfcProperty)> = e.properties.iter().filter_map(|(name, v)| Some((assigned.get(name)?.as_str(), v))).collect();
        let named = |wanted: &dyn Fn(&(String, String)) -> bool| e.properties.iter().find(|(n, _)| wanted(n)).map(|(_, v)| v.value.trim().to_string());
        let tag = match tag_property {
            Some(p) => named(&|n| names(p, n)).unwrap_or_default(),
            None => named(&|n| (n.0.as_str(), n.1.as_str()) == TAG).unwrap_or_else(|| [&e.tag, &e.name].into_iter().find(|t| prj.device_id(t).is_some()).unwrap_or(&e.tag).clone()),
        };
        if values.is_empty() {
            continue;
        }
        let by_id = uuid(&e.id).and_then(|u| objectid::object_of_guid(&prj.info.id, &u)).and_then(|o| own.get(&o).copied());
        let by_key = prj.foreign_keys.object(SYSTEM, &e.id).and_then(|o| known.get(&o).copied());
        let mut row = Row { kind: Kind::Device, key: tag.clone(), foreign: e.id.clone(), action: Action::Ambiguous, object: None, matched: None, changes: Vec::new(), reason: String::new(), records_key: false };
        let device = match by_id.or(by_key) {
            Some(t) => {
                row.matched = Some(Matched::ForeignKey);
                t.to_string()
            }
            None if !tag.is_empty() && prj.device_id(&tag).is_some() => {
                let other = prj.device_id(&tag).and_then(|id| prj.foreign_keys.foreign(SYSTEM, id));
                if let Some(other) = other {
                    row.reason = tr_fmt!("The device {} has the ID {} of this system already", tag, other);
                    out.rows.push(row);
                    continue;
                }
                row.matched = Some(Matched::Key);
                row.records_key = !e.id.is_empty();
                tag.clone()
            }
            None => {
                // An element with a tag is meant for a device; the walls and pipes are only counted.
                if tag.is_empty() {
                    unmatched += 1;
                } else {
                    row.reason = tr("The project has no device of this tag").to_string();
                    out.rows.push(row);
                }
                continue;
            }
        };
        row.key = device.clone();
        // Several elements of one device (its place in two views, a second one of its tag).
        if let Some(first) = seen.get(&device) {
            let first: &mut Row = &mut out.rows[*first];
            first.action = Action::Ambiguous;
            (first.object, first.records_key) = (None, false);
            first.changes.clear();
            first.reason = tr_fmt!("The file names the device {} more than once", device);
            continue;
        }
        row.object = prj.device_id(&device);
        let object = Object::Device(device.clone());
        for (key, v) in values {
            let Some(d) = properties::valid_key(prj, key) else { continue };
            let old = d.format(&properties::get(prj, &object, key));
            let set = entered(d, v).and_then(|text| tables::set_property(&mut after, &object, key, &text).map(|()| text));
            match set {
                Ok(text) => {
                    if properties::stored(&after, &object, key) != properties::stored(prj, &object, key) {
                        row.changes.push(FieldChange { field: key.into(), old, new: text, conflict: false });
                    }
                }
                Err(reason) => refused.push(format!("{device}, {}: {reason}", d.title())),
            }
        }
        row.action = if row.changes.is_empty() { Action::Unchanged } else { Action::Change };
        seen.insert(device, out.rows.len());
        out.rows.push(row);
    }
    out.ignored = elements.iter().flat_map(|e| e.properties.keys()).filter(|n| !assigned.contains_key(*n) && (n.0.as_str(), n.1.as_str()) != TAG).map(|(s, n)| format!("{s}.{n}")).collect();
    if unmatched > 0 {
        out.left_out.push(tr_fmt!("{} elements have such properties and neither an ID nor a tag of a device", unmatched));
    }
    if not_read > 0 {
        out.left_out.push(tr_fmt!("{} properties are lists, tables or other kinds that are not read", not_read));
    }
    let more = refused.len().saturating_sub(REFUSED);
    out.left_out.extend(refused.into_iter().take(REFUSED));
    if more > 0 {
        out.left_out.push(tr_fmt!("{} further values could not be taken", more));
    }
    if assigned.is_empty() && !elements.is_empty() {
        out.notes.push(tr("No property of the file has the name of a property of the project: define one of that name, or assign them with map").to_string());
    }
    Ok(out)
}

/// Makes the change of the chosen rows.
pub fn apply(prj: &mut Project, _: &Analysis, proposal: &Proposal, _: &Args) -> Result<(), String> {
    for row in proposal.rows.iter().filter(|r| matches!(r.action, Action::Change | Action::Unchanged)) {
        let object = Object::Device(row.key.clone());
        for c in row.changes.iter().filter(|c| !c.conflict) {
            tables::set_property(prj, &object, &c.field, &c.new)?;
        }
        if let Some(id) = prj.device_id(&row.key).filter(|_| row.records_key) {
            prj.foreign_keys.put(SYSTEM, &row.foreign, Some(id));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests;
