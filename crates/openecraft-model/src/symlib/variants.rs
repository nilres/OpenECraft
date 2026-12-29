//! Drawn variants of a user symbol (roadmap F05.1): up to eight drawings of one symbol with the
//! same connection points, chosen by a letter from A to H.
//!
//! A variant is no storage of its own. The symbol has the text input [`INPUT`], and every element
//! of a variant the condition `variant = "B"` ([`super::inputs`]), so that everything that draws,
//! checks or exports a symbol with inputs knows them: `user:contactor?variant=B`. An element
//! without such a condition is there in every variant.
//!
//! Beside them a symbol can have a drawing for the contact images its device draws, the variant [`CONTACT_IMAGE`]: made,
//! changed and removed as they are, never placed.

use super::inputs::{self, condition, moved_fields, set_condition, Values};
use super::{SymbolInput, UserPin, UserSymbol};
use crate::model::symlib::InputKind;
use crate::symbols::{self, Prim};
use openecraft_base::geom::{p, P};
use openecraft_i18n::{tr, tr_fmt};
use std::collections::BTreeMap;

/// The input that chooses the variant.
pub const INPUT: &str = "variant";

/// The letters of the variants of a symbol.
pub const LETTERS: [&str; 8] = ["A", "B", "C", "D", "E", "F", "G", "H"];

/// The variant drawn for the symbol in a contact image, the last of its variants.
pub const CONTACT_IMAGE: &str = "image";

/// The letters among the variants `values`, without the one for contact images.
fn placeable(values: &[String]) -> &[String] {
    match values {
        [letters @ .., last] if last == CONTACT_IMAGE => letters,
        letters => letters,
    }
}

fn is_variants(input: &SymbolInput) -> bool {
    let letters = placeable(&input.values);
    input.name == INPUT && input.kind == InputKind::Text && !letters.is_empty() && letters.iter().all(|v| LETTERS.contains(&v.as_str()))
}

/// The letters of the variants of `u` that can be placed; none for a symbol with one drawing.
pub fn letters(u: &UserSymbol) -> &[String] {
    placeable(all(u))
}

/// The variants of `u`, the one for contact images among them.
pub fn all(u: &UserSymbol) -> &[String] {
    u.inputs.iter().find(|i| is_variants(i)).map_or(&[], |i| &i.values)
}

/// Whether `u` has a drawing for contact images.
pub fn has_contact_image(u: &UserSymbol) -> bool {
    all(u).last().is_some_and(|v| v == CONTACT_IMAGE)
}

/// The key that draws the symbol placed as `key` in a contact image, with its other values and in its own size; none for a
/// symbol without a variant for it.
pub fn contact_image_key(prj: &crate::model::Project, key: &str) -> Option<String> {
    super::library_symbol(prj, key).filter(|u| has_contact_image(u))?;
    let mut values = inputs::values_of(key);
    values.insert(INPUT.into(), CONTACT_IMAGE.into());
    Some(inputs::with_values(super::library_key(key), &values))
}

/// Why the symbol `key` cannot be placed: its variant is the one for contact images.
pub fn not_placeable(prj: &crate::model::Project, key: &str) -> Option<String> {
    refused(&super::library_symbol(prj, key)?.inputs, &inputs::values_of(key))
}

/// A variant as a user names it: the letters in either case.
fn named(name: &str) -> String {
    let name = name.trim();
    if name.eq_ignore_ascii_case(CONTACT_IMAGE) { CONTACT_IMAGE.into() } else { name.to_uppercase() }
}

/// Why `values` cannot be those of a placed symbol.
pub(super) fn refused(inputs: &[SymbolInput], values: &Values) -> Option<String> {
    let image = values.get(INPUT).is_some_and(|v| v.trim() == CONTACT_IMAGE) && inputs.iter().any(is_variants);
    image.then(|| tr("The contact image variant is drawn in contact images and cannot be placed").to_string())
}

/// The variant a placement without a letter draws.
pub fn default_letter(u: &UserSymbol) -> Option<&str> {
    let input = u.inputs.iter().find(|i| is_variants(i))?;
    input.default.as_ref().filter(|d| placeable(&input.values).contains(d)).or(input.values.first()).map(String::as_str)
}

