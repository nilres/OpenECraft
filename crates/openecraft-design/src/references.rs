//! Live function references shared by property fields, drawing and extension queries.

pub mod external;

use crate::index::{DeviceEntry, Index, Loc, PlugPins};
use crate::model::{CableDef, ContactImageForm, ContactImagePlace, Project, SymbolInst, DEFAULT_INTERRUPTION_TEXT};
use crate::netlist::PinRef;
use crate::representation;
use openecraft_i18n::{tr, tr_fmt};
use crate::symbols::{BlockRow, ContactKind, Func, PinKind, Prim, SymbolDef};
use std::cell::OnceCell;

pub const PROPERTY: &str = crate::properties::CROSS_REFERENCES;

/// The cross reference text of an interruption point that differs from the project's
/// ([`crate::model::CrossRefs::interruption_text`]).
pub const TEXT_PROPERTY: &str = "function.cross_reference_text";

/// Whether an interruption point is incoming or outgoing in the chain of
/// [`crate::model::InterruptionMode::Chain`]: `Incoming`, `Outgoing`, or none to take it from
/// the direction of its arrow.
pub const DIRECTION_PROPERTY: &str = "function.interruption_direction";

/// An interruption point that is the source of a star for its name, whatever
/// [`crate::model::InterruptionMode`] the project has: it refers to all other points of the
/// name and they refer to it.
pub const STAR_PROPERTY: &str = "function.interruption_star";

/// The points of `all` that [`STAR_PROPERTY`] makes the source of a star, in the same order.
/// Read from the rows of the property alone: a name can have a point on every page.
pub fn star_sources(prj: &Project, all: &[Loc]) -> Vec<Loc> {
    let Some(d) = crate::properties::def(prj, STAR_PROPERTY) else { return Vec::new() };
    let star = |l: &&Loc| prj.property_rows.get(l.sym_id, d.id, 0) == Some(&crate::model::prop_value::PropValue::Bool(true));
    all.iter().filter(star).copied().collect()
}

/// The direction an interruption point is given by [`DIRECTION_PROPERTY`]: `Some(true)`
/// outgoing, `Some(false)` incoming, `None` from its arrow.
pub fn chain_direction(prj: &Project, symbol: &SymbolInst) -> Option<bool> {
    let value = symbol.own(prj, DIRECTION_PROPERTY)?;
    let value = value.trim();
    if value.eq_ignore_ascii_case("outgoing") {
        Some(true)
    } else if value.eq_ignore_ascii_case("incoming") {
        Some(false)
    } else {
        None
    }
}

/// Puts the interruption points `ids`, all of one name, in this order for the pairs, the star
/// and the chain of [`crate::model::InterruptionMode`], the other points of the name after them.
/// An empty list of a name takes the order by hand away ([`clear_order`]).
pub fn set_order(prj: &mut Project, ids: &[u64]) -> Result<(), String> {
    let key = |id: u64| {
        let s = prj.pages.iter().flat_map(|p| &p.symbols).find(|s| s.id == id)?;
        let def = prj.symbol(&s.sym)?;
        (s.func(&def) == Func::Interruption).then(|| s.interruption_key())
    };
    let mut name = None;
    for &id in ids {
        let of = key(id).ok_or_else(|| tr_fmt!("No interruption point with id {}", id))?;
        if name.get_or_insert_with(|| of.clone()) != &of {
            return Err(tr("The interruption points do not have the same name").to_string());
        }
    }
    let Some(name) = name else { return Ok(()) };
    if ids.iter().collect::<std::collections::HashSet<_>>().len() != ids.len() {
        return Err(tr("An interruption point is named twice").to_string());
    }
    clear_order(prj, &name);
    let keys = openecraft_model::sort_key::spread(ids.len());
    for s in prj.pages.iter_mut().flat_map(|p| &mut p.symbols) {
        if let Some(i) = ids.iter().position(|id| *id == s.id) {
            s.sort_key.clone_from(&keys[i]);
        }
    }
    Ok(())
}

/// Gives the interruption points `ids` the name `name`. They come after those with an order by hand of that name; what else
/// they have stays.
pub fn name_points(prj: &mut Project, ids: &[u64], name: &str) -> Result<(), String> {
    let symbols = prj.symbol_table();
    let is_point = |s: &crate::model::SymbolInst| symbols.get(&s.sym).is_some_and(|d| s.func(&d) == Func::Interruption);
    if let Some(id) = ids.iter().find(|id| !prj.pages.iter().flat_map(|p| &p.symbols).any(|s| s.id == **id && is_point(s))) {
        return Err(tr_fmt!("No interruption point with id {}", id));
    }
    for s in prj.pages.iter_mut().flat_map(|p| &mut p.symbols).filter(|s| ids.contains(&s.id) && s.label != name) {
        s.label = name.to_string();
        s.sort_key.clear();
    }
    Ok(())
}

/// Gives the interruption points `ids` the name of the point `like` and the data it has: its function text and its
/// properties but those that say how it is drawn or sorted and that it is the source of a star.
pub fn take_over_point(prj: &mut Project, ids: &[u64], like: u64) -> Result<(), String> {
    use crate::properties::{keys_of, put, set, Object};
    let found = prj.pages.iter().flat_map(|p| &p.symbols).find(|s| s.id == like).map(|s| (s.label.clone(), prj.function_of(s).function_text.clone()));
    let (name, text) = found.ok_or_else(|| tr_fmt!("No interruption point with id {}", like))?;
    let drawn = [STAR_PROPERTY, DIRECTION_PROPERTY, TEXT_PROPERTY, DISPLAY_PROPERTY];
    let from = prj.pages.iter().flat_map(|p| &p.symbols).find(|s| s.id == like);
    let keys: Vec<String> = keys_of(prj, &Object::Function(like), false, true).into_iter().map(|k| k.0).filter(|k| !drawn.contains(&k.as_str())).collect();
    let values: Vec<(String, String)> = keys.into_iter().filter_map(|k| Some((from?.own(prj, &k)?.into_owned(), k))).map(|(v, k)| (k, v)).collect();
    let ids: Vec<u64> = ids.iter().copied().filter(|id| *id != like).collect();
    name_points(prj, &[ids.as_slice(), &[like]].concat(), &name)?;
    for id in &ids {
        set(prj, &Object::Function(*id), "function.function_text", &text)?;
        for (key, value) in &values {
            put(prj, &Object::Function(*id), key, value);
        }
    }
    Ok(())
}

