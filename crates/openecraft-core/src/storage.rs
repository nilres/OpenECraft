//! The project as a set of files (path → content): the split format for version
//! control. A folder with these files, an archive of them and the single project
//! file hold the same project; [`split`] and [`join`] convert between them.
//!
//! ```text
//! project.oecp                  index: layout version, page order, small settings
//! pages/<page id>.json          one file per page: what checks, reports and connections read
//! pages/<page id>.graphics.json what is only drawn, if the page has any ([`graphics`])
//! data/<field>/<x>/<key>.json   one file per record (devices, parts, cables, …),
//!                               in 16 folders (`x`) so that none grows too large
//! data/<field>/order.json       order of the records of a list
//! data/<field>.json             project-wide data kept in one file
//! data/clients/<number>.json    one file per client number (`crate::working_copy`)
//! files/<sha256>.<ext>          embedded documents and images as plain files
//! ```
//!
//! Every JSON file is written by [`canonical`]: one property per line. The files of a
//! project depend only on its content: splitting an unchanged project gives the same
//! bytes. A list whose records have no
//! unique key is kept in one file, and embedded files that cannot be decoded stay in
//! the JSON, so every project can be stored.
//!
//! Saving a large project again and again must not cost what the whole project
//! costs: [`split_since`] writes only the pages and data that differ from the
//! project saved before.

pub mod canonical;
pub mod folder;
pub mod graphics;
pub mod library;
pub mod merge;

pub use canonical::canonical;

use crate::archive::{self, Conversion};
use crate::document::{base64_encode, Document};
use crate::model::document::{with_reader, with_writer};
use crate::model::structure_refs::{self, Rows};
use crate::model::{Page, Project};
use graphics::Graphics;
use openecraft_i18n::tr_fmt;
use openecraft_parts::Shared;
use serde::ser::{Impossible, SerializeMap, SerializeStruct};
use serde::{Deserialize, Serialize, Serializer};
use serde_json::value::RawValue;
use sha2::{Digest, Sha256};
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

/// Files of a project by their path (`/` separated, relative to the project folder).
pub type Files = BTreeMap<String, Vec<u8>>;

pub const INDEX_EXT: &str = "oecp";
/// Path of the index in [`Files`]; a project folder names it after the project.
pub const INDEX: &str = "project.oecp";
/// Version of the file layout.
/// 2: the client table in `data/clients/`, no id counter in the files of a working copy
/// (roadmap 3.28).
/// 3: the files written by [`canonical`], one property per line (plan 3.25); the
/// one-line files of layouts 1 and 2 are read as before.
/// 4: the graphics of a page in a file of its own ([`graphics`]); a page file of layout 3
/// holds the whole page and is read as before.
pub const LAYOUT: u32 = 4;
/// The layout that put the graphics of a page in a file of its own.
const GRAPHICS_LAYOUT: u32 = 4;

const PAGES: &str = "pages";
/// The id counter of the project (`Project::next_id`): in the files of client 0 only.
const NEXT_ID: &str = "next_id";
const ORDER: &str = "order";
/// Folder of the embedded files of the split format, named by their hash.
pub const EMBEDDED: &str = "files/";
/// Prefix of [`Document::data`] that names a file instead of holding its content
/// (base64 has no colon).
pub(crate) const FILE_REF: &str = "file:";

type Raw = Box<RawValue>;
type Fields = BTreeMap<String, Raw>;

