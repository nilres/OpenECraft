//! The project written as the text of an EPLAN project export (`.epj`), which describes the same objects with the same
//! numbers. So the reader of these exports reads the project, and nothing of it is built twice.
//!
//! Compared object by object with the export of the same project:
//! - A record of type 17 is an element `O17`; the field 60185 its attribute `A185`, a reference an `R`; an object of type 53
//!   inside the field 60005 is `S53x5`, a set of properties in the field 60011 is `P11`. Several values stand in one
//!   attribute with semicolons between them.
//! - The database leaves out a field with its usual value. The export writes it, and the reader needs some of them ([`usual`]).
//! - The field 60401 names the object a placement stands in: its page, its group, or the variant of a library symbol.
//! - The symbol libraries are numbered by a setting of the project. The export of a project can lack their symbols; the
//!   database has them, and those the pages use are written.

use crate::fields::{Field, Property, Value};
use crate::files::{large, MAX_UNPACKED};
use crate::schema::FIRST_FIELD;
use crate::{Database, Files, ObjectId, Record};
use openecraft_i18n::tr;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write;

const PAGE: u16 = 4;
const PROJECT: u16 = 14;
const SYMBOL: u16 = 20;
const SHEET: u16 = 21;
const VARIANT: u16 = 45;
const LAYER: u16 = 76;
const PART: u16 = 117;
/// The number of a variant within its symbol, and the most a symbol may have.
const VARIANT_NUMBER: u16 = 822;
const MAX_VARIANTS: i64 = 64;
/// How deep placements may stand inside each other.
const MAX_DEPTH: usize = 64;
/// Tables that hold no object of their own for the reader: texts and links of others, or what is written apart.
const APART: [&str; 8] = ["Page", "Layer", "Form", "Instance", "TxtLookUp", "Relation", "User", "ArticleRef"];

/// The tables whose records come first in a page, in this order.
const FIRST: [&str; 3] = ["Instance", "Function", "IPoint"];

/// Records with the ones that stand in them, by the field 60401.
#[derive(Default)]
struct Tree {
    records: BTreeMap<ObjectId, Record>,
    inside: BTreeMap<ObjectId, Vec<ObjectId>>,
}

impl Tree {
    fn add(&mut self, records: Vec<Record>) {
        for r in records {
            // A number stands for one object. Written as often as a damaged file has it, one inside the other, a few records
            // would fill the memory.
            if self.records.contains_key(&r.id) {
                continue;
            }
            if let Some(owner) = reference(&r.fields, 401) {
                self.inside.entry(owner).or_default().push(r.id);
            }
            self.records.insert(r.id, r);
        }
    }

    fn of_kind(&self, kind: u16) -> impl Iterator<Item = &Record> {
        self.records.range(ObjectId { kind, number: 0 }..=ObjectId { kind, number: u32::MAX }).map(|r| r.1)
    }

    /// Writes a record with the ones that stand in it.
    fn write(&self, out: &mut String, record: &Record, depth: usize) {
        element(out, &format!("O{}", record.id.kind), &record.fields, &mut |out| {
            self.write_inside(out, record.id, depth);
        });
    }

    fn write_inside(&self, out: &mut String, owner: ObjectId, depth: usize) {
        for id in self.inside.get(&owner).into_iter().flatten().filter(|_| depth < MAX_DEPTH) {
            self.write(out, &self.records[id], depth + 1);
        }
    }

    /// Everything that stands in the objects `owners`, however deep, and they themselves.
    fn below(&self, owners: Vec<ObjectId>) -> Vec<&Record> {
        let (mut open, mut seen, mut out) = (owners, BTreeSet::new(), Vec::new());
        while let Some(id) = open.pop() {
            if seen.insert(id) {
                open.extend(self.inside.get(&id).into_iter().flatten());
                out.extend(self.records.get(&id));
            }
        }
        out
    }
}