/// The variant `values` draws of `u`: the default for a letter it does not have.
pub fn letter_of<'a>(u: &'a UserSymbol, values: &Values) -> Option<&'a str> {
    let own = values.get(INPUT).and_then(|v| all(u).iter().find(|l| *l == v.trim()));
    own.map(String::as_str).or_else(|| default_letter(u))
}

/// `values` without a letter the symbol does not have (any more): it draws its default.
pub(super) fn settled(u: &UserSymbol, values: &Values) -> Option<Values> {
    let letter = values.get(INPUT)?;
    let known = all(u);
    if known.is_empty() || known.iter().any(|l| l == letter.trim()) {
        return None;
    }
    let mut out = values.clone();
    out.remove(INPUT);
    Some(out)
}

/// The placed key with the variant after the one it draws, the first after the last; none for a
/// symbol without variants.
pub fn next_key(prj: &crate::model::Project, key: &str) -> Option<String> {
    let u = super::library_symbol(prj, key)?;
    let letters = letters(u);
    let now = letter_of(u, &inputs::values_of(key))?;
    let next = &letters[letters.iter().position(|l| l == now).map_or(0, |i| i + 1) % letters.len()];
    Some(key_of(u, key, next))
}

/// The placed key with the variant `letter` of its symbol `u`; the default one is not named.
pub fn key_of(u: &UserSymbol, key: &str, letter: &str) -> String {
    let mut values = inputs::values_of(key);
    if Some(letter) == default_letter(u) {
        values.remove(INPUT);
    } else {
        values.insert(INPUT.into(), letter.to_string());
    }
    inputs::with_values(key, &values)
}

/// The variant of `u` a user names, in either case; refused for one it does not have and for the one that is never placed.
pub fn placeable_letter(u: &UserSymbol, letter: &str) -> Result<String, String> {
    let letter = named(letter);
    if let Some(why) = refused(&u.inputs, &[(INPUT.to_string(), letter.clone())].into()) {
        return Err(why);
    }
    if letters(u).contains(&letter) { Ok(letter) } else { Err(tr_fmt!("The symbol has no variant {}", letter)) }
}

/// The library key `key` with the variant `letter` named, the default one too: what is kept for that variant alone goes by it.
pub fn named_key(key: &str, letter: &str) -> String {
    inputs::with_values(key, &[(INPUT.to_string(), letter.to_string())].into())
}

impl crate::model::Project {
    /// The key what the variant the placed key `key` draws has of its own is kept under ([`named_key`]); none for a symbol
    /// with one drawing.
    pub fn variant_key(&self, key: &str) -> Option<String> {
        let letter = letter_of(super::library_symbol(self, key)?, &inputs::values_of(key))?;
        Some(named_key(super::library_key(key), letter))
    }

    /// The keys a default of the placed key `key` is looked up by: that of its variant, then that of its symbol.
    pub fn variant_and_library_key<'a>(&self, key: &'a str) -> (Option<String>, &'a str) {
        (self.variant_key(key), super::library_key(key))
    }
}

/// Makes `letter` the variant a placement without a letter draws. Gives the one before.
pub fn set_default(u: &mut UserSymbol, letter: &str) -> Result<String, String> {
    let letter = placeable_letter(u, letter)?;
    let before = default_letter(u).unwrap_or(LETTERS[0]).to_string();
    if let Some(input) = u.inputs.iter_mut().find(|i| is_variants(i)) {
        input.default = Some(letter);
    }
    Ok(before)
}

/// The condition of an element without the variant it is bound to, and the letter of that one.
pub fn split(when: &str) -> (&str, Option<&str>) {
    let bound = |rest: &str| LETTERS.into_iter().chain([CONTACT_IMAGE]).find(|l| rest == format!("{INPUT} = \"{l}\""));
    let when = when.trim();
    if let Some(letter) = bound(when) {
        return ("", Some(letter));
    }
    match when.rsplit_once(") and ") {
        Some((base, rest)) if base.starts_with('(') => match bound(rest) {
            Some(letter) => (&base[1..], Some(letter)),
            None => (when, None),
        },
        _ => (when, None),
    }
}

