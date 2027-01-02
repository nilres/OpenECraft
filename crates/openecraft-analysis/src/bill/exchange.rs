//! The bill of materials as a table to edit in a spreadsheet and read back (F13.13): a row for each place a quantity is
//! stored (a part reference of a device), found again by its ID, and one for what the program counts for a part beside
//! them, which cannot be edited. Read back as a [`Proposal`], like the lists of `exporters::missing_words`.

use super::{groups, numbers, GroupBy, Line};
use openecraft_core::analysis::Analysis;
use openecraft_core::collab::held;
use openecraft_core::exporters::missing_words::read;
use openecraft_core::interchange::{Action, FieldChange, Kind, Matched, Proposal, Row, OWN};
use openecraft_core::model::{protection, Project};
use openecraft_core::objectid::object_of_guid;
use openecraft_core::parts::PartRef;
use openecraft_core::release_guard;
use openecraft_core::xlsx::Cell;
use openecraft_i18n::{tr, tr_fmt};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

/// The columns of the table. Only `position` and `quantity` are read back; `id` and `part_number` find the place.
pub const COLUMNS: [&str; 9] = ["id", "device", "part_number", "description", "manufacturer", "position", "quantity", "counted", "editable"];

/// What the ID of a counted quantity begins with; the part number follows.
const COUNTED: &str = "part:";

/// So many names of what a counted quantity is for are written out; the others are counted.
const NAMES: usize = 10;

/// The name of the step that imports a file, for the guards of the project.
const STEP: &str = "import_into";

/// What the program counts for the part of a line beside the quantities stored at devices, and what for.
fn counted(l: &Line) -> Option<(String, Vec<&str>)> {
    let stored: f32 = l.uses.iter().filter(|u| u.index > 0).map(|u| u.quantity).sum();
    let rest = Line { quantity: l.quantity - stored, unknown_length: l.unknown_length, ..Default::default() };
    let names: Vec<&str> = l.uses.iter().filter(|u| u.index == 0).map(|u| u.tag.as_str()).chain(l.others.iter().map(String::as_str)).collect();
    (!names.is_empty() || rest.unknown_length || rest.quantity.abs() > 1e-2).then(|| (rest.quantity_text(), names))
}

/// The ID of a part reference in the file: its GUID, which no other project has; of a project without an ID its number.
fn id_text(prj: &Project, id: u64) -> String {
    if prj.info.id.is_empty() { format!("ref:{id}") } else { prj.guid(id) }
}

fn id_of(prj: &Project, text: &str) -> Option<u64> {
    if prj.info.id.is_empty() { text.strip_prefix("ref:")?.parse().ok() } else { object_of_guid(&prj.info.id, text) }
}

/// The table, the header first. `an` is the analysis of `prj`.
pub fn rows(prj: &Project, an: &Analysis) -> Vec<Vec<String>> {
    let mut out = vec![COLUMNS.map(String::from).to_vec()];
    for l in groups(prj, an, GroupBy::None).iter().flat_map(|g| &g.lines) {
        let position = l.position.map(|n| n.to_string()).unwrap_or_default();
        let row = |id: String, device: String, quantity: String, counted: String, editable: &str| {
            vec![id, device, l.part.clone(), l.description.clone(), l.manufacturer.clone(), position.clone(), quantity, counted, editable.to_string()]
        };
        for u in l.uses.iter().filter(|u| u.index > 0) {
            out.push(row(id_text(prj, u.id), u.tag.clone(), u.count.to_string(), super::amount(u.quantity), "yes"));
        }
        if let Some((quantity, names)) = counted(l) {
            let more = names.len().saturating_sub(NAMES);
            let mut device = names.into_iter().take(NAMES).collect::<Vec<_>>().join(", ");
            if more > 0 {
                device.push_str(&format!(" (+{more})"));
            }
            out.push(row(format!("{COUNTED}{}", l.part), device, quantity.clone(), quantity, "no"));
        }
    }
    out
}

fn text(cell: &Cell) -> &str {
    match cell {
        Cell::Text(t) | Cell::Error(t) | Cell::Formula(t) => t.trim(),
    }
}

/// The whole number of a cell, also written `2,0` or `2.00`. Three zeros after the sign may be thousands: not guessed.
fn whole(cell: &Cell) -> Result<i64, String> {
    let t = text(cell);
    if !matches!(cell, Cell::Text(_)) {
        return Err(tr_fmt!("The cell holds a formula without a value: {}", t));
    }
    let (n, rest) = t.split_once([',', '.']).unwrap_or((t, ""));
    n.parse().ok().filter(|_| rest.len() <= 2 && rest.bytes().all(|b| b == b'0')).ok_or_else(|| tr_fmt!("{} is not a whole number", t))
}

