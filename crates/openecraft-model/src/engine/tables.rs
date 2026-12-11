//! Typed operations on the project tables that hold no page objects: the rows of the
//! device table (`Project::devices`, by tag) and the project's parts (`Project::parts`,
//! by index). A row carries what it replaces, so the inverse is the same op swapped.

use std::collections::BTreeSet;

use crate::model::foreign_keys::ForeignKeys;
use crate::model::name_table::NameTable;
use crate::model::{ByDevice, DeviceData, Project};
use openecraft_parts::Part;

use super::object::TypedOp;
use super::op::EngineError;
use super::stats;

/// Puts `after` in the device row `tag`; the row must hold `before` now (`None`: no row).
pub(super) fn set_device(p: &mut Project, tag: &str, before: &Option<Box<DeviceData>>, after: &Option<Box<DeviceData>>) -> Result<(), EngineError> {
    if p.devices.get(tag) != before.as_deref() {
        return Err(EngineError::Stale(format!("device {tag}")));
    }
    match after {
        Some(d) => {
            p.devices.insert(tag.to_string(), (**d).clone());
            p.adopt_device_id(tag);
        }
        None => {
            p.devices.remove(tag);
        }
    };
    Ok(())
}

/// Sets the id of the device `tag`; it must be `before` now (`None`: no entry).
pub(super) fn set_device_id(ids: &mut NameTable, tag: &str, before: Option<u64>, after: Option<u64>) -> Result<(), EngineError> {
    if ids.get(tag).copied() != before || before == after {
        return Err(EngineError::Stale(format!("id of device {tag}")));
    }
    match after {
        Some(id) => ids.insert(tag.to_string(), id),
        None => ids.remove(tag),
    };
    Ok(())
}

/// Moves the id `id` and the row of the tag `before` to the tag `after` (see [`TypedOp::RenameDevice`]).
pub(super) fn rename_device(devices: &mut ByDevice<DeviceData>, ids: &mut NameTable, id: u64, before: &str, after: &str) -> Result<(), EngineError> {
    if ids.get(before) != Some(&id) {
        return Err(if ids.values().any(|x| *x == id) { EngineError::Stale(format!("device {before}")) } else { EngineError::Missing(id) });
    }
    if before == after || ids.contains_key(after) || devices.contains_key(after) {
        return Err(EngineError::Invalid(format!("device {before} cannot be renamed to {after}: the tag is in use")));
    }
    ids.rename(before, after);
    if devices.rename(before, after) {
        devices.set_id(after, id);
    }
    Ok(())
}

/// Sets the key `foreign` of `system` (see [`TypedOp::ForeignKey`]); it must be `before` now.
pub(super) fn set_foreign_key(keys: &mut ForeignKeys, system: &str, foreign: &str, before: Option<u64>, after: Option<u64>) -> Result<(), EngineError> {
    if keys.object(system, foreign) != before || before == after {
        return Err(EngineError::Stale(format!("foreign key {foreign} of {system}")));
    }
    if let Some(id) = after {
        if let Some(other) = keys.foreign(system, id) {
            return Err(EngineError::Invalid(format!("object {id} has the foreign key {other} of {system} already")));
        }
    }
    keys.put(system, foreign, after);
    Ok(())
}

/// The ops that turn the foreign keys `before` into `after`: first every key taken away
/// (a moved key too), then every key set, so that keys can change hands in one step.
pub(super) fn foreign_key_ops(before: &ForeignKeys, after: &ForeignKeys) -> Vec<TypedOp> {
    let (mut away, mut new) = (Vec::new(), Vec::new());
    before.changed(after, |system, foreign, b, a| {
        let op = |before, after| TypedOp::ForeignKey { system: system.into(), foreign: foreign.into(), before, after };
        if b.is_some() {
            away.push(op(b, None));
        }
        if a.is_some() {
            new.push(op(None, a));
        }
    });
    away.extend(new);
    away
}

/// Inserts (`before` is `None`), removes (`after` is `None`) or replaces the part at `at`.
/// Whether two parts hold the same values, a measure that is not a number too (`==` never finds NaN equal to itself;
/// a part read from a file without a value can hold one).
pub(crate) fn same_part(a: &Part, b: &Part) -> bool {
    a == b || serde_json::to_value(a).ok() == serde_json::to_value(b).ok()
}

/// [`same_part`] for two lists of parts.
pub(crate) fn same_parts(a: &[Part], b: &[Part]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(x, y)| same_part(x, y))
}

pub(super) fn set_part(p: &mut Project, at: usize, before: &Option<Box<Part>>, after: &Option<Box<Part>>) -> Result<(), EngineError> {
    let stale = || EngineError::Stale(format!("part {at}"));
    let found = |b: &Part, p: &Project| p.parts.get(at).is_some_and(|x| same_part(x, b));
    match (before, after) {
        (None, Some(x)) if at <= p.parts.len() => p.parts.insert(at, (**x).clone()),
        (Some(b), None) if found(b, p) => {
            p.parts.remove(at);
        }
        (Some(b), Some(x)) if found(b, p) => p.parts[at] = (**x).clone(),
        (None, None) => return Err(EngineError::Invalid("part op without a part".into())),
        _ => return Err(stale()),
    }
    Ok(())
}

/// The ops that turn the device rows, device ids and parts of `before` into those of `after`. A
/// device whose id is at another tag in `after` is a [`TypedOp::RenameDevice`] (where the rows allow it),
/// not a delete and a create; the rest are row and id ops.
pub fn table_ops(before: &Project, after: &Project) -> Vec<TypedOp> {
    let mut ops = device_ops(&before.devices, &before.names, &after.devices, &after.names);
    ops.extend(part_ops(before, after));
    ops
}