/// How a field of the project is stored; fields without a rule stay in the index.
#[derive(Debug, PartialEq)]
enum Rule {
    /// A map: one file per entry.
    Map,
    /// A list: one file per record, named by this field of the record.
    List(&'static str),
    /// One file.
    Whole,
    /// A list: one file per record named by this number of the record, sorted by it.
    Numbered(&'static str),
}

/// The rules are part of the layout: a version that does not know a rule reads the
/// project without that field and removes its files with the next save. Whoever
/// changes them (a field gets files of its own, or loses them) raises [`LAYOUT`];
/// a test holds the rules of each layout.
const RULES: &[(&str, Rule)] = &[
    ("baselines", Rule::List("name")),
    ("cables", Rule::List("id")),
    ("clients", Rule::Numbered("number")),
    ("configuration", Rule::Whole),
    ("devices", Rule::Map),
    ("electrical", Rule::Whole),
    ("field", Rule::Whole),
    ("forms", Rule::Whole),
    ("harnesses", Rule::List("id")),
    ("import_sources", Rule::Map),
    ("languages", Rule::Whole),
    ("layout", Rule::Whole),
    ("mounting_marks", Rule::Whole),
    // Changes with every new object: kept out of the index.
    ("next_id", Rule::Whole),
    ("page_templates", Rule::Whole),
    ("parts", Rule::List("number")),
    ("pct_loops", Rule::Whole),
    ("plc", Rule::Whole),
    ("plc_cards", Rule::Map),
    ("plugs", Rule::Map),
    ("preplanning", Rule::Whole),
    ("property_db", Rule::Whole),
    ("report_blocks", Rule::Whole),
    ("review", Rule::Whole),
    ("revisions", Rule::Whole),
    ("strips", Rule::Map),
    ("structures", Rule::Whole),
    ("symbols", Rule::List("key")),
    ("wiring_marks", Rule::Whole),
];

/// The fields with a rule that are the same in both projects. Their names are those
/// of [`RULES`] (a test compares them).
fn same_fields(a: &Project, b: &Project) -> Vec<&'static str> {
    macro_rules! same {
        ($($field:ident),*) => {{
            let mut same = Vec::new();
            $(if a.$field == b.$field {
                same.push(stringify!($field));
            })*
            same
        }};
    }
    same!(
        baselines, cables, clients, configuration, devices, electrical, field, forms, harnesses, import_sources, languages, layout, mounting_marks, next_id, page_templates, parts, pct_loops, plc, plc_cards, plugs,
        preplanning, property_db, report_blocks, review, revisions, strips, structures, symbols, wiring_marks
    )
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Index {
    layout: u32,
    /// Page files in the order of the pages.
    pages: Vec<String>,
    project: Fields,
}

/// Calls `f` with the fields of the project that the index `content` holds and returns
/// the index with them as `f` left them (`storage::library`: the ids and the layers of
/// the library items).
pub(crate) fn edit_index<T>(content: &[u8], f: impl FnOnce(&mut BTreeMap<String, Raw>) -> Result<T, String>) -> Result<(Vec<u8>, T), String> {
    let mut index: Index = serde_json::from_slice(content).map_err(|e| e.to_string())?;
    let out = f(&mut index.project)?;
    Ok((canonical(&index)?, out))
}

/// The fields of the project that the index `content` holds, read without writing it again.
pub(crate) fn index_fields(content: &[u8]) -> Result<BTreeMap<String, Raw>, String> {
    serde_json::from_slice::<Index>(content).map(|index| index.project).map_err(|e| e.to_string())
}

/// The files [`split_since`] left out: they are as the project before has them.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Kept {
    pages: BTreeSet<String>,
    fields: Vec<&'static str>,
    /// Embedded files: those of the pages and data left out are not known.
    embedded: bool,
}

impl Kept {
    /// The file was left out: it is unchanged, or an embedded file that may still
    /// be in use.
    pub fn covers(&self, name: &str) -> bool {
        (self.embedded && name.starts_with(EMBEDDED))
            || self.pages.contains(name)
            || name.strip_prefix("data/").is_some_and(|rest| self.fields.iter().any(|f| rest.strip_prefix(f).is_some_and(|end| end == ".json" || end.starts_with('/'))))
    }
}

/// Whether the files of a store are not those this version writes for `base`: their layout is older
/// (one line, defaults written out), their format is older (the identifiers are texts), or the rows
/// in `structures` (the file of the store, if any) are not the rows of `base` (loading joined a row
/// away, gave ids). The first commit against such a base writes every file again
/// ([`split_since_as`] with `upgrade`). A store whose files cannot be read counts as stale.
pub fn pages_stale(index: Option<&[u8]>, structures: Option<&[u8]>, base: &Project) -> bool {
    older(index) || other_rows(structures, base)
}

/// Whether the rows in `structures` (the file of a store, if any) are not the rows of `base`.
fn other_rows(structures: Option<&[u8]>, base: &Project) -> bool {
    let stored = structures.and_then(|bytes| serde_json::from_slice::<crate::model::structure::Structures>(bytes).ok()).map(|s| s.segments);
    stored.unwrap_or_default() != base.complete().structures.segments
}

/// Whether the files of a store differ from those this version writes for `base` (the project
/// read from them) in their form only: an older layout of this format, with the rows of `base`.
/// Each file then holds what this version writes of it. Not after a conversion (an older format,
/// rows that loading joined or gave ids): its files name each other by what it changed, so one
/// of them left as it was does not fit the others written again.
pub(crate) fn form_only(index: Option<&[u8]>, structures: Option<&[u8]>, base: &Project) -> bool {
    head(index).is_some_and(|(layout, format)| layout < LAYOUT && format >= crate::model::FORMAT) && !other_rows(structures, base)
}

/// Whether the file `name`, as this version writes it of files of an older layout (`index`),
/// holds what the file of that layout does ([`form_only`]). Not the page files and the index
/// of a layout before 4: such a page file holds the graphics of the page too, and the builds
/// of such an index read a graphics file as a page.
pub(crate) fn only_reformed(index: Option<&[u8]>, name: &str) -> bool {
    head(index).is_some_and(|(layout, _)| layout >= GRAPHICS_LAYOUT) || !(name == INDEX || name.starts_with("pages/"))
}

/// Whether the index is of an older layout or format than this version writes (or cannot be read).
pub(crate) fn older(index: Option<&[u8]>) -> bool {
    head(index).is_none_or(|(layout, format)| layout < LAYOUT || format < crate::model::FORMAT)
}

/// D-R5: an index on disk of a newer format (another program rewrote it) gets nothing
/// of this version written over or beside it.
pub fn refuse_newer_index(index: Option<&[u8]>) -> Result<(), String> {
    head(index).map_or(Ok(()), |(_, format)| archive::refuse_newer(format))
}

/// The layout and the format an index names (none: it cannot be read).
fn head(index: Option<&[u8]>) -> Option<(u32, u32)> {
    #[derive(Default, Deserialize)]
    #[serde(default)]
    struct Head {
        layout: u32,
        project: HeadProject,
    }
    #[derive(Default, Deserialize)]
    #[serde(default)]
    struct HeadProject {
        format: u32,
    }
    let head = index.and_then(|bytes| serde_json::from_slice::<Head>(bytes).ok())?;
    Some((head.layout, head.project.format))
}

/// The files of the project.
pub fn split(prj: &Project) -> Result<Files, String> {
    split_since(prj, None).map(|(files, _)| files)
}

/// The project cannot be written as files (nothing is written then: an empty set
/// of files would take the place of the project).
fn unwritable(e: impl std::fmt::Display) -> String {
    tr_fmt!("The project cannot be written as files: {}", e)
}

/// The files of the project that differ from those of `last` (the project as it
/// was saved before), and which were left out. The pages and each field stored on
/// its own are compared, so the cost follows what changed. Without `last`: all files.
pub fn split_since(prj: &Project, last: Option<&Project>) -> Result<(Files, Kept), String> {
    split_since_as(prj, last, false)
}

/// [`split_since`]; with `upgrade` every file is written, also where `last` equals `prj`: the
/// files `last` was read from are of an older layout or format, or name the identifiers by rows
/// that loading joined away ([`pages_stale`]).
pub fn split_since_as(prj: &Project, last: Option<&Project>, upgrade: bool) -> Result<(Files, Kept), String> {
    let last = last.filter(|_| !upgrade);
    crate::model::split_form(|| split_files(prj, last)).map(|(files, kept)| (files, Kept { embedded: upgrade || kept.embedded, ..kept }))
}

/// The files of the project as layout 2 wrote them: one line each, the values at their
/// default written out, the whole numbers of floats with `.0`.
#[cfg(test)]
pub(crate) fn layout_2_files(prj: &Project) -> Files {
    fn line<T: Serialize + ?Sized>(value: &T) -> Vec<u8> {
        format!("{}\n", serde_json::to_string(value).unwrap()).into_bytes()
    }
    let (spelled, _) = split_files(prj, None).unwrap();
    let rows = Rows::of_project(&prj.complete());
    let mut old = Files::new();
    for (path, content) in &spelled {
        let content = if path.starts_with(EMBEDDED) {
            content.clone()
        } else if path.ends_with(graphics::EXT) {
            continue;
        } else if let Some(pg) = prj.pages.iter().find(|pg| *path == format!("{PAGES}/{}.json", pg.id)) {
            structure_refs::store_form(&rows, || structure_refs::pages_scope(|| line(pg)))
        } else {
            let mut node: serde_json::Value = serde_json::from_slice(content).unwrap();
            if path == INDEX {
                node["layout"] = 2.into();
            }
            line(&node)
        };
        old.insert(path.clone(), content);
    }
    old
}

/// The files of the project as layout 3 wrote them: each page whole in one file.
#[cfg(test)]
pub(crate) fn layout_3_files(prj: &Project) -> Files {
    let mut files = split(prj).unwrap();
    files.retain(|path, _| !path.ends_with(graphics::EXT));
    let prj = prj.complete();
    let rows = Rows::of_project(&prj);
    crate::model::split_form(|| {
        structure_refs::store_form(&rows, || {
            with_writer(Box::new(|doc| take_out(doc, &mut Files::new())), || {
                for pg in &prj.pages {
                    files.insert(format!("{PAGES}/{}.json", pg.id), structure_refs::pages_scope(|| canonical(pg)).unwrap());
                }
            })
        })
    });
    let mut index: canonical::Node = serde_json::from_slice(&files[INDEX]).unwrap();
    if let canonical::Node::Map(fields) = &mut index {
        fields.iter_mut().filter(|(key, _)| key == "layout").for_each(|(_, layout)| *layout = canonical::Node::Value(3.into()));
    }
    files.insert(INDEX.into(), canonical::written(&index));
    files
}

fn split_files(prj: &Project, last: Option<&Project>) -> Result<(Files, Kept), String> {
    let completed = prj.complete();
    let prj = &*completed;
    let mut kept = Kept { embedded: last.is_some(), fields: last.map(|last| same_fields(prj, last)).unwrap_or_default(), ..Default::default() };
    if let Some(last) = last.filter(|last| last.library_ids != prj.library_ids) {
        let other = library::fields_with_other_ids(&last.library_ids, &prj.library_ids);
        kept.fields.retain(|field| !other.contains(field));
    }
    // The pages name their structure identifiers by the id of their row (`structure_refs`): the same
    // texts with other rows are another file, for the report blocks and pre-planning as for a page.
    let rows = Rows::of_project(prj);
    let last_rows = last.filter(|last| last.structures.segments != prj.structures.segments).map(|last| Rows::of(&last.structures));
    if last_rows.as_ref().is_some_and(|last| !rows.agree_blocks(last, prj)) {
        kept.fields.retain(|field| !matches!(*field, "report_blocks" | "preplanning"));
    }
    let embedded = Rc::new(RefCell::new(Files::new()));
    let sink = embedded.clone();
    let mut files = Files::new();
    let mut index = Index { layout: LAYOUT, ..Default::default() };
    // Pages with unique ids are files of their own; otherwise they stay in the index.
    let unique = |pages: &[Page]| pages.iter().map(|pg| pg.id).collect::<BTreeSet<_>>().len() == pages.len();
    let own_pages = unique(&prj.pages);
    let before: BTreeMap<u64, &Page> = last.filter(|last| unique(&last.pages)).map(|last| last.pages.iter().map(|pg| (pg.id, pg)).collect()).unwrap_or_default();
    let unchanged = |pg: &Page, was: &Page| pg == was && last_rows.as_ref().is_none_or(|last| rows.agree(last, pg));
    let mut project = structure_refs::store_form(&rows, || {
        with_writer(Box::new(move |doc| take_out(doc, &mut sink.borrow_mut())), || {
            if own_pages {
                for pg in &prj.pages {
                    let (name, drawn) = (format!("{PAGES}/{}.json", pg.id), graphics::path(pg.id));
                    let was = before.get(&pg.id);
                    if was.is_some_and(|was| unchanged(pg, was)) {
                        kept.pages.extend([name, drawn]);
                    } else {
                        // Each file of the page is written only if its side changed.
                        let gfx = Graphics::of(pg);
                        if was.is_some_and(|was| graphics::engineering_eq(pg, was) && last_rows.as_ref().is_none_or(|last| rows.agree(last, pg))) {
                            kept.pages.insert(name);
                        } else {
                            files.insert(name, structure_refs::pages_scope(|| graphics::engineering_file(pg))?);
                        }
                        if was.is_some_and(|was| Graphics::of(was) == gfx) {
                            kept.pages.insert(drawn);
                        } else if !gfx.is_empty() || was.is_some() {
                            // A page that had drawn content keeps its file ([`graphics::stay`]).
                            files.insert(drawn, structure_refs::pages_scope(|| canonical(&gfx))?);
                        }
                    }
                    index.pages.push(pg.id.to_string());
                }
            }
            let skip = |field: &str| (own_pages && field == PAGES) || kept.fields.contains(&field);
            prj.serialize(Capture { skip: &skip }).map_err(unwritable)
        })
    })?;
    project.insert("format".into(), raw(&prj.file_format()));
    // A working copy keeps the counter of its client outside the files
    // (`crate::working_copy`); that of client 0 (a project from before client numbers, an
    // archive, a subproject) stays in them.
    if prj.client != 0 {
        project.remove(NEXT_ID);
    }
    for (field, rule) in RULES {
        let Some(raw) = project.remove(*field) else { continue };
        let folder = format!("data/{field}");
        let records = match rule {
            Rule::Map => split_map(&raw, &folder),
            Rule::List(key) => match split_list(&raw, key, &folder) {
                Some((mut records, order)) => {
                    if !order.is_empty() {
                        records.insert(format!("{folder}/{ORDER}.json"), canonical(&order)?);
                    }
                    Some(records)
                }
                None => None,
            },
            Rule::Numbered(key) => split_numbered(&raw, key, &folder),
            Rule::Whole => None,
        };
        match records {
            Some(records) => files.extend(records),
            None => {
                files.insert(format!("{folder}.json"), canonical(&raw)?);
            }
        }
    }
    index.project = project;
    files.insert(INDEX.into(), canonical(&index)?);
    files.append(&mut embedded.borrow_mut());
    Ok((files, kept))
}

/// Takes the fields of the project as they are serialized, without serializing
/// those to skip (pages and data that did not change).
struct Capture<'a> {
    skip: &'a dyn Fn(&str) -> bool,
}

