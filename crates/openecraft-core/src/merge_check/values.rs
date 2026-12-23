//! Automatic values of the incoming side given again after a git merge (roadmap 3.31 PR 3): the tags and the wire
//! numbers that the merge brought onto objects of both sides. Reading the merged files joins two devices of one tag
//! ([`Project::resolve_names`]), so the files are read a second time with a stand-in tag on the incoming object: what
//! names it by its id follows it, and the difference of the two readings is what changes.

use super::wires;
use crate::engine::{self, Op};
use crate::model::names::Kind;
use crate::model::released::Refusal;
use crate::model::{protection, Project};
use crate::netlist::Netlist;
use crate::placements::main_candidates;
use crate::storage::merge::analysis::{is_index, tags_of};
use crate::storage::Files;
use crate::store::layout;
use crate::structure::{letters_of, Dt};
use crate::{ops, wirenum};
use serde_json::Value;
use std::collections::HashSet;

/// An object of the incoming side with a tag that the merge gave twice.
#[derive(Clone, Debug, PartialEq)]
pub struct Incoming {
    pub kind: Kind,
    pub id: u64,
    pub tag: String,
}

/// A value given again.
#[derive(Clone, Debug, PartialEq)]
pub struct Again {
    /// The object: a device, cable or harness, or the first wire of a connection.
    pub id: u64,
    pub from: String,
    pub to: String,
}

/// How a clash of tags of the analysis stands in the merged files.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    /// The objects of both sides have the tag.
    Open,
    /// One side has another tag now.
    Settled,
    /// Only one of the objects is left: the project was saved since, which joined them, or one was deleted.
    Joined,
}

/// The [`State`] of the clash of `tag` between `ours` and `theirs` in the merged `files`.
pub fn state(files: &Files, kind: Kind, tag: &str, ours: &[u64], theirs: &[u64]) -> State {
    let Some(index) = files.keys().find(|name| is_index(name)) else { return State::Joined };
    let tags = tags_of(index, files, false);
    // Whether a side still has the tag; none when none of its objects is left.
    let on = |ids: &[u64]| ids.iter().filter_map(|id| tags.get(&(kind, *id))).map(|t| t == tag).reduce(|a, b| a || b);
    match (on(ours), on(theirs)) {
        // The same id on both sides: one row, nothing tells the two objects apart.
        _ if ours == theirs => State::Joined,
        (Some(true), Some(true)) => State::Open,
        (Some(false), _) | (_, Some(false)) => State::Settled,
        _ => State::Joined,
    }
}

fn stand_in(i: usize) -> String {
    format!("\u{1}{i}")
}

/// The merged `files` with the stand-in tag of each of `incoming` on its object.
fn marked(files: &Files, incoming: &[&Incoming]) -> Result<Files, String> {
    let mut files = files.clone();
    let error = |e: serde_json::Error| e.to_string();
    for (name, bytes) in &mut files {
        let index = is_index(name);
        if !index && !name.starts_with("data/cables") {
            continue;
        }
        let mut value: Value = serde_json::from_slice(bytes).map_err(error)?;
        for (i, object) in incoming.iter().enumerate() {
            if index {
                let rows = value.pointer_mut("/project/names").and_then(Value::as_array_mut).into_iter().flatten();
                for row in rows.filter(|row| row["id"] == object.id && row.get("kind").map_or(Ok(Kind::Device), |k| serde_json::from_value(k.clone())).is_ok_and(|k| k == object.kind)) {
                    row["verbatim"] = stand_in(i).into();
                }
            } else if object.kind == Kind::Cable {
                mark_cable(&mut value, object.id, &stand_in(i));
            }
        }
        *bytes = serde_json::to_vec(&value).map_err(error)?;
    }
    Ok(files)
}

/// Puts `tag` on the cable `id` of a file of cables: the cable itself, or a record of a group.
fn mark_cable(value: &mut Value, id: u64, tag: &str) {
    match value {
        Value::Object(map) if map.get("id").is_some_and(|v| *v == id) => {
            map.insert("tag".into(), tag.into());
        }
        Value::Object(map) => map.values_mut().for_each(|v| mark_cable(v, id, tag)),
        Value::Array(list) => list.iter_mut().for_each(|v| mark_cable(v, id, tag)),
        _ => {}
    }
}

/// Gives values to `all` with `give` in `prj`; where a protection refuses the change, to those alone that it leaves free.
fn give_free<T: Clone>(prj: &mut Project, all: &[T], give: impl Fn(&mut Project, &[T]) -> Result<Vec<Again>, String>) -> Result<Vec<Again>, String> {
    let attempt = |some: &[T]| -> Result<_, String> {
        let mut next = prj.clone();
        let again = give(&mut next, some)?;
        Ok(protection::refused(prj, &next, "merge_renumber").is_none().then_some((next, again)))
    };
    let mut made = attempt(all)?;
    if made.is_none() {
        let mut free = Vec::new();
        for one in all {
            if attempt(std::slice::from_ref(one))?.is_some() {
                free.push(one.clone());
            }
        }
        made = attempt(&free)?;
    }
    let Some((next, again)) = made else { return Ok(Vec::new()) };
    *prj = next;
    Ok(again)
}