/// [`table_ops`] for a step known to have changed the device rows and ids of the tags `tags` at most:
/// only their rows are compared (a cost in proportion to them, not to the tables). The parts are compared whole.
pub(super) fn table_ops_of(before: &Project, after: &Project, tags: &BTreeSet<String>) -> Vec<TypedOp> {
    fn rows(table: &NameTable, tags: &BTreeSet<String>) -> NameTable {
        tags.iter().filter_map(|t| table.get_key_value(t)).map(|(t, v)| (t.clone(), *v)).collect()
    }
    fn device_rows(table: &ByDevice<DeviceData>, tags: &BTreeSet<String>) -> ByDevice<DeviceData> {
        tags.iter().filter_map(|t| table.get_key_value(t)).map(|(t, v)| (t.clone(), v.clone())).collect()
    }
    let mut ops = device_ops(&device_rows(&before.devices, tags), &rows(&before.names, tags), &device_rows(&after.devices, tags), &rows(&after.names, tags));
    ops.extend(part_ops(before, after));
    ops
}

/// Calls `f` for the rows of `a` and `b` that differ, by tag (`None`: no row), walking both tables once in order.
fn changed_rows<'a, T: PartialEq + 'a>(a: impl ExactSizeIterator<Item = (&'a String, &'a T)>, b: impl ExactSizeIterator<Item = (&'a String, &'a T)>, mut f: impl FnMut(&'a String, Option<&'a T>, Option<&'a T>)) {
    stats::rows_compared(a.len().max(b.len()));
    let (mut x, mut y) = (a.peekable(), b.peekable());
    loop {
        match (x.peek().copied(), y.peek().copied()) {
            (None, None) => break,
            (Some((ta, va)), Some((tb, vb))) if ta == tb => {
                if va != vb {
                    f(ta, Some(va), Some(vb));
                }
                x.next();
                y.next();
            }
            (Some((ta, va)), Some((tb, _))) if ta < tb => {
                f(ta, Some(va), None);
                x.next();
            }
            (Some((ta, va)), None) => {
                f(ta, Some(va), None);
                x.next();
            }
            (_, Some((tb, vb))) => {
                f(tb, None, Some(vb));
                y.next();
            }
        }
    }
}

/// The renames, row ops and id ops that turn the device rows `devices` and ids `ids` into `to_devices` and `to_ids`.
fn device_ops(devices: &ByDevice<DeviceData>, ids: &NameTable, to_devices: &ByDevice<DeviceData>, to_ids: &NameTable) -> Vec<TypedOp> {
    let mut ops = Vec::new();
    let mut work: Option<(ByDevice<DeviceData>, NameTable)> = None;
    if ids != to_ids {
        let now: std::collections::HashMap<u64, &String> = to_ids.iter().map(|(t, id)| (*id, t)).collect();
        // A chain (K1 to K2 while K2 goes to K3) needs several passes; a cycle is left to the row and id ops.
        let mut pending: Vec<(&String, u64, &String)> = ids.iter().filter_map(|(tag, id)| now.get(id).filter(|t| **t != tag).map(|t| (tag, *id, *t))).collect();
        while !pending.is_empty() {
            let n = pending.len();
            pending.retain(|(tag, id, new)| {
                let (devices, ids) = work.get_or_insert_with(|| (devices.clone(), ids.clone()));
                let done = rename_device(devices, ids, *id, tag, new).is_ok();
                if done {
                    ops.push(TypedOp::RenameDevice { id: *id, before: (*tag).clone(), after: (*new).clone() });
                }
                !done
            });
            if pending.len() == n {
                break;
            }
        }
    }
    let (devices, ids) = work.as_ref().map_or((devices, ids), |(d, i)| (d, i));
    changed_rows(devices.iter(), to_devices.iter(), |tag, a, b| ops.push(TypedOp::Device { tag: tag.clone(), before: a.cloned().map(Box::new), after: b.cloned().map(Box::new) }));
    changed_rows(ids.iter(), to_ids.iter(), |tag, a, b| ops.push(TypedOp::DeviceId { tag: tag.clone(), before: a.copied(), after: b.copied() }));
    ops
}

/// The row ops that turn the parts of `before` into those of `after`.
fn part_ops(before: &Project, after: &Project) -> Vec<TypedOp> {
    let mut ops = Vec::new();
    let (a, b) = (&before.parts, &after.parts);
    let head = a.iter().zip(b).take_while(|(x, y)| same_part(x, y)).count();
    let tail = a[head..].iter().rev().zip(b[head..].iter().rev()).take_while(|(x, y)| same_part(x, y)).count();
    let (old, new) = (&a[head..a.len() - tail], &b[head..b.len() - tail]);
    let part = |x: Option<&Part>| x.cloned().map(Box::new);
    let both = old.len().min(new.len());
    for i in 0..both {
        ops.push(TypedOp::PartRow { at: head + i, before: part(old.get(i)), after: part(new.get(i)) });
    }
    // The rows beyond the common length: removed last first, inserted first first.
    for i in (both..old.len()).rev() {
        ops.push(TypedOp::PartRow { at: head + i, before: part(old.get(i)), after: None });
    }
    for i in both..new.len() {
        ops.push(TypedOp::PartRow { at: head + i, before: None, after: part(new.get(i)) });
    }
    ops
}
