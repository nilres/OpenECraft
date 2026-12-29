//! The values of the inputs of placed symbols and the inputs and conditions of library symbols
//! (roadmap 2.48, ADR 0017). A connection point keeps its number, its designation, its values
//! and its wires while other points appear and disappear beside it; one with a wire or a
//! connection does not disappear: the change is refused and names it.

use crate::geom::P;
use crate::issue;
use openecraft_base::format_lang;
use crate::issue::{Issue, Severity};
use crate::model::{Project, SymbolInst};
use crate::netlist::{pin_designation, Netlist, PinRef};
use crate::props;
use crate::symbols::Prim;
use crate::symlib::inputs::{self, Values};
pub use crate::symlib::inputs::{condition, set_condition};
use crate::symlib::variants;
use crate::symlib::{library_symbol, scale_of, SymbolInput, UserPin, UserSymbol, PREFIX};
use openecraft_i18n::{tr, tr_fmt};
use std::collections::{BTreeMap, HashSet};

/// The inputs of the symbol a placed key names, with the value the key gives each.
pub fn inputs_of(prj: &Project, key: &str) -> Vec<(SymbolInput, Option<String>)> {
    let mut values = inputs::values_of(key);
    library_symbol(prj, key).map(|u| u.inputs.iter().map(|i| (i.clone(), values.remove(&i.name))).collect()).unwrap_or_default()
}

/// Sets values of inputs of the placed symbol `id` of page `page`; `None` goes back to the
/// default. The others stay; values of names that are no inputs any more go. Refused when a
/// connection point with a wire or a connection would disappear.
pub fn set_symbol_inputs(prj: &mut Project, page: usize, id: u64, set: &BTreeMap<String, Option<String>>) -> Result<(), String> {
    let pg = prj.pages.get(page).ok_or_else(|| tr_fmt!("No page {}", page + 1))?;
    let s = pg.symbols.iter().find(|s| s.id == id).ok_or_else(|| tr_fmt!("No symbol with id {}", id))?;
    let u = library_symbol(prj, &s.sym).filter(|u| !u.inputs.is_empty()).ok_or_else(|| tr("The symbol has no inputs").to_string())?;
    let mut values = inputs::values_of(&s.sym);
    values.retain(|name, _| u.inputs.iter().any(|i| i.name == *name));
    let given: Values = set.iter().filter_map(|(name, value)| Some((name.clone(), value.clone()?))).collect();
    if let Some(name) = set.keys().find(|name| !u.inputs.iter().any(|i| i.name == **name)) {
        return Err(tr_fmt!("{} is no input of the symbol", name));
    }
    let given = inputs::checked(&u.inputs, &given)?;
    values.retain(|name, _| !set.contains_key(name));
    values.extend(given);
    let key = inputs::with_values(&s.sym, &values);
    if key == s.sym {
        return Ok(());
    }
    keeps_points(s, u, &values)?;
    let u = u.clone();
    redraw(prj, vec![(page, id, key)], &u, u.clone(), None).map(|_| ())
}

/// Draws the placed symbol `id` of page `page` as `key`, a key of the same library symbol: with its
/// values and its scale. Returns the numbers and designations of the connection points that went;
/// refused as [`set_symbol_inputs`] is.
pub(crate) fn redraw_as(prj: &mut Project, page: usize, id: u64, key: &str) -> Result<Vec<(u32, String)>, String> {
    let pg = prj.pages.get(page).ok_or_else(|| tr_fmt!("No page {}", page + 1))?;
    let s = pg.symbols.iter().find(|s| s.id == id).ok_or_else(|| tr_fmt!("No symbol with id {}", id))?;
    let u = library_symbol(prj, key).ok_or_else(|| tr_fmt!("Unknown symbol: {}", key))?;
    let values = inputs::checked(&u.inputs, &inputs::values_of(key))?;
    keeps_points(s, u, &values)?;
    let u = u.clone();
    redraw(prj, vec![(page, id, inputs::with_values(key, &values))], &u, u.clone(), None)
}

/// Refuses values that change the connection points of a further placement.
fn keeps_points(s: &SymbolInst, u: &UserSymbol, values: &Values) -> Result<(), String> {
    let (was, is) = (inputs::resolve(u, &inputs::values_of(&s.sym)).1, inputs::resolve(u, values).1);
    // Another variant has them at other places, each the same one of the function.
    let same = was.len() == is.len() && matched(u, &was, u, &is, None).iter().enumerate().all(|(i, from)| *from == Some(i));
    if s.is_placement() && !same {
        return Err(tr_fmt!("{}: a further placement has the connection points of its function; these values would change them", s.tag));
    }
    Ok(())
}

