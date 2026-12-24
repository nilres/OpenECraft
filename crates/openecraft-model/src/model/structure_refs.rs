//! The two written forms of the structure identifiers of pages, structure boxes and regions
//! (roadmap 2.2a PR 3, `docs/architecture.md`).
//!
//! In memory a page keeps its identifiers as text (`Page::function` …), the only copy.
//! The *exchange form* writes them so: clips, macros, templates, revision snapshots,
//! baselines, what external plugins get. The *store form* (the project file, the files
//! of a split project, an archive, a project folder) names each identifier that has a
//! row in [`Structures::segments`] by the id of the row, `"function": {"id": 17}`, so a
//! rename changes one row and no page. Text and row agree: every identifier has one row
//! per aspect ([`Project::sync_structure_ids`]).
//!
//! Which form is written is chosen by thread-local switches, like the writers of
//! `model::document`: the store form is on only inside [`store_form`] (what writes a
//! project to disk) and only for the holders of the project's own structure
//! ([`pages`]: the `pages` field, the switched-off pages, `report_blocks` and
//! `preplanning`). Everything else,
//! also a project nested in a project ([`nested`]), keeps the text. Both forms are read
//! everywhere; ids are resolved at the end of [`Project::read_json`] ([`reading`]).

use crate::model::structure::{Aspect, Dt, Structures};
use crate::model::structure_levels::Held;
use crate::model::preplanning::Segment;
use crate::model::report_blocks::ReportBlock;
use crate::model::{Page, Project};
use crate::model::names::ObjectName;
use serde::de::{Deserializer, MapAccess, Visitor};
use serde::ser::{SerializeStruct, Serializer};
use serde::{Deserialize, Serialize};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

/// Marks a text that stands for the row with the id after it until [`resolve`] replaces
/// it. A text read from a file never starts with it ([`clean`]).
pub const PENDING_MARK: char = '\u{1}';

/// The ids of the rows by aspect and text: what the store form writes.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Rows([HashMap<String, u64>; 6], Rc<Vec<ObjectName>>, Rc<Tags>);

/// The ids of the devices and of the cables by tag: a holder is written by the id its text names
/// ([`stored_ref`]).
#[derive(Debug, Default, PartialEq)]
struct Tags([HashMap<String, u64>; 2]);

/// The ids the store form names cables by: none for a tag two cables have ([`crate::Project::cable`]), nor for
/// an id two cables have, which reading could not tell apart.
pub(crate) fn cable_ids(cables: &[crate::model::Cable]) -> HashMap<&str, u64> {
    let mut held: HashMap<u64, usize> = HashMap::with_capacity(cables.len());
    let mut ids: HashMap<&str, u64> = HashMap::with_capacity(cables.len());
    for c in cables.iter().filter(|c| c.id != 0) {
        *held.entry(c.id).or_default() += 1;
        if !c.tag.is_empty() {
            ids.entry(c.tag.as_str()).and_modify(|id| *id = 0).or_insert(c.id);
        }
    }
    ids.retain(|_, id| held.get(&*id) == Some(&1));
    ids
}

impl Rows {
    /// The rows of the project and its names (`crate::names`): what the store form writes.
    pub fn of_project(prj: &Project) -> Rows {
        let mut rows = Rows::of_holders(prj);
        rows.1 = Rc::new(prj.names());
        rows
    }

    /// [`Rows::of_project`] without the names, which only the index holds.
    pub fn of_holders(prj: &Project) -> Rows {
        let mut rows = Rows::of(&prj.structures);
        let devices = prj.names.iter().map(|(tag, id)| (tag.clone(), *id)).collect();
        let cables = cable_ids(&prj.cables).into_iter().map(|(tag, id)| (tag.to_string(), id)).collect();
        rows.2 = Rc::new(Tags([devices, cables]));
        rows
    }

    /// The names the store form writes, while it is on (empty: not on).
    pub(crate) fn stored_names() -> Option<Rc<Vec<ObjectName>>> {
        STORE.with(|s| s.borrow().as_ref().map(|rows| rows.1.clone()))
    }

    pub fn of(structures: &Structures) -> Rows {
        let mut rows = Rows::default();
        for s in structures.segments.iter().filter(|s| s.id != 0) {
            rows.0[s.aspect as usize].entry(s.identifier.clone()).or_insert(s.id);
        }
        rows
    }