/// Takes the order by hand of the interruption points of a name away: schematic order again.
pub fn clear_order(prj: &mut Project, name: &str) {
    let symbols = prj.symbol_table();
    for s in prj.pages.iter_mut().flat_map(|p| &mut p.symbols).filter(|s| !s.sort_key.is_empty()) {
        if symbols.get(&s.sym).is_some_and(|d| s.func(&d) == Func::Interruption) && s.interruption_key() == name {
            s.sort_key.clear();
        }
    }
}

/// The value of [`DIRECTION_PROPERTY`] of an outgoing or an incoming point.
pub fn direction_value(outgoing: bool) -> &'static str {
    if outgoing { "Outgoing" } else { "Incoming" }
}

/// A text typed as a cross reference of a function, in one or several lines before the automatic ones ([`manual`]).
pub const MANUAL_PROPERTY: &str = "function.manual_cross_reference";

/// Gives where the mounting layout pages of a project show each device, by its tag and in the order of the pages; `sym_id`
/// is the item of the layout. Only the crate that draws these pages knows it.
pub type PanelPlaces = fn(&Project) -> std::collections::HashMap<String, Vec<Loc>>;

static PANEL_PLACES: std::sync::OnceLock<PanelPlaces> = std::sync::OnceLock::new();

/// Lets the cross references find the places on mounting layout pages; the first one set stays.
pub fn set_panel_places(f: PanelPlaces) {
    let _ = PANEL_PLACES.set(f);
}

/// Where the mounting layout pages show the device `tag`; none while the project does not refer to them
/// ([`crate::model::CrossRefs::panel_places`]).
pub fn panel_places(prj: &Project, idx: &Index, tag: &str) -> Vec<Loc> {
    let Some(find) = PANEL_PLACES.get().filter(|_| prj.xref.panel_places && !tag.is_empty()) else { return Vec::new() };
    let mut kept = idx.panel_places.0.lock().unwrap_or_else(|e| e.into_inner());
    kept.entry(()).or_insert_with(|| find(prj)).get(tag).cloned().unwrap_or_default()
}

/// Keeps in `idx` where the device tag lists show each device, by its tag and in the order of the pages, unless it has the
/// places: `find` reads the reports, which the index knows nothing of. References that read an index without them name none.
pub fn keep_list_places(idx: &Index, find: impl FnOnce() -> std::collections::HashMap<String, Vec<Loc>>) {
    let kept = || idx.list_places.0.lock().unwrap_or_else(|e| e.into_inner());
    if kept().is_empty() {
        // Not while it is locked: a report can ask for cross references.
        let found = find();
        kept().entry(()).or_insert(found);
    }
}

/// Where the device tag lists show the device of `symbol`: at its main functions, and at its auxiliary ones where the
/// project wants it ([`crate::model::CrossRefs::device_lists`]).
fn list_places(prj: &Project, idx: &Index, def: &SymbolDef, symbol: &SymbolInst) -> Vec<Loc> {
    let wanted = match symbol.func(def) {
        Func::Main { .. } => prj.xref.device_lists,
        Func::Aux(_) | Func::Auxiliary => prj.xref.device_lists && prj.xref.device_lists_auxs,
        _ => false,
    };
    if !wanted || symbol.tag.is_empty() {
        return Vec::new();
    }
    let kept = idx.list_places.0.lock().unwrap_or_else(|e| e.into_inner());
    let places = kept.get(&()).and_then(|places| places.get(&symbol.tag)).into_iter().flatten();
    // A page deleted since the index was built is no longer there.
    places.filter(|l| l.page < prj.pages.len()).copied().collect()
}

/// The places of the main functions of the device `tag`, which a mounting layout page (`page_i`) refers to; none while the
/// project does not want them ([`crate::model::CrossRefs::panel_mains`]).
pub fn of_mounted(prj: &Project, idx: &Index, page_i: usize, tag: &str) -> Vec<Reference> {
    let Some(device) = idx.devices.get(tag).filter(|_| prj.xref.panel_mains && !tag.is_empty()) else { return Vec::new() };
    // A device drawn as a box alone, such as a PLC card, is found at its box.
    let places = if device.mains.is_empty() { &device.boxes } else { &device.mains };
    once(prj, page_i, &per_type(prj, places.iter()))
}

/// The references to `places`; places beside each other read the same and are named once.
fn once(prj: &Project, page_i: usize, places: &[&Loc]) -> Vec<Reference> {
    let mut shown: Vec<Reference> = Vec::new();
    for loc in places {
        let text = loc.reference_from(prj, page_i);
        if !shown.iter().any(|r| r.text == text) {
            shown.push(Reference { text, page: Some(loc.page), sym_id: loc.sym_id });
        }
    }
    shown
}

/// Whether a function shows its cross references: `Automatic`, `Never` or `Always`
/// (see [`Display`]); a function without a value takes its device's
/// ([`DEVICE_DISPLAY_PROPERTY`]).
pub const DISPLAY_PROPERTY: &str = "function.xref_display";

/// The [`DISPLAY_PROPERTY`] of every function of a device without a value of its own.
pub const DEVICE_DISPLAY_PROPERTY: &str = "device.xref_display";

/// The display switch of the cross references of a function.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Display {
    /// As the drawing decides: a function beside another one of its device leaves out
    /// the references that one shows.
    #[default]
    Automatic,
    /// No cross references.
    Never,
    /// Every cross reference, also those the function beside it shows.
    Always,
}

impl Display {
    pub const ALL: [Display; 3] = [Display::Automatic, Display::Never, Display::Always];

    /// The stored value.
    pub fn code(self) -> &'static str {
        match self {
            Display::Automatic => "Automatic",
            Display::Never => "Never",
            Display::Always => "Always",
        }
    }

    pub fn from_code(code: &str) -> Option<Display> {
        Display::ALL.into_iter().find(|d| d.code().eq_ignore_ascii_case(code.trim()))
    }
}

/// The display switch in effect at a function, as the property chain gives it: the value
/// of the function (its own, its function definition's, the project's), else the value of
/// its device (its own, the project's), else automatic.
pub fn display(prj: &Project, symbol: &SymbolInst) -> Display {
    let defaults = &prj.property_db.project_defaults;
    let code = |v: Option<&String>| v.and_then(|v| Display::from_code(v));
    let own = |v: Option<std::borrow::Cow<str>>| v.and_then(|v| Display::from_code(&v));
    own(symbol.own(prj, DISPLAY_PROPERTY))
        .or_else(|| crate::functions::of_symbol(prj, symbol).and_then(|f| code(f.defaults.get(DISPLAY_PROPERTY))))
        .or_else(|| code(defaults.get(DISPLAY_PROPERTY)))
        .or_else(|| own(prj.device_own(&symbol.tag, DEVICE_DISPLAY_PROPERTY)))
        .or_else(|| code(defaults.get(DEVICE_DISPLAY_PROPERTY)))
        .unwrap_or_default()
}

