//! The symbols that stand for the functions of a part.

use super::symlib::UserSymbol;
use super::Project;
use crate::geom::P;
use crate::symlib::{inputs, library_key, merge_symbol_definitions, project_symbol, same_points, usage, PREFIX};
use openecraft_parts::symbol_copies::{self as symbols, Clash};
use openecraft_parts::{eplan_variants, variant, FunctionSymbol, FunctionTemplate, Part};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::BTreeSet;

/// Why a symbol of the project cannot stand for a part or a function ([`part_symbol_as`]).
#[derive(Clone, Debug, PartialEq)]
pub enum Mismatch {
    /// The project has no symbol of the key.
    Unknown,
    /// The symbol's connection points (given) are those of no function of the part.
    Pins(Vec<String>),
}

/// A symbol of the project (a drawn or imported one) placed for a part and its
/// connection point designations: the symbol's own when they are those of one of the
/// part's functions, in any order; the function's when the symbol names none of its
/// as many points. A part whose functions name no connection points takes any symbol.
pub fn part_symbol_as(prj: &Project, part: &Part, key: &str) -> Result<(&'static str, Vec<String>), Mismatch> {
    symbol_for_functions(prj, &part.functions, key)
}

fn symbol_for_functions(prj: &Project, functions: &[FunctionTemplate], key: &str) -> Result<(&'static str, Vec<String>), Mismatch> {
    let def = prj.symbol(key).ok_or(Mismatch::Unknown)?;
    let own: Vec<String> = def.pins.iter().map(|p| p.label.trim().to_string()).collect();
    let functions: Vec<Vec<String>> = functions.iter().map(|f| f.pin_list()).filter(|p| !p.is_empty()).collect();
    if functions.is_empty() {
        return Ok((def.key, own));
    }
    let sorted = |pins: &[String]| {
        let mut pins = pins.to_vec();
        pins.sort();
        pins
    };
    if own.iter().all(String::is_empty) {
        if let Some(pins) = functions.into_iter().find(|f| f.len() == own.len()) {
            return Ok((def.key, pins));
        }
    } else if functions.iter().any(|f| sorted(f) == sorted(&own)) {
        return Ok((def.key, own));
    }
    Err(Mismatch::Pins(own))
}

/// The symbol `key` of the project for the one function `f`, as [`part_symbol_as`]; a symbol with as many
/// connection points of other designations takes those of the function, which lists them in the order of the symbol.
pub fn function_symbol(prj: &Project, f: &FunctionTemplate, key: &str) -> Result<(&'static str, Vec<String>), Mismatch> {
    symbol_for_functions(prj, std::slice::from_ref(f), key).or_else(|e| match (&e, prj.symbol(key)) {
        (Mismatch::Pins(own), Some(def)) if own.len() == f.pin_list().len() => Ok((def.key, f.pin_list())),
        _ => Err(e),
    })
}

/// Whether the symbol the function `f` of `part` names can be placed: a symbol variant of the part, a symbol of
/// the project or one the part carries a copy of, with as many connection points.
pub fn check_function_symbol(prj: &Project, part: &Part, f: &FunctionTemplate) -> Result<(), Mismatch> {
    if part.function_variant(f).is_some() {
        return Ok(());
    }
    match (function_symbol(prj, f, &f.symbol), part.eplan_variant(&f.symbol)) {
        (Err(Mismatch::Unknown), None) if has_copy(part, f) => Ok(()),
        (Err(Mismatch::Unknown), Some(v)) => Err(Mismatch::Pins(v["symbol"]["pins"].as_array().into_iter().flatten().map(|p| p["label"].as_str().unwrap_or_default().to_string()).collect())),
        (found, _) => found.map(drop),
    }
}

/// Whether the part carries a copy of the symbol its function `f` names, which is placed when the project has none.
fn has_copy(part: &Part, f: &FunctionTemplate) -> bool {
    part.symbol_copy(library_key(f.symbol.trim())).is_some_and(|copy| eplan_variants::fits(copy, f) && drawing(copy).is_some())
}

/// The most values the graphics and connection points of a copy have, and the largest number among them (mm): more than
/// any symbol made here. Parts come from servers and files of others, and what is placed is drawn on every frame.
const MAX_VALUES: usize = 500_000;
const MAX_COORD: f64 = 1e6;