    pub(crate) fn id(&self, aspect: Aspect, text: &str) -> Option<u64> {
        self.0[aspect as usize].get(text).copied()
    }

    /// Whether `page` and its boxes are written the same way with both: each identifier
    /// has the same row (or none) in both.
    pub fn agree(&self, other: &Rows, page: &Page) -> bool {
        let same = |a: Aspect, text: &str| text.is_empty() || self.id(a, text) == other.id(a, text);
        Aspect::ALL.into_iter().all(|a| same(a, page_text(page, a))) && page.held_structures().all(|dt| Aspect::ALL.into_iter().all(|a| same(a, dt.get(a))))
    }
}

impl Rows {
    /// Whether the report blocks and pre-planning segments are written the same way with both.
    pub fn agree_blocks(&self, other: &Rows, prj: &Project) -> bool {
        self.agree_texts(other, prj.report_blocks.iter().flat_map(block_texts).chain(prj.preplanning.segments.iter().flat_map(segment_texts)))
    }

    fn agree_texts<'a>(&self, other: &Rows, mut texts: impl Iterator<Item = (Aspect, &'a str)>) -> bool {
        texts.all(|(a, text)| text.is_empty() || self.id(a, text) == other.id(a, text))
    }
}

fn block_texts(b: &ReportBlock) -> [(Aspect, &str); 2] {
    [(Aspect::Function, &b.function), (Aspect::Location, &b.location)]
}

fn segment_texts(s: &Segment) -> [(Aspect, &str); 2] {
    [(Aspect::Function, &s.function), (Aspect::Location, &s.location)]
}

pub fn page_text(pg: &Page, aspect: Aspect) -> &str {
    match aspect {
        Aspect::Assignment => &pg.assignment,
        Aspect::Function => &pg.function,
        Aspect::Installation => &pg.installation,
        Aspect::Location => &pg.location,
        Aspect::Other => &pg.other,
        Aspect::Product => &pg.product,
    }
}

thread_local! {
    static STORE: RefCell<Option<Rc<Rows>>> = const { RefCell::new(None) };
    /// Depth of the holders of the project's own pages being written or read.
    static SCOPE: Cell<u32> = const { Cell::new(0) };
    /// The side tables of the project's own devices are being written ([`holders`]).
    static HOLDERS: Cell<bool> = const { Cell::new(false) };
    /// Reading a project file ([`reading`]): ids may stand for rows.
    static READING: Cell<bool> = const { Cell::new(false) };
    /// Texts read that stand for a row and wait for [`resolve`].
    static PENDING: Cell<usize> = const { Cell::new(0) };
}

/// Puts a switch back when the work is done, also after a panic.
struct Restore<F: FnMut()>(F);

impl<F: FnMut()> Drop for Restore<F> {
    fn drop(&mut self) {
        (self.0)();
    }
}

/// Runs `work` with the store form on for the pages it writes: the identifiers become
/// the ids of the rows of `structures`.
pub fn store_form<R>(rows: &Rows, work: impl FnOnce() -> R) -> R {
    let before = STORE.with(|s| s.borrow_mut().replace(Rc::new(rows.clone())));
    let mut before = Some(before);
    let _restore = Restore(move || {
        if let Some(b) = before.take() {
            STORE.with(|s| *s.borrow_mut() = b);
        }
    });
    work()
}

/// The id, and the pin of a connection point, the store form writes for a holder that shows `text`
/// (a cable when `cable`; bound to `id`): the device or cable the text names, as binding does
/// (`Project::bind_devices`; a device with `:pin`), or the id the text waits for
/// ([`missing_row_text`]: a page the merge driver read alone). Else, also outside the store form and
/// in a [`nested`] project, the holder is written as its text.
pub(crate) fn stored_ref(cable: bool, id: Option<u64>, text: &str) -> Option<(u64, Option<&str>)> {
    // Only the holders `Project::refresh_device_tags` names again when the project is read: not those of revisions or page templates.
    if text.is_empty() || (SCOPE.with(Cell::get) == 0 && !HOLDERS.with(Cell::get)) {
        return None;
    }
    STORE.with(|s| {
        let store = s.borrow();
        let ids = &store.as_ref()?.2.0[usize::from(cable)];
        if let Some(named) = ids.get(text).filter(|id| **id != 0) {
            return Some((*named, None));
        }
        if !cable {
            let pinned = text.match_indices(':').find_map(|(at, _)| ids.get(&text[..at]).map(|id| (*id, Some(&text[at + 1..]))));
            if pinned.is_some() {
                return pinned;
            }
        }
        let id = id?;
        let rest = text.strip_prefix(missing_row_text(id).as_str())?;
        match rest {
            "" => Some((id, None)),
            _ if cable => None,
            _ => rest.strip_prefix(':').map(|pin| (id, Some(pin))),
        }
    })
}

