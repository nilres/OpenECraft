//! Offline numbering of device tags and pages (in the spirit of EPLAN's "Number
//! devices" and "Renumber pages"). Device tags are numbered per structure and
//! identifying letter in schematic order (page, column by column or row by row) after a
//! format such as `letter & n` (`-K1`), `letter & page & column` (`-K34`) or the
//! NFPA style `page & column & letter` (`-34CR`); the device keeps its structure, and
//! everything that refers to its tag follows (see [`ops::rename_device`]). Pages are
//! numbered with a start value and step, optionally restarting per structure and
//! keeping sub-pages (`3.a`); in every section counting starts again after the
//! section's number (`2.3.1`), the sections themselves can be numbered 1, 2, 3 …
//! The device formats are those of the tags given on placement ([`crate::allocation::TagFormat`]),
//! expressions of the format language (`pad_digits(page, 2)` writes page 9 as `09`; the syntax
//! `{letter}{n}` of older versions is still read), and every tag a run gives is marked as given
//! automatically.

use crate::allocation::{TagFormat, DEVICE};
use crate::geom::P;
use crate::index::{Index, Loc};
use crate::model::Project;
use crate::ops;
use crate::sections;
use crate::structure::page_name::{self, PageNameError};
use crate::structure::{self, Dt};
use openecraft_i18n::tr_fmt;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

/// Formats offered for device tags: (format, example).
pub const DEVICE_FORMATS: [(&str, &str); 5] = [
    ("letter & n", "-K1"),
    ("letter & page & \".\" & n", "-K3.1"),
    ("letter & page & column", "-K34"),
    ("page & column & letter", "-34K"),
    ("letter & pad_digits(page, 2) & \".\" & column & row", "-K03.4B"),
];

/// Settings of the device numbering.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct DeviceNumbering {
    /// An expression of the format language ([`TagFormat`]): `letter`: identifying letter(s), `n`:
    /// counter, `page`: page name, `column` / `row`: where the device's main function stands;
    /// `pad_digits(page, 2)`: at least two digits.
    pub format: String,
    pub start: u32,
    pub step: u32,
    /// Only devices whose main function is on these pages (indices); empty = all.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub pages: Vec<usize>,
    /// Only these identifying letters (e.g. `K`, `Q`); empty = all.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub letters: Vec<String>,
    /// Terminal strips, plugs and PLC cards keep their tags.
    pub skip_terminals: bool,
    /// Only the devices whose tag is to be numbered later (`-K1?`), terminal strips, plugs and PLC cards too; all
    /// others keep their tags.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub only_open: bool,
    /// The devices without a tag get one too ([`untagged`]), also with [`Self::only_open`].
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub untagged: bool,
    /// The devices numbered with PLC data keep their tags.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub keep_plc: bool,
    /// Counts row by row (left to right, then down) instead of column by column.
    pub by_rows: bool,
    /// Only these devices, by tag; empty = all.
    #[serde(skip_serializing_if = "BTreeSet::is_empty")]
    pub devices: BTreeSet<String>,
    /// Only the devices of this structure and of what lies below it, as entered ([`Dt::filter`]); empty = all.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub structure: String,
    /// One counter for the devices of different identifying letters (`-K1`, `-KT2`) instead of one per letter.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub group: bool,
    /// Tags given by hand in the preview, by the tag of the device, in place of the one the numbering gives. The other
    /// devices are counted as without them.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub tags: BTreeMap<String, String>,
}

impl Default for DeviceNumbering {
    fn default() -> Self {
        DeviceNumbering {
            format: DEVICE_FORMATS[0].0.into(),
            start: 1,
            step: 1,
            pages: Vec::new(),
            letters: Vec::new(),
            skip_terminals: true,
            by_rows: false,
            only_open: false,
            untagged: false,
            keep_plc: false,
            devices: BTreeSet::new(),
            structure: String::new(),
            group: false,
            tags: BTreeMap::new(),
        }
    }
}