/// The references to functions of one representation type a function lists: with
/// [`crate::model::CrossRefs::first_only`] the first in schematic order, else all in
/// their order.
pub fn per_type<'a>(prj: &Project, locs: impl Iterator<Item = &'a Loc>) -> Vec<&'a Loc> {
    if prj.xref.first_only {
        locs.min_by_key(|l| l.order(prj)).into_iter().collect()
    } else {
        locs.collect()
    }
}

/// The cross references typed at a function ([`MANUAL_PROPERTY`]), one per line, leading nowhere. An interruption point
/// has none: its text is a pattern of its own ([`TEXT_PROPERTY`]).
pub fn manual(prj: &Project, def: &SymbolDef, symbol: &SymbolInst) -> Vec<Reference> {
    if symbol.func(def).is_interruption() {
        return Vec::new();
    }
    let Some(text) = symbol.own(prj, MANUAL_PROPERTY) else { return Vec::new() };
    prj.languages.shown(&text).lines().filter(|l| !l.trim().is_empty()).map(|l| Reference { text: l.trim_end().into(), page: None, sym_id: 0 }).collect()
}

/// The cross references a function shows: those typed, then the automatic ones ([`of_symbol`]), without these where its
/// display switch says never; what the drawing, the reference fields and `list_cross_references` show.
pub fn shown(prj: &Project, idx: &Index, page_i: usize, def: &SymbolDef, symbol: &SymbolInst) -> Vec<Reference> {
    let mut refs = manual(prj, def, symbol);
    if display(prj, symbol) != Display::Never {
        refs.extend(of_symbol(prj, idx, page_i, def, symbol));
    }
    refs
}

/// The auxiliary functions `auxs` of device `tag` in the order of its cross references
/// and contact image: first those its device definition has (the function templates of
/// its parts, matched by kind and designations, then by kind), in the order of the
/// definition; then the others by connection point designation, numeric ones first,
/// then alphanumeric ones (shorter first), then those without; equal ones keep their
/// order in `auxs` (schematic order).
pub fn aux_order(prj: &Project, tag: &str, auxs: &[Loc]) -> Vec<Loc> {
    let symbols: Vec<Option<&SymbolInst>> = auxs.iter().map(|l| prj.pages.get(l.page).and_then(|p| p.symbols.iter().find(|s| s.id == l.sym_id))).collect();
    let defined = definition_places(prj, tag, &symbols);
    let mut order: Vec<usize> = (0..auxs.len()).collect();
    order.sort_by_cached_key(|&i| (defined[i].unwrap_or(usize::MAX), designation_key(symbols[i].map(|s| s.pins.as_slice()).unwrap_or_default()), i));
    order.into_iter().map(|i| auxs[i]).collect()
}

/// The auxiliary functions of `device` its main function refers to and shows in its contact image, in [`aux_order`]:
/// one shown by a pair cross-reference is left out, its references go to that one (EPLAN).
pub fn main_auxs(prj: &Project, tag: &str, device: &DeviceEntry) -> Vec<Loc> {
    let mut auxs = aux_order(prj, tag, &device.auxs);
    auxs.retain(|l| pairs(prj, device, l.sym_id).is_empty());
    auxs
}

/// The pair cross-references of the function `function` of `device` ([`representation::pair_cross_reference`]).
pub fn pairs<'a>(prj: &Project, device: &'a DeviceEntry, function: u64) -> Vec<&'a Loc> {
    let pair = |l: &&Loc| prj.pages[l.page].symbols.iter().any(|s| s.id == l.sym_id && s.function == function && representation::placed_type(prj, l.page, s).key == "pair_cross_reference");
    device.overviews.iter().filter(pair).collect()
}

/// The place in the device definition of each of the auxiliary functions `symbols`, if it
/// has one.
fn definition_places(prj: &Project, tag: &str, symbols: &[Option<&SymbolInst>]) -> Vec<Option<usize>> {
    let mut places = vec![None; symbols.len()];
    let Some(device) = prj.devices.get(tag).filter(|d| !d.parts.is_empty() && symbols.len() > 1) else { return places };
    // The contacts the function templates of its parts define, as often as each part is
    // there, but no more often than there are functions to match.
    let most = u32::try_from(symbols.len()).unwrap_or(u32::MAX);
    // A variant defines the contacts of its base (roadmap 2.22), which the project holds with it.
    let find = |n: &str| prj.parts.iter().find(|p| p.number == n);
    let parts: Vec<_> = device.parts.iter().filter_map(|r| find(&r.number).map(|p| (openecraft_parts::variant::resolve(p, &find), r.quantity().min(most)))).collect();
    let templates: Vec<(ContactKind, Vec<String>)> = parts
        .iter()
        .flat_map(|(p, n)| (0..*n).flat_map(move |_| p.functions.iter()))
        .filter_map(|f| Some((template_contact(f.kind)?, f.pin_list())))
        .take(symbols.len().saturating_mul(64))
        .collect();
    let functions: Vec<Option<(ContactKind, &[String])>> =
        symbols.iter().map(|s| s.and_then(|s| Some((prj.symbol(&s.sym)?.contact_kind()?, s.pins.as_slice())))).collect();
    let mut used = vec![false; templates.len()];
    for same_pins in [true, false] {
        for (i, f) in functions.iter().enumerate() {
            let (Some((kind, pins)), None) = (f, places[i]) else { continue };
            let found = templates.iter().enumerate().position(|(t, (k, p))| !used[t] && k == kind && (!same_pins || p.as_slice() == *pins));
            if let Some(t) = found {
                used[t] = true;
                places[i] = Some(t);
            }
        }
    }
    places
}

/// The contact a function template of a part defines.
fn template_contact(kind: openecraft_parts::FnKind) -> Option<ContactKind> {
    use openecraft_parts::FnKind;
    Some(match kind {
        FnKind::No => ContactKind::No,
        FnKind::Nc => ContactKind::Nc,
        FnKind::Changeover => ContactKind::Changeover,
        FnKind::NoOnDelay => ContactKind::NoOnDelay,
        FnKind::NcOnDelay => ContactKind::NcOnDelay,
        FnKind::NoOffDelay => ContactKind::NoOffDelay,
        FnKind::NcOffDelay => ContactKind::NcOffDelay,
        FnKind::MainContacts3 | FnKind::MainContacts4 | FnKind::MainContact => ContactKind::MainNo,
        _ => return None,
    })
}