/// `serialize_with` of a field of the project with holders of its devices beside the pages (the layout,
/// harnesses, side tables, [`Project::REF_FIELDS`]): in the store form they name them by id.
pub fn holders<T: Serialize, S: Serializer>(value: &T, s: S) -> Result<S::Ok, S::Error> {
    holders_scope(|| value.serialize(s))
}

/// Runs `work` as the writing of holders of the project's devices beside the pages ([`holders`]).
pub fn holders_scope<R>(work: impl FnOnce() -> R) -> R {
    let before = HOLDERS.with(|h| h.replace(true));
    let _restore = Restore(move || HOLDERS.with(|h| h.set(before)));
    work()
}

/// Runs `work` as part of the holders of the project's own pages: the store form (if on)
/// and ids as texts apply inside.
pub fn pages_scope<R>(work: impl FnOnce() -> R) -> R {
    SCOPE.with(|d| d.set(d.get() + 1));
    let _restore = Restore(|| SCOPE.with(|d| d.set(d.get().saturating_sub(1))));
    work()
}

/// Runs `work` for a project nested in the project: its pages keep their texts in both
/// directions (a baseline has rows of its own, ids of the outer project would be wrong).
pub(crate) fn nested<R>(work: impl FnOnce() -> R) -> R {
    let store = STORE.with(|s| s.borrow_mut().take());
    let (scope, reading, holders) = (SCOPE.with(|d| d.replace(0)), READING.with(|r| r.replace(false)), HOLDERS.with(|h| h.replace(false)));
    let mut saved = Some((store, scope, reading, holders));
    let _restore = Restore(move || {
        if let Some((store, scope, reading, holders)) = saved.take() {
            STORE.with(|s| *s.borrow_mut() = store);
            SCOPE.with(|d| d.set(scope));
            READING.with(|r| r.set(reading));
            HOLDERS.with(|h| h.set(holders));
        }
    });
    work()
}

/// Runs the reading of a project file: ids of rows in the holders of its pages are
/// resolved when it is done (by `finish`, which gets the project read).
pub(crate) fn reading<T>(read: impl FnOnce() -> Result<T, String>, finish: impl FnOnce(&mut T)) -> Result<T, String> {
    let before = (READING.with(|r| r.replace(true)), SCOPE.with(|d| d.replace(0)), PENDING.with(|p| p.replace(0)));
    let mut before = Some(before);
    let _restore = Restore(move || {
        if let Some((reading, scope, pending)) = before.take() {
            READING.with(|r| r.set(reading));
            SCOPE.with(|d| d.set(scope));
            PENDING.with(|p| p.set(pending));
        }
    });
    let mut value = read()?;
    finish(&mut value);
    Ok(value)
}

/// Reads a part of a project file on this thread as [`reading`] reads a whole one (the open
/// cache reads its pages on all threads): ids of rows in the holders of its pages wait for
/// [`Project::resolve_parts`], as do devices and cables named by id. Returns the part, the number of
/// those rows and whether it named a device or cable by id.
pub fn reading_part<T>(read: impl FnOnce() -> Result<T, String>) -> Result<(T, usize, bool), String> {
    let mut waiting = 0;
    super::device_ref::take_read_ids();
    let value = reading(read, |_| waiting = PENDING.with(Cell::get))?;
    Ok((value, waiting, super::device_ref::take_read_ids()))
}

fn active() -> bool {
    SCOPE.with(Cell::get) > 0 && STORE.with(|s| s.borrow().is_some())
}