/// The definition an entry of [`Part::symbols`] holds, without what a project gives its own (place, item number,
/// retired). `None` for one without a drawing, a broken one and one over the limits: the part is used without it.
fn drawing(entry: &Value) -> Option<UserSymbol> {
    fn small(v: &Value, left: &mut usize) -> bool {
        *left = left.saturating_sub(1);
        *left > 0
            && match v {
                Value::Array(list) => list.iter().all(|v| small(v, left)),
                Value::Object(map) => map.values().all(|v| small(v, left)),
                Value::Number(n) => n.as_f64().is_some_and(|n| n.abs() <= MAX_COORD),
                _ => true,
            }
    }
    let symbol = &entry["symbol"];
    let known = symbols::key(entry).is_some_and(|k| k.starts_with(PREFIX) && library_key(k) == k);
    let mut left = MAX_VALUES;
    if !known || !small(&symbol["prims"], &mut left) || !small(&symbol["pins"], &mut left) {
        return None;
    }
    let read = UserSymbol::deserialize(symbol).ok().filter(|u| !u.pins.is_empty() || !u.prims.is_empty())?;
    Some(UserSymbol { sort_key: String::new(), number: String::new(), retired: false, ..read })
}

/// Whether both are the same symbol but for their keys and what a project gives its own.
fn same_drawing(a: &UserSymbol, b: &UserSymbol) -> bool {
    *b == UserSymbol { key: b.key.clone(), sort_key: b.sort_key.clone(), number: b.number.clone(), retired: b.retired, ..a.clone() }
}

/// The library keys of the symbols the part names.
fn named(part: &Part) -> BTreeSet<String> {
    part.symbol_names().map(|s| library_key(s).to_string()).collect()
}

/// Gives the symbols the part names, and its copies of them, the keys `new` has for theirs; `None` keeps a key.
pub fn rename_symbols(part: &mut Part, new: impl Fn(&str) -> Option<String>) {
    for symbol in part.functions.iter_mut().map(|f| &mut f.symbol).chain([&mut part.symbol, &mut part.plan_symbol]) {
        if let Some(key) = new(library_key(symbol.trim())) {
            *symbol = inputs::placed_as(&key, symbol.trim());
        }
    }
    for copy in &mut part.symbols {
        if let Some(key) = symbols::key(copy).and_then(&new) {
            copy.make_mut()["symbol"]["key"] = key.into();
        }
    }
}

/// Puts a copy of every symbol of the project the part names into the part ([`Part::symbols`]), before it leaves the
/// project or on request, with the day `date`. A copy that is still what the project places stays with its origin, one
/// of another drawing is made anew, and one the part no longer names goes. The symbol variants of the part are its own.
pub fn copy_symbols(prj: &Project, part: &mut Part, date: &str) {
    let names: BTreeSet<String> = {
        let whole = variant::resolve(part, &|n| prj.parts.iter().find(|b| b.number == n));
        named(part).into_iter().filter(|k| k.starts_with(PREFIX) && whole.eplan_variant(k).is_none()).collect()
    };
    part.symbols.retain(|copy| symbols::key(copy).is_none_or(|k| names.contains(k)));
    for own in names.iter().filter_map(|key| project_symbol(prj, key)) {
        if part.symbol_copy(&own.key).and_then(drawing).is_some_and(|copy| same_drawing(&copy, own)) {
            continue;
        }
        let plain = UserSymbol { sort_key: String::new(), number: String::new(), retired: false, ..own.clone() };
        // By its text, which has the short form of the numbers.
        let Some(symbol) = serde_json::to_string(&plain).ok().and_then(|text| serde_json::from_str::<Value>(&text).ok()) else { continue };
        let mut from = json!({ "key": own.key, "name": own.name });
        if !date.is_empty() {
            from["date"] = date.into();
        }
        let copy = json!({ "symbol": symbol, "copied_from": from });
        if drawing(&copy).is_none() {
            continue;
        }
        match part.symbols.iter_mut().find(|e| symbols::key(e) == Some(&own.key)) {
            Some(old) => *old = copy.into(),
            None => part.symbols.push(copy.into()),
        }
    }
}