/// What [`define_symbol_inputs`] changes of a library symbol; what is `None` or not named stays.
#[derive(Clone, Debug, Default)]
pub struct Definition {
    pub inputs: Option<Vec<SymbolInput>>,
    /// The input of the first name gets the second, also in the conditions and for the placed symbols.
    pub rename: Option<(String, String)>,
    /// Conditions of connection points by their place in the symbol; empty: always there.
    pub pins: BTreeMap<usize, String>,
    /// Conditions of graphics by their place in the symbol; empty: always there.
    pub graphics: BTreeMap<usize, String>,
}

/// Changes the inputs and conditions of the library symbol `key` and everything drawn with it.
/// Refused for inputs and conditions with problems, and when a connection point with a wire or
/// a connection of a placed symbol would disappear.
pub fn define_symbol_inputs(prj: &mut Project, key: &str, change: &Definition) -> Result<(), String> {
    prj.refuse_shadowed("symbol", key)?;
    let old = prj.symbols.iter().find(|u| u.key == key).ok_or_else(|| tr_fmt!("Unknown user symbol: {}", key))?.clone();
    let mut new = old.clone();
    if let Some(inputs) = &change.inputs {
        new.inputs.clone_from(inputs);
    }
    if let Some((from, to)) = &change.rename {
        new.inputs.iter_mut().find(|i| i.name == *from).ok_or_else(|| tr_fmt!("{} is no input of the symbol", from))?.name.clone_from(to);
        for pin in &mut new.pins {
            pin.when = format_lang::renamed(&pin.when, from, to);
        }
        for mut prim in &mut new.prims {
            while let Prim::When { when, draw } = prim {
                *when = format_lang::renamed(when, from, to);
                prim = draw;
            }
        }
    }
    for (&i, when) in &change.pins {
        new.pins.get_mut(i).ok_or_else(|| tr_fmt!("Connection point index {} is out of range", i))?.when = when.trim().to_string();
    }
    for (&i, when) in &change.graphics {
        let prim = new.prims.get_mut(i).ok_or_else(|| tr_fmt!("Graphic index {} is out of range", i))?;
        set_condition(prim, when);
    }
    if new == old {
        return Ok(());
    }
    let had = inputs::problems(&old);
    if let Some(problem) = inputs::problems(&new).into_iter().find(|p| !had.contains(p)) {
        return Err(problem);
    }
    // Placed symbols keep the values of the inputs there are.
    let names: Vec<String> = new.inputs.iter().map(|i| i.name.clone()).collect();
    let kept = |sym: &str| {
        let mut values = inputs::values_of(sym);
        if let Some((from, to)) = &change.rename {
            if let Some(value) = values.remove(from) {
                values.insert(to.clone(), value);
            }
        }
        values.retain(|name, _| names.contains(name));
        inputs::with_values(sym, &values)
    };
    let placed = prj.pages.iter().enumerate().flat_map(|(page, pg)| pg.symbols.iter().filter(|s| s.library_key() == key).map(move |s| (page, s.id, &s.sym))).map(|(page, id, sym)| (page, id, kept(sym))).collect();
    redraw(prj, placed, &old, new, None)?;
    // Those of inactive options too, which nothing is connected to: a value under the old name would be lost.
    prj.each_symbol_mut(&mut |s| {
        if s.library_key() == key {
            s.sym = kept(&s.sym);
        }
    });
    Ok(())
}

/// Makes a variant of the user symbol `key` from another of its variants ([`variants::make`]) and gives its
/// letter. What is placed keeps its drawing and its wires.
pub fn make_symbol_variant(prj: &mut Project, key: &str, letter: Option<&str>, from: Option<&str>, rot: u8, mirror: bool) -> Result<String, String> {
    change_variants(prj, key, |u| variants::make(u, letter, from, rot, mirror))
}