/// The project in `files` as the text of its export. Records that cannot be read to their end are refused, not cut short.
pub fn export(files: &Files) -> Result<String, String> {
    let db = Database::open(files, "")?;
    let mut tree = Tree::default();
    let mut others = Vec::new();
    let mut tables: Vec<String> = db.tables()?.into_iter().map(|t| t.0).collect();
    // What stands in a page is written in the order of the export: the first function of a device is its main one.
    tables.sort_by_key(|t| FIRST.iter().position(|f| f == t).unwrap_or(FIRST.len()));
    for name in tables {
        let mut records = whole(db.records(&name)?)?;
        records.sort_by_key(|r| r.id.number);
        if !APART.contains(&name.as_str()) {
            others.extend(records.iter().filter(|r| reference(&r.fields, 401).is_none()).map(|r| r.id));
        }
        tree.add(records);
    }
    let settings = Settings::read(files)?;
    let mut out = String::new();
    let project = tree.of_kind(PROJECT).next();
    let name = project.and_then(|p| text(&p.fields, 133)).map(|n| n.rsplit_once('@').map_or(n, |n| n.0)).unwrap_or_default();
    let _ = write!(out, "<EplanPxfRoot Name=\"{}\" Type=\"Project\">", escaped(name));
    for (i, library) in settings.libraries.iter().enumerate() {
        let _ = write!(out, "<ESymLib Name=\"{}\" ID=\"{i}\"/>", escaped(library));
    }
    tree.of_kind(LAYER).for_each(|layer| tree.write(&mut out, layer, 0));
    element(&mut out, "O14", project.map_or(&[], |p| &p.fields), &mut |_| ());
    // Of the other records only what tells that they are there.
    for id in others.iter().filter(|id| !matches!(id.kind, PART | PROJECT)) {
        let _ = write!(out, "<O{} A1=\"{}/{}\"/>", id.kind, id.kind, id.number);
    }
    let mut parts: Vec<&Record> = tree.of_kind(PART).collect();
    parts.sort_by_cached_key(|p| property(p, 22001).unwrap_or_default().to_lowercase());
    parts.into_iter().for_each(|part| tree.write(&mut out, part, 0));
    let mut pages: Vec<&Record> = tree.of_kind(PAGE).collect();
    pages.sort_by_cached_key(|page| place(&tree, page));
    for page in pages {
        let page = with_sheet(page, settings.sheet.as_deref());
        element(&mut out, "O4", &page.fields, &mut |out| {
            designation(out, &tree, &page);
            for (path, data) in pictures(&tree, page.id, files) {
                let _ = write!(out, "<ExternalFile Path=\"{}\" Coding=\"Hex\">", escaped(path));
                data.iter().for_each(|b| {
                    let _ = write!(out, "{b:02x}");
                });
                out.push_str("</ExternalFile>");
            }
            tree.write_inside(out, page.id, 0);
        });
        // Pages can show the same large picture.
        if out.len() as u64 > MAX_UNPACKED {
            return Err(large(MAX_UNPACKED));
        }
    }
    let used = used(&tree);
    for (i, library) in settings.libraries.iter().enumerate() {
        out.push_str("<O46>");
        let folder = format!("{library}.sdb");
        if used.keys().any(|k| k.0 == i as i64) && files.get(&format!("{folder}/Blob.eod")).is_some() {
            symbols(&mut out, files, &folder, |number| used.get(&(i as i64, number)))?;
        }
        out.push_str("</O46>");
    }
    tree.of_kind(SHEET).for_each(|sheet| element(&mut out, "O21", &sheet.fields, &mut |_| ()));
    out.push_str("</EplanPxfRoot>");
    Ok(out)
}

/// The place of a page among the pages: by its function, location and document type, each in the order the project gives
/// them, then by its number.
fn place(tree: &Tree, page: &Record) -> (Vec<Sorted>, i64, String) {
    let order = |number: u16| {
        let name = reference(&page.fields, number).and_then(|id| tree.records.get(&id));
        Sorted(name.and_then(|n| if let Some(Value::Real(x)) = get(&n.fields, 83) { Some(*x) } else { None }).unwrap_or(f64::MAX))
    };
    let number = text(&page.fields, 1101).unwrap_or_default().trim();
    let digits = number.find(|c: char| !c.is_ascii_digit()).unwrap_or(number.len());
    let behind = format!("{}.{}", &number[digits..], text(&page.fields, 1102).unwrap_or_default());
    ([982, 984, 986].map(order).to_vec(), number[..digits].parse().unwrap_or(i64::MAX), behind)
}

