//! The conflicts of a replay of the operation journal as rows (plan 3.26, the dialog per
//! property): what each addresses, the property, the files' value and the journal's, and
//! whether the journal's can be taken. The editor's dialog and the tools of the command
//! line and the MCP server show them; [`crate::session::Session::take_replayed`] takes the
//! picked ones. Translated when they are made.

use openecraft_core::engine::object::{find, Object, ObjectKind, Place, TypedOp};
use openecraft_core::engine::replay::{self, path_text, Conflict, LeftOut, Report, Retaken};
use openecraft_core::engine::Op;
use openecraft_core::model::Project;
use openecraft_core::store::redo::released_text;
use openecraft_core::structure::page_full_name;
use openecraft_i18n::{tr, tr_fmt};
use serde_json::Value as Json;
use std::collections::{BTreeSet, HashSet};

/// A conflict of a replay as a row.
#[derive(Clone, Debug, PartialEq)]
pub struct ConflictRow {
    /// The index of the conflict (what [`crate::session::Session::take_replayed`] takes).
    pub index: usize,
    /// The sequence number of the journal line.
    pub seq: u64,
    /// The object, device, field or row the conflict addresses, with its page.
    pub subject: String,
    /// The property or properties that differ, as the engine names them.
    pub property: String,
    /// The files' value (the project keeps it); none: there is none (the object is gone).
    pub files: Option<String>,
    /// The journal's value; none: the journal deleted it.
    pub journal: Option<String>,
    /// Whether the journal's value can be taken (there is an op that puts it over the files).
    pub takes: bool,
    /// Why not, for a change of a released page: it can be taken once the next revision is started.
    pub held: Option<String>,
}

/// The rows of `conflicts` of the replay over `p`, in their order. A row takes the journal's
/// value when it fits `p` as it is now ([`Conflict::fits`]: an edit since may have changed the property).
pub fn rows(p: &Project, conflicts: &[Conflict]) -> Vec<ConflictRow> {
    let mut scratch = None;
    conflicts
        .iter()
        .enumerate()
        .map(|(index, c)| {
            let mut held = None;
            let released = p.pages.iter().any(|pg| pg.locked);
            if c.step.is_some() || released {
                let mut next = scratch.get_or_insert_with(|| p.clone()).clone();
                let fits = put(c, &mut next);
                held = fits.then(|| released_by(p, &next)).flatten();
                if let Some(step) = &c.step {
                    let takes = fits && held.is_none();
                    let property = match step.author.trim() {
                        "" => tr_fmt!("Step {}", step.command),
                        author => tr_fmt!("Step {} by {}", step.command, author),
                    };
                    // Why it was left out, unless the project changed since so that it no longer fits.
                    let reason = if fits { step.reason.clone() } else { tr("The journal's value cannot be put there: the object is gone or no longer fits").to_string() };
                    let journal = match step.ops.len() {
                        1 => c.values(p).1.map(text),
                        n => Some(tr_fmt!("{} changes", n)),
                    };
                    return ConflictRow { index, seq: c.seq, subject: step_subject(p, step), property, files: Some(reason), journal, takes, held };
                }
            }
            let (files, journal) = c.values(p);
            let (files, journal) = match is_place(c) {
                true => (files.map(|v| place_text(p, v)), journal.map(|v| place_text(p, v))),
                false => (files.map(text), journal.map(text)),
            };
            let takes = held.is_none() && c.ours.is_some() && c.fits(scratch.get_or_insert_with(|| p.clone()));
            ConflictRow { index, seq: c.seq, subject: subject(p, &c.target), property: property_title(c), files, journal, takes, held }
        })
        .collect()
}

/// Puts the journal's value of `c`, or its whole step, over `p`; false when it does not fit, `p` is then not to be used.
fn put(c: &Conflict, p: &mut Project) -> bool {
    let Some(step) = &c.step else { return c.take(p) != Retaken::Not };
    let mut report = Report::default();
    replay::replay(p, &step.line(), &mut report);
    report.conflicts.is_empty()
}

/// Why the change from `p` to `next` cannot be made: it is one of released pages.
fn released_by(p: &Project, next: &Project) -> Option<String> {
    let names = openecraft_core::model::released::changed(p, next, |_| true);
    (!names.is_empty()).then(|| released_text(&names))
}

/// Why the step `ops` of another program is refused over `p`: it changes a released page, whose release that program has
/// not read yet. A step that releases or unlocks pages knows them.
pub fn released_by_ops(p: &Project, ops: &[Op]) -> Option<String> {
    if !p.pages.iter().any(|pg| pg.locked) {
        return None;
    }
    let mut next = p.clone();
    next.apply_step(ops).ok()?;
    let locks = |p: &Project| p.pages.iter().map(|pg| (pg.id, pg.locked)).collect::<std::collections::BTreeMap<_, _>>();
    let same = locks(p).iter().all(|(id, was)| locks(&next).get(id).is_none_or(|is| is == was));
    released_by(p, &next).filter(|_| same)
}