/// Sort key of the connection point designations of a function: its first one, numeric
/// before alphanumeric (by length, then text) before none.
fn designation_key(pins: &[String]) -> (u8, u64, usize, String) {
    match pins.iter().map(|p| p.trim()).find(|p| !p.is_empty()) {
        Some(d) if d.bytes().all(|b| b.is_ascii_digit()) => (0, d.parse().unwrap_or(u64::MAX), 0, String::new()),
        Some(d) => (1, 0, d.chars().count(), d.to_string()),
        None => (2, 0, 0, String::new()),
    }
}

/// The placeholders of the cross reference text of interruption points.
pub const PLACEHOLDERS: [&str; 7] = ["ref", "page", "column", "device", "device.short", "pin", "label"];

#[derive(Clone, Debug, PartialEq)]
pub struct Reference {
    pub text: String,
    pub page: Option<usize>,
    /// The symbol it leads to; 0 for a missing one and for a linked device of the other discipline.
    pub sym_id: u64,
}

impl Reference {
    fn missing() -> Reference {
        Reference { text: "?".into(), page: None, sym_id: 0 }
    }
}

/// The further placements of the function `function` of `device` in types that count for cross references (roadmap 2.19):
/// by type, then in schematic order; with [`crate::model::CrossRefs::first_only`] the first of each type.
pub fn placed<'a>(prj: &Project, device: &'a DeviceEntry, function: u64) -> Vec<&'a Loc> {
    // Each page once: a strip can have hundreds of overviews, and each of its functions asks in every frame.
    let mut pages: Vec<usize> = device.overviews.iter().map(|loc| loc.page).collect();
    pages.sort_unstable();
    pages.dedup();
    let mut found: Vec<(usize, &Loc)> = pages
        .into_iter()
        .flat_map(|page| prj.pages.get(page).into_iter().flat_map(|p| &p.symbols).filter(|s| s.is_placement() && s.function == function).map(move |s| (page, s)))
        .filter_map(|(page, s)| {
            let loc = device.overviews.iter().find(|loc| loc.page == page && loc.sym_id == s.id)?;
            let ty = representation::placed_type(prj, page, s);
            let at = representation::TYPES.iter().position(|t| t.key == ty.key)?;
            ty.counts_for_cross_reference.then_some((at, loc))
        })
        .collect();
    found.sort_by_cached_key(|(ty, loc)| (*ty, loc.order(prj)));
    if prj.xref.first_only {
        found.dedup_by_key(|(ty, _)| *ty);
    }
    found.into_iter().map(|(_, loc)| loc).collect()
}

/// Does the reference of `symbol` to `sym_id` on `page` join a function and one of its further placements?
pub fn joins_placement(prj: &Project, symbol: &SymbolInst, page: usize, sym_id: u64) -> bool {
    symbol.is_placement() || prj.pages[page].symbols.iter().any(|s| s.id == sym_id && s.is_placement())
}

/// An authored field replaces the automatic reference annotation.
pub fn has_field(def: &SymbolDef, symbol: &SymbolInst) -> bool {
    symbol.props.iter().any(|p| p.key == PROPERTY) || def.prims.iter().any(|p| matches!(p,
        Prim::PropertyBlock(block) if block.rows.iter().any(|row| matches!(row, BlockRow::Property(key) if key == PROPERTY))))
}

/// The I/O points of the device of a symbol by address, those without one last: what the properties of
/// [`crate::properties::io_point`] number. None for a function that is not the main one or an overview, and for a complete module ([`channel_text`]).
pub fn io_points<'a>(prj: &Project, idx: &'a Index, symbol: &SymbolInst) -> Vec<&'a Loc> {
    let mut points: Vec<(&str, &Loc)> = idx.devices.get(&symbol.tag).filter(|_| shows_io_points(prj, symbol)).into_iter()
        .flat_map(|d| &d.plc_points).map(|loc| (point_symbol(prj, loc).map_or("", |s| s.label.trim()), loc)).collect();
    points.sort_by(|a, b| a.0.is_empty().cmp(&b.0.is_empty()).then_with(|| crate::model::natural_cmp(a.0, b.0)));
    points.into_iter().map(|(_, loc)| loc).collect()
}

fn shows_io_points(prj: &Project, symbol: &SymbolInst) -> bool {
    !symbol.tag.is_empty() && prj.symbol(&symbol.sym).is_some_and(|def| def.plc_channels.is_empty() && matches!(symbol.func(&def), Func::Main { .. } | Func::Overview))
}

/// Whether the page is an overview page, whose symbols are no functions of the devices.
fn on_overview(prj: &Project, page: usize) -> bool {
    let page = &prj.pages[page];
    page.kind == crate::model::PageKind::Overview && prj.device_scope(page) == crate::model::page_types::DeviceScope::Overviews
}

/// The PLC connection points a point refers to (roadmap F07.5): one of the schematic to those on overview pages and the
/// reverse, with the same card, function definition and connection point designation. The address says nothing.
fn same_points<'a>(prj: &Project, idx: &'a Index, page_i: usize, symbol: &SymbolInst) -> Vec<&'a Loc> {
    if symbol.tag.is_empty() || symbol.pins.iter().all(|p| p.trim().is_empty()) {
        return Vec::new();
    }
    let others = if on_overview(prj, page_i) {
        idx.devices.get(&symbol.tag).map(|d| &d.plc_points)
    } else {
        idx.plc_overviews.get(&symbol.tag)
    };
    let definition = |s: &SymbolInst| crate::functions::of_symbol(prj, s).map(|d| d.key.clone());
    let own = definition(symbol);
    let same = |l: &&Loc| point_symbol(prj, l).is_some_and(|s| s.pins == symbol.pins && definition(s) == own);
    others.into_iter().flatten().filter(same).collect()
}

fn point_symbol<'a>(prj: &'a Project, loc: &Loc) -> Option<&'a SymbolInst> {
    prj.pages.get(loc.page)?.symbols.iter().find(|s| s.id == loc.sym_id)
}