/// Removes the variant `gone` of the user symbol `key`. The symbols placed with it are drawn with the
/// default one, their wires follow; refused when that one lacks a connection point with a wire.
pub fn remove_symbol_variant(prj: &mut Project, key: &str, gone: &str) -> Result<(), String> {
    let before: Vec<String> = prj.symbols.iter().find(|u| u.key == key).map(|u| variants::letters(u).to_vec()).unwrap_or_default();
    change_variants(prj, key, |u| variants::remove(u, gone).map(|origin| ((), origin)))?;
    // The arrangements of variants that are none any more: that of the drawing left is the symbol's.
    let left = prj.symbols.iter().find(|u| u.key == key).map(|u| variants::letters(u).to_vec()).unwrap_or_default();
    for letter in before.iter().filter(|l| !left.contains(l)) {
        let own = prj.property_db.symbol_schemes.remove(&variants::named_key(key, letter));
        if let Some(own) = own.filter(|_| left.is_empty() && !letter.eq_ignore_ascii_case(gone.trim())) {
            prj.property_db.symbol_schemes.insert(key.to_string(), own);
        }
    }
    Ok(())
}

/// Makes the variant `letter` the default of the user symbol `key`: the one new placements start with. The symbols
/// placed keep the drawing they have, so those of the default before name it from now on; refused where one of them is
/// on a released page.
pub fn set_default_symbol_variant(prj: &mut Project, key: &str, letter: &str) -> Result<(), String> {
    let u = prj.symbols.iter().find(|u| u.key == key).ok_or_else(|| tr_fmt!("Unknown user symbol: {}", key))?.clone();
    start_with(prj, vec![u], letter)
}

/// What [`set_default_library_variant`] did, as the keys of the symbols.
#[derive(Debug, Default, PartialEq)]
pub struct LibraryDefault {
    pub changed: Vec<String>,
    /// Those with drawn variants, but not this one: they keep their default.
    pub without: Vec<String>,
}

/// Makes the variant `letter` the default of every symbol of the project's library `library` that has it, as
/// [`set_default_symbol_variant`]; all of them or, where one is refused, none.
pub fn set_default_library_variant(prj: &mut Project, library: &str, letter: &str) -> Result<LibraryDefault, String> {
    let wanted = letter.trim().to_uppercase();
    if !variants::LETTERS.contains(&wanted.as_str()) {
        return Err(tr_fmt!("{} is no variant: the letters are A to H", letter));
    }
    let drawn = prj.symbols.iter().filter(|u| u.library.trim() == library.trim() && !variants::letters(u).is_empty());
    let (has, without): (Vec<&UserSymbol>, Vec<&UserSymbol>) = drawn.partition(|u| variants::letters(u).contains(&wanted));
    if has.is_empty() {
        return Err(tr_fmt!("No symbol of the library {} has the variant {}", library, wanted));
    }
    let change: Vec<UserSymbol> = has.into_iter().filter(|u| variants::default_letter(u) != Some(wanted.as_str())).cloned().collect();
    let keys = |list: &mut dyn Iterator<Item = &UserSymbol>| list.map(|u| u.key.clone()).collect();
    let done = LibraryDefault { changed: keys(&mut change.iter()), without: keys(&mut without.into_iter()) };
    start_with(prj, change, &wanted)?;
    Ok(done)
}

/// Makes `letter` the default of the symbols `list` of the project; the placed ones keep their drawing.
fn start_with(prj: &mut Project, list: Vec<UserSymbol>, letter: &str) -> Result<(), String> {
    let mut new = BTreeMap::new();
    for mut u in list {
        prj.refuse_shadowed("symbol", &u.key)?;
        let before = variants::set_default(&mut u, letter)?;
        new.insert(u.key.clone(), (u, before));
    }
    // A letter the symbol does not have draws the default, so that one is named for it too.
    let kept = |s: &SymbolInst| {
        let (u, before) = new.get(s.library_key())?;
        let values = inputs::values_of(&s.sym);
        let named = values.get(variants::INPUT).map(|l| l.trim()).filter(|l| variants::letters(u).iter().any(|has| has == l));
        Some(variants::key_of(u, &s.sym, named.unwrap_or(before))).filter(|to| *to != s.sym)
    };
    let released = prj.pages.iter().filter(|p| p.locked && p.symbols.iter().any(|s| kept(s).is_some())).map(|p| p.id);
    let refusal = crate::model::released::Refusal::of(prj, released.collect::<Vec<_>>());
    if !refusal.is_empty() {
        return Err(refusal.refuse());
    }
    prj.each_symbol_mut(&mut |s| {
        if let Some(to) = kept(s) {
            s.sym = to;
        }
    });
    for u in prj.symbols.iter_mut() {
        if let Some((to, _)) = new.remove(&u.key) {
            *u = to;
        }
    }
    Ok(())
}