struct Captured<'a> {
    skip: &'a dyn Fn(&str) -> bool,
    fields: Fields,
    /// Key of the entry whose value is next (a map).
    key: String,
}

impl SerializeStruct for Captured<'_> {
    type Ok = Fields;
    type Error = serde_json::Error;

    fn serialize_field<T: ?Sized + Serialize>(&mut self, key: &'static str, value: &T) -> Result<(), Self::Error> {
        if !(self.skip)(key) {
            self.fields.insert(key.into(), serde_json::value::to_raw_value(value)?);
        }
        Ok(())
    }

    fn end(self) -> Result<Fields, Self::Error> {
        Ok(self.fields)
    }
}

macro_rules! key_unsupported {
    ($($method:ident($($arg:ty),*))*) => {
        $(fn $method(self $(, _: $arg)*) -> Result<String, Self::Error> {
            not_a_project()
        })*
    };
}

/// A project with fields it does not know serializes as a map (`flatten`): the keys
/// of its entries are text.
impl SerializeMap for Captured<'_> {
    type Ok = Fields;
    type Error = serde_json::Error;

    fn serialize_key<T: ?Sized + Serialize>(&mut self, key: &T) -> Result<(), Self::Error> {
        self.key = key.serialize(KeyName)?;
        Ok(())
    }

    fn serialize_value<T: ?Sized + Serialize>(&mut self, value: &T) -> Result<(), Self::Error> {
        if !(self.skip)(&self.key) {
            self.fields.insert(std::mem::take(&mut self.key), serde_json::value::to_raw_value(value)?);
        }
        Ok(())
    }

    fn end(self) -> Result<Fields, Self::Error> {
        Ok(self.fields)
    }
}

