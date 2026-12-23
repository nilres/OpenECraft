//! What a git merge of two branches does before it is made (roadmap 3.31, decision D-R1): the
//! files of the common base and of both sides are merged as [`super::merge_files`] does, and all
//! that both sides touched is listed. The conflicts are those of the merge itself, not of rules
//! of their own, so the list holds every one the merge driver reports.
//!
//! Whether a tag of a [`Kind::Tag`] was given automatically or typed is not told: the marks are
//! operations of the history (`TypedOp::Allocate`), not in the files compared here. An object is
//! compared within one file: a symbol moved on one side whose property values changed on the
//! other is not listed.

use super::super::canonical::Node;
use super::{check_versions, client_clash, format_of, merge_files_recorded, Change, Side};
use crate::model::names::{Kind as Named, ObjectName, Texts};
use crate::model::structure::Structures;
use crate::model::FileFormat;
use crate::storage::{index_fields, Files, INDEX_EXT};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

const STRUCTURES: &str = "data/structures.json";

/// Something both sides of a merge touched.
#[derive(Clone, Debug, PartialEq)]
pub struct Finding {
    pub file: String,
    /// The place in the file as the merge driver names it (`symbols[2].pos`, `modify/delete`).
    pub place: String,
    pub kind: Kind,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Kind {
    /// Both sides edited one property or object, or one edited what the other deleted.
    Change(Change),
    /// Only the merge gives different objects one tag: those of ours and those theirs brings. The
    /// same id on both sides: two devices that both sides made with it.
    Tag { kind: Named, tag: String, ours: Vec<u64>, theirs: Vec<u64> },
    /// Two working copies took one client number, by the ids of their computers ([`client_clash`]).
    Client { number: u16, ours: String, theirs: String },
    /// The sides are in different file formats: the merged project takes the newer one.
    Format { ours: FileFormat, theirs: FileFormat },
}

/// What both sides did since `base`, in the order of the files; then the versions and the tags.
/// The files are those of a split project or of a project folder, by their path in it.
pub fn analyse(base: &Files, ours: &Files, theirs: &Files) -> Vec<Finding> {
    let (merged, found) = merge_files_recorded(base, ours, theirs);
    let mut findings: Vec<Finding> = found.into_iter().map(|(file, found)| Finding { file, place: found.place, kind: Kind::Change(found.change) }).collect();
    clients(base, ours, theirs, &mut findings);
    if let Some(index) = merged.keys().find(|name| is_index(name)) {
        versions(index, ours, theirs, &mut findings);
        tags(index, base, ours, theirs, &merged, &mut findings);
    }
    findings
}

fn is_index(name: &str) -> bool {
    name == "project.json" || name.strip_suffix(INDEX_EXT).is_some_and(|stem| stem.ends_with('.') && !stem.contains('/'))
}

/// The client files the driver refuses: those both sides changed. Their conflicts are the clash.
fn clients(base: &Files, ours: &Files, theirs: &Files, findings: &mut Vec<Finding>) {
    for (file, o) in ours {
        let Some(t) = theirs.get(file).filter(|t| base.get(file).is_none_or(|b| b != o && b != *t)) else { continue };
        let Some((number, ours, theirs)) = client_clash(file, o, t) else { continue };
        let kind = Kind::Client { number, ours, theirs };
        let mut listed = false;
        for finding in findings.iter_mut().filter(|f| f.file == *file) {
            finding.kind = kind.clone();
            listed = true;
        }
        if !listed {
            findings.push(Finding { file: file.clone(), place: "/".into(), kind });
        }
    }
}

/// The versions of the index `file` on both sides: git runs the driver only on an index both
/// sides changed, so a side upgraded alone would merge without a word.
fn versions(file: &str, ours: &Files, theirs: &Files, findings: &mut Vec<Finding>) {
    let sides = [ours, theirs].map(|side| side.get(file).and_then(|bytes| serde_json::from_slice::<Node>(bytes).ok()));
    if !findings.iter().any(|f| f.file == file && matches!(f.kind, Kind::Change(Change::Refused(_)))) {
        if let Some(message) = sides.iter().flatten().find_map(|side| check_versions(side).err()) {
            findings.push(Finding { file: file.into(), place: "/".into(), kind: Kind::Change(Change::Refused(message)) });
        }
    }
    if let [Some(ours), Some(theirs)] = sides.map(|side| side.as_ref().and_then(format_of)) {
        if ours != theirs {
            findings.push(Finding { file: file.into(), place: "project.format".into(), kind: Kind::Format { ours, theirs } });
        }
    }
}

type Tags = BTreeMap<(Named, u64), String>;

/// The tags of devices, cables and harnesses by id, as the index names them. None of a project
/// written before the index held them.
fn tags_of(index: &str, files: &Files) -> Tags {
    let names = files.get(index).and_then(|bytes| index_fields(bytes).ok()).and_then(|fields| serde_json::from_str::<Vec<ObjectName>>(fields.get("names")?.get()).ok()).unwrap_or_default();
    let structures: Structures = files.get(STRUCTURES).and_then(|bytes| serde_json::from_slice(bytes).ok()).unwrap_or_default();
    let texts = Texts::of(&structures);
    names.into_iter().map(|name| ((name.kind, name.id), name.tag(&texts))).collect()
}

fn tags(index: &str, base: &Files, ours: &Files, theirs: &Files, merged: &Files, findings: &mut Vec<Finding>) {
    let [base, o, t, merged] = [base, ours, theirs, merged].map(|side| tags_of(index, side));
    let mut by_tag: BTreeMap<(Named, &str), Vec<u64>> = BTreeMap::new();
    for ((kind, id), tag) in &merged {
        by_tag.entry((*kind, tag)).or_default().push(*id);
    }
    let has = |side: &Tags, kind: Named, id: u64, tag: &str| side.get(&(kind, id)).is_some_and(|other| other == tag);
    // Given on both sides under one id, or to several objects that no side alone has under it.
    by_tag.retain(|(kind, tag), ids| match ids[..] {
        [id] => !base.contains_key(&(*kind, id)) && has(&o, *kind, id, tag) && has(&t, *kind, id, tag),
        _ => ![&o, &t].iter().any(|side| ids.iter().all(|id| has(side, *kind, *id, tag))),
    });
    if by_tag.is_empty() {
        return;
    }
    let wanted: BTreeSet<&str> = by_tag.keys().map(|(_, tag)| *tag).collect();
    let (on_ours, on_theirs) = (placed(ours, &wanted), placed(theirs, &wanted));
    for ((kind, tag), ids) in by_tag {
        let symbols = [&on_ours, &on_theirs].map(|side| side.get(tag).map(Vec::as_slice).unwrap_or_default());
        // A symbol that is the same on both sides: one device, taken over before or given an id by both.
        if symbols[0].iter().any(|symbol| symbols[1].contains(symbol)) {
            continue;
        }
        let (from_theirs, from_ours): (Vec<u64>, Vec<u64>) = match ids[..] {
            // Not placed on both sides: nothing tells two devices from one.
            [_] if symbols.iter().any(|side| side.is_empty()) => continue,
            [id] => (vec![id], vec![id]),
            _ => ids.into_iter().partition(|id| has(&t, kind, *id, tag) && !has(&o, kind, *id, tag)),
        };
        let place = format!("project.names[{}]", from_theirs.first().or(from_ours.first()).copied().unwrap_or_default());
        findings.push(Finding { file: index.into(), place, kind: Kind::Tag { kind, tag: tag.into(), ours: from_ours, theirs: from_theirs } });
    }
}

/// The symbols with one of the tags `wanted`, by tag: their page file and what it holds of them.
fn placed(files: &Files, wanted: &BTreeSet<&str>) -> BTreeMap<String, Vec<(String, Value)>> {
    let mut out: BTreeMap<String, Vec<(String, Value)>> = BTreeMap::new();
    for (name, bytes) in files.iter().filter(|(name, _)| name.starts_with("pages/")) {
        let page: Value = serde_json::from_slice(bytes).unwrap_or_default();
        for symbol in page["symbols"].as_array().into_iter().flatten() {
            if let Some(tag) = symbol["tag"].as_str().filter(|tag| wanted.contains(tag)) {
                out.entry(tag.into()).or_default().push((name.clone(), symbol.clone()));
            }
        }
    }
    out
}

#[cfg(test)]
mod tests;
