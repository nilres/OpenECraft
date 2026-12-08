//! What the field wiring pane writes to the project: the fields typed in as one open edit, every click as one named
//! undo step. The pane draws on a copy of the field and collects steps; nothing is written while it draws.

use crate::app::edit_copy;
use crate::app::plugins_ui::run_named;
use crate::session::Session;
use openecraft_api::{builtin::field as plugin, Plugins};
use openecraft_core::engine::{FieldValue, Op, TypedOp};
use openecraft_core::field::{self, AccessoryKind, Bond, BondKind, Field, SegmentKind};
use openecraft_core::model::Project;
use openecraft_i18n::{tr, tr_fmt};
use serde_json::{json, Value};

/// The commands of the field wiring plugin the pane runs.
const COMMANDS: [&str; 7] = ["field_add_node", "field_add_segment", "field_add_outline", "field_place", "field_remove", "field_add_accessory", "field_plan"];

/// A click of the pane: one undo step each. Rows are named by place and id (a place by its tag): the entry is not
/// touched when the list changed since the row was drawn.
#[derive(Clone, Debug, PartialEq)]
pub enum Step {
    /// A node at the position (metres).
    AddNode(f32, f32),
    /// A segment of the kind between the nodes of the ids.
    AddSegment(u64, u64, SegmentKind),
    /// An outline with the corners (metres).
    AddOutline(Vec<[f32; 2]>),
    /// The tag placed at the node of the id.
    Place(u64, String),
    /// Removes the node with its segments and places.
    RemoveNode(u64),
    RemoveSegment(usize, u64),
    RemovePlace(usize, String),
    RemoveOutline(usize, u64),
    /// The nodes a cable passes and the segments it avoids.
    Route(String, Vec<u64>, Vec<u64>),
    /// A bonding conductor from the main earthing terminal.
    AddBond,
    RemoveBond(usize, u64),
    /// An accessory of the cable of the tag.
    AddAccessory(String),
    RemoveAccessory(usize, u64),
    /// Takes the planned cut lengths over as cable lengths.
    TakeLengths,
}

/// What a step gives back.
#[derive(Clone, Debug, PartialEq)]
pub enum Done {
    Nothing,
    /// The id of what was added.
    Added(u64),
    /// How many cable lengths were taken over.
    Count(usize),
}

/// The commands of the field wiring plugin are there (the plugin is switched on).
pub fn commands_on(plugins: &Plugins) -> bool {
    COMMANDS.iter().all(|c| plugins.command(c).is_some())
}

/// Why the clicks that run its commands are unavailable.
pub fn plugin_off() -> &'static str {
    tr("The plugin Field wiring is switched off")
}

fn stale() -> String {
    tr("The list changed since it was shown").into()
}

/// The fields of the pane `after` instead of the project's, as an edit that stays open while the user types or drags:
/// one undo step at the commit after the gesture.
pub fn open_field(session: &mut Session, after: Field) -> Result<(), String> {
    if after.same(&session.prj.field) {
        return Ok(());
    }
    // Made from the project's own field: the op fits.
    let op = TypedOp::set_field(FieldValue::field(session.prj.field.clone()), FieldValue::field(after));
    session.apply_ops(vec![Op::Typed(op)]).map_err(|e| e.to_string())
}

/// The text the commands of the plugin name the node by, refused when another node answers to it.
fn node_key(prj: &Project, id: u64) -> Result<String, String> {
    let f = &prj.field;
    f.node(id).ok_or_else(|| tr_fmt!("Unknown node: {}", f.node_name(id)))?;
    [id.to_string(), format!("N{id}")]
        .into_iter()
        .find(|key| plugin::node_id(f, key) == Ok(id))
        .ok_or_else(|| tr_fmt!("The name {} is used twice: rename one of them", f.node_name(id)))
}

/// [`node_key`] for a segment.
fn segment_key(prj: &Project, id: u64) -> Result<String, String> {
    let f = &prj.field;
    [id.to_string(), format!("S{id}")]
        .into_iter()
        .find(|key| plugin::segment_id(f, key) == Ok(id))
        .ok_or_else(|| tr_fmt!("The name {} is used twice: rename one of them", f.segment_name(id)))
}

/// The id a command added, from its answer.
fn added(answer: Value) -> Done {
    answer["id"].as_u64().map_or(Done::Nothing, Done::Added)
}