/// The address or the comment of the n-th channel of a complete module, whose symbol has the channels itself: the
/// numbers follow the channels, so that one without an address keeps its place. `None` for another symbol.
fn channel_text(prj: &Project, symbol: &SymbolInst, base: &str, n: usize) -> Option<String> {
    use crate::properties::{IO_ADDRESS, IO_DESCRIPTION};
    let channels = prj.symbol(&symbol.sym)?.plc_channels.len();
    let field = match base {
        IO_ADDRESS => "address",
        IO_DESCRIPTION => "comment",
        _ => "",
    };
    (channels > 0).then(|| if n > channels || field.is_empty() { String::new() } else { crate::model::plc_hw::bindings::value(prj, symbol.id, n - 1, field).unwrap_or_default() })
}

/// What a property that shows an I/O point of the device ([`crate::properties::io_point`]) shows on page `page_i`: only
/// a location leads to a page. `None` for another key, an empty text without such a point.
pub fn io_reference(prj: &Project, idx: &Index, page_i: usize, symbol: &SymbolInst, key: &str) -> Option<Reference> {
    crate::properties::io_point(key)?;
    io_reference_of(prj, &io_points(prj, idx, symbol), page_i, symbol, key)
}

/// [`io_reference`] with the [`io_points`] of the symbol at hand: a card shows three texts for each of them.
pub fn io_reference_of(prj: &Project, points: &[&Loc], page_i: usize, symbol: &SymbolInst, key: &str) -> Option<Reference> {
    use crate::properties::{io_point, IO_ADDRESS, IO_LOCATION};
    let (base, n) = io_point(key)?;
    let plain = |text: String| Reference { text, page: None, sym_id: 0 };
    if let Some(text) = channel_text(prj, symbol, base, n) {
        return Some(plain(text));
    }
    let Some((loc, s)) = points.get(n - 1).and_then(|loc| Some((*loc, point_symbol(prj, loc)?))) else { return Some(plain(String::new())) };
    Some(match base {
        IO_ADDRESS => plain(s.label.clone()),
        IO_LOCATION => Reference { text: loc.reference_from(prj, page_i), page: Some(loc.page), sym_id: loc.sym_id },
        _ => plain(crate::properties::shown_function_text(prj, loc.page, s).to_owned()),
    })
}

/// The I/O points whose location the graphics of the symbol show (`function.io_location[n]`).
fn located_points(prj: &Project, idx: &Index, def: &SymbolDef, symbol: &SymbolInst) -> Vec<u64> {
    let shown: Vec<usize> = def.prims.iter().filter_map(|prim| if let Prim::PropertyBlock(block) = prim.plain() { Some(&block.rows) } else { None }).flatten()
        .filter_map(|row| if let BlockRow::Property(key) = row { crate::properties::io_point(key) } else { None })
        .filter(|(base, _)| *base == crate::properties::IO_LOCATION).map(|(_, n)| n - 1).collect();
    if shown.is_empty() {
        return Vec::new();
    }
    let points = io_points(prj, idx, symbol);
    shown.into_iter().filter_map(|i| points.get(i).map(|loc| loc.sym_id)).collect()
}

/// The cross references in the tag block of a symbol ([`shown`]): the contacts of a coil are in its contact image,
/// an interruption point writes its own beside it and the graphics of a card can show the locations of its points.
pub fn in_tag_block(prj: &Project, idx: &Index, page_i: usize, def: &SymbolDef, symbol: &SymbolInst) -> Vec<Reference> {
    if has_field(def, symbol) || symbol.func(def) == Func::Interruption {
        return Vec::new();
    }
    let mut shown = manual(prj, def, symbol);
    if display(prj, symbol) == Display::Never {
        return shown;
    }
    // A device whose contact image is switched off lists its contacts instead.
    let contacts = !matches!(symbol.func(def), Func::Main { mirror: true }) || symbol.contact_image_place == Some(ContactImagePlace::None);
    let located = located_points(prj, idx, def, symbol);
    let mut refs = references(prj, idx, page_i, def, symbol, contacts);
    refs.retain(|r| !located.contains(&r.sym_id));
    shown.append(&mut refs);
    shown
}

/// References follow the current device index, section names and reference settings.
pub fn of_symbol(prj: &Project, idx: &Index, page_i: usize, def: &SymbolDef, symbol: &SymbolInst) -> Vec<Reference> {
    references(prj, idx, page_i, def, symbol, true)
}

/// [`of_symbol`]; without `contacts` the main function of a device leaves out its contacts
/// and the other functions its contact image shows ([`in_contact_image`]), keeping the rest, PLC points and boxes.
fn references(prj: &Project, idx: &Index, page_i: usize, def: &SymbolDef, symbol: &SymbolInst, contacts: bool) -> Vec<Reference> {
    let mut refs = all_references(prj, idx, page_i, def, symbol, contacts);
    // Only functions are chosen by their representation types: an interruption point refers to its counterparts.
    if !prj.xref.unreferred.is_empty() && !symbol.func(def).is_interruption() {
        let own = representation::placed_type(prj, page_i, symbol);
        refs.retain(|r| {
            let target = r.page.and_then(|page| Some((page, prj.pages.get(page)?.symbols.iter().find(|s| s.id == r.sym_id)?)));
            target.is_none_or(|(page, s)| representation::refers(prj, own, representation::placed_type(prj, page, s)))
        });
    }
    external::add(prj, symbol, contacts, &mut refs);
    refs
}