/// The condition `base` in the variant `letter` alone.
fn joined(base: &str, letter: &str) -> String {
    match base.trim() {
        "" => format!("{INPUT} = \"{letter}\""),
        base => format!("({base}) and {INPUT} = \"{letter}\""),
    }
}

/// Binds the elements of `u` from the place `prims` / `pins` of their list on that have no
/// condition to the variant `letter`: those just drawn while it is shown.
pub fn bind_new(u: &mut UserSymbol, prims: usize, pins: usize, letter: &str) {
    if !all(u).iter().any(|l| l == letter) {
        return;
    }
    for prim in u.prims.iter_mut().skip(prims).filter(|prim| !matches!(prim, Prim::When { .. })) {
        set_condition(prim, &joined("", letter));
    }
    for pin in u.pins.iter_mut().skip(pins).filter(|pin| pin.when.is_empty()) {
        pin.when = joined("", letter);
    }
}

/// Copies the connection point `i` with everything the symbol keeps by its index, turned.
fn copy_pin(u: &mut UserSymbol, i: usize, when: String, rot: u8, mirror: bool) -> usize {
    let new = u.pins.len();
    u.pins.push(UserPin { pos: turned(u.pins[i].pos, rot, mirror), when, ..u.pins[i].clone() });
    if let Some(kind) = u.fluid_ports.get(&i).copied() {
        u.fluid_ports.insert(new, kind);
    }
    if let Some(mask) = u.pin_directions.get(&i).copied() {
        u.pin_directions.insert(new, symbols::turned_directions(mask, rot, mirror));
    }
    if let Some(side) = u.pin_label_sides.get(&i).copied() {
        u.pin_label_sides.insert(new, side.on_page(rot, mirror));
    }
    new
}

/// Copies the elements `prims` and `pins` of `u` into the variant `letter`, turned; `origin` gets
/// the connection point each new one was copied from. Gives the places of the new ones.
fn copy_into(u: &mut UserSymbol, prims: &[usize], pins: &[usize], letter: &str, rot: u8, mirror: bool, origin: &mut Vec<usize>) -> BTreeMap<usize, usize> {
    let mut places = BTreeMap::new();
    for &i in pins {
        let when = joined(split(&u.pins[i].when).0, letter);
        places.insert(i, copy_pin(u, i, when, rot, mirror));
        origin.push(origin[i]);
    }
    let bounds = symbols::bounds_of(&prims.iter().map(|&i| u.prims[i].plain().clone()).collect::<Vec<_>>(), std::iter::empty());
    for &i in prims {
        let when = condition(&u.prims[i]);
        let at = |pin: usize| places.get(&pin).copied();
        let Some(mut copy) = moved_fields(u.prims[i].plain(), &at) else { continue };
        turn(&mut copy, rot, mirror, bounds);
        set_condition(&mut copy, &joined(split(&when).0, letter));
        u.prims.push(copy);
    }
    let bridges: Vec<_> = u.bridges.iter().filter_map(|(a, b)| Some((*places.get(a)?, *places.get(b)?))).collect();
    u.bridges.extend(bridges);
    places
}

/// Gives every element that several variants share to each of them, so that one can be turned or
/// changed alone.
fn separate(u: &mut UserSymbol, origin: &mut Vec<usize>) {
    let Some(first) = default_letter(u).map(str::to_string) else { return };
    let prims: Vec<usize> = (0..u.prims.len()).filter(|&i| split(&condition(&u.prims[i])).1.is_none()).collect();
    let pins: Vec<usize> = (0..u.pins.len()).filter(|&i| split(&u.pins[i].when).1.is_none()).collect();
    for letter in all(u).to_vec().iter().filter(|l| **l != first) {
        let (drawn, bridged) = (u.prims.len(), u.bridges.len());
        let places = copy_into(u, &prims, &pins, letter, 0, false, origin);
        // What the variant had of its own names its own points now.
        let at = |pin: usize| places.get(&pin).copied().unwrap_or(pin);
        for i in (0..drawn).filter(|&i| split(&condition(&u.prims[i])).1 == Some(letter.as_str())).collect::<Vec<_>>() {
            if let Some(prim) = moved_fields(&u.prims[i], &|pin| Some(at(pin))) {
                u.prims[i] = prim;
            }
        }
        let own = |pin: usize| split(&u.pins[pin].when).1 == Some(letter.as_str());
        let mixed: Vec<_> = u.bridges[..bridged].iter().filter(|&&(a, b)| own(a) != own(b) && own(at(a)) && own(at(b))).map(|&(a, b)| (at(a), at(b))).collect();
        u.bridges.extend(mixed);
    }
    for i in prims {
        let when = joined(&condition(&u.prims[i]), &first);
        set_condition(&mut u.prims[i], &when);
    }
    for i in pins {
        u.pins[i].when = joined(&u.pins[i].when, &first);
    }
}