/// Runs the click `step` as one undo step (an edit still open is committed first). What the plugin of field wiring
/// has a command for runs through it and, with the plugin switched off, gives [`plugin_off`] and changes nothing (the
/// pane disables the controls); the rest has no command and is a step of the pane. A step that fails changes nothing.
pub fn field_step(session: &mut Session, plugins: &Plugins, step: Step) -> Result<Done, String> {
    let run = |session: &mut Session, name: &str, args: Value| run_named(session, plugins, name, args);
    let command = matches!(step, Step::AddNode(..) | Step::AddSegment(..) | Step::AddOutline(_) | Step::Place(..) | Step::RemoveNode(_) | Step::RemoveSegment(..) | Step::AddAccessory(_) | Step::TakeLengths);
    if command && !commands_on(plugins) {
        return Err(plugin_off().to_string());
    }
    match step {
        Step::AddNode(x, y) => run(session, "field_add_node", json!({ "x": x, "y": y })).map(added),
        Step::AddSegment(a, b, kind) => {
            let (a, b) = (node_key(&session.prj, a)?, node_key(&session.prj, b)?);
            run(session, "field_add_segment", json!({ "a": a, "b": b, "kind": kind.key() })).map(added)
        }
        Step::AddOutline(points) => {
            let name = format!("+M{}", session.prj.field.outlines.len() + 1);
            run(session, "field_add_outline", json!({ "name": name, "points": points, "conductive": true })).map(added)
        }
        Step::Place(node, tag) => {
            let node = node_key(&session.prj, node)?;
            run(session, "field_place", json!({ "tag": tag, "node": node })).map(|_| Done::Nothing)
        }
        Step::RemoveNode(id) => {
            let node = node_key(&session.prj, id)?;
            run(session, "field_remove", json!({ "what": "node", "id": node })).map(|_| Done::Nothing)
        }
        Step::RemoveSegment(row, id) => {
            if session.prj.field.segments.get(row).is_none_or(|s| s.id != id) {
                return Err(stale());
            }
            let segment = segment_key(&session.prj, id)?;
            run(session, "field_remove", json!({ "what": "segment", "id": segment })).map(|_| Done::Nothing)
        }
        Step::AddAccessory(cable) => run(session, "field_add_accessory", json!({ "cable": cable, "kind": AccessoryKind::default().key(), "count": 1 })).map(added),
        Step::TakeLengths => run(session, "field_plan", json!({ "apply": true })).map(|answer| Done::Count(answer["applied"].as_u64().unwrap_or(0) as usize)),
        Step::RemovePlace(row, tag) => edit_copy(session, "remove_field_place", |prj| {
            if prj.field.places.get(row).is_none_or(|p| p.tag != tag) {
                return Err(stale());
            }
            prj.field.places.remove(row);
            Ok(())
        })
        .map(|_| Done::Nothing),
        Step::RemoveOutline(row, id) => edit_copy(session, "remove_field_outline", |prj| {
            if prj.field.outlines.get(row).is_none_or(|o| o.id != id) {
                return Err(stale());
            }
            prj.field.outlines.remove(row);
            Ok(())
        })
        .map(|_| Done::Nothing),
        Step::Route(cable, via, avoid) => edit_copy(session, "set_field_route", |prj| {
            if prj.cable(&cable).is_none() {
                return Err(tr_fmt!("Unknown cable: {}", cable));
            }
            let def = prj.field.route_mut(&cable);
            (def.via, def.avoid) = (via, avoid);
            prj.field.routes.retain(|r| !r.is_empty());
            Ok(())
        })
        .map(|_| Done::Nothing),
        Step::AddBond => {
            let mut id = 0;
            edit_copy(session, "add_field_bond", |prj| {
                id = prj.new_id();
                let a = prj.field.rules.main_earth.clone();
                let b = field::bonding::points(prj).into_iter().map(|p| p.name).find(|n| *n != a).unwrap_or_default();
                prj.field.bonds.push(Bond { id, a, b, kind: BondKind::Main, cross_section: "6".into(), ..Default::default() });
                Ok(())
            })?;
            Ok(Done::Added(id))
        }
        Step::RemoveBond(row, id) => edit_copy(session, "remove_field_bond", |prj| {
            if prj.field.bonds.get(row).is_none_or(|b| b.id != id) {
                return Err(stale());
            }
            prj.field.bonds.remove(row);
            Ok(())
        })
        .map(|_| Done::Nothing),
        Step::RemoveAccessory(row, id) => edit_copy(session, "remove_field_accessory", |prj| {
            if prj.field.accessories.get(row).is_none_or(|a| a.id != id) {
                return Err(stale());
            }
            prj.field.accessories.remove(row);
            Ok(())
        })
        .map(|_| Done::Nothing),
    }
}

#[cfg(test)]
mod tests;
