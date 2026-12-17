//! What the field wiring pane writes to the project: the fields typed in as one open edit, every click as one named
//! undo step run through the commands of the field wiring plugin. The pane draws on a copy of the field and collects
//! steps; nothing is written while it draws.

use crate::app::plugins_ui::run_named;
use crate::session::Session;
use openecraft_api::{builtin::field as plugin, Plugins};
use openecraft_core::engine::{FieldValue, Op, TypedOp};
use openecraft_core::field::{self, AccessoryKind, BondKind, Field, SegmentKind};
use openecraft_core::model::Project;
use openecraft_i18n::{tr, tr_fmt};
use serde_json::{json, Value};

/// The commands of the field wiring plugin the pane runs.
const COMMANDS: [&str; 9] = ["field_add_node", "field_add_segment", "field_add_outline", "field_place", "field_remove", "field_add_accessory", "field_plan", "field_route", "field_add_bond"];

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

/// The first of `keys` the plugin resolves back to the entry (`resolves`); none that holds a comma, which ends a key in a
/// list. Refused, naming the text that clashes, when another entry answers to every one of them.
fn exact_key(keys: impl IntoIterator<Item = String>, resolves: impl Fn(&str) -> bool) -> Result<String, String> {
    let keys: Vec<String> = keys.into_iter().filter(|k| !k.contains(',')).collect();
    let clash = keys.first().cloned().unwrap_or_default();
    keys.into_iter().find(|k| resolves(k)).ok_or_else(|| tr_fmt!("The name {} is used twice: rename one of them", clash))
}

/// The text the commands of the plugin name the node by, refused when another node answers to it.
fn node_key(prj: &Project, id: u64) -> Result<String, String> {
    let f = &prj.field;
    f.node(id).ok_or_else(|| tr_fmt!("Unknown node: {}", f.node_name(id)))?;
    exact_key([id.to_string(), format!("N{id}"), f.node_name(id)], |k| plugin::node_id(f, k) == Ok(id))
}

/// [`node_key`] for a segment; a segment that has a name is also named by it.
fn segment_key(prj: &Project, id: u64) -> Result<String, String> {
    let f = &prj.field;
    f.segment(id).ok_or_else(|| tr_fmt!("Unknown segment: {}", f.segment_name(id)))?;
    exact_key([id.to_string(), format!("S{id}"), f.segment_name(id)], |k| plugin::segment_id(f, k) == Ok(id))
}

/// The keys of the nodes or segments `ids`, as the list a command takes.
fn key_list(ids: &[u64], key: impl Fn(u64) -> Result<String, String>) -> Result<String, String> {
    Ok(ids.iter().map(|id| key(*id)).collect::<Result<Vec<_>, _>>()?.join(","))
}

/// The id a command added, from its answer.
fn added(answer: Value) -> Done {
    answer["id"].as_u64().map_or(Done::Nothing, Done::Added)
}

/// The row of `rows` named by `row` and `id`; refused when the list changed since the row was drawn, or when another
/// row has the id (a command names the entry by it).
fn row_of<T>(rows: &[T], row: usize, id: u64, id_of: impl Fn(&T) -> u64) -> Result<(), String> {
    if rows.get(row).is_none_or(|r| id_of(r) != id) || rows.iter().filter(|r| id_of(r) == id).count() > 1 {
        return Err(stale());
    }
    Ok(())
}

/// The first outline name `+M<n>` that no outline and no bonding point has.
fn outline_name(prj: &Project) -> String {
    let taken = field::bonding::names(prj);
    (1..).map(|n| format!("+M{n}")).find(|name| prj.field.outlines.iter().all(|o| o.name != *name) && taken.iter().all(|(t, _)| t != name)).unwrap_or_default()
}

/// Runs the click `step` as one undo step (an edit still open is committed first) by the command of the field wiring
/// plugin that does it. With the plugin switched off it gives [`plugin_off`] and changes nothing (the pane disables
/// the controls). A step that fails changes nothing.
pub fn field_step(session: &mut Session, plugins: &Plugins, step: Step) -> Result<Done, String> {
    if !commands_on(plugins) {
        return Err(plugin_off().to_string());
    }
    let run = |session: &mut Session, name: &str, args: Value| run_named(session, plugins, name, args);
    let remove = |session: &mut Session, what: &str, id: String| run(session, "field_remove", json!({ "what": what, "id": id })).map(|_| Done::Nothing);
    match step {
        Step::AddNode(x, y) => run(session, "field_add_node", json!({ "x": x, "y": y })).map(added),
        Step::AddSegment(a, b, kind) => {
            let (a, b) = (node_key(&session.prj, a)?, node_key(&session.prj, b)?);
            run(session, "field_add_segment", json!({ "a": a, "b": b, "kind": kind.key() })).map(added)
        }
        Step::AddOutline(points) => {
            let name = outline_name(&session.prj);
            run(session, "field_add_outline", json!({ "name": name, "points": points, "conductive": true })).map(added)
        }
        Step::Place(node, tag) => {
            let node = node_key(&session.prj, node)?;
            run(session, "field_place", json!({ "tag": tag, "node": node })).map(|_| Done::Nothing)
        }
        Step::RemoveNode(id) => {
            let node = node_key(&session.prj, id)?;
            remove(session, "node", node)
        }
        Step::RemoveSegment(row, id) => {
            row_of(&session.prj.field.segments, row, id, |s| s.id)?;
            let segment = segment_key(&session.prj, id)?;
            remove(session, "segment", segment)
        }
        Step::RemovePlace(row, tag) => {
            let places = &session.prj.field.places;
            if places.get(row).is_none_or(|p| p.tag != tag) {
                return Err(stale());
            }
            // The plugin removes every place of the tag without the blanks around it.
            let key = tag.trim().to_string();
            if places.iter().filter(|p| p.tag.trim() == key).count() > 1 {
                return Err(tr_fmt!("The name {} is used twice: rename one of them", key));
            }
            remove(session, "place", key)
        }
        Step::RemoveOutline(row, id) => {
            row_of(&session.prj.field.outlines, row, id, |o| o.id)?;
            remove(session, "outline", id.to_string())
        }
        Step::RemoveBond(row, id) => {
            row_of(&session.prj.field.bonds, row, id, |b| b.id)?;
            remove(session, "bond", id.to_string())
        }
        Step::RemoveAccessory(row, id) => {
            row_of(&session.prj.field.accessories, row, id, |a| a.id)?;
            remove(session, "accessory", id.to_string())
        }
        Step::Route(cable, via, avoid) => {
            let prj = &session.prj;
            let args = json!({ "cable": cable, "via": key_list(&via, |id| node_key(prj, id))?, "avoid": key_list(&avoid, |id| segment_key(prj, id))? });
            run(session, "field_route", args).map(|_| Done::Nothing)
        }
        Step::AddBond => {
            let prj = &session.prj;
            let a = prj.field.rules.main_earth.clone();
            let b = field::bonding::points(prj).into_iter().map(|p| p.name).find(|n| *n != a).unwrap_or_default();
            run(session, "field_add_bond", json!({ "a": a, "b": b, "kind": BondKind::Main.key(), "cross_section": "6" })).map(added)
        }
        Step::AddAccessory(cable) => run(session, "field_add_accessory", json!({ "cable": cable, "kind": AccessoryKind::default().key(), "count": 1 })).map(added),
        Step::TakeLengths => run(session, "field_plan", json!({ "apply": true })).map(|answer| Done::Count(answer["applied"].as_u64().unwrap_or(0) as usize)),
    }
}