pub use crate::structure::letters_of;

/// Where a device is numbered from: its first main function, otherwise its first
/// other function (terminal, PLC point …), otherwise its first auxiliary function.
fn anchor(prj: &Project, idx: &Index, tag: &str, by_rows: bool) -> Option<Loc> {
    let d = idx.devices.get(tag)?;
    let first = |v: &[Loc]| v.iter().min_by_key(|l| key(prj, l.page, l.pos, by_rows)).copied();
    first(&d.mains).or_else(|| first(&d.others)).or_else(|| first(&d.auxs))
}

/// Schematic order: page, column, top to bottom, left to right; by rows: page, row, left to right, top to bottom.
type Order = (usize, usize, i64, i64);

fn key(prj: &Project, page: usize, pos: P, by_rows: bool) -> Order {
    let frame = crate::frame::of_page(prj, page);
    let (x, y) = ((pos.x * 10.0) as i64, (pos.y * 10.0) as i64);
    if by_rows {
        return (page, frame.row_index(pos), x, y);
    }
    (page, frame.column_index(pos), y, x)
}

/// Where a device to number stands, and its main function when it has no tag.
struct Place {
    page: usize,
    pos: P,
    untagged: Option<Untagged>,
}

/// The main function of a device without a tag: its id, its letters and the structure it gets.
struct Untagged {
    id: u64,
    letter: String,
    scope: Dt,
}