/// What a decision for `picked` leaves waiting of `conflicts`: with something taken, the changes a release still holds
/// back; with nothing taken, none.
pub fn left_after(p: &Project, conflicts: &[Conflict], picked: &[usize]) -> Vec<Conflict> {
    if picked.is_empty() {
        return Vec::new();
    }
    rows(p, conflicts).into_iter().filter(|r| r.held.is_some() && !picked.contains(&r.index)).map(|r| conflicts[r.index].clone()).collect()
}

/// The conflicts `kept` in the folder and those `found` in its journal on opening, as they stand over `now`: a step found
/// again is the one kept.
pub fn with_kept(kept: Vec<Conflict>, found: Vec<Conflict>, now: &Project) -> Vec<Conflict> {
    let mut report = Report { conflicts: once(kept.into_iter().chain(found)), ..Report::default() };
    report.settle(now);
    // A step the project holds already was taken before a crash.
    report.conflicts.retain(|c| {
        let mut next = now.clone();
        c.step.is_none() || !put(c, &mut next) || next != *now
    });
    report.conflicts
}

/// `all` with a step found again only once, as it was found last.
fn once(all: impl Iterator<Item = Conflict>) -> Vec<Conflict> {
    let mut out: Vec<Conflict> = Vec::new();
    for c in all {
        match out.iter().position(|o| o.step.is_some() && o.is(&c)) {
            Some(i) => out[i] = c,
            None => out.push(c),
        }
    }
    out
}

/// The ops that take the journal's values of the conflicts `picked` (indices of `conflicts`,
/// each once, in their order) over `p`, one after the other: a later conflict of an object
/// taken before is built over what the earlier ones put. An error for an index that is not
/// there or a conflict whose value no longer fits `p`.
pub fn take_ops(p: &Project, conflicts: &[Conflict], picked: &[usize]) -> Result<Vec<TypedOp>, String> {
    let picked: BTreeSet<usize> = picked.iter().copied().collect();
    let mut next = p.clone();
    let mut touched = HashSet::new();
    let mut ops = Vec::new();
    for i in picked {
        let c = conflicts.get(i).ok_or_else(|| tr_fmt!("There is no conflict {}", i))?;
        if c.step.is_some() {
            let mut taken = next.clone();
            if !put(c, &mut taken) {
                return Err(tr_fmt!("The journal's value of conflict {} cannot be put there: the object is gone or no longer fits", i));
            }
            ops.extend(openecraft_core::engine::diff(&next, &taken));
            next = taken;
            continue;
        }
        // Each fits the project with the ones before taken; one of an object taken before is built over that.
        let fits = c.ours.is_some() && (touched.contains(&c.target) || c.fits(&mut next));
        let taken = if fits { c.take(&mut next) } else { Retaken::Not };
        match taken {
            Retaken::Put(op) => ops.push(op),
            Retaken::Already => {}
            Retaken::Not => return Err(tr_fmt!("The journal's value of conflict {} cannot be put there: the object is gone or no longer fits", i)),
        }
        touched.insert(c.target.clone());
    }
    match released_by(p, &next) {
        Some(why) => Err(openecraft_core::error_kind::coded(openecraft_core::error_kind::ErrorKind::Locked, why)),
        None => Ok(ops),
    }
}

/// The conflicts `waiting` for the user over the project `before`, and those `found` when files
/// another program changed were read again, as they stand over `now`, the project then: a value
/// the files changed once more can still be taken. One whose property was edited here since stays
/// as it is (it no longer fits); of two of one property the one found stays.
pub fn join(waiting: Vec<Conflict>, found: Vec<Conflict>, before: &Project, now: &Project) -> Vec<Conflict> {
    if waiting.is_empty() {
        return found;
    }
    let mut scratch = before.clone();
    let (open, edited): (Vec<Conflict>, Vec<Conflict>) = waiting.into_iter().partition(|c| c.ours.is_none() || c.fits(&mut scratch));
    let mut report = Report { conflicts: once(open.into_iter().chain(found)), ..Report::default() };
    report.settle(now);
    let settled = report.conflicts;
    let mut all: Vec<Conflict> = edited.into_iter().filter(|c| !settled.iter().any(|s| s.target == c.target && s.property == c.property)).collect();
    all.extend(settled);
    all
}

/// A value as text: a string as it is, anything else as JSON.
fn text(v: Json) -> String {
    match v {
        Json::String(s) => s,
        v => v.to_string(),
    }
}

