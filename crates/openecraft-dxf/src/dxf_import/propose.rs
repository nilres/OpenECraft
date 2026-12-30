//! What the import of a drawing would change, row by row, before anything is imported: the
//! import runs on a copy of the project and the copy is compared with it.

use super::*;
use crate::interchange::{Action, FieldChange, Kind, Matched, Proposal, Row};
use openecraft_i18n::tr_fmt;
use std::collections::BTreeMap;

/// The system the rows of a drawing belong to.
const SYSTEM: &str = "dxf";

/// What [`import_page`] would change: the page it adds, the symbols it makes of blocks and the
/// devices of their tags, new or found in the project. The import is applied as a whole.
pub fn propose(prj: &Project, text: &str, description: &str, after: usize, opts: DxfOptions) -> Result<Proposal, String> {
    let mut then = prj.clone();
    let r = import_page(&mut then, text, description, after, opts)?;
    let page = &then.pages[r.page];
    let mut rows = vec![Row { changes: change("description", "", description).into_iter().collect(), ..row(Kind::Document, &crate::structure::page_full_name(page), Action::Add) }];

    let used: BTreeSet<&str> = page.symbols.iter().map(|s| s.sym.as_str()).collect();
    for s in then.symbols.iter().filter(|s| used.contains(s.key.as_str())) {
        let action = if prj.symbols.iter().any(|old| old.key == s.key) { Action::Unchanged } else { Action::Add };
        let mut symbol = row(Kind::Symbol, &s.name, action);
        if action == Action::Add && prj.symbols.iter().any(|old| old.name == s.name) {
            symbol.reason = tr("The project has another symbol of this name: this one is added beside it").into();
        }
        rows.push(symbol);
    }

    let mut tags: BTreeMap<&str, usize> = BTreeMap::new();
    for s in page.symbols.iter().filter(|s| !s.tag.is_empty()) {
        *tags.entry(&s.tag).or_default() += 1;
    }
    let known = prj.device_tags();
    let found = tags.keys().filter(|t| known.contains(*t)).count();
    for (tag, blocks) in tags {
        let changes = device_changes(prj, &then, tag);
        let action = match (known.contains(tag), changes.is_empty()) {
            (false, _) => Action::Add,
            (true, false) => Action::Change,
            (true, true) => Action::Unchanged,
        };
        let reason = if blocks > 1 { tr_fmt!("{} blocks of the drawing have this device tag", blocks) } else { String::new() };
        rows.push(Row { object: prj.device_id(tag), matched: known.contains(tag).then_some(Matched::Key), changes, reason, ..row(Kind::Device, tag, action) });
    }

    let mut notes = vec![tr_fmt!("{} drawing elements, {} texts and {} symbols on the page", r.shapes, r.texts, r.symbols)];
    if r.pins > 0 {
        notes.push(tr_fmt!("{} connection points found: the drawing has none, they are the short lines out of the outline of a block with the text beside them", r.pins));
    }
    if found > 0 {
        notes.push(tr_fmt!("Device tags the project has already: {}. The symbols join these devices, which keep the data they have", found));
    }
    let layers: Vec<&str> = then.layers.iter().map(|l| l.name.as_str()).filter(|n| !prj.layers.iter().any(|l| l.name == *n)).collect();
    if !layers.is_empty() {
        notes.push(tr_fmt!("New layers: {}", layers.join(", ")));
    }
    Ok(Proposal { system: SYSTEM.into(), rows, left_out: r.skipped, notes, whole: true, ..Default::default() })
}

/// Whether the drawing has references of blocks whose attributes name a device tag: the import
/// can make symbols and devices of them.
pub fn tagged_blocks(text: &str) -> bool {
    parse(text).is_ok_and(|d| symbols::split(&d, &AttMap::default()).1.iter().any(|i| i.attrs.iter().any(|(t, v)| *t == AttTarget::Tag && !v.trim().is_empty())))
}

fn row(kind: Kind, key: &str, action: Action) -> Row {
    Row { kind, key: key.into(), foreign: String::new(), action, object: None, matched: None, changes: Vec::new(), reason: String::new(), records_key: false }
}

/// The change of a field; none when both values are the same.
fn change(field: &str, old: &str, new: &str) -> Option<FieldChange> {
    (old != new).then(|| FieldChange { field: field.into(), old: old.into(), new: new.into(), conflict: false })
}

/// The properties and parts the import gives the device `tag`: a value the project has already
/// hides the one of the drawing.
fn device_changes(prj: &Project, then: &Project, tag: &str) -> Vec<FieldChange> {
    let Some(new) = then.devices.get(tag) else { return Vec::new() };
    let values = new.values.iter().filter(|(k, _)| prj.device_own(tag, k) != then.device_own(tag, k));
    let mut out: Vec<FieldChange> = values.filter_map(|(k, v)| change(k, "", v)).collect();
    let parts = |d: Option<&DeviceData>| d.map(|d| d.parts.iter().map(|r| r.number.as_str()).collect::<Vec<_>>().join(", ")).unwrap_or_default();
    out.extend(change("part", &parts(prj.devices.get(tag)), &parts(Some(new))));
    out
}