/// The main functions without a tag on the analysed pages, by page index and id: devices whose tag is still to be
/// given. One drawn without a tag on a single-line or overview page is none.
pub fn untagged(prj: &Project) -> Vec<(usize, u64)> {
    let on = |(i, pg): (usize, &'_ crate::model::Page)| pg.symbols.iter().filter(|s| s.tag.is_empty() && !s.auxiliary && !s.is_cable_symbol() && crate::placements::draws_main(prj, s) && !letter_of(prj, s).is_empty()).map(|s| (i, s.id)).collect::<Vec<_>>();
    prj.pages.iter().enumerate().filter(|(_, pg)| prj.analysed(pg)).flat_map(on).collect()
}

fn letter_of(prj: &Project, s: &crate::model::SymbolInst) -> String {
    prj.symbol(&s.sym).map(|d| crate::letter_codes::letter(prj, &d)).unwrap_or_default()
}

/// A device a run numbers.
#[derive(Clone, Debug, PartialEq)]
pub struct PlannedDevice {
    /// Empty for a device without a tag ([`Self::untagged`]).
    pub old: String,
    /// The same as `old` when the device has its number already.
    pub new: String,
    /// Why the device cannot get the tag `new`: it is none, or another device has it then too.
    pub problem: Option<String>,
    /// The page (index) and the id of the main function of a device without a tag.
    pub untagged: Option<(usize, u64)>,
}

/// The new tags of the devices the settings cover: (old, new), only changed ones, in
/// schematic order; the old one of a device without a tag is empty (see [`device_plan`]).
pub fn plan_devices(prj: &Project, opts: &DeviceNumbering) -> Vec<(String, String)> {
    device_plan(prj, opts).into_iter().filter(|d| d.new != d.old).map(|d| (d.old, d.new)).collect()
}

/// The devices the settings cover with their new tags, in schematic order. Devices with a function on a
/// released page are left out; a format or a structure that cannot be read ([`TagFormat::parse`],
/// [`Dt::filter`]) covers none. A device without a tag is none of [`DeviceNumbering::devices`].
pub fn device_plan(prj: &Project, opts: &DeviceNumbering) -> Vec<PlannedDevice> {
    let (Ok(format), Ok(within)) = (TagFormat::parse(&opts.format), Dt::filter(&opts.structure)) else { return Vec::new() };
    let idx = Index::build(prj);
    let locked: HashSet<&str> = prj.pages.iter().filter(|pg| pg.locked).flat_map(|pg| pg.symbols.iter().map(|s| s.tag.as_str())).collect();
    let from_plc: HashSet<&str> = if opts.keep_plc { prj.pages.iter().flat_map(|pg| &pg.symbols).filter(|s| crate::model::plc_hw::numbering::is_numbered(prj, s)).map(|s| s.tag.as_str()).collect() } else { HashSet::new() };
    let terminal = |tag: &str| {
        prj.strips.contains_key(tag)
            || prj.plugs.contains_key(tag)
            || prj.plc_cards.contains_key(tag)
            || idx.devices.get(tag).is_some_and(|d| d.mains.is_empty() && !d.others.is_empty())
    };
    let mut todo: Vec<(Order, String, Place)> = Vec::new();
    let mut keep: HashSet<String> = HashSet::new();
    // The letters of the devices that count with the others but keep their tags: their numbers are taken too.
    let mut beside: BTreeSet<String> = BTreeSet::new();
    for tag in idx.devices.keys() {
        let dt = Dt::parse(tag);
        let letters = letters_of(&dt.name).filter(|l| opts.letters.is_empty() || opts.letters.iter().any(|x| x.eq_ignore_ascii_case(l)));
        let covered = anchor(prj, &idx, tag, opts.by_rows).filter(|l| {
            letters.is_some()
                && (opts.pages.is_empty() || opts.pages.contains(&l.page))
                && (opts.devices.is_empty() || opts.devices.contains(tag))
                && within.as_ref().is_none_or(|w| w.accepts(&dt))
                && !locked.contains(tag.as_str())
                && !from_plc.contains(tag.as_str())
                && (!opts.only_open || structure::is_open_tag(tag))
                && !(opts.skip_terminals && !opts.only_open && terminal(tag))
        });
        match covered {
            Some(l) => todo.push((key(prj, l.page, l.pos, opts.by_rows), tag.clone(), Place { page: l.page, pos: l.pos, untagged: None })),
            None => {
                if opts.group && !(opts.skip_terminals && terminal(tag)) {
                    beside.extend(letters);
                }
                keep.insert(tag.clone());
            }
        }
    }
    // Cables and harnesses share the tag space, devices that are not placed (or not
    // on analysed pages) keep their tags.
    keep.extend(prj.cables.iter().map(|c| c.tag.clone()));
    keep.extend(prj.harnesses.iter().map(|h| h.tag.clone()));
    let moving: HashSet<&str> = todo.iter().map(|t| t.1.as_str()).collect();
    keep.extend(prj.unplaced_tags().filter(|t| !moving.contains(t)).map(String::from));
    keep.extend(prj.all_tags().into_iter().filter(|t| !moving.contains(t.as_str())));
    let bare = if opts.untagged && opts.devices.is_empty() { untagged(prj) } else { Vec::new() };
    for (page, id) in bare.into_iter().filter(|(page, _)| !prj.pages[*page].locked && (opts.pages.is_empty() || opts.pages.contains(page))) {
        let Some(s) = prj.pages[page].symbols.iter().find(|s| s.id == id) else { continue };
        let letter = letter_of(prj, s);
        let kind = prj.symbol(&s.sym).map_or(structure::schemes::DeviceKind::General, |d| crate::device_kinds::of_new(&d));
        let scope = prj.naming_scope(kind, &prj.pages[page], s.pos);
        if (opts.letters.is_empty() || opts.letters.iter().any(|x| x.eq_ignore_ascii_case(&letter))) && within.as_ref().is_none_or(|w| w.accepts(&scope)) {
            todo.push((key(prj, page, s.pos, opts.by_rows), String::new(), Place { page, pos: s.pos, untagged: Some(Untagged { id, letter, scope }) }));
        }
    }
    todo.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
    // Counted in u64: a start near the largest u32 cannot overflow.
    let step = u64::from(opts.step.max(1));
    let mut counters: BTreeMap<String, u64> = BTreeMap::new();
    let mut used = keep.clone();
    let mut out: Vec<PlannedDevice> = Vec::new();
    for (_, tag, loc) in todo {
        let (dt, letter) = match &loc.untagged {
            Some(u) => (u.scope.clone(), u.letter.clone()),
            None => {
                let dt = Dt::parse(&tag);
                let letter = letters_of(&dt.name).unwrap_or_default();
                (dt, letter)
            }
        };
        let frame = crate::frame::of_page(prj, loc.page);
        // The rung of a ladder frame numbered after the page names the page itself.
        let page = if crate::frame::rungs_name_page(prj, loc.page) { "" } else { prj.pages[loc.page].name.as_str() };
        let (column, row) = (crate::frame::column_of(prj, loc.page, loc.pos), frame.row_of(loc.pos));
        let filled = format.fill(&letter, page, &column, &row);
        let base = filled.head;
        let make = |dt: &Dt, name: String| Dt { name: format!("-{name}"), ..dt.clone() }.tag();
        let numbered = |letter: &str, n: u64| {
            let f = format.fill(letter, page, &column, &row);
            f.counter.map(|(digits, after)| make(&dt, format!("{}{n:0digits$}{after}", f.head)))
        };
        let new = if let Some((digits, after)) = filled.counter {
            // The counter of a group is the one of the format without the letters.
            let shared = opts.group.then(|| format.fill("", page, &column, &row)).and_then(|f| Some((f.head, f.counter?.1)));
            let (head, tail) = shared.as_ref().map_or((&base, &after), |(head, tail)| (head, tail));
            let c = counters.entry(format!("{}{head}{{n}}{tail}", dt.structure())).or_insert(opts.start.into());
            loop {
                let n = *c;
                let t = make(&dt, format!("{base}{n:0digits$}{after}"));
                *c += step;
                if !used.contains(&t) && !beside.iter().any(|l| numbered(l, n).is_some_and(|t| keep.contains(&t))) {
                    break t;
                }
            }
        } else {
            let plain = make(&dt, base.clone());
            if used.contains(&plain) {
                (2..).map(|k| make(&dt, format!("{base}.{k}"))).find(|t| !used.contains(t)).unwrap_or(plain)
            } else {
                plain
            }
        };
        used.insert(new.clone());
        let new = opts.tags.get(&tag).filter(|_| loc.untagged.is_none()).map_or(new, |own| own.trim().to_string());
        out.push(PlannedDevice { old: tag, new, problem: None, untagged: loc.untagged.map(|u| (loc.page, u.id)) });
    }
    if out.iter().any(|d| opts.tags.contains_key(&d.old)) {
        mark_problems(&mut out, &keep, &opts.tags);
    }
    out
}

/// Marks the devices of `plan` whose new tag is none or is one of `keep` or of another device of the plan. Only tags
/// given by hand (`own`) can be so: the numbering gives each once.
fn mark_problems(plan: &mut [PlannedDevice], keep: &HashSet<String>, own: &BTreeMap<String, String>) {
    let mut times: HashMap<String, usize> = HashMap::new();
    for d in plan.iter() {
        *times.entry(d.new.clone()).or_default() += 1;
    }
    for d in plan {
        let wrong = if own.contains_key(&d.old) && d.new != d.old { ops::check_renamed_tag(&d.old, &d.new).err() } else { None };
        d.problem = wrong
            .or_else(|| keep.contains(&d.new).then(|| tr_fmt!("Device {} already exists", d.new)))
            .or_else(|| (times[&d.new] > 1).then(|| tr_fmt!("Two devices of this run would get the tag {}", d.new)));
    }
}

/// The devices and cables whose tags are still to be numbered, in natural order, each with the page and the id of its
/// first symbol.
pub fn open_tags(prj: &Project) -> Vec<(String, Option<(usize, u64)>)> {
    let places: BTreeMap<&str, (usize, u64)> = prj.pages.iter().enumerate().rev().flat_map(|(i, pg)| pg.symbols.iter().rev().map(move |s| (s.tag.as_str(), (i, s.id)))).collect();
    let mut tags: Vec<String> = prj.all_tags().into_iter().chain(prj.unplaced_tags().map(String::from)).chain(prj.cables.iter().map(|c| c.tag.clone())).filter(|t| structure::is_open_tag(t)).collect();
    tags.sort_by(|a, b| crate::model::natural_cmp(a, b));
    tags.dedup();
    tags.into_iter().map(|tag| (tag.clone(), places.get(tag.as_str()).copied())).collect()
}

/// Renumbers the devices (see [`device_plan`]); returns the renamed ones. Every new tag is
/// marked as given automatically, but for those given by hand. A plan with a problem renames none.
pub fn renumber_devices(prj: &mut Project, opts: &DeviceNumbering) -> Vec<(String, String)> {
    let mut plan = device_plan(prj, opts);
    if plan.iter().any(|d| d.problem.is_some()) {
        return Vec::new();
    }
    plan.retain(|d| d.new != d.old);
    // Through temporary tags, so that swapped tags do not merge two devices.
    for (i, p) in plan.iter().enumerate().filter(|(_, p)| p.untagged.is_none()) {
        ops::rename_device(prj, &p.old, &format!("\u{1}{i}"));
    }
    for (i, p) in plan.iter().enumerate() {
        match p.untagged {
            Some((page, id)) => {
                // Its further placements show the same device.
                let shows = |s: &crate::model::SymbolInst| s.id == id || s.is_placement() && s.function == id;
                let pages: Vec<usize> = (0..prj.pages.len()).filter(|i| *i == page || prj.pages[*i].symbols.iter().any(shows)).collect();
                for i in pages {
                    prj.pages[i].symbols.iter_mut().filter(|s| shows(s)).for_each(|s| s.set_tag(p.new.clone()));
                }
            }
            None => ops::rename_device(prj, &format!("\u{1}{i}"), &p.new),
        }
        if p.untagged.is_some() || !opts.tags.contains_key(&p.old) {
            prj.numbering.record(DEVICE, &p.new, &p.new, None);
        }
    }
    plan.into_iter().map(|p| (p.old, p.new)).collect()
}

/// Settings of the page numbering.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PageNumbering {
    pub start: u32,
    pub step: u32,
    /// Counting starts again on every page whose structure differs from the page
    /// before.
    pub per_structure: bool,
    /// Pages with a suffix (`3.a`, `3.1`) stay sub-pages of the page before.
    pub subpages: bool,
    /// The sub-pages of a page are counted from 1 again, as the project names them ([`crate::subpages::style`]).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub count_subpages: bool,
    /// The pages keep the distances between their numbers, the lowest gets [`Self::start`]; no step then.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub keep_interval: bool,
    /// The text around the number of a page stays (`E12b`: `E5b`), and a page without a number keeps its name.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub keep_text: bool,
    /// The sections are numbered 1, 2, 3 … on every level first.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub sections: bool,
    /// Only these pages (indices); empty = all.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub pages: Vec<usize>,
    /// Names given by hand in the preview, by the id of the page, in place of the one the numbering gives. The pages
    /// after it are counted as without it.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub names: BTreeMap<u64, String>,
}