/// The copies of the part the project has to take for it, each with what is done about another drawing under its key
/// (`None`: there is no symbol of the key). Without an answer in `clash` a symbol the project's own record of the part
/// names stays the project's, and any other copy comes under a new key; a copy the record already has under a new key
/// gets that one in `part`.
fn to_take(prj: &Project, part: &mut Part, clash: Option<Clash>) -> Vec<(UserSymbol, Option<Clash>)> {
    if part.symbols.is_empty() {
        return Vec::new();
    }
    let own = prj.parts.iter().find(|p| p.number == part.number).map(|p| variant::resolve(p, &|n| prj.parts.iter().find(|b| b.number == n)));
    let linked = own.as_deref().map(named).unwrap_or_default();
    let mut out = Vec::new();
    for key in named(part) {
        let Some(mut copy) = part.symbol_copy(&key).and_then(drawing) else { continue };
        if let Some(own) = own.as_ref().filter(|_| clash.is_none() && !linked.contains(&key)) {
            let had = own.symbols.iter().filter_map(|e| drawing(e)).find(|had| linked.contains(&had.key) && same_drawing(&copy, had));
            if let Some(had) = had {
                rename_symbols(part, |k| (k == key).then(|| had.key.clone()));
                copy.key = had.key;
            }
        }
        match project_symbol(prj, &copy.key) {
            None => out.push((copy, None)),
            Some(have) if same_drawing(&copy, have) => {}
            Some(_) => match clash.unwrap_or(if linked.contains(&copy.key) { Clash::Keep } else { Clash::Rename }) {
                Clash::Keep => {}
                answer => out.push((copy, Some(answer))),
            },
        }
    }
    out
}

/// Whether the project has every symbol the part brings, under the keys `part` then names.
pub fn symbols_taken(prj: &Project, part: &mut Part) -> bool {
    to_take(prj, part, None).is_empty()
}

/// Puts the symbols the part carries a copy of and names into the project that lacks them, before the part is placed or
/// becomes one of the project. Where the project has another drawing under the key, `clash` says what is done; without it
/// ([`Clash`]) nothing of the project changes: the copy comes under a new key, but for a part whose record in the project
/// already names the project's symbol. Fails only for [`Clash::Replace`], when a placed symbol would get other
/// connection points.
pub fn take_symbols(prj: &mut Project, part: &mut Part, clash: Option<Clash>) -> Result<(), String> {
    let copies = to_take(prj, part, clash);
    // All before the first is replaced: a refusal leaves the project as it was.
    for (copy, _) in copies.iter().filter(|(_, answer)| *answer == Some(Clash::Replace)) {
        may_replace(prj, copy)?;
    }
    for (copy, answer) in copies {
        if answer == Some(Clash::Replace) {
            replace_symbol(prj, copy);
            continue;
        }
        let key = copy.key.clone();
        let new = merge_symbol_definitions(prj, &[copy]).remove(0);
        if new != key {
            rename_symbols(part, |k| (k == key).then(|| new.clone()));
        }
    }
    Ok(())
}

/// Gives `part`, which took fields of `from`, the copies of the symbols it did not name before (`old`): the names alone
/// would point at nothing, or at another drawing of the project.
pub fn add_named_copies(part: &mut Part, old: &Part, from: &Part) {
    let before = named(old);
    for key in named(part).difference(&before) {
        if let Some(copy) = from.symbols.iter().find(|c| symbols::key(c) == Some(key)).filter(|_| part.symbol_copy(key).is_none()) {
            part.symbols.push(copy.clone());
        }
    }
}

/// Adds the part to those of the project, with the symbols it brings ([`take_symbols`]).
pub fn add_part(prj: &mut Project, mut part: Part) {
    // It fails only for an answer that replaces symbols.
    let _ = take_symbols(prj, &mut part, None);
    prj.parts.push(part);
}

/// Refuses to put `new` in place of the project's symbol when one is placed and would get other connection points.
fn may_replace(prj: &Project, new: &UserSymbol) -> Result<(), String> {
    match project_symbol(prj, &new.key) {
        Some(now) if usage(prj, &new.key) > 0 => {
            let points = |u: &UserSymbol| -> Vec<(String, P)> { u.pins.iter().map(|p| (p.label.clone(), p.pos)).collect() };
            same_points(&new.key, &points(now), &points(new))
        }
        _ => Ok(()),
    }
}