fn change_variants<T>(prj: &mut Project, key: &str, change: impl FnOnce(&mut UserSymbol) -> Result<(T, Vec<usize>), String>) -> Result<T, String> {
    prj.refuse_shadowed("symbol", key)?;
    let old = prj.symbols.iter().find(|u| u.key == key).ok_or_else(|| tr_fmt!("Unknown user symbol: {}", key))?.clone();
    let mut new = old.clone();
    let (told, origin) = change(&mut new)?;
    let had = inputs::problems(&old);
    if let Some(problem) = inputs::problems(&new).into_iter().find(|p| !had.contains(p)) {
        return Err(problem);
    }
    let has: Vec<String> = variants::all(&new).to_vec();
    let kept = |sym: &str| {
        let mut values = inputs::values_of(sym);
        // A letter that was no variant before is left for the check to name.
        values.retain(|name, value| name != variants::INPUT || has.contains(value) || !variants::all(&old).contains(value));
        inputs::with_values(sym, &values)
    };
    let mut placed = Vec::new();
    for (page, pg) in prj.pages.iter().enumerate() {
        for s in pg.symbols.iter().filter(|s| s.library_key() == key) {
            let to = kept(&s.sym);
            if s.is_placement() {
                let (was, is) = (inputs::resolve(&old, &inputs::values_of(&s.sym)).1, inputs::resolve(&new, &inputs::values_of(&to)).1);
                if was.len() != is.len() || matched(&old, &was, &new, &is, Some(&origin)).iter().enumerate().any(|(i, from)| *from != Some(i)) {
                    return Err(tr_fmt!("{}: a further placement has the connection points of its function; these values would change them", s.tag));
                }
            }
            placed.push((page, s.id, to));
        }
    }
    redraw(prj, placed, &old, new, Some(&origin))?;
    prj.each_symbol_mut(&mut |s| {
        if s.library_key() == key {
            s.sym = kept(&s.sym);
        }
    });
    Ok(told)
}

/// How a placed symbol changes: its key, and for each new connection point the old one it was.
struct Change {
    page: usize,
    id: u64,
    key: String,
    map: Vec<Option<usize>>,
    old: Vec<P>,
    new: Vec<P>,
    labels: Vec<String>,
    /// The arrangement a new placement had by the key of before, as its ID.
    arranged: Option<String>,
}

/// Draws the placed symbols (page, id, new key) of the library symbol `old` with `new`, whose
/// connection points are those of `old` at the places `origin` (none: the same places). Nothing changes when one is refused. Returns
/// the numbers and designations of the connection points that went.
fn redraw(prj: &mut Project, placed: Vec<(usize, u64, String)>, old: &UserSymbol, new: UserSymbol, origin: Option<&[usize]>) -> Result<Vec<(u32, String)>, String> {
    let (changes, lost) = planned(prj, placed, old, &new, origin);
    if let Some(refused) = wired(prj, &lost).into_iter().next() {
        return Err(refused);
    }
    if let Some(u) = prj.symbols.iter_mut().find(|u| u.key == new.key) {
        if *u != new {
            *u = new;
        }
    }
    Ok(apply(prj, changes))
}

/// Several placed symbols of one page drawn with other values ([`plan`]).
pub(crate) struct Plan {
    changes: Vec<Change>,
    /// The connection points that go: ask [`wired`] before [`Plan::apply`].
    pub lost: Vec<PinRef>,
}

/// How the placed symbols `keys` of page `page` are drawn with their new keys, each a key of the library symbol
/// it has.
pub(crate) fn plan(prj: &Project, page: usize, keys: &[(u64, String)]) -> Result<Plan, String> {
    let mut all = Plan { changes: Vec::new(), lost: Vec::new() };
    for (id, key) in keys {
        let s = prj.pages[page].symbols.iter().find(|s| s.id == *id).ok_or_else(|| tr_fmt!("No symbol with id {}", id))?;
        let u = library_symbol(prj, key).ok_or_else(|| tr_fmt!("Unknown symbol: {}", key))?;
        let values = inputs::checked(&u.inputs, &inputs::values_of(key))?;
        keeps_points(s, u, &values)?;
        let (changes, lost) = planned(prj, vec![(page, *id, inputs::with_values(key, &values))], u, u, None);
        all.changes.extend(changes);
        all.lost.extend(lost);
    }
    Ok(all)
}

impl Plan {
    pub fn apply(self, prj: &mut Project) {
        apply(prj, self.changes);
    }
}