/// Writes the function, location … and document type of a page as the export writes them of a function (`P150`); of a page
/// it has only numbers. The fields name records of type 6: their level (1100 the function, 1101 the level below it), their
/// text and the one above them.
fn designation(out: &mut String, tree: &Tree, page: &Record) {
    let mut texts: BTreeMap<i64, &str> = BTreeMap::new();
    for number in 982..=988 {
        let mut next = reference(&page.fields, number);
        // Ten levels at most.
        for _ in 0..10 {
            let Some(name) = next.and_then(|id| tree.records.get(&id)) else { break };
            if let (Some(level), Some(t)) = (whole_number(&name.fields, 81), text(&name.fields, 82)) {
                texts.entry(level).or_insert(t);
            }
            next = reference(&name.fields, 84);
        }
    }
    if !texts.is_empty() {
        out.push_str("<P150");
        for (level, t) in texts {
            let _ = write!(out, " P{level}=\"{}\"", escaped(t));
        }
        out.push_str("/>");
    }
}

/// A real number to sort by.
#[derive(Clone, Copy, PartialEq)]
struct Sorted(f64);

impl Eq for Sorted {}

impl PartialOrd for Sorted {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Sorted {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.0.total_cmp(&other.0)
    }
}

/// The pictures the page shows, by the path it names them with.
fn pictures<'a>(tree: &'a Tree, page: ObjectId, files: &'a Files) -> BTreeMap<&'a str, &'a [u8]> {
    tree.below(vec![page]).into_iter().filter_map(|r| text(&r.fields, 1671)).filter_map(|path| Some((path, files.picture(path)?))).collect()
}

/// The symbols the placements on pages use, by the number of their library and their own, with their variants.
fn used(tree: &Tree) -> BTreeMap<(i64, i64), BTreeSet<i64>> {
    let mut out: BTreeMap<(i64, i64), BTreeSet<i64>> = BTreeMap::new();
    for r in tree.below(tree.of_kind(PAGE).map(|p| p.id).collect()) {
        if let (Some(library), Some(number)) = (whole_number(&r.fields, 1261), whole_number(&r.fields, 1262)) {
            out.entry((library, number)).or_default().insert(whole_number(&r.fields, 1263).unwrap_or(0));
        }
    }
    out
}

/// Writes the symbols of the library in `folder` that `wanted` names variants of. The reader takes the variants by their
/// order, so an empty one stands where a number is free. When that one is asked for, the symbol ends there: it is missing.
fn symbols<'a>(out: &mut String, files: &Files, folder: &str, wanted: impl Fn(i64) -> Option<&'a BTreeSet<i64>>) -> Result<(), String> {
    let db = Database::open(files, folder)?;
    let mut tree = Tree::default();
    for table in ["Symbol", "Variant", "Instance"] {
        tree.add(whole(db.records(table)?)?);
    }
    let mut variants: BTreeMap<ObjectId, BTreeMap<i64, &Record>> = BTreeMap::new();
    for v in tree.of_kind(VARIANT) {
        if let Some(symbol) = reference(&v.fields, 821) {
            variants.entry(symbol).or_default().insert(whole_number(&v.fields, VARIANT_NUMBER).unwrap_or(0), v);
        }
    }
    for symbol in tree.of_kind(SYMBOL) {
        let Some(wanted) = wanted(whole_number(&symbol.fields, 242).unwrap_or(0)) else { continue };
        let own = variants.remove(&symbol.id).unwrap_or_default();
        element(out, "O20", &symbol.fields, &mut |out| {
            let last = own.keys().copied().filter(|n| (0..MAX_VARIANTS).contains(n)).max().unwrap_or(-1);
            for n in 0..=last {
                match own.get(&n) {
                    Some(v) => tree.write(out, v, 0),
                    None if wanted.contains(&n) => break,
                    None => out.push_str("<O45/>"),
                }
            }
        });
    }
    Ok(())
}