fn replace_symbol(prj: &mut Project, new: UserSymbol) {
    let Some(now) = project_symbol(prj, &new.key).cloned() else { return };
    let standards = prj.standards.libraries.values_mut().filter(|l| l.symbol.contains(&now)).flat_map(|l| l.symbol.iter_mut());
    for held in prj.symbols.iter_mut().chain(standards).filter(|u| **u == now) {
        held.replace_with(new.clone());
    }
}

/// Answers afterwards which symbol the part `number` of the project is placed with where the project has another drawing
/// than its copy: the copy under a new key or in place of the project's symbol, or the project's symbol. A copy that
/// came under a new key is asked about under the key it was copied from.
pub fn use_symbols(prj: &mut Project, number: &str, clash: Clash) -> Result<(), String> {
    let Some(at) = prj.parts.iter().position(|p| p.number == number) else { return Ok(()) };
    let mut part = prj.parts[at].clone();
    let names = named(&part);
    let renamed = |c: &symbols::Copied| c.key.strip_prefix(c.from_key).and_then(|rest| rest.strip_prefix("_import_")).is_some_and(|n| n.parse::<u32>().is_ok());
    let back: Vec<(String, String)> = symbols::list(&part).iter().filter(|c| renamed(c) && !names.contains(c.from_key) && project_symbol(prj, c.from_key).is_some()).map(|c| (c.key.to_string(), c.from_key.to_string())).collect();
    for (key, from) in back {
        if part.symbol_copy(&from).is_none() {
            rename_symbols(&mut part, |k| (k == key).then(|| from.clone()));
        }
    }
    take_symbols(prj, &mut part, Some(clash))?;
    if prj.parts[at] != part {
        prj.parts[at] = part;
    }
    Ok(())
}

/// A part of the project that names a symbol ([`symbol_users`]).
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct SymbolUser {
    /// The part number.
    pub part: String,
    /// The functions that name it, counted from 1.
    pub functions: Vec<usize>,
    /// It is the symbol of the part ([`Part::symbol`]).
    pub symbol: bool,
    /// It is the symbol of the part on installation plans ([`Part::plan_symbol`]).
    pub plan_symbol: bool,
}

/// The parts of the project that name the symbol `key`, at any scale. A function that names a symbol variant of its
/// part, or a symbol the part has a copy of, is left out: the part brings that symbol itself. What a variant inherits is listed with its base.
pub fn symbol_users(prj: &Project, key: &str) -> Vec<SymbolUser> {
    let named = |symbol: &str| library_key(symbol.trim()) == key;
    let user = |p: &Part| {
        let mut functions: Vec<usize> = p.functions.iter().zip(1..).filter(|(f, _)| named(&f.symbol)).map(|(_, n)| n).collect();
        if !functions.is_empty() {
            let whole = variant::resolve(p, &|n| prj.parts.iter().find(|b| b.number == n));
            functions.retain(|n| whole.function_variant(&p.functions[n - 1]).is_none() && !has_copy(&whole, &p.functions[n - 1]));
        }
        let user = SymbolUser { part: p.number.clone(), functions, symbol: named(&p.symbol), plan_symbol: named(&p.plan_symbol) };
        (!user.functions.is_empty() || user.symbol || user.plan_symbol).then_some(user)
    };
    prj.parts.iter().filter_map(user).collect()
}

/// The symbols a function of a part can name in the part editor: the built-in ones and those of the project, but
/// the retired ones and the symbol variants, which are the parts' own.
pub fn function_symbols(prj: &Project) -> Vec<FunctionSymbol> {
    let own = prj.own_symbols().into_iter().filter(|u| !u.retired && u.key.starts_with(crate::symlib::PREFIX) && !u.key.starts_with("user:ema:")).map(|u| u.key.as_str());
    let offered = |key: &str| {
        let (def, kind) = (prj.symbol(key)?, prj.symbol_kind(key)?);
        Some(FunctionSymbol { key: def.key, name: def.name, kind, points: def.pins.len() })
    };
    crate::symbols::library().iter().map(|d| d.key).chain(own).filter_map(offered).collect()
}

#[cfg(test)]
mod tests;