/// What [`redraw`] changes, with the connection points that go.
fn planned(prj: &Project, placed: Vec<(usize, u64, String)>, old: &UserSymbol, new: &UserSymbol, origin: Option<&[usize]>) -> (Vec<Change>, Vec<PinRef>) {
    let mut changes = Vec::new();
    let mut lost = Vec::new();
    for (page, id, key) in placed {
        let Some((sym, s)) = prj.pages[page].symbols.iter().enumerate().find(|(_, s)| s.id == id) else { continue };
        let (had, was) = inputs::resolve(old, &inputs::values_of(&s.sym));
        let (has, is) = inputs::resolve(new, &inputs::values_of(&key));
        let map = matched(old, &was, new, &is, origin);
        lost.extend((0..was.len()).filter(|i| !map.contains(&Some(*i))).map(|pin| PinRef { page, sym, pin }));
        let at = |u: &UserSymbol, factor: f32| u.pins.iter().map(|x| s.pos + (x.pos * factor).transform(s.rot, s.mirror)).collect::<Vec<P>>();
        changes.push(Change { page, id, map, old: at(&had, scale_of(&s.sym).1), new: at(&has, scale_of(&key).1), labels: has.pins.iter().map(|x| x.label.clone()).collect(), arranged: default_arrangement(prj, &s.sym), key });
    }
    (changes, lost)
}

/// Draws the planned changes and returns the numbers and designations of the connection points that went.
fn apply(prj: &mut Project, changes: Vec<Change>) -> Vec<(u32, String)> {
    let mut gone = Vec::new();
    for c in changes {
        let moves: Vec<(P, P)> = c.map.iter().zip(&c.new).filter_map(|(from, to)| Some((c.old[(*from)?], *to))).filter(|(a, b)| !a.same(*b)).collect();
        let pg = &mut prj.pages[c.page];
        crate::ops::follow_points(pg, &moves);
        if let Some(s) = pg.symbols.iter_mut().find(|s| s.id == c.id) {
            s.sym = c.key;
            let went: Vec<String> = (0..c.old.len()).filter(|i| !c.map.contains(&Some(*i))).map(|i| s.pins.get(i).cloned().unwrap_or_default()).collect();
            gone.extend(s.map_points(c.old.len(), &c.map, &c.labels.iter().map(String::as_str).collect::<Vec<_>>()).into_iter().zip(went));
        }
        crate::ops::drop_misfits(prj, c.page, c.id);
        arrange_as_variant(prj, c.page, c.id, c.arranged.as_deref());
    }
    gone
}

fn default_arrangement(prj: &Project, key: &str) -> Option<String> {
    crate::properties::default_scheme(prj, key).map(|scheme| props::scheme_id(prj, scheme))
}

/// A symbol with the default arrangement `before` of its variant gets that of the variant it is drawn in now; the texts
/// changed at it stay. One that was arranged otherwise is left as it is.
fn arrange_as_variant(prj: &mut Project, page: usize, id: u64, before: Option<&str>) {
    let Some(at) = prj.pages[page].symbols.iter().position(|s| s.id == id) else { return };
    let mut s = prj.pages[page].symbols[at].clone();
    let Some(now) = crate::properties::default_scheme(prj, &s.sym) else { return };
    let now_id = props::scheme_id(prj, now);
    if before == Some(now_id.as_str()) {
        return;
    }
    if before.is_some_and(|b| b == s.scheme) {
        props::place_again(&prj.symbol_table(), &mut s, now, &now_id);
    } else if before.is_some() || !crate::properties::apply_default_scheme(prj, &mut s) {
        return;
    }
    prj.pages[page].symbols[at] = s;
}

/// For each of the shown connection points `is` of `new` the place in `was` of the one of `old` it
/// is: the same one of the symbol (`origin` as in [`redraw`]), else one with its designation that would
/// go (a point exchanged for another by the condition of both). Points without a designation are
/// matched in their order between two variants of the symbol only.
fn matched(old: &UserSymbol, was: &[usize], new: &UserSymbol, is: &[usize], origin: Option<&[usize]>) -> Vec<Option<usize>> {
    let from = |i: usize| origin.map_or(Some(i), |o| o.get(i).copied());
    let mut map: Vec<Option<usize>> = is.iter().map(|i| was.iter().position(|w| Some(*w) == from(*i))).collect();
    for (at, i) in is.iter().enumerate() {
        let pin = &new.pins[*i];
        // After the last removal the points of the variant left have no letter any more.
        let ((base, letter), named) = (variants::split(&pin.when), !pin.label.is_empty());
        let same = |other: &UserPin| named || matches!(variants::split(&other.when), (b, l) if b == base && l != letter);
        if map[at].is_none() {
            map[at] = (0..was.len()).find(|w| !map.contains(&Some(*w)) && old.pins[was[*w]].label == pin.label && same(&old.pins[was[*w]]));
        }
    }
    map
}