/// What the cell changes of the quantity stored at `held`, or why it cannot be taken.
fn quantity_change(cell: &Cell, held: &PartRef) -> Result<Option<FieldChange>, String> {
    if text(cell).is_empty() {
        return Err(tr("The row has no quantity").into());
    }
    let n = whole(cell)?;
    if n < 0 {
        return Err(tr_fmt!("{} must not be negative", n));
    }
    let n = u32::try_from(n).map_err(|_| tr("Part quantity exceeds the supported range").to_string())?;
    if n == held.count {
        return Ok(None);
    }
    if n == 0 && !held.total {
        return Err(tr("Zero quantity requires total counting mode").into());
    }
    Ok(Some(change("quantity", held.count.to_string(), n)))
}

fn change(field: &str, old: String, new: u32) -> FieldChange {
    FieldChange { field: field.into(), old, new: new.to_string(), conflict: false }
}

/// Whether the cell of a counted quantity is as the program counts it `now`, however a spreadsheet writes the number.
fn as_counted(cell: &Cell, now: &str) -> bool {
    let number = |t: &str| t.replace(',', ".").parse::<f64>().ok();
    let t = text(cell);
    t.is_empty() || t == now || number(t).zip(number(now)).is_some_and(|(a, b)| (a - b).abs() < 1e-2)
}

/// A row that is not taken until something says it is.
fn listed(kind: Kind, key: &str, foreign: &str) -> Row {
    Row { kind, key: key.into(), foreign: foreign.into(), action: Action::Ambiguous, object: None, matched: None, changes: Vec::new(), reason: String::new(), records_key: false }
}

/// What a row of the file is about.
enum Place<'a> {
    /// The key of the row in the preview, and the part reference.
    Stored(&'a str, &'a PartRef),
    /// The part, and its quantity as it is counted now.
    Counted(&'a str, &'a str),
}

/// The places of the project a file can name.
struct Places<'a> {
    prj: &'a Project,
    /// Key and part reference by the id of the reference.
    stored: HashMap<u64, (String, &'a PartRef)>,
    counted: HashMap<String, String>,
}

impl<'a> Places<'a> {
    fn new(prj: &'a Project, an: &Analysis) -> Places<'a> {
        let mut stored = HashMap::new();
        for (tag, d) in prj.devices.iter() {
            for (i, r) in d.parts.iter().enumerate().filter(|(_, r)| r.id != 0) {
                let twice = d.parts.iter().filter(|o| o.number == r.number).count() > 1;
                let key = if twice { format!("{tag} #{} {}", i + 1, r.number) } else { format!("{tag} {}", r.number) };
                stored.insert(r.id, (key, r));
            }
        }
        let lines = groups(prj, an, GroupBy::None).into_iter().flat_map(|g| g.lines);
        let counted = lines.filter_map(|l| counted(&l).map(|(n, _)| n).map(|n| (l.part, n))).collect();
        Places { prj, stored, counted }
    }

    /// The place with the ID `id`, if it still holds `part`.
    fn find(&self, id: &str, part: &str) -> Result<Place<'_>, String> {
        let unknown = || tr("No part of a device has this ID: it was removed since the export, or the file is of another project").to_string();
        if let Some(part) = id.strip_prefix(COUNTED) {
            return self.counted.get_key_value(part).map(|(part, now)| Place::Counted(part, now)).ok_or_else(unknown);
        }
        let (key, held) = id_of(self.prj, id).and_then(|id| self.stored.get(&id)).ok_or_else(unknown)?;
        if held.number.trim() != part {
            return Err(tr_fmt!("The row is for the part {}, the project has {} there", part, held.number));
        }
        Ok(Place::Stored(key, held))
    }
}