impl PageNumbering {
    /// The name the page at row `i` is given by hand: none for a released page or one that is not numbered.
    pub fn corrected(&self, prj: &Project, i: usize) -> Option<&str> {
        let page = prj.pages.get(i).filter(|p| !p.locked && (self.pages.is_empty() || self.pages.contains(&i)))?;
        self.names.get(&page.id).map(|n| n.trim())
    }
}

/// The names given by hand that are none: the page and why.
pub fn name_errors(prj: &Project, opts: &PageNumbering) -> Vec<(usize, PageNameError)> {
    let own = (0..prj.pages.len()).filter(|_| !opts.names.is_empty()).filter_map(|i| Some((i, opts.corrected(prj, i)?)));
    own.filter_map(|(i, name)| page_name::form(prj, name).err().map(|e| (i, e))).collect()
}

impl Default for PageNumbering {
    fn default() -> Self {
        PageNumbering { start: 1, step: 1, per_structure: false, subpages: true, count_subpages: false, keep_interval: false, keep_text: false, sections: false, pages: Vec::new(), names: BTreeMap::new() }
    }
}

/// The text before the number of a page name, the number and the text after it; all of it before without a number.
fn around_number(name: &str) -> (&str, Option<u64>, &str) {
    let Some(at) = name.find(|c: char| c.is_ascii_digit()) else { return (name, None, "") };
    let end = name[at..].find(|c: char| !c.is_ascii_digit()).map_or(name.len(), |n| at + n);
    match name[at..end].parse() {
        Ok(n) => (&name[..at], Some(n), &name[end..]),
        Err(_) => (name, None, ""),
    }
}