/// Rows that write the identifiers of a page read without its project as they stood in
/// the file: each `{"id": n}` read as [`missing_row_text`] is written as `{"id": n}` again
/// (the merge driver reads one file at a time).
pub fn rows_of_file(pg: &Page) -> Rows {
    let mut rows = Rows::default();
    for id in missing_rows(pg) {
        for map in rows.0.iter_mut() {
            map.insert(missing_row_text(id), id);
        }
    }
    rows
}

/// What stands in a file for a text with this row.
fn id_of(aspect: Aspect, text: &str) -> Option<u64> {
    if text.is_empty() || SCOPE.with(Cell::get) == 0 {
        return None;
    }
    STORE.with(|s| s.borrow().as_ref().and_then(|rows| rows.id(aspect, text)))
}

/// The id of a row as a field: `{"id": 17}`, not a number or a text, so that ids that
/// become texts later stay different from identifiers.
struct IdField(u64);

impl Serialize for IdField {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        let mut st = s.serialize_struct("Row", 1)?;
        st.serialize_field("id", &self.0)?;
        st.end()
    }
}

fn write<S: Serializer>(aspect: Aspect, text: &str, s: S) -> Result<S::Ok, S::Error> {
    match id_of(aspect, text) {
        Some(id) => IdField(id).serialize(s),
        None => s.serialize_str(text),
    }
}

/// The text of a file without the mark of a pending row: such a text is no id.
fn clean(text: &str) -> String {
    text.trim_start_matches(PENDING_MARK).to_string()
}

/// The text of an identifier that names a row the project lacks. Unique per id, so that
/// the pages that used it stay together; `openecraft verify` lists it.
pub fn missing_row_text(id: u64) -> String {
    format!("?{id}")
}

/// The row an unresolved text stands for.
fn missing_row(text: &str) -> Option<u64> {
    text.strip_prefix('?')?.parse().ok()
}

/// Whether the text is the stand-in of [`missing_row_text`].
pub fn is_missing_row(text: &str) -> bool {
    missing_row(text).is_some()
}

/// The rows the identifiers of the page and of its structure boxes and regions name without the project
/// having them ([`missing_row_text`]), each once.
pub fn missing_rows(pg: &Page) -> Vec<u64> {
    let mut ids: Vec<u64> = Aspect::ALL
        .into_iter()
        .map(|a| page_text(pg, a))
        .chain(pg.held_structures().flat_map(|dt| Aspect::ALL.into_iter().map(move |a| dt.get(a))))
        .filter_map(missing_row)
        .collect();
    ids.sort_unstable();
    ids.dedup();
    ids
}

/// The number of structure identifiers a page and its structure boxes and regions hold.
pub fn held_on(pg: &Page) -> usize {
    Aspect::ALL.into_iter().filter(|a| !page_text(pg, *a).is_empty()).count() + pg.held_structures().map(|dt| Aspect::ALL.into_iter().filter(|a| !dt.get(*a).is_empty()).count()).sum::<usize>()
}

/// The number of structure identifiers the pages, structure boxes and regions of the project hold.
pub fn held(prj: &Project) -> usize {
    prj.pages.iter().map(held_on).sum()
}

/// The number of structure identifiers the report blocks and pre-planning segments hold.
pub fn held_by_blocks(prj: &Project) -> usize {
    let texts = prj.report_blocks.iter().flat_map(block_texts).chain(prj.preplanning.segments.iter().flat_map(segment_texts));
    texts.filter(|(_, text)| !text.is_empty()).count()
}

/// The rows the identifiers of the report blocks and pre-planning segments name without the
/// project having them ([`missing_row_text`]), each once.
pub fn missing_block_rows(prj: &Project) -> Vec<u64> {
    let mut ids: Vec<u64> = prj.report_blocks.iter().flat_map(block_texts).chain(prj.preplanning.segments.iter().flat_map(segment_texts)).filter_map(|(_, text)| missing_row(text)).collect();
    ids.sort_unstable();
    ids.dedup();
    ids
}

struct Field;

impl<'de> Visitor<'de> for Field {
    type Value = String;

    fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str("a structure identifier or {\"id\": row}")
    }

    fn visit_str<E>(self, v: &str) -> Result<String, E> {
        Ok(if v.starts_with(PENDING_MARK) { clean(v) } else { v.to_string() })
    }

    fn visit_string<E>(self, v: String) -> Result<String, E> {
        Ok(if v.starts_with(PENDING_MARK) { clean(&v) } else { v })
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<String, A::Error> {
        let mut id = 0u64;
        while let Some(key) = map.next_key::<String>()? {
            if key == "id" {
                id = map.next_value()?;
            } else {
                map.next_value::<serde::de::IgnoredAny>()?;
            }
        }
        if id == 0 {
            return Ok(String::new());
        }
        // Only the pages of the project being read can wait for the rows.
        if READING.with(Cell::get) && SCOPE.with(Cell::get) > 0 {
            PENDING.with(|p| p.set(p.get() + 1));
            return Ok(format!("{PENDING_MARK}{id}"));
        }
        Ok(missing_row_text(id))
    }
}

fn read<'de, D: Deserializer<'de>>(d: D) -> Result<String, D::Error> {
    d.deserialize_any(Field)
}

macro_rules! aspect_field {
    ($($name:ident: $aspect:expr),*) => {$(
        /// For `#[serde(with)]` of the field of this aspect.
        pub mod $name {
            use super::*;
            pub fn serialize<S: Serializer>(text: &str, s: S) -> Result<S::Ok, S::Error> {
                write($aspect, text, s)
            }
            pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<String, D::Error> {
                read(d)
            }
        }
    )*};
}

aspect_field!(assignment: Aspect::Assignment, function: Aspect::Function, installation: Aspect::Installation, location: Aspect::Location, other: Aspect::Other, product: Aspect::Product);

/// For `#[serde(with)]` of the holders of the project's own pages.
pub mod pages {
    use super::*;

    pub fn serialize<S: Serializer, T: Serialize + ?Sized>(value: &T, s: S) -> Result<S::Ok, S::Error> {
        pages_scope(|| value.serialize(s))
    }

    pub fn deserialize<'de, D: Deserializer<'de>, T: Deserialize<'de>>(d: D) -> Result<T, D::Error> {
        pages_scope(|| T::deserialize(d))
    }
}

/// [`Dt`] of a structure box as the file holds it: the aspects of the identifiers by row
/// in the store form; the name of a tag is no structure.
#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct BoxDt {
    #[serde(skip_serializing_if = "String::is_empty", with = "assignment")]
    assignment: String,
    #[serde(skip_serializing_if = "String::is_empty", with = "function")]
    function: String,
    #[serde(skip_serializing_if = "String::is_empty", with = "installation")]
    installation: String,
    #[serde(skip_serializing_if = "String::is_empty", with = "location")]
    location: String,
    #[serde(skip_serializing_if = "String::is_empty", with = "other")]
    other: String,
    #[serde(skip_serializing_if = "String::is_empty", with = "product")]
    product: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    name: String,
}

/// For `#[serde(with)]` of `StructureBox::structure`.
pub mod box_structure {
    use super::*;

    pub fn serialize<S: Serializer>(dt: &Dt, s: S) -> Result<S::Ok, S::Error> {
        if !active() {
            return dt.serialize(s);
        }
        let stored = BoxDt {
            assignment: dt.assignment.clone(),
            function: dt.function.clone(),
            installation: dt.installation.clone(),
            location: dt.location.clone(),
            other: dt.other.clone(),
            product: dt.product.clone(),
            name: dt.name.clone(),
        };
        stored.serialize(s)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Dt, D::Error> {
        let r = BoxDt::deserialize(d)?;
        Ok(Dt { assignment: r.assignment, function: r.function, installation: r.installation, location: r.location, other: r.other, product: r.product, name: r.name })
    }
}

impl Project {
    /// Resolves a project assembled from parts read with [`reading_part`], `waiting` the sum of
    /// the numbers they returned and `ids` whether one named a device or cable by id: what
    /// [`Project::read_json`] does at the end of a file.
    pub fn resolve_parts(&mut self, waiting: usize, ids: bool) {
        let before = PENDING.with(|p| p.replace(waiting));
        self.resolve_structure_refs();
        PENDING.with(|p| p.set(before));
        let rowless = self.resolve_names();
        if ids {
            self.resolve_device_keys(&rowless);
        }
    }