/// Gives each of `incoming` the next free tag of its letters and structure in the open project `prj`, which was read
/// from the merged `files` of the manifest or index `entry`. `theirs` is the incoming side: its counters count too.
/// Those on released pages and those a protection keeps as they are keep their tag and are not in the answer.
pub fn tags_again(prj: &mut Project, entry: &str, files: &Files, theirs: &Project, incoming: &[Incoming]) -> Result<Vec<Again>, String> {
    give_free(prj, incoming, |prj, some| give_tags(prj, entry, files, theirs, some))
}

fn give_tags(prj: &mut Project, entry: &str, files: &Files, theirs: &Project, incoming: &[Incoming]) -> Result<Vec<Again>, String> {
    let mut incoming: Vec<&Incoming> = incoming.iter().collect();
    let merged = loop {
        if incoming.is_empty() {
            return Ok(Vec::new());
        }
        let merged = layout::read_files(entry, &marked(files, &incoming)?)?;
        let released = |i: usize, object: &Incoming| match object.kind {
            Kind::Cable => ops::cable_released(&merged, object.id),
            _ => ops::rename_released(&merged, &stand_in(i)),
        };
        let free: Vec<&Incoming> = incoming.iter().enumerate().filter(|(i, object)| released(*i, object).is_empty()).map(|(_, object)| *object).collect();
        if free.len() == incoming.len() {
            break merged;
        }
        incoming = free;
    };
    let joined = layout::read_files(entry, files)?;
    let mut apart = merged;
    apart.numbering.merge(&theirs.numbering);
    let mut again = Vec::new();
    for (i, object) in incoming.iter().enumerate() {
        let (old, dt) = (stand_in(i), Dt::parse(&object.tag));
        let letter = letters_of(&dt.name).unwrap_or_default();
        let to = if object.kind == Kind::Device {
            // By the place of its main function, which the tag format may name.
            let symbols = || apart.pages.iter().enumerate().flat_map(|(page, pg)| pg.symbols.iter().map(move |s| (page, s)));
            let main = main_candidates(&apart, &old).first().copied();
            let at = symbols().find(|(_, s)| main.map_or(s.tag == old, |id| s.id == id)).map(|(page, s)| (page, s.pos));
            apart.allocate_device_tag(at, &dt.structure(), &letter)
        } else {
            apart.allocate_tag(&dt.structure(), &letter)
        };
        match object.kind {
            Kind::Device => ops::rename_device(&mut apart, &old, &to),
            Kind::Cable => _ = ops::rename_project_cable(&mut apart, object.id, &to)?,
            Kind::Harness => apart.harnesses.iter_mut().filter(|h| h.id == object.id).for_each(|h| h.tag.clone_from(&to)),
        }
        again.push(Again { id: object.id, from: object.tag.clone(), to });
    }
    let changes: Vec<Op> = engine::diff(&joined, &apart).into_iter().map(Op::Typed).collect();
    prj.apply_step(&changes).map_err(|e| e.to_string())?;
    // The marks of the values given: the step of the caller makes them its ops.
    prj.numbering.given.extend(apart.numbering.given);
    Ok(again)
}

/// Gives the connections of the incoming side `theirs` whose automatic number is also on a connection of `ours` the next
/// free number of the settings; those with a wire on a released page, also behind a feed-through terminal that passes
/// the number on, and those a protection keeps as they are keep theirs.
pub fn wires_again(prj: &mut Project, ours: &Project, theirs: &Project) -> Result<Vec<Again>, String> {
    let (open, bridged) = (Netlist::build(prj, false), Netlist::build(prj, true));
    let units = wirenum::units(prj, &open);
    let joined = wirenum::through(prj, &units);
    let released = |wire: u64| {
        units.iter().position(|unit| unit.wires.iter().any(|w| w.1 == wire)).is_none_or(|unit| {
            let group = joined.iter().find(|t| t.units.contains(&unit)).map_or_else(|| vec![unit], |t| t.units.clone());
            !Refusal::of(prj, group.iter().flat_map(|u| &units[*u].wires).map(|w| prj.pages[w.0].id)).is_empty()
        })
    };
    let clashes = wires(prj, ours, theirs);
    let found: Vec<(u64, String)> = clashes.iter().filter(|c| c.automatic[1]).flat_map(|c| c.clash.theirs.iter().map(|id| (*id, c.clash.number.clone()))).filter(|(id, _)| !released(*id)).collect();
    give_free(prj, &found, |prj, some| {
        if some.is_empty() {
            return Ok(Vec::new());
        }
        wirenum::renumber_only(prj, &open, &bridged, &some.iter().map(|(id, _)| *id).collect::<HashSet<u64>>());
        let numbers = wirenum::wire_numbers(prj, &open, None);
        Ok(some.iter().filter_map(|(id, from)| Some(Again { id: *id, to: numbers.get(id).filter(|to| *to != from)?.clone(), from: from.clone() })).collect())
    })
}

#[cfg(test)]
mod tests;