/// The pages a numbering counts, in runs that each start at [`PageNumbering::start`]: a section, and per structure
/// the pages of one designation that follow each other.
fn page_runs(prj: &Project, opts: &PageNumbering) -> Vec<Vec<usize>> {
    let mut runs: Vec<Vec<usize>> = Vec::new();
    let mut before: Option<(String, u64)> = None;
    for (i, pg) in prj.pages.iter().enumerate().filter(|(i, _)| opts.pages.is_empty() || opts.pages.contains(i)) {
        let here = (prj.page_designation(pg), sections::of_page(prj, i));
        match runs.last_mut().filter(|_| before.as_ref().is_some_and(|b| b.1 == here.1 && (!opts.per_structure || b.0 == here.0))) {
            Some(run) => run.push(i),
            None => runs.push(vec![i]),
        }
        before = Some(here);
    }
    runs
}

/// New page names: (page index, new name) of the pages that change. Released pages
/// keep their name.
pub fn plan_pages(prj: &Project, opts: &PageNumbering) -> Vec<(usize, String)> {
    let (start, step) = (u64::from(opts.start), u64::from(opts.step.max(1)));
    let renumbered = if opts.sections { sections::renumbered(prj) } else { Default::default() };
    let mut out = Vec::new();
    for run in page_runs(prj, opts) {
        let section = sections::of_page(prj, run[0]);
        let prefix = match renumbered.get(&section) {
            Some(full) => sections::prefix_of(prj, full),
            None => sections::prefix(prj, section),
        };
        let parts = |i: usize| {
            let (main, suffix) = sections::local_name(prj, i).split_once('.').unwrap_or((sections::local_name(prj, i), ""));
            (main, Some(suffix).filter(|x| !x.is_empty()))
        };
        let lowest = run.iter().filter(|&&i| i == run[0] || parts(i).1.is_none()).filter_map(|&i| around_number(parts(i).0).1).min();
        // The main page before (its new name), its new number, the names of its sub-pages.
        let mut main_name: Option<String> = None;
        let mut last: Option<u64> = None;
        let mut below: Vec<String> = Vec::new();
        // Sub-pages that became pages push the ones after them on.
        let mut pushed = 0;
        for i in run {
            let (main, suffix) = parts(i);
            let sub = suffix.filter(|_| opts.subpages);
            let (head, number, tail) = around_number(main);
            if sub.is_none() || main_name.is_none() {
                if number.is_none() && opts.keep_text {
                    // Its name is a text; sub-pages after it are its own.
                    main_name = Some(main.to_string());
                } else {
                    let next = match (number, lowest) {
                        _ if opts.keep_interval && suffix.is_some() && sub.is_none() && last.is_some() => {
                            pushed += 1;
                            last.map_or(start, |n| n.saturating_add(1))
                        }
                        (Some(n), Some(lowest)) if opts.keep_interval => start.saturating_add(n.saturating_sub(lowest)).saturating_add(pushed),
                        _ => last.map_or(start, |n| n.saturating_add(if opts.keep_interval { 1 } else { step })),
                    };
                    last = Some(next);
                    main_name = Some(if opts.keep_text { format!("{head}{next}{tail}") } else { next.to_string() });
                }
                below.clear();
            }
            let base = main_name.as_deref().unwrap_or_default();
            let name = match sub {
                Some(_) if opts.count_subpages => {
                    let next = crate::subpages::next(crate::subpages::style(prj), &below);
                    below.push(next.clone());
                    format!("{prefix}{base}.{next}")
                }
                Some(suffix) => format!("{prefix}{base}.{suffix}"),
                None => format!("{prefix}{base}"),
            };
            let pg = &prj.pages[i];
            let name = opts.corrected(prj, i).map_or(name, String::from);
            if name != pg.name && !pg.locked {
                out.push((i, name));
            }
        }
    }
    out
}