/// Whether the values of `c` are places (a move or reorder).
fn is_place(c: &Conflict) -> bool {
    c.property == "place" && matches!(c.line, TypedOp::Move { .. } | TypedOp::Reorder { .. })
}

/// A place as text: the page and the position in it.
fn place_text(p: &Project, v: Json) -> String {
    let Ok(at) = serde_json::from_value::<Place>(v.clone()) else { return text(v) };
    match p.pages.iter().find(|pg| pg.id == at.parent) {
        Some(pg) => tr_fmt!("Page {}, position {}", page_full_name(pg), at.index + 1),
        None => tr_fmt!("Position {}", at.index + 1),
    }
}

/// The property of a conflict as the dialog names it: the names of the engine where they are
/// the property, a word where it is a place, a device row or the object itself.
fn property_title(c: &Conflict) -> String {
    match c.property.as_str() {
        "place" => tr("Place").to_string(),
        "tag" => tr("Device tag").to_string(),
        "identifier" => tr("Identifier").to_string(),
        "object" => tr("Object").to_string(),
        "active" => tr("Active").to_string(),
        "id" => tr("Device ID").to_string(),
        "" => match c.line {
            TypedOp::Delete { .. } => tr("Deleted").to_string(),
            TypedOp::Create { .. } => tr("Created").to_string(),
            _ => tr("All properties").to_string(),
        },
        other => path_text(other),
    }
}

/// How many objects of a step a row names.
const NAMED: usize = 3;

/// What a step left out changes.
fn step_subject(p: &Project, step: &LeftOut) -> String {
    let mut names: Vec<String> = Vec::new();
    for op in &step.ops {
        let name = subject(p, &replay::target_of(op));
        if !names.contains(&name) {
            names.push(name);
        }
    }
    let more = if names.len() > NAMED { ", \u{2026}" } else { "" };
    names.truncate(NAMED);
    names.join(", ") + more
}

fn subject(p: &Project, target: &str) -> String {
    if let Ok(id) = target.parse::<u64>() {
        return match find(p, id) {
            Some((_, Object::Page(pg))) => tr_fmt!("Page {}", page_full_name(&pg)),
            Some((at, o)) => {
                let page = p.pages.iter().find(|pg| pg.id == at.parent).map(page_full_name).unwrap_or_default();
                match &o {
                    Object::Symbol(s) if !s.tag.is_empty() => tr_fmt!("{} {} on page {}", kind_title(o.kind()), s.tag, page),
                    _ => tr_fmt!("{} on page {}", kind_title(o.kind()), page),
                }
            }
            None => tr_fmt!("Object {}", id),
        };
    }
    let (kind, rest) = target.split_once(':').unwrap_or(("", target));
    match kind {
        "device" => tr_fmt!("Device {}", rest),
        "field" => tr_fmt!("Project data {}", rest),
        "part" => tr_fmt!("Part row {}", rest.parse::<usize>().map_or(rest.to_string(), |i| (i + 1).to_string())),
        "segment" => {
            let id = rest.parse::<u64>().ok();
            let name = p.structures.segments.iter().find(|s| Some(s.id) == id).map_or(rest, |s| s.identifier.as_str());
            tr_fmt!("Structure identifier {}", name)
        }
        "foreign_key" => tr_fmt!("ID of another system {}", rest),
        "option" => tr_fmt!("Option {}", rest),
        "record" => {
            let record = rest.parse::<u64>().ok().and_then(|id| p.records.get(&id));
            let kind = record.map(|r| p.record_kinds.get(&r.kind).map_or(r.kind.as_str(), |k| k.title.as_str()));
            tr_fmt!("Record of a plugin {}", kind.unwrap_or(rest))
        }
        _ => target.to_string(),
    }
}

/// What kind of object of a page it is, e.g. "Symbol".
pub fn kind_title(kind: ObjectKind) -> &'static str {
    match kind {
        ObjectKind::Page => tr("Page"),
        ObjectKind::Symbol => tr("Symbol"),
        ObjectKind::Wire => tr("Wire"),
        ObjectKind::Text => tr("Text"),
        ObjectKind::Shape => tr("Shape"),
        ObjectKind::Dimension => tr("Dimension"),
        ObjectKind::Image => tr("Image"),
        ObjectKind::RefDrawing => tr("Reference drawing"),
        ObjectKind::ConnDef => tr("Connection definition"),
        ObjectKind::CableDef => tr("Cable definition"),
        ObjectKind::Junction => tr("Junction"),
        ObjectKind::StructureBox => tr("Structure box"),
        ObjectKind::MacroBox => tr("Macro box"),
        ObjectKind::Region => tr("Region"),
    }
}

#[cfg(test)]
mod tests;