/// Takes the text of a map key.
struct KeyName;

impl Serializer for KeyName {
    type Ok = String;
    type Error = serde_json::Error;
    type SerializeSeq = Impossible<String, Self::Error>;
    type SerializeTuple = Impossible<String, Self::Error>;
    type SerializeTupleStruct = Impossible<String, Self::Error>;
    type SerializeTupleVariant = Impossible<String, Self::Error>;
    type SerializeMap = Impossible<String, Self::Error>;
    type SerializeStruct = Impossible<String, Self::Error>;
    type SerializeStructVariant = Impossible<String, Self::Error>;

    fn serialize_str(self, v: &str) -> Result<String, Self::Error> {
        Ok(v.into())
    }
    fn collect_str<T: ?Sized + std::fmt::Display>(self, v: &T) -> Result<String, Self::Error> {
        Ok(v.to_string())
    }
    fn serialize_some<T: ?Sized + Serialize>(self, v: &T) -> Result<String, Self::Error> {
        v.serialize(self)
    }
    fn serialize_newtype_struct<T: ?Sized + Serialize>(self, _: &'static str, v: &T) -> Result<String, Self::Error> {
        v.serialize(self)
    }
    key_unsupported! {
        serialize_bool(bool) serialize_i8(i8) serialize_i16(i16) serialize_i32(i32) serialize_i64(i64)
        serialize_u8(u8) serialize_u16(u16) serialize_u32(u32) serialize_u64(u64) serialize_f32(f32) serialize_f64(f64)
        serialize_char(char) serialize_bytes(&[u8]) serialize_none() serialize_unit()
        serialize_unit_struct(&'static str) serialize_unit_variant(&'static str, u32, &'static str)
    }
    fn serialize_newtype_variant<T: ?Sized + Serialize>(self, _: &'static str, _: u32, _: &'static str, _: &T) -> Result<String, Self::Error> {
        not_a_project()
    }
    fn serialize_seq(self, _: Option<usize>) -> Result<Self::SerializeSeq, Self::Error> {
        not_a_project()
    }
    fn serialize_tuple(self, _: usize) -> Result<Self::SerializeTuple, Self::Error> {
        not_a_project()
    }
    fn serialize_tuple_struct(self, _: &'static str, _: usize) -> Result<Self::SerializeTupleStruct, Self::Error> {
        not_a_project()
    }
    fn serialize_tuple_variant(self, _: &'static str, _: u32, _: &'static str, _: usize) -> Result<Self::SerializeTupleVariant, Self::Error> {
        not_a_project()
    }
    fn serialize_map(self, _: Option<usize>) -> Result<Self::SerializeMap, Self::Error> {
        not_a_project()
    }
    fn serialize_struct(self, _: &'static str, _: usize) -> Result<Self::SerializeStruct, Self::Error> {
        not_a_project()
    }
    fn serialize_struct_variant(self, _: &'static str, _: u32, _: &'static str, _: usize) -> Result<Self::SerializeStructVariant, Self::Error> {
        not_a_project()
    }
}

/// Only a struct (the project) is taken.
fn not_a_project<T>() -> Result<T, serde_json::Error> {
    Err(serde::ser::Error::custom("not a project"))
}

macro_rules! no_value {
    ($($method:ident($($arg:ty),*))*) => {
        $(fn $method(self $(, _: $arg)*) -> Result<Fields, Self::Error> {
            not_a_project()
        })*
    };
}

impl<'a> Serializer for Capture<'a> {
    type Ok = Fields;
    type Error = serde_json::Error;
    type SerializeSeq = Impossible<Fields, Self::Error>;
    type SerializeTuple = Impossible<Fields, Self::Error>;
    type SerializeTupleStruct = Impossible<Fields, Self::Error>;
    type SerializeTupleVariant = Impossible<Fields, Self::Error>;
    type SerializeMap = Captured<'a>;
    type SerializeStruct = Captured<'a>;
    type SerializeStructVariant = Impossible<Fields, Self::Error>;