/// The names of all pages after a numbering, of those that keep theirs too.
pub fn page_names(prj: &Project, opts: &PageNumbering) -> Vec<String> {
    let mut names: Vec<String> = prj.pages.iter().map(|p| p.name.clone()).collect();
    for (i, name) in plan_pages(prj, opts) {
        names[i] = name;
    }
    names
}

/// The pages a numbering would give a full name (designation and name) another page has then too: the page that
/// gets the name and the first other one that has it, one released or not chosen, or renamed as well. Pages that share
/// a full name already and keep it are no clash of the numbering.
pub fn page_clashes(prj: &Project, opts: &PageNumbering) -> Vec<(usize, usize)> {
    let mut names: Vec<String> = if opts.sections {
        // The sections rename the pages that are not chosen as well.
        let mut trial = prj.clone();
        sections::renumber(&mut trial);
        trial.pages.iter().map(|p| p.name.clone()).collect()
    } else {
        prj.pages.iter().map(|p| p.name.clone()).collect()
    };
    for (i, name) in plan_pages(prj, opts) {
        names[i] = name;
    }
    // One given by hand that is the name of today is in no plan, but the sections would have changed it.
    for (i, name) in names.iter_mut().enumerate().filter(|_| !opts.names.is_empty()) {
        if let Some(own) = opts.corrected(prj, i) {
            *name = own.to_string();
        }
    }
    let mut at: HashMap<(String, &str), Vec<usize>> = HashMap::new();
    for (i, (pg, name)) in prj.pages.iter().zip(&names).enumerate() {
        at.entry((prj.page_designation(pg), name.as_str())).or_default().push(i);
    }
    let mut clashes: Vec<(usize, usize)> = at.values().filter(|same| same.len() > 1)
        .flat_map(|same| same.iter().filter(|&&i| names[i] != prj.pages[i].name).map(|&i| (i, *same.iter().find(|&&j| j != i).expect("more than one"))))
        .collect();
    clashes.sort_unstable();
    clashes
}

/// Renumbers the pages (and the sections, see [`sections::renumber`]); returns how
/// many pages were renamed. The new name of each is marked as given automatically.
pub fn renumber_pages(prj: &mut Project, opts: &PageNumbering) -> usize {
    let before: Vec<String> = prj.pages.iter().map(|p| p.name.clone()).collect();
    if opts.sections {
        sections::renumber(prj);
    }
    for (i, name) in plan_pages(prj, opts) {
        prj.pages[i].name = name;
    }
    let renamed: Vec<usize> = (0..before.len()).filter(|&i| prj.pages[i].name != before[i]).collect();
    renamed.iter().for_each(|&i| prj.page_number_given(i));
    renamed.len()
}

#[cfg(test)]
mod tests;