/// [`references`] between all representation types.
fn all_references(prj: &Project, idx: &Index, page_i: usize, def: &SymbolDef, symbol: &SymbolInst, contacts: bool) -> Vec<Reference> {
    let mut refs = Vec::new();
    let mut add = |loc: &Loc| {
        if loc.sym_id != symbol.id { refs.push(Reference { text: loc.reference_from(prj, page_i), page: Some(loc.page), sym_id: loc.sym_id }); }
    };
    if let Some((page, f)) = prj.function_place(symbol).filter(|_| !symbol.tag.is_empty()) {
        add(&Loc { page, sym_id: f.id, pos: f.pos });
        return refs;
    }
    let device = idx.devices.get(&symbol.tag).filter(|_| !symbol.tag.is_empty());
    match symbol.func(def) {
        // A contact shown by a pair cross-reference refers to it alone, below.
        Func::Aux(_) | Func::Auxiliary if device.is_some_and(|d| !pairs(prj, d, symbol.id).is_empty()) => {}
        Func::Aux(_) | Func::Auxiliary => {
            if let Some(device) = device.filter(|d| !d.mains.is_empty()) {
                for loc in per_type(prj, device.mains.iter()) { add(loc); }
            } else { refs.push(Reference::missing()); }
        }
        Func::Overview => {
            if let Some(device) = device { for loc in per_type(prj, device.mains.iter()) { add(loc); } }
        }
        Func::Plc => {
            let same = same_points(prj, idx, page_i, symbol);
            // A point on an overview page leads to its point in the schematic, one without to its card.
            let overview = on_overview(prj, page_i);
            if let Some(device) = device.filter(|_| !overview || same.is_empty()) {
                for loc in per_type(prj, device.mains.iter()) { add(loc); }
            }
            for loc in per_type(prj, same.into_iter()) { add(loc); }
        }
        Func::Main { .. } if !symbol.box_role.is_device() => {
            if let Some(device) = device { for loc in per_type(prj, device.mains.iter().filter(|l| l.page != page_i)) { add(loc); } }
        }
        Func::Main { .. } => {
            if let Some(device) = device {
                for loc in &main_auxs(prj, &symbol.tag, device) {
                    if contacts || !image_shows(prj, symbol, loc) {
                        add(loc);
                    }
                }
                for loc in &device.plc_points { add(loc); }
                for loc in per_type(prj, device.boxes.iter().filter(|l| l.page != page_i)) { add(loc); }
            }
        }
        Func::Interruption => {
            let others = idx.interruption_targets(prj, &symbol.interruption_key(), symbol.id);
            let texts = interruption_texts(prj, idx, page_i, symbol, &others);
            refs.extend(others.iter().zip(texts).map(|(loc, text)| Reference { text, page: Some(loc.page), sym_id: loc.sym_id }));
            if refs.is_empty() { refs.push(Reference::missing()); }
        }
        Func::Plug(kind) => refs.extend(mating_pins(prj, idx, page_i, symbol, kind, true)),
        Func::Busbar => {
            if let Some(device) = device { for loc in per_type(prj, bar_points(prj, device, page_i, symbol.id).into_iter()) { add(loc); } }
        }
        _ => {}
    }
    if matches!(symbol.func(def), Func::Main { .. }) && !symbol.tag.is_empty() {
        refs.extend(fluid(prj, idx, page_i, &symbol.tag).into_iter().map(|(text, page)| Reference { text, page, sym_id: 0 }));
    }
    if matches!(symbol.func(def), Func::Main { .. }) && !symbol.is_placement() {
        let places = panel_places(prj, idx, &symbol.tag);
        refs.extend(once(prj, page_i, &per_type(prj, places.iter())));
    }
    if !symbol.is_placement() {
        refs.extend(once(prj, page_i, &per_type(prj, list_places(prj, idx, def, symbol).iter())));
    }
    if let Some(device) = device.filter(|_| !symbol.is_placement()) {
        let placed = placed(prj, device, symbol.id);
        refs.extend(placed.into_iter().map(|loc| Reference { text: loc.reference_from(prj, page_i), page: Some(loc.page), sym_id: loc.sym_id }));
    }
    refs
}

/// The points of the busbar `device` that its point `id` on page `page_i` refers to: the first of the bar in schematic
/// order to the first point on each other page, every other point to that first one if it is on another page. Like a main
/// function and its auxiliary ones, so that a bar with many points does not list all of them at each.
fn bar_points<'a>(prj: &Project, device: &'a DeviceEntry, page_i: usize, id: u64) -> Vec<&'a Loc> {
    let is_point = |l: &&Loc| point_symbol(prj, l).is_some_and(|s| prj.symbol(&s.sym).is_some_and(|d| s.func(&d) == Func::Busbar));
    let mut all: Vec<&Loc> = device.others.iter().collect();
    all.sort_by_cached_key(|l| l.order(prj));
    let Some(first) = all.iter().copied().find(is_point) else { return Vec::new() };
    if first.sym_id != id {
        return if first.page == page_i { Vec::new() } else { vec![first] };
    }
    let mut pages = std::collections::BTreeSet::from([page_i]);
    all.into_iter().filter(|l| is_point(l) && pages.insert(l.page)).collect()
}

/// The other definition lines of the cable of the line `def` on page `page_i`, on the other pages, in
/// schematic order (roadmap F09.1); with [`crate::model::CrossRefs::first_only`] the first of them. Lines whose
/// references read the same are named once.
pub fn cable_lines(prj: &Project, idx: &Index, page_i: usize, def: &CableDef) -> Vec<Reference> {
    let Some(lines) = idx.cable_lines.get(&def.cable).filter(|_| !def.cable.is_empty()) else { return Vec::new() };
    let mut others = per_type(prj, lines.iter().filter(|l| l.page != page_i));
    others.sort_by_cached_key(|l| l.order(prj));
    let mut refs: Vec<Reference> = Vec::new();
    for loc in others {
        let text = loc.reference_from(prj, page_i);
        if refs.iter().all(|r| r.text != text || r.page != Some(loc.page)) {
            refs.push(Reference { text, page: Some(loc.page), sym_id: loc.sym_id });
        }
    }
    refs
}

/// Can the symbol draw a contact image, whatever the project and the device say: a main function of a device.
pub fn may_show_contact_image(def: &SymbolDef, symbol: &SymbolInst) -> bool {
    matches!(symbol.func(def), Func::Main { .. }) && symbol.box_role.is_device()
}

/// Does the symbol draw a contact image: where the device has a place of its own by that one, else coils and overload
/// relays (symbols with a contact image) and, if the project says so, every other main function of a device.
pub fn shows_contact_image(prj: &Project, def: &SymbolDef, symbol: &SymbolInst) -> bool {
    let Func::Main { mirror } = symbol.func(def) else { return false };
    let wanted = match symbol.contact_image_place {
        Some(place) => place != ContactImagePlace::None,
        None => !prj.xref.hide_contact_image && (mirror || prj.xref.contact_image_devices),
    };
    wanted && may_show_contact_image(def, symbol) && display(prj, symbol) != Display::Never
}