    /// Replaces what stands for a row in the pages of the project by the identifier of the row;
    /// a row the project lacks gives [`missing_row_text`]. Nothing to do (and no cost) for a
    /// file whose pages hold texts.
    pub(crate) fn resolve_structure_refs(&mut self) {
        let waiting = PENDING.with(|p| p.replace(0));
        if waiting == 0 {
            return;
        }
        let mut by_id: [HashMap<u64, String>; 6] = Default::default();
        for s in &self.structures.segments {
            by_id[s.aspect as usize].entry(s.id).or_insert_with(|| clean(&s.identifier));
        }
        let mut replaced = 0;
        // The levels of `Project::visit_levels` are those written by row; the patterns (the filters of the work
        // areas) are plain text and never hold a stand-in.
        self.visit_levels(&mut |held, aspect, text| {
            if held == Held::Pattern {
                return;
            }
            let Some(id) = text.strip_prefix(PENDING_MARK).and_then(|n| n.parse::<u64>().ok()) else { return };
            *text = by_id[aspect as usize].get(&id).cloned().unwrap_or_else(|| missing_row_text(id));
            replaced += 1;
        });
        // A holder this does not know would leak the mark into a text.
        debug_assert_eq!(replaced, waiting, "texts that stand for a row were read outside the pages of the project");
    }
}

/// Names the identifiers of the pages by the rows of `to` where they named those of `from`: a text
/// that has a row in `from` becomes the text the row has in `to`; one without a row there, or whose
/// row `to` lacks, stays. For pages kept next to structure rows another program changed
/// ([`crate::storage::take_over`]): their texts follow a rename made there.
pub fn carry<'a>(from: &Structures, to: &Structures, pages: impl IntoIterator<Item = &'a mut Page>) {
    let carrier = Carrier::new(from, to);
    for pg in pages {
        for a in Aspect::ALL {
            carrier.fix(a, page_field(pg, a));
        }
        pg.held_structures_mut().for_each(|dt| carrier.fix_all(dt));
    }
}

/// The rows of `from` by aspect and text, the texts of `to` by aspect and id.
struct Carrier<'a> {
    rows: Rows,
    by_id: [HashMap<u64, &'a str>; 6],
}

impl<'a> Carrier<'a> {
    fn new(from: &Structures, to: &'a Structures) -> Carrier<'a> {
        let mut by_id: [HashMap<u64, &str>; 6] = Default::default();
        for s in to.segments.iter().filter(|s| s.id != 0) {
            by_id[s.aspect as usize].entry(s.id).or_insert(&s.identifier);
        }
        Carrier { rows: Rows::of(from), by_id }
    }

    fn fix_all(&self, dt: &mut Dt) {
        for a in Aspect::ALL {
            self.fix(a, dt.get_mut(a));
        }
    }

    fn fix(&self, aspect: Aspect, text: &mut String) {
        if text.is_empty() {
            return;
        }
        if let Some(now) = self.rows.id(aspect, text).and_then(|id| self.by_id[aspect as usize].get(&id)) {
            if *now != text.as_str() {
                *text = now.to_string();
            }
        }
    }
}

/// [`carry`] for report blocks.
pub fn carry_blocks(from: &Structures, to: &Structures, blocks: &mut [ReportBlock]) {
    let carrier = Carrier::new(from, to);
    for b in blocks {
        carrier.fix(Aspect::Function, &mut b.function);
        carrier.fix(Aspect::Location, &mut b.location);
    }
}

/// [`carry`] for pre-planning segments.
pub fn carry_segments(from: &Structures, to: &Structures, segments: &mut [Segment]) {
    let carrier = Carrier::new(from, to);
    for s in segments {
        carrier.fix(Aspect::Function, &mut s.function);
        carrier.fix(Aspect::Location, &mut s.location);
    }
}

/// [`carry`] for the switched-off pages of the model options `held` and the structure boxes on no page.
pub fn carry_switched_off(from: &Structures, to: &Structures, held: &mut crate::model::options::ModelOptions) {
    carry(from, to, held.switched_off_pages_mut());
    let carrier = Carrier::new(from, to);
    held.lost_structures_mut().for_each(|dt| carrier.fix_all(dt));
}

pub fn page_field(pg: &mut Page, aspect: Aspect) -> &mut String {
    match aspect {
        Aspect::Assignment => &mut pg.assignment,
        Aspect::Function => &mut pg.function,
        Aspect::Installation => &mut pg.installation,
        Aspect::Location => &mut pg.location,
        Aspect::Other => &mut pg.other,
        Aspect::Product => &mut pg.product,
    }
}