    fn serialize_struct(self, _: &'static str, _: usize) -> Result<Captured<'a>, Self::Error> {
        Ok(Captured { skip: self.skip, fields: Fields::new(), key: String::new() })
    }

    no_value! {
        serialize_bool(bool) serialize_i8(i8) serialize_i16(i16) serialize_i32(i32) serialize_i64(i64)
        serialize_u8(u8) serialize_u16(u16) serialize_u32(u32) serialize_u64(u64) serialize_f32(f32) serialize_f64(f64)
        serialize_char(char) serialize_str(&str) serialize_bytes(&[u8]) serialize_none() serialize_unit()
        serialize_unit_struct(&'static str) serialize_unit_variant(&'static str, u32, &'static str)
    }

    fn serialize_some<T: ?Sized + Serialize>(self, _: &T) -> Result<Fields, Self::Error> {
        not_a_project()
    }
    fn serialize_newtype_struct<T: ?Sized + Serialize>(self, _: &'static str, _: &T) -> Result<Fields, Self::Error> {
        not_a_project()
    }
    fn serialize_newtype_variant<T: ?Sized + Serialize>(self, _: &'static str, _: u32, _: &'static str, _: &T) -> Result<Fields, Self::Error> {
        not_a_project()
    }
    fn serialize_seq(self, _: Option<usize>) -> Result<Self::SerializeSeq, Self::Error> {
        not_a_project()
    }
    fn serialize_tuple(self, _: usize) -> Result<Self::SerializeTuple, Self::Error> {
        not_a_project()
    }
    fn serialize_tuple_struct(self, _: &'static str, _: usize) -> Result<Self::SerializeTupleStruct, Self::Error> {
        not_a_project()
    }
    fn serialize_tuple_variant(self, _: &'static str, _: u32, _: &'static str, _: usize) -> Result<Self::SerializeTupleVariant, Self::Error> {
        not_a_project()
    }
    fn serialize_map(self, _: Option<usize>) -> Result<Self::SerializeMap, Self::Error> {
        Ok(Captured { skip: self.skip, fields: Fields::new(), key: String::new() })
    }
    fn serialize_struct_variant(self, _: &'static str, _: u32, _: &'static str, _: usize) -> Result<Self::SerializeStructVariant, Self::Error> {
        not_a_project()
    }
}

/// The project of the files written by [`split`].
pub fn join(files: &Files) -> Result<(Project, Conversion), String> {
    let index: Index = parse(files, INDEX)?;
    check_layout(index.layout)?;
    let mut project = index.project;
    if !project.contains_key(PAGES) {
        project.insert(PAGES.into(), raw(&join_pages(files, &index.pages)?));
    }
    for (field, rule) in RULES {
        let folder = format!("data/{field}");
        let whole = format!("{folder}.json");
        let value = if files.contains_key(&whole) {
            Some(parse::<Raw>(files, &whole)?)
        } else {
            match rule {
                Rule::Map => {
                    let mut entries = Fields::new();
                    for path in records(files, &folder) {
                        entries.extend(parse::<Fields>(files, path)?);
                    }
                    (!entries.is_empty()).then(|| raw(&entries))
                }
                Rule::List(_) => {
                    let order_file = format!("{folder}/{ORDER}.json");
                    let order: Vec<String> = if files.contains_key(&order_file) { parse(files, &order_file)? } else { Vec::new() };
                    let list = join_list(files, &folder, &order, true)?;
                    (!list.is_empty()).then(|| raw(&list))
                }
                Rule::Numbered(key) => join_numbered(files, &folder, key)?,
                Rule::Whole => None,
            }
        };
        if let Some(value) = value {
            project.insert((*field).into(), value);
        }
    }
    // Embedded files are read wherever the project holds one; a file used several
    // times is decoded once and shared.
    let embedded: Rc<RefCell<BTreeMap<String, Shared<String>>>> = Rc::default();
    let missing = Rc::new(RefCell::new(None::<String>));
    // The reader must own what it reads from: the files the project names are
    // encoded before, found by their names in the JSON files.
    let named = format!("\"{FILE_REF}{EMBEDDED}");
    for (_, content) in files.iter().filter(|(name, _)| !name.starts_with(EMBEDDED)) {
        let Ok(text) = std::str::from_utf8(content) else { continue };
        for (at, _) in text.match_indices(&named) {
            let path = text[at + 1 + FILE_REF.len()..].split('"').next().unwrap_or_default();
            if let Some(bytes) = files.get(path).filter(|_| !embedded.borrow().contains_key(path)) {
                embedded.borrow_mut().insert(path.to_string(), base64_encode(bytes).into());
            }
        }
    }
    let text = serde_json::to_string(&project).map_err(unwritable)?;
    let (content, noted) = (embedded.clone(), missing.clone());
    let reader = move |stored: &str| {
        let path = stored.strip_prefix(FILE_REF)?;
        let data = content.borrow().get(path).cloned();
        if data.is_none() {
            noted.borrow_mut().get_or_insert_with(|| path.to_string());
        }
        data
    };
    let (prj, conv) = with_reader(Box::new(reader), || archive::convert(&text))?;
    let missing = missing.borrow_mut().take();
    match missing {
        Some(path) => Err(missing_file(&path)),
        None => Ok((prj, conv)),
    }
}

/// The layout version of an index must be one this version knows. An index that
/// names none was not written by [`split`].
fn check_layout(layout: u32) -> Result<(), String> {
    match layout {
        0 => Err(tr_fmt!("The index of the project names no file layout: it was not written by OpenECraft")),
        layout if layout > LAYOUT => Err(tr_fmt!("The project was written by a newer version (file layout {})", layout)),
        _ => Ok(()),
    }
}

/// `prj` with the content of the files `names` taken from `from`: the pages, the
/// data of the fields stored apart and, for the index, the order of the pages and
/// all other data. A working copy takes over what another program changed in the
/// folder this way, also in its undo steps (`crate::history::History::rebase`).
pub fn take_over(prj: &Project, from: &Project, names: &BTreeSet<String>) -> Project {
    let index = names.contains(INDEX);
    // The data without files of its own comes with the index.
    let mut out = if index { from.clone() } else { prj.clone() };
    let theirs = |field: &str| names.iter().any(|n| n.strip_prefix("data/").and_then(|rest| rest.strip_prefix(field)).is_some_and(|end| end == ".json" || end.starts_with('/')));
    macro_rules! fields {
        ($($field:ident),*) => {
            $(match (theirs(stringify!($field)), index) {
                (true, false) => out.$field = from.$field.clone(),
                (false, true) => out.$field = prj.$field.clone(),
                _ => {}
            })*
        };
    }
    fields!(
        baselines, cables, clients, configuration, devices, electrical, field, forms, harnesses, import_sources, languages, layout, mounting_marks, page_templates, parts, pct_loops, plc, plc_cards, plugs,
        preplanning, property_db, report_blocks, review, revisions, strips, structures, symbols, wiring_marks
    );
    // The pages in the order of the side the index is from; each page from the side
    // its file is from. A page whose file they removed is gone.
    let named = |id: u64| (names.contains(&format!("{PAGES}/{id}.json")), names.contains(&graphics::path(id)));
    let foreign = |id: u64| named(id) != (false, false);
    fn of(side: &Project, id: u64) -> Option<&Page> {
        side.pages.iter().find(|pg| pg.id == id)
    }
    let mut pages: Vec<Page> = Vec::new();
    // The pages of our side name their identifiers by the rows of `prj`: a rename made elsewhere
    // is in the rows of `from` only, the pages follow it ([`structure_refs::carry`]).
    let mut ours: BTreeSet<u64> = BTreeSet::new();
    // A page whose engineering or graphics file they changed takes that side from them.
    let mut found = |id: u64| match (named(id), of(prj, id), of(from, id)) {
        ((true, true), _, theirs) | ((_, _), None, theirs) => theirs.cloned(),
        ((false, false), Some(own), _) | ((false, true), Some(own), None) => {
            ours.insert(id);
            Some(own.clone())
        }
        ((false, true), Some(own), Some(theirs)) => {
            ours.insert(id);
            Some(graphics::combined(own, theirs))
        }
        ((true, false), Some(own), theirs) => theirs.map(|theirs| graphics::combined(theirs, own)),
    };
    for pg in if index { &from.pages } else { &prj.pages } {
        pages.extend(found(pg.id));
    }
    for (side, theirs) in [(prj, false), (from, true)] {
        for pg in &side.pages {
            if foreign(pg.id) == theirs && !pages.iter().any(|p| p.id == pg.id) {
                pages.extend(found(pg.id));
            }
        }
    }
    if theirs("structures") {
        let own = prj.complete();
        structure_refs::carry(&own.structures, &from.structures, pages.iter_mut().filter(|pg| ours.contains(&pg.id)));
        if !index {
            structure_refs::carry_parked(&own.structures, &from.structures, &mut out.model_options);
        }
        // The report blocks and pre-planning segments of our side follow the rename too.
        if !theirs("report_blocks") {
            structure_refs::carry_blocks(&own.structures, &from.structures, &mut out.report_blocks);
        }
        if !theirs("preplanning") {
            structure_refs::carry_segments(&own.structures, &from.structures, &mut out.preplanning.segments);
        }
    }
    out.pages = pages;
    // The working copy goes on as the client it is, after the ids of its client it now holds.
    (out.client, out.next_id, out.id_floor) = (prj.client, prj.next_id, prj.id_floor);
    // Client 0 (a subproject) keeps its counter in the files: one another program raised stays.
    if prj.client == 0 && theirs(NEXT_ID) {
        out.next_id = out.next_id.max(from.next_id);
    }
    out.fix_next_id();
    // Its number stays registered when the files taken over lost the client file: the
    // next save writes it again.
    if let Some(own) = prj.clients.get(prj.client).filter(|_| prj.client != 0 && out.clients.get(prj.client).is_none()) {
        out.clients.add(own.clone());
    }
    out
}

fn missing_file(path: &str) -> String {
    tr_fmt!("The project file {} is missing", path)
}

fn parse<'a, T: Deserialize<'a>>(files: &'a Files, path: &str) -> Result<T, String> {
    let bytes = files.get(path).ok_or_else(|| missing_file(path))?;
    serde_json::from_slice(bytes).map_err(|e| {
        if conflict_markers(bytes) {
            tr_fmt!("{} holds an unresolved merge conflict of git: the file was merged as text. Take one version of the file (git checkout --ours or --theirs), then set up the merge driver for split projects (merge_project_file) before merging again", path)
        } else {
            tr_fmt!("Not a valid project file: {}", format!("{path}: {e}"))
        }
    })
}

/// Git wrote both versions of a conflict into the file.
fn conflict_markers(bytes: &[u8]) -> bool {
    let mut lines = bytes.split(|b| *b == b'\n');
    lines.any(|l| l.starts_with(b"<<<<<<< ")) && bytes.split(|b| *b == b'\n').any(|l| l.starts_with(b">>>>>>> "))
}

fn raw<T: Serialize>(value: &T) -> Raw {
    serde_json::value::to_raw_value(value).unwrap_or_default()
}

/// Record files of `folder` (sorted): directly in it or in one of its subfolders,
/// without its order file and the graphics files of pages.
fn records<'a>(files: &'a Files, folder: &str) -> impl Iterator<Item = &'a String> {
    let prefix = format!("{folder}/");
    let order = format!("{prefix}{ORDER}.json");
    files.range(prefix.clone()..).map_while(move |(path, _)| Some((path, path.strip_prefix(&prefix)?))).filter_map(move |(path, name)| {
        (name.ends_with(".json") && !name.ends_with(graphics::EXT) && name.matches('/').count() <= 1 && *path != order).then_some(path)
    })
}

/// File name (without extension) of the record with this key. Keys are device tags,
/// part numbers and names: characters that are not safe in file names are replaced,
/// the hash keeps the names of different keys apart (also on file systems that
/// ignore case).
pub(crate) fn file_stem(key: &str) -> String {
    let name: String = key.chars().take(48).map(|c| if c.is_ascii_alphanumeric() || "-_+=.".contains(c) { c } else { '_' }).collect();
    format!("{name}~{}", &sha256(key.as_bytes())[..8])
}

/// Path of the record file `stem` of `folder`. A project has thousands of devices
/// and parts: `spread` puts their files into 16 folders, by the first digit of the
/// hash in the name or the last hex digit of an id.
pub(crate) fn record_path(folder: &str, stem: &str, spread: bool) -> String {
    if !spread {
        return format!("{folder}/{stem}.json");
    }
    let digit = match stem.rsplit_once('~') {
        Some((_, hash)) => hash.chars().next().unwrap_or('0'),
        None => char::from_digit((stem.parse::<u64>().unwrap_or(0) & 15) as u32, 16).unwrap_or('0'),
    };
    format!("{folder}/{digit}/{stem}.json")
}

pub(crate) fn sha256(bytes: &[u8]) -> String {
    Sha256::digest(bytes).iter().map(|b| format!("{b:02x}")).collect()
}

/// One file per entry of a map (the entry as a map of its own); none if `raw` is
/// not a map or two keys give the same file.
fn split_map(raw: &RawValue, folder: &str) -> Option<Files> {
    let entries: BTreeMap<String, &RawValue> = serde_json::from_str(raw.get()).ok()?;
    let mut files = Files::new();
    for (key, value) in entries {
        let path = record_path(folder, &file_stem(&key), true);
        if files.insert(path, canonical(&BTreeMap::from([(key, value)])).ok()?).is_some() {
            return None;
        }
    }
    Some(files)
}

/// One file per record of a list, named by the number `key` of the record; none if
/// `raw` is not a list of records with a unique number.
fn split_numbered(raw: &RawValue, key: &str, folder: &str) -> Option<Files> {
    let list: Vec<&RawValue> = serde_json::from_str(raw.get()).ok()?;
    let mut files = Files::new();
    for record in list {
        let fields: BTreeMap<String, &RawValue> = serde_json::from_str(record.get()).ok()?;
        let number: u64 = serde_json::from_str(fields.get(key)?.get()).ok()?;
        if files.insert(record_path(folder, &number.to_string(), false), canonical(&record).ok()?).is_some() {
            return None;
        }
    }
    Some(files)
}

/// The records of [`split_numbered`] sorted by their number `key`.
fn join_numbered(files: &Files, folder: &str, key: &str) -> Result<Option<Raw>, String> {
    let mut list: Vec<(u64, Raw)> = Vec::new();
    for path in records(files, folder).filter(|path| !path[folder.len() + 1..].contains('/')) {
        let record: Raw = parse(files, path)?;
        let number = serde_json::from_str::<BTreeMap<String, &RawValue>>(record.get()).ok().and_then(|f| serde_json::from_str::<u64>(f.get(key)?.get()).ok()).unwrap_or(u64::MAX);
        list.push((number, record));
    }
    list.sort_by_key(|(number, _)| *number);
    Ok((!list.is_empty()).then(|| raw(&list.into_iter().map(|(_, record)| record).collect::<Vec<_>>())))
}

/// One file per record of a list and the file names in the order of the list; none
/// if `raw` is not a list of records with a unique `key`.
fn split_list(raw: &RawValue, key: &str, folder: &str) -> Option<(Files, Vec<String>)> {
    let list: Vec<&RawValue> = serde_json::from_str(raw.get()).ok()?;
    let mut files = Files::new();
    let mut order = Vec::new();
    for record in list {
        let fields: BTreeMap<String, &RawValue> = serde_json::from_str(record.get()).ok()?;
        let value = fields.get(key)?.get();
        let stem = match serde_json::from_str::<String>(value) {
            Ok(text) => file_stem(&text),
            Err(_) if !value.is_empty() && value.bytes().all(|b| b.is_ascii_digit()) => value.to_string(),
            Err(_) => return None,
        };
        if files.insert(record_path(folder, &stem, true), canonical(&record).ok()?).is_some() {
            return None;
        }
        order.push(stem);
    }
    Some((files, order))
}

/// The records of a list: those of `order`, then the other files of the folder
/// (records added by hand or by a merge that left the order alone).
fn join_list(files: &Files, folder: &str, order: &[String], spread: bool) -> Result<Vec<Raw>, String> {
    list_paths(files, folder, order, spread).iter().map(|path| parse(files, path)).collect()
}

/// The paths of the records of [`join_list`].
fn list_paths(files: &Files, folder: &str, order: &[String], spread: bool) -> Vec<String> {
    let ordered: Vec<String> = order.iter().map(|stem| record_path(folder, stem, spread)).collect();
    let listed: BTreeSet<&String> = ordered.iter().collect();
    let other: Vec<String> = records(files, folder).filter(|path| !listed.contains(path)).cloned().collect();
    ordered.into_iter().chain(other).collect()
}

/// The pages: each page file joined with its graphics file, if it has one.
fn join_pages(files: &Files, order: &[String]) -> Result<Vec<Raw>, String> {
    let mut pages = Vec::new();
    for path in list_paths(files, PAGES, order, false) {
        let drawn = format!("{}{}", path.strip_suffix(".json").unwrap_or(&path), graphics::EXT);
        if !files.contains_key(&drawn) {
            pages.push(parse(files, &path)?);
            continue;
        }
        let mut page: Fields = parse(files, &path)?;
        graphics::join_into(&mut page, parse(files, &drawn)?, &path, &drawn)?;
        pages.push(raw(&page));
    }
    Ok(pages)
}

/// The hash and the path (`files/<hash>.<ext>`) of an embedded file.
pub fn embedded_path(ext: &str, bytes: &[u8]) -> (String, String) {
    let ext: String = ext.chars().filter(char::is_ascii_alphanumeric).take(8).collect::<String>().to_ascii_lowercase();
    let hash = sha256(bytes);
    let path = format!("{EMBEDDED}{hash}.{}", if ext.is_empty() { "bin" } else { &ext });
    (hash, path)
}

/// Moves the content of an embedded file into `files`; returns what the JSON holds
/// in its place (none: the content, if it is empty or cannot be decoded).
fn take_out(doc: &Document, files: &mut Files) -> Option<String> {
    if doc.data.is_empty() {
        return None;
    }
    let bytes = doc.bytes().ok()?;
    let path = embedded_path(&doc.extension(), &bytes).1;
    files.insert(path.clone(), bytes);
    Some(format!("{FILE_REF}{path}"))
}

#[cfg(test)]
mod tests;