/// Why the connection points `lost` cannot be taken away: something is connected to them. One message for each.
pub(crate) fn wired(prj: &Project, lost: &[PinRef]) -> Vec<String> {
    if lost.is_empty() || crate::netlist::plainly_free(prj, lost) {
        return Vec::new();
    }
    let open = Netlist::build(prj, false);
    let free: HashSet<(u64, usize)> = open.unconnected.iter().map(|(_, id, pin)| (*id, *pin)).collect();
    let is_wired = |pin: &PinRef| {
        let s: &SymbolInst = &prj.pages[pin.page].symbols[pin.sym];
        let Some(at) = pin.world(prj) else { return false };
        let ends = prj.pages[pin.page].wires.iter().any(|w| w.a.same(at) || w.b.same(at));
        ends || (open.pin_net.contains_key(&(s.id, pin.pin)) && !free.contains(&(s.id, pin.pin)))
    };
    let connected: Vec<PinRef> = lost.iter().copied().filter(is_wired).collect();
    let nets: HashSet<usize> = lost.iter().filter_map(|pin| open.pin_net.get(&(prj.pages[pin.page].symbols[pin.sym].id, pin.pin))).copied().collect();
    let connections = crate::netlist::connections_of(prj, &Netlist::build(prj, true), &open, |net| nets.contains(&net));
    let message = |pin: PinRef| {
        let at = pin_designation(prj, pin);
        let c = connections.iter().find(|c| c.a == pin || c.b == pin)?;
        let (a, b) = (pin_designation(prj, c.a), pin_designation(prj, c.b));
        Some(match c.number.is_empty() {
            true => tr_fmt!("Connection point {} has a wire: {} – {}. Remove the wire first", at, a, b),
            false => tr_fmt!("Connection point {} has a wire: {} – {} (wire {}). Remove the wire first", at, a, b, c.number),
        })
    };
    if connected.is_empty() {
        return lost.iter().filter_map(|pin| message(*pin)).collect();
    }
    connected.into_iter().map(|pin| message(pin).unwrap_or_else(|| tr_fmt!("Connection point {} has a wire. Remove the wire first", pin_designation(prj, pin)))).collect()
}

/// The issues of the check `symbol_inputs`: placed symbols with an input without a value or a value
/// it does not take, and library symbols with conditions that do not work.
pub fn problems(prj: &Project) -> Vec<Issue> {
    let mut out = Vec::new();
    let own = prj.own_symbols();
    let symbols: BTreeMap<&str, &UserSymbol> = own.iter().map(|u| (u.key.as_str(), *u)).collect();
    let name = |u: &UserSymbol| if u.name.is_empty() { u.key.clone() } else { u.name.clone() };
    for u in own.iter().copied() {
        out.extend(inputs::problems(u).into_iter().map(|e| issue!(Severity::Error, None, "Symbol {}: {}", name(u), e)));
    }
    for (page, s) in prj.pages.iter().enumerate().flat_map(|(page, pg)| pg.symbols.iter().map(move |s| (page, s))) {
        // A shipped symbol without values draws with its defaults: nothing to say.
        let u = if s.sym.starts_with(PREFIX) { symbols.get(s.library_key()).copied() } else { s.sym.contains('?').then(|| library_symbol(prj, &s.sym)).flatten() };
        let Some(u) = u else { continue };
        let values = inputs::values_of(&s.sym);
        if u.inputs.is_empty() && values.is_empty() {
            continue;
        }
        let at = Some((page, s.id));
        let tag = if s.tag.is_empty() { name(u) } else { s.tag.clone() };
        for i in &u.inputs {
            match values.get(&i.name) {
                None if i.default.is_none() => out.push(issue!(Severity::Error, at, "{}: the input {} of its symbol has no value", tag, i.name)),
                Some(value) => {
                    if let Err(e) = i.check(value) {
                        out.push(issue!(Severity::Error, at, "{}: value {} of an input of its symbol: {}", tag, value, e));
                    }
                }
                None => {}
            }
        }
        for name in values.keys().filter(|n| !u.inputs.iter().any(|i| i.name == **n)) {
            out.push(issue!(Severity::Warning, at, "{}: has a value for {}, which is no input of its symbol", tag, name));
        }
    }
    out
}

#[cfg(test)]
mod tests;