/// What reading the edited table `bytes` (CSV or Excel) back would change: a row for each row of the file, and one for each
/// part that gets another position number, as the number belongs to the part and not to the device. What cannot be taken is
/// listed with the reason; a row the file lacks and an empty position change nothing. `an` is the analysis of `prj`.
pub fn propose(prj: &Project, an: &Analysis, bytes: &[u8]) -> Result<Proposal, String> {
    let mut table = read(bytes)?.into_iter().filter(|r| r.iter().any(|c| !text(c).is_empty()));
    let header: Vec<String> = table.next().ok_or_else(|| tr("The file is empty").to_string())?.iter().map(|c| text(c).to_lowercase()).collect();
    let column = |name: &str| header.iter().position(|h| h == name);
    let needed = |name: &str| column(name).ok_or_else(|| tr_fmt!("The file has no column {}", name));
    let (id, part, quantity) = (needed("id")?, needed("part_number")?, needed("quantity")?);
    let (device, position) = (column("device"), column("position"));
    let ignored = header.iter().filter(|h| !h.is_empty() && !COLUMNS.contains(&h.as_str())).cloned().collect();
    let mut out = Proposal { system: OWN.into(), ignored, ..Default::default() };
    let places = Places::new(prj, an);
    let empty = Cell::Text(String::new());
    let mut seen = HashSet::new();
    let mut given: BTreeMap<&str, BTreeSet<u32>> = BTreeMap::new();
    for r in table {
        let cell = |i: usize| r.get(i).unwrap_or(&empty);
        let (foreign, named) = (text(cell(id)), text(cell(part)));
        let tag = device.map_or("", |i| text(cell(i)));
        let mut row = listed(Kind::Device, format!("{tag} {named}").trim(), foreign);
        let found = if foreign.is_empty() {
            Err(tr("The row has no ID").to_string())
        } else if !seen.insert(foreign.to_string()) {
            Err(tr("The file has this ID more than once; the first row counts").to_string())
        } else {
            places.find(foreign, named)
        };
        let (part, judged) = match found {
            Err(why) => {
                row.reason = why;
                out.rows.push(row);
                continue;
            }
            Ok(Place::Stored(key, held)) => {
                row.key = key.into();
                row.object = Some(held.id);
                (held.number.as_str(), quantity_change(cell(quantity), held))
            }
            Ok(Place::Counted(part, now)) => {
                let same = as_counted(cell(quantity), now);
                (part, if same { Ok(None) } else { Err(tr("This quantity is counted by the program: change what it counts").to_string()) })
            }
        };
        row.matched = Some(Matched::Key);
        match judged {
            Ok(change) => {
                row.action = if change.is_some() { Action::Change } else { Action::Unchanged };
                row.changes.extend(change);
            }
            Err(why) => row.reason = why,
        }
        out.rows.push(row);
        let Some(c) = position.map(cell).filter(|c| !text(c).is_empty()) else { continue };
        match whole(c).map(|n| u32::try_from(n).ok().filter(|n| (1..=numbers::MAX_NUMBER).contains(n))) {
            Ok(Some(n)) if prj.bill_numbers.numbers.get(part) == Some(&n) => {}
            Ok(Some(n)) => _ = given.entry(part).or_default().insert(n),
            Ok(None) => out.rows.push(Row { reason: tr_fmt!("{} takes a whole number from {} to {}", tr("Position number"), 1, numbers::MAX_NUMBER), ..listed(Kind::Part, part, "") }),
            Err(reason) => out.rows.push(Row { reason, ..listed(Kind::Part, part, "") }),
        }
    }
    for (part, numbers) in given {
        let mut row = listed(Kind::Part, part, "");
        if let (Some(n), 1) = (numbers.first(), numbers.len()) {
            let old = prj.bill_numbers.numbers.get(part).map(|n| n.to_string()).unwrap_or_default();
            (row.action, row.matched) = (Action::Change, Some(Matched::Key));
            row.changes.push(change("position", old, *n));
        } else {
            let all = numbers.iter().map(|n| n.to_string()).collect::<Vec<_>>().join(", ");
            row.reason = tr_fmt!("The rows of the part have different position numbers: {}", all);
        }
        out.rows.push(row);
    }
    leave_refused(prj, &mut out.rows);
    Ok(out)
}

/// Takes the changes out of `rows` that the project would refuse, which would refuse the whole step: of a protected device,
/// of one a working section keeps and of a text shown on a released page.
// shortcut: each change is tried on a copy of the project once one of them is refused; group them by device when that is felt.
fn leave_refused(prj: &Project, rows: &mut [Row]) {
    let refused = |rows: &[Row]| {
        let mut after = prj.clone();
        rows.iter().for_each(|r| write(&mut after, r));
        protection::refused(prj, &after, STEP).or_else(|| held::refused(prj, &after, STEP)).or_else(|| release_guard::refused(prj, &after, STEP, &[]))
    };
    if rows.iter().all(|r| r.changes.is_empty()) || refused(rows).is_none() {
        return;
    }
    for row in rows.iter_mut().filter(|r| !r.changes.is_empty()) {
        if let Some(why) = refused(std::slice::from_ref(row)) {
            (row.action, row.reason) = (Action::Ambiguous, why);
            row.changes.clear();
        }
    }
}

/// Makes the changes of the chosen rows of a [`propose`]d import.
pub fn apply(prj: &mut Project, proposal: &Proposal) {
    proposal.rows.iter().for_each(|r| write(prj, r));
}

fn write(prj: &mut Project, row: &Row) {
    for n in row.changes.iter().filter(|c| !c.conflict).filter_map(|c| c.new.parse::<u32>().ok()) {
        let Some(id) = row.object else {
            prj.bill_numbers.numbers.insert(row.key.clone(), n);
            continue;
        };
        let Some(tag) = prj.devices.iter().find(|(_, d)| d.parts.iter().any(|r| r.id == id)).map(|(tag, _)| tag.to_string()) else { continue };
        if let Some(held) = prj.devices.get_mut(&tag).and_then(|d| d.parts.iter_mut().find(|r| r.id == id)) {
            held.count = n;
        }
    }
}

#[cfg(test)]
mod tests;