/// Makes the variant `letter` (none: the next free one) of `u` as a copy of the variant `from`
/// (none: the default), mirrored and then turned by `rot` quarter turns. The first one makes the
/// drawing there is variant A; [`CONTACT_IMAGE`] is made when it is asked for only. Gives its letter and for each connection point the one of `u` before it stands for.
pub fn make(u: &mut UserSymbol, letter: Option<&str>, from: Option<&str>, rot: u8, mirror: bool) -> Result<(String, Vec<usize>), String> {
    if !u.plc_channels.is_empty() {
        return Err(tr("A symbol with PLC channels has no variants: its channels name their connection points").to_string());
    }
    let mut had = all(u).to_vec();
    if had.is_empty() {
        if u.inputs.iter().any(|i| i.name == INPUT) {
            return Err(tr_fmt!("The symbol has an input {} of its own; rename it first", INPUT));
        }
        had.push(LETTERS[0].to_string());
    }
    let letter = match letter.map(named) {
        Some(l) if l != CONTACT_IMAGE && !LETTERS.contains(&l.as_str()) => return Err(tr_fmt!("{} is no variant: the letters are A to H", l)),
        Some(l) if had.contains(&l) => return Err(tr_fmt!("The symbol has the variant {} already", l)),
        Some(l) => l,
        None => LETTERS.iter().find(|l| !had.iter().any(|h| h == **l)).ok_or_else(|| tr("The symbol has all eight variants").to_string())?.to_string(),
    };
    let from = match from.map(named) {
        Some(l) if !had.contains(&l) => return Err(tr_fmt!("The symbol has no variant {}", l)),
        Some(l) => l,
        None => default_letter(u).unwrap_or(LETTERS[0]).to_string(),
    };
    if letters(u).is_empty() {
        u.inputs.push(SymbolInput { name: INPUT.into(), kind: InputKind::Text, default: Some(LETTERS[0].into()), values: had });
    }
    let mut origin: Vec<usize> = (0..u.pins.len()).collect();
    separate(u, &mut origin);
    let of = |when: &str| split(when).1 == Some(from.as_str());
    let prims: Vec<usize> = (0..u.prims.len()).filter(|&i| of(&condition(&u.prims[i]))).collect();
    let pins: Vec<usize> = (0..u.pins.len()).filter(|&i| of(&u.pins[i].when)).collect();
    copy_into(u, &prims, &pins, &letter, rot % 4, mirror, &mut origin);
    if let Some(input) = u.inputs.iter_mut().find(|i| is_variants(i)) {
        input.values.push(letter.clone());
        input.values.sort();
    }
    Ok((letter, origin))
}