/// The page; one that names no sheet has the one the settings of the project name.
fn with_sheet(page: &Record, sheet: Option<&str>) -> Record {
    let mut page = page.clone();
    for f in &mut page.fields {
        if let (Value::Properties(p), Some(sheet), true) = (&mut f.value, sheet, f.id == FIRST_FIELD + 11) {
            if p.iter().all(|p| p.id != 11016) {
                p.push(Property { id: 11016, index: 0, text: sheet.to_string() });
            }
        }
    }
    page
}

/// What the settings of the project say of its libraries and sheets.
#[derive(Default)]
struct Settings {
    /// The symbol libraries: a placement names one by its place here.
    libraries: Vec<String>,
    sheet: Option<String>,
}

impl Settings {
    fn read(files: &Files) -> Result<Settings, String> {
        const FOLDER: &str = "Settings.xdb";
        let mut out = Settings::default();
        if files.get(&format!("{FOLDER}/Blob.eod")).is_none() {
            return Ok(out);
        }
        for r in whole(Database::open(files, FOLDER)?.records("Setting")?)? {
            match text(&r.fields, 5503) {
                Some("TrDMProject.EmbeddedMasterDataLibraries.SymbolLibs") => out.libraries = names(&r),
                Some("TrDMProject.Frame") => out.sheet = names(&r).into_iter().next(),
                _ => {}
            }
        }
        // Behind the last library an empty name can stand.
        while out.libraries.last().is_some_and(String::is_empty) {
            out.libraries.pop();
        }
        Ok(out)
    }
}

/// The texts a setting holds.
fn names(setting: &Record) -> Vec<String> {
    let mut out = Vec::new();
    for value in setting.fields.iter().filter(|f| f.id != FIRST_FIELD + 5503).map(|f| &f.value) {
        match value {
            Value::Text(t) => out.push(t.clone()),
            Value::List(list) => out.extend(list.iter().filter_map(|v| if let Value::Text(t) = v { Some(t.clone()) } else { None })),
            _ => {}
        }
    }
    out
}

/// The records, all of them read to their end.
fn whole(records: Vec<Record>) -> Result<Vec<Record>, String> {
    match records.iter().any(|r| r.stopped.is_some()) {
        true => Err(tr("The EPLAN project holds records this program cannot read to their end: nothing was read").to_string()),
        false => Ok(records),
    }
}

fn get(fields: &[Field], number: u16) -> Option<&Value> {
    fields.iter().find(|f| f.id == FIRST_FIELD + number).map(|f| &f.value)
}

/// The property `id` of a record, from its set 60011.
fn property(record: &Record, id: u16) -> Option<&str> {
    let Some(Value::Properties(set)) = get(&record.fields, 11) else { return None };
    set.iter().find(|p| p.id == id && p.index == 0).map(|p| p.text.as_str())
}

fn text(fields: &[Field], number: u16) -> Option<&str> {
    if let Some(Value::Text(t)) = get(fields, number) { Some(t) } else { None }
}

fn whole_number(fields: &[Field], number: u16) -> Option<i64> {
    if let Some(Value::Whole(n)) = get(fields, number) { Some(*n) } else { None }
}

fn reference(fields: &[Field], number: u16) -> Option<ObjectId> {
    if let Some(Value::Object(id)) = get(fields, number) { Some(*id) } else { None }
}