/// The pins a plug pin mates with in the counterpart plug of another tag (E-08-100): the tag of the counterpart and the
/// place of its pin of the same designation, the tag alone for one its definition has and no page shows. None without a
/// coupling, for a coupling on one side only and for a pin the counterpart does not have. Without `named` a place has no tag.
fn mating_pins(prj: &Project, idx: &Index, page_i: usize, symbol: &SymbolInst, kind: PinKind, named: bool) -> Vec<Reference> {
    let Some(other) = crate::model::plugs::mating_plug(prj, &symbol.tag) else { return Vec::new() };
    let tag = prj.structures.notation.show(&crate::structure::relative_at(&prj.pages[page_i], symbol.pos, &other));
    let mut cache = idx.plug_pins.0.lock().unwrap_or_else(|e| e.into_inner());
    let Some(pins) = cache.entry(other.clone()).or_insert_with(|| placed_pins(prj, idx, &other)).get(&symbol.label) else {
        let defined = crate::model::plugs::definition(prj, &other).is_some_and(|d| d.pins.contains_key(&symbol.label));
        return if defined { vec![Reference { text: tag, page: None, sym_id: 0 }] } else { Vec::new() };
    };
    // A counterpart drawn with both sides mates with its opposite one.
    let fits = |k: PinKind| k != kind || k == PinKind::Pair;
    let any = !pins.iter().any(|(_, k)| fits(*k));
    let mut locs: Vec<&Loc> = pins.iter().filter(|(_, k)| any || fits(*k)).map(|(l, _)| l).collect();
    locs.sort_by_cached_key(|l| l.order(prj));
    let text = |l: &Loc| {
        let place = l.reference_from(prj, page_i);
        if named { format!("{tag} {place}") } else { place }
    };
    per_type(prj, locs.into_iter()).into_iter().map(|l| Reference { text: text(l), page: Some(l.page), sym_id: l.sym_id }).collect()
}

/// The references to the mating pins drawn beside the tag of a plug pin whose symbol has no tag block ([`in_tag_block`]);
/// `before` gives the pin before it in its row. Like the tag of the plug, that of the counterpart is written once in a row:
/// after a pin that names it the place stands alone.
pub fn at_pin<'a>(prj: &Project, idx: &Index, page_i: usize, def: &SymbolDef, symbol: &SymbolInst, before: impl FnOnce() -> Option<&'a SymbolInst>) -> Vec<Reference> {
    let Func::Plug(kind) = symbol.func(def) else { return Vec::new() };
    if def.show_tag || symbol.is_placement() || has_field(def, symbol) {
        return Vec::new();
    }
    let drawn = |s: &SymbolInst, named| if display(prj, s) == Display::Never { Vec::new() } else { mating_pins(prj, idx, page_i, s, kind, named) };
    let refs = drawn(symbol, true);
    let outside = if display(prj, symbol) == Display::Never { Vec::new() } else { external::shown(prj, symbol) };
    let before = if refs.is_empty() && outside.is_empty() { None } else { before() };
    let refs = if !refs.is_empty() && before.is_some_and(|b| !drawn(b, true).is_empty()) { drawn(symbol, false) } else { refs };
    let named = before.is_some_and(|b| !external::shown(prj, b).is_empty());
    let outside = outside.into_iter().map(|r| if named { external::without_tag(r) } else { r });
    manual(prj, def, symbol).into_iter().chain(refs).chain(outside).collect()
}

/// The placed pins of a plug by designation: its pages are read once for all pins that refer to it.
fn placed_pins(prj: &Project, idx: &Index, plug: &str) -> PlugPins {
    let mut pages: Vec<usize> = idx.devices.get(plug).into_iter().flat_map(|d| &d.others).map(|l| l.page).collect();
    pages.sort_unstable();
    pages.dedup();
    let mut found = PlugPins::new();
    for page in pages {
        for s in prj.pages.get(page).into_iter().flat_map(|p| &p.symbols).filter(|s| s.tag == plug) {
            if let Some(Func::Plug(kind)) = prj.symbol(&s.sym).map(|d| s.func(&d)) {
                found.entry(s.label.clone()).or_default().push((Loc { page, sym_id: s.id, pos: s.pos }, kind));
            }
        }
    }
    found
}

/// Whether the contact image of a main function with one (`mirror`) has a row for the auxiliary function `symbol`: for
/// each contact, and for a function that is none (a shunt trip, a motor operator) in the form that has room for its own
/// symbol. The others are in the tag block of the main function.
pub fn in_contact_image(prj: &Project, main: &SymbolInst, def: &SymbolDef, symbol: &SymbolInst) -> bool {
    let drawn = || prj.symbol(&main.sym).is_some_and(|def| shows_contact_image(prj, &def, main));
    let own_symbol = || !symbol.auxiliary && main.contact_image_form(prj) == ContactImageForm::Mirror && drawn();
    def.contact_kind().is_some() || own_symbol()
}

fn image_shows(prj: &Project, main: &SymbolInst, loc: &Loc) -> bool {
    let symbol = prj.pages.get(loc.page).and_then(|p| p.symbols.iter().find(|s| s.id == loc.sym_id));
    symbol.is_some_and(|s| prj.symbol(&s.sym).is_some_and(|def| in_contact_image(prj, main, &def, s)))
}

pub fn text(refs: &[Reference]) -> String {
    refs.iter().map(|r| r.text.as_str()).collect::<Vec<_>>().join("\n")
}

/// Linked devices of the other discipline, shared with electro-fluid annotations.
pub fn fluid(prj: &Project, idx: &Index, page_i: usize, tag: &str) -> Vec<(String, Option<usize>)> {
    let forward = prj.fluid.links.get(tag).into_iter().flatten().map(|t| t.as_str());
    let reverse = prj.fluid.links.iter().filter(|(_, tags)| tags.iter().any(|t| t == tag)).map(|(t, _)| t.as_str());
    forward.chain(reverse).map(|other| {
        let rel = prj.structures.notation.show(&crate::structure::relative(&prj.pages[page_i], other));
        match idx.devices.get(other).and_then(|d| d.mains.first()) {
            Some(m) => (format!("{rel} {}", m.reference_from(prj, page_i)), Some(m.page)),
            None => (format!("{rel} ?"), None),
        }
    }).collect()
}

/// The cross reference text of an interruption point: its own or the project's.
pub fn interruption_pattern<'a>(prj: &'a Project, symbol: &'a SymbolInst) -> std::borrow::Cow<'a, str> {
    let project = Some(prj.xref.interruption_text.as_str()).filter(|t| !t.trim().is_empty()).unwrap_or(DEFAULT_INTERRUPTION_TEXT);
    symbol.own(prj, TEXT_PROPERTY).filter(|t| !t.trim().is_empty()).unwrap_or(project.into())
}