/// Removes the variant `letter` with its elements; with the last but one the symbol has one
/// drawing again and no variants. Gives for each connection point left the one before it is.
pub fn remove(u: &mut UserSymbol, letter: &str) -> Result<Vec<usize>, String> {
    let letter = named(letter);
    if !all(u).contains(&letter) {
        return Err(tr_fmt!("The symbol has no variant {}", letter));
    }
    if default_letter(u) == Some(letter.as_str()) {
        return Err(tr_fmt!("Variant {} is the default of the symbol and cannot be deleted", letter));
    }
    let kept: Vec<usize> = (0..u.pins.len()).filter(|&i| split(&u.pins[i].when).1 != Some(letter.as_str())).collect();
    let at = |old: usize| kept.iter().position(|k| *k == old);
    u.prims = u.prims.iter().filter(|prim| split(&condition(prim)).1 != Some(letter.as_str())).filter_map(|prim| moved_fields(prim, &at)).collect();
    u.pins = kept.iter().map(|&i| u.pins[i].clone()).collect();
    u.fluid_ports = u.fluid_ports.iter().filter_map(|(i, v)| Some((at(*i)?, *v))).collect();
    u.pin_directions = u.pin_directions.iter().filter_map(|(i, v)| Some((at(*i)?, *v))).collect();
    u.pin_label_sides = u.pin_label_sides.iter().filter_map(|(i, v)| Some((at(*i)?, *v))).collect();
    u.bridges = u.bridges.iter().filter_map(|&(a, b)| Some((at(a)?, at(b)?))).collect();
    if let Some(input) = u.inputs.iter_mut().find(|i| is_variants(i)) {
        input.values.retain(|l| *l != letter);
    }
    if let [last] = all(u) {
        let last = last.clone();
        let freed = |when: &str| match split(when) {
            (base, Some(l)) if l == last => Some(base.to_string()),
            _ => None,
        };
        for prim in &mut u.prims {
            if let Some(base) = freed(&condition(prim)) {
                set_condition(prim, &base);
            }
        }
        for pin in &mut u.pins {
            if let Some(base) = freed(&pin.when) {
                pin.when = base;
            }
        }
        // A condition written by hand may still read it.
        if !inputs::conditions(u).iter().any(|when| openecraft_base::format_lang::parse(when).is_ok_and(|e| openecraft_base::format_lang::names(&e).iter().any(|n| *n == INPUT))) {
            u.inputs.retain(|i| !is_variants(i));
        }
    }
    Ok(kept)
}

/// Whether two connection points are never there together: those of two variants.
pub(super) fn apart(a: &UserPin, b: &UserPin) -> bool {
    matches!((split(&a.when).1, split(&b.when).1), (Some(a), Some(b)) if a != b)
}

/// A point turned about the insertion point, without a negative zero in the file.
fn turned(q: P, rot: u8, mirror: bool) -> P {
    let q = q.transform(rot, mirror);
    p(q.x + 0.0, q.y + 0.0)
}

/// Turns a graphic about the insertion point as a placement turned so draws it; texts stay
/// readable. `bounds` are those of the graphics it belongs to.
fn turn(prim: &mut Prim, rot: u8, mirror: bool, bounds: openecraft_base::geom::R) {
    if rot == 0 && !mirror {
        return;
    }
    let q = |at: &mut P| *at = turned(*at, rot, mirror);
    // The direction of a text; a mirrored one runs the other way from the other side.
    let direction = |angle: f32, anchor: &mut symbols::Anchor| {
        if mirror {
            *anchor = anchor.opposite();
        }
        let angle = if mirror { -angle } else { angle } - 90.0 * f32::from(rot);
        180.0 - (180.0 - angle).rem_euclid(360.0)
    };
    let field = matches!(prim, Prim::Field { kind, .. } if *kind != symbols::FieldKind::FunctionText);
    match prim {
        Prim::Image { corners, .. } | Prim::PartPicture { corners, .. } => corners.iter_mut().for_each(q),
        Prim::Line { a, b, .. } => [a, b].into_iter().for_each(q),
        Prim::Poly { pts, .. } | Prim::Path { pts, .. } => pts.iter_mut().for_each(q),
        Prim::Circle { c, .. } => q(c),
        Prim::Text { pos, anchor, angle, .. } | Prim::Field { pos, anchor, angle, .. } => {
            match angle {
                Some(a) => {
                    *a = direction(*a, anchor);
                    // A field is drawn as its angle says, a text upright whatever it is.
                    if field && (*a > 90.0 || *a <= -90.0) {
                        *a += if *a > 0.0 { -180.0 } else { 180.0 };
                        *anchor = anchor.opposite();
                    }
                }
                None => *anchor = symbols::turned_anchor(*anchor, rot, mirror, *pos, || bounds),
            }
            q(pos);
        }
        Prim::PropertyBlock(block) => {
            block.angle = direction(block.angle, &mut block.anchor);
            q(&mut block.pos);
            q(&mut block.step);
        }
        Prim::When { draw, .. } => turn(draw, rot, mirror, bounds),
    }
}

#[cfg(test)]
mod tests;