/// The attributes the reader needs although the database leaves them out, by the element. Their values are those the
/// export writes for a field that is not in the database.
fn usual(element: &str) -> &'static [(u16, &'static str)] {
    match element {
        "O4" => &[(47, "1")],
        "O17" | "O42" | "O59" | "O93" | "O33" | "O70" | "O106" | "O88" => &[(1261, "-1"), (1262, "-1"), (1263, "0")],
        "O20" => &[(242, "0")],
        "S48x823" => &[(861, "0"), (863, "0")],
        "S53x5" => &[(501, "0/0")],
        "S39x761" => &[(751, "1"), (752, "0"), (753, "0"), (754, "1")],
        "O34" | "S34x5" => &[(623, "0")],
        "O32" | "S32x5" => &[(553, "0"), (554, "6.28318530717959"), (557, "1")],
        "O30" | "S30x5" | "O83" => &[(511, "")],
        "O89" | "S89x5" | "O91" => &[(1651, "0/0"), (1652, "0/0")],
        _ => &[],
    }
}

/// Writes an element: the plain fields as attributes, then the objects inside it and its sets of properties, then what
/// `children` adds.
fn element(out: &mut String, name: &str, fields: &[Field], children: &mut dyn FnMut(&mut String)) {
    let _ = write!(out, "<{name}");
    let mut attributes: Vec<(String, Vec<String>)> = Vec::new();
    for f in fields.iter().filter(|f| f.id > FIRST_FIELD) {
        let Some(mut values) = values(&f.value) else { continue };
        let letter = if matches!(f.value, Value::Object(_)) && f.id != crate::fields::OWN_ID { 'R' } else { 'A' };
        let key = format!("{letter}{}", f.id - FIRST_FIELD);
        match attributes.iter_mut().find(|a| a.0 == key) {
            Some(known) => known.1.append(&mut values),
            None => attributes.push((key, values)),
        }
    }
    for (number, value) in usual(name) {
        let key = format!("A{number}");
        if attributes.iter().all(|a| a.0 != key) {
            attributes.push((key, vec![value.to_string()]));
        }
    }
    for (key, values) in &attributes {
        let value = match &values[..] {
            [one] => one.clone(),
            many => many.iter().map(|v| v.replace(';', "\\;")).collect::<Vec<_>>().join(";"),
        };
        let _ = write!(out, " {key}=\"{}\"", escaped(&value));
    }
    out.push('>');
    for f in fields {
        match &f.value {
            Value::Properties(set) => {
                let _ = write!(out, "<P{}", f.id.saturating_sub(FIRST_FIELD));
                for p in set {
                    let index = if p.index == 0 { String::new() } else { format!("_{}", p.index) };
                    let _ = write!(out, " P{}{index}=\"{}\"", p.id, escaped(&p.text));
                }
                out.push_str("/>");
            }
            Value::Inside(kind, inner) => element(out, &format!("S{kind}x{}", f.id.saturating_sub(FIRST_FIELD)), inner, &mut |_| ()),
            _ => {}
        }
    }
    children(out);
    let _ = write!(out, "</{name}>");
}

/// The values of a field as the export writes them; none for what is no attribute or that no reader asks for.
fn values(value: &Value) -> Option<Vec<String>> {
    let id = |o: &ObjectId| format!("{}/{}", o.kind, o.number);
    let numbers = |n: &[f64]| n.iter().map(f64::to_string).collect::<Vec<_>>().join("/");
    let one = match value {
        Value::Whole(n) => n.to_string(),
        Value::Real(x) => x.to_string(),
        Value::Point(p) => numbers(p),
        Value::Point3(p) => numbers(p),
        Value::Text(t) => t.clone(),
        Value::Object(o) => id(o),
        Value::Part(o, n) => format!("{}/{n}", id(o)),
        Value::List(list) => return list.iter().map(values).collect::<Option<Vec<_>>>().map(|v| v.concat()).filter(|v| !v.is_empty()),
        Value::Guid(_) | Value::Properties(_) | Value::Property(_) | Value::Inside(..) | Value::Data(_) => return None,
    };
    Some(vec![one])
}

/// A text as the value of an attribute; characters XML has no place for are left out.
fn escaped(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\n' | '\r' | '\t' => {
                let _ = write!(out, "&#{};", c as u32);
            }
            c if c.is_control() => {}
            c => out.push(c),
        }
    }
    out
}

#[cfg(test)]
mod tests;