/// The cross references of an interruption point to its counterparts `locs`, as its
/// text sets them ([`interruption_pattern`]): `{ref}` the reference as for any
/// function, `{page}` and `{column}` of the counterpart, `{label}` its name,
/// `{device}` the tag of the device its conductor lands on ([`landing`]),
/// `{device.short}` that tag without the structure in effect at the point,
/// `{pin}` the connection point there (`A1`, `3@2:a` for a terminal). A text that
/// comes out empty shows the reference. What the counterparts share is looked up once: a
/// potential has hundreds.
pub fn interruption_texts(prj: &Project, idx: &Index, page_i: usize, symbol: &SymbolInst, locs: &[Loc]) -> Vec<String> {
    let pattern = interruption_pattern(prj, symbol);
    let mut positions = crate::properties::PositionsFrom::new(prj, page_i);
    locs.iter().map(|loc| interruption_text(prj, idx, (page_i, symbol), &pattern, &mut positions, loc)).collect()
}

/// One of [`interruption_texts`]: the text `pattern` of the point `symbol` on the page `page_i` for the counterpart `loc`.
fn interruption_text(prj: &Project, idx: &Index, (page_i, symbol): (usize, &SymbolInst), pattern: &str, positions: &mut crate::properties::PositionsFrom<'_>, loc: &Loc) -> String {
    let landed = OnceCell::new();
    let landed = || *landed.get_or_init(|| landing(prj, idx, loc));
    let device = || {
        let pin = landed()?;
        let s = &prj.pages[pin.page].symbols[pin.sym];
        Some(if s.tag.is_empty() { String::new() } else { crate::structure::complete_at(&prj.pages[pin.page], s.pos, &s.tag) })
    };
    let text = fill(pattern, |name| {
        Some(match name {
            "ref" => positions.text(loc.page, loc.pos),
            "page" => prj.pages[loc.page].name.clone(),
            "column" => crate::frame::column_at(prj, loc.page, loc.pos).unwrap_or_default(),
            "label" => prj.pages[loc.page].symbols.iter().find(|s| s.id == loc.sym_id).map(|s| s.label.clone()).unwrap_or_default(),
            "device" => device().map(|tag| prj.structures.notation.show(&tag)).unwrap_or_default(),
            "device.short" => device().map(|tag| prj.structures.notation.show(&crate::structure::relative_at(&prj.pages[page_i], symbol.pos, &tag))).unwrap_or_default(),
            "pin" => landed().map(|pin| pin_text(prj, pin)).unwrap_or_default(),
            _ => return None,
        })
    });
    if text.is_empty() { positions.text(loc.page, loc.pos) } else { text }
}

/// The device connection point the conductor of an interruption point lands on: the
/// first one reached along the wires of its page ([`crate::netlist::landings`], worked
/// out once per page and index).
pub fn landing(prj: &Project, idx: &Index, loc: &Loc) -> Option<PinRef> {
    let mut cache = idx.landings.0.lock().unwrap_or_else(|e| e.into_inner());
    let page = cache.entry(loc.page).or_insert_with(|| crate::netlist::landings(prj, loc.page).into_iter().map(|(id, p)| (id, (p.sym, p.pin))).collect());
    page.get(&loc.sym_id).map(|&(sym, pin)| PinRef { page: loc.page, sym, pin })
}

/// The designation of a connection point as a cross reference shows it after the
/// device: the terminal (with its level), plug pin or PLC address, followed by the
/// connection point designation if it has one, or the connection point designation.
fn pin_text(prj: &Project, pin: PinRef) -> String {
    let s = &prj.pages[pin.page].symbols[pin.sym];
    let designation = s.pins.get(pin.pin).map(String::as_str).unwrap_or("");
    let point = match prj.symbol(&s.sym).map(|d| (s.func(&d), d.plc_channel.is_none() && d.plc_channels.is_empty())) {
        Some((Func::Terminal, _)) => prj.terminal_key(s),
        Some((Func::Plug(_), _)) | Some((Func::Plc, true)) => s.label.clone(),
        _ => return designation.to_string(),
    };
    if designation.is_empty() || point.is_empty() { format!("{point}{designation}") } else { format!("{point}:{designation}") }
}

/// Fills the placeholders of a text (`{name}`) with `value`; a name it does not know
/// (None) stays as written. An empty value drops the text between it and the next
/// placeholder (the one before it for the last), so that no separator stays without
/// its value: `{device}:{pin} {ref}` without device and pin is the reference alone.
pub fn fill(pattern: &str, mut value: impl FnMut(&str) -> Option<String>) -> String {
    // texts[i] comes before values[i], the last text after the last value.
    let (mut texts, mut values) = (vec![String::new()], Vec::new());
    let mut rest = pattern;
    while let Some(open) = rest.find('{') {
        let text = texts.last_mut().expect("a text");
        text.push_str(&rest[..open]);
        let after = &rest[open + 1..];
        let Some(close) = after.find('}') else {
            text.push_str(&rest[open..]);
            rest = "";
            break;
        };
        let name = &after[..close];
        if name.contains('{') {
            text.push('{');
            rest = after;
            continue;
        }
        match value(name) {
            Some(v) => {
                values.push(v);
                texts.push(String::new());
            }
            None => text.push_str(&rest[open..open + close + 2]),
        }
        rest = &after[close + 1..];
    }
    texts.last_mut().expect("a text").push_str(rest);
    let mut keep = vec![true; texts.len()];
    for i in (0..values.len()).filter(|&i| values[i].is_empty()) {
        if i + 1 < values.len() {
            keep[i + 1] = false;
        } else if i > 0 {
            keep[i] = false;
        }
    }
    let mut out = String::new();
    for (i, text) in texts.iter().enumerate() {
        if keep[i] {
            out.push_str(text);
        }
        if let Some(v) = values.get(i) {
            out.push_str(v);
        }
    }
    out.trim().to_string()
}

/// Lets the model read the cross references and the I/O points of a function, which it needs the device index for.
pub fn install() {
    crate::properties::set_reference_text(property);
}

/// Individual property queries; batch drawing/query callers reuse their index instead.
pub fn property(prj: &Project, page_i: usize, symbol: &SymbolInst, key: &str) -> String {
    if let Some((base, n)) = crate::properties::io_point(key) {
        if let Some(text) = channel_text(prj, symbol, base, n) {
            return text;
        }
        if !shows_io_points(prj, symbol) {
            return String::new();
        }
        return io_reference(prj, &Index::of_device(prj, &symbol.tag), page_i, symbol, key).map(|r| r.text).unwrap_or_default();
    }
    prj.symbol(&symbol.sym).map(|def| text(&of_symbol(prj, &Index::build(prj), page_i, &def, symbol))).unwrap_or_default()
}

#[cfg(test)]
mod tests;
