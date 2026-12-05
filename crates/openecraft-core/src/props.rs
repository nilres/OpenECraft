//! Property placement: properties shown as texts beside a symbol, the position of
//! the tag block, and placement schemes – named arrangements of properties that are
//! applied to symbols and updated on all symbols using them.

use openecraft_i18n::{tr, tr_const, tr_fmt};
use crate::geom::{p, P};
use crate::model::*;
use crate::properties;
use crate::symlib::Symbols;
use std::sync::OnceLock;
pub use crate::model::{default_anchor, is_left, migrate};
pub use crate::model::props::Scheme;
pub mod layout;

/// Text of a placed property ("" if it has no value): the value in the unit, decimal
/// places and date format of the placement, with the property name in front and in
/// the languages the placement shows.
pub fn text(prj: &Project, page_i: usize, s: &SymbolInst, pp: &PlacedProp) -> String {
    let Some(d) = properties::valid_key(prj, &pp.key) else { return String::new() };
    // A property of several kinds is read from the first object the symbol has.
    let kinds = if d.kinds.is_empty() { std::slice::from_ref(&d.class) } else { &d.kinds[..] };
    let Some(obj) = kinds.iter().find_map(|c| properties::object_at_symbol(prj, page_i, s, *c)) else { return String::new() };
    let raw = properties::get(prj, &obj, &pp.key);
    let v = format_value(d, &raw, &pp.value);
    if v.is_empty() {
        return v;
    }
    let neutral = pp.format.languages == PropLanguages::Neutral;
    let name = (pp.name && !neutral).then(|| d.title_of(&pp.key));
    let with_name = |t: String| match &name {
        Some(n) => format!("{n}: {t}"),
        None => t,
    };
    let langs = &prj.languages;
    match &pp.format.languages {
        PropLanguages::Source => with_name(v),
        PropLanguages::Neutral => v,
        PropLanguages::One(code) => with_name(langs.translate(&v, code)),
        PropLanguages::Stacked | PropLanguages::SideBySide => {
            let mut shown: Vec<String> = Vec::new();
            for l in langs.all() {
                let t = with_name(langs.translate(&v, &l));
                if !shown.contains(&t) {
                    shown.push(t);
                }
            }
            shown.join(if pp.format.languages == PropLanguages::Stacked { "\n" } else { " / " })
        }
    }
}

/// A value as shown with the unit, decimal places, zero as blank and date format of a
/// placement (the property's own display where the placement sets none).
pub fn format_value(d: &properties::PropDef, raw: &str, f: &PropValueFormat) -> String {
    if raw.is_empty() {
        return String::new();
    }
    if *f == PropValueFormat::default() {
        return d.format(raw);
    }
    let number = |x: f64| match f.decimals {
        Some(n) => format!("{x:.*}", n as usize),
        None => crate::model::prop_value::shown(x),
    };
    let with_unit = |x: f64, unit: &str| {
        if f.blank_zero && x == 0.0 {
            String::new()
        } else if unit.is_empty() {
            number(x)
        } else {
            format!("{} {unit}", number(x))
        }
    };
    match d.parse_value(raw) {
        properties::PropValue::Quantity { si, group } if d.ty == properties::DataType::Quantity => {
            let unit = group.unit(&f.unit).or_else(|| group.unit(&d.unit)).unwrap_or(group.base());
            with_unit(unit.from_si(si), unit.symbol)
        }
        properties::PropValue::Int(n) if d.ty == properties::DataType::Integer => with_unit(n as f64, &d.unit),
        properties::PropValue::Real(x) if d.ty == properties::DataType::Real => with_unit(x, &d.unit),
        properties::PropValue::Date(t) | properties::PropValue::DateTime(t) => date_text(&t, f.date),
        _ => d.format(raw),
    }
}

/// `YYYY-MM-DD` with an optional `THH:MM` in the date format.
fn date_text(t: &str, format: DateFormat) -> String {
    let (date, time) = t.split_once('T').unwrap_or((t, ""));
    let parts: Vec<&str> = date.split('-').collect();
    let day = match (format, parts.as_slice()) {
        (DateFormat::Dmy, [y, m, d]) => format!("{d}.{m}.{y}"),
        (DateFormat::Mdy, [y, m, d]) => format!("{m}/{d}/{y}"),
        _ => date.to_string(),
    };
    if time.is_empty() { day } else { format!("{day} {time}") }
}

/// A symbol block resolves part data on its function's selected assignment.
pub fn function_property_text(prj: &Project, id: u64, key: &str) -> String {
    properties::display(prj, &properties::Object::Function(id), key)
}

/// Drawing and cable fields use their context; part fields retain function selection.
pub fn symbol_property_text(prj:&Project,page_i:usize,symbol:&SymbolInst,key:&str)->String {
    if let Some(definition)=properties::valid_key(prj,key)
        .filter(|d|matches!(d.class,properties::ObjectClass::Project|properties::ObjectClass::Page|properties::ObjectClass::Cable)) {
        return properties::object_at_symbol(prj,page_i,symbol,definition.class)
            .map(|object|properties::display(prj,&object,key)).unwrap_or_default();
    }
    function_property_text(prj,symbol.id,key)
}

/// Reference point of placed properties and schemes: right of and below the
/// symbol graphics, relative to the symbol position.
pub fn reference(symbols: &Symbols, s: &SymbolInst) -> P {
    symbols.get(&s.sym).map(|d| s.bounds(&d).max - s.pos + p(1.5, 2.0)).unwrap_or_default()
}

/// Adds a property text below the ones already placed.
pub fn add(symbols: &Symbols, s: &mut SymbolInst, key: &str) {
    let below = reference(symbols, s);
    let y = s.props.iter().map(|p| p.offset.y + 2.8).fold(below.y, f32::max);
    s.props.push(PlacedProp { key: key.into(), offset: p(below.x, y), ..Default::default() });
}

// ------------------------------------------------------------------- schemes

impl Scheme {
    pub fn title(&self) -> String {
        if self.builtin { tr_static(&self.name) } else { self.name.clone() }
    }
}

const BUILTIN: &[(&str, &[&str])] = &[
    (tr_const!("Description"), &["device.description"]),
    (tr_const!("Description and part"), &["device.description", "device.parts"]),
    (tr_const!("Part data"), &["device.parts", "device.type_numbers", "device.manufacturers"]),
    (tr_const!("Technical data"), &["device.rated_voltage", "device.rated_current", "device.rated_power"]),
    (tr_const!("Motor data"), &["device.rated_power", "device.rated_current", "device.speed"]),
    (tr_const!("Protection setting"), &["device.characteristic", "device.rated_current", "device.current_setting"]),
    (tr_const!("PLC data"), &["plc.symbolic", "plc.comment"]),
    (tr_const!("Terminal data"), &["terminal.description", "terminal.cross_section"]),
];

fn tr_static(name: &str) -> String {
    BUILTIN.iter().find(|b| b.0 == name).map(|b| tr(b.0).to_string()).unwrap_or_else(|| name.to_string())
}

/// The built-in schemes.
pub fn builtin_schemes() -> &'static [Scheme] {
    static SCHEMES: OnceLock<Vec<Scheme>> = OnceLock::new();
    SCHEMES.get_or_init(|| {
        BUILTIN
            .iter()
            .map(|(name, keys)| Scheme {
                name: name.to_string(),
                description: String::new(),
                entries: keys.iter().enumerate().map(|(i, k)| PlacedProp { key: k.to_string(), offset: p(0.0, i as f32 * 2.8), ..Default::default() }).collect(),
                builtin: true,
                ..Default::default()
            })
            .collect()
    })
}

pub fn builtin_scheme(name: &str) -> Option<&'static Scheme> {
    builtin_schemes().iter().find(|s| s.name == name)
}

/// A scheme by name: built-in or the project's.
pub fn scheme<'a>(prj: &'a Project, name: &str) -> Option<&'a Scheme> {
    builtin_scheme(name).or_else(|| prj.property_db.schemes.iter().find(|s| s.name == name))
}

pub fn all_schemes(prj: &Project) -> impl Iterator<Item = &Scheme> {
    builtin_schemes().iter().chain(prj.property_db.schemes.iter())
}

/// How far a scheme moves a text with the symbol: only what is measured from the
/// insertion point; a docked text moves with the one it is docked to, and the column
/// and row of the page path are the page's.
fn moved_by(pp: &PlacedProp, reference: P) -> P {
    if pp.position.dock.is_some() || pp.position.base != PropBase::Insertion {
        return P::default();
    }
    p(if pp.position.x_from_column { 0.0 } else { reference.x }, if pp.position.y_from_row { 0.0 } else { reference.y })
}

/// A scheme from the properties placed at a symbol.
pub fn capture(symbols: &Symbols, s: &SymbolInst, name: &str) -> Scheme {
    let r = reference(symbols, s);
    let entries = s.props.iter().map(|pp| PlacedProp { offset: pp.offset - moved_by(pp, r), ..pp.clone() }).collect();
    Scheme { name: name.trim().into(), entries, pin_labels: s.pin_text.clone(), contact_image: s.contact_text.clone(), ..Default::default() }
}

/// Places the properties of a scheme at a symbol (replacing the ones placed so far).
pub fn apply_scheme(symbols: &Symbols, s: &mut SymbolInst, scheme: &Scheme) {
    let r = reference(symbols, s);
    s.props = scheme.entries.iter().map(|e| PlacedProp { offset: e.offset + moved_by(e, r), ..e.clone() }).collect();
    s.pin_text = scheme.pin_labels.clone();
    s.contact_text = scheme.contact_image.clone();
    s.scheme = scheme.name.clone();
}

/// Makes a scheme the default of a symbol variant (empty `scheme_name`: none).
pub fn set_default(prj: &mut Project, symbol: &str, scheme_name: &str) -> Result<(), String> {
    let symbol = crate::symlib::scale_of(symbol.trim()).0;
    if prj.symbol(symbol).is_none() {
        return Err(tr_fmt!("Unknown symbol: {}", symbol));
    }
    if scheme_name.is_empty() {
        prj.property_db.symbol_schemes.remove(symbol);
    } else if scheme(prj, scheme_name).is_none() {
        return Err(tr_fmt!("Unknown scheme: {}", scheme_name));
    } else {
        prj.property_db.symbol_schemes.insert(symbol.into(), scheme_name.into());
    }
    Ok(())
}

/// The project's schemes that nothing uses: no symbol was taken from them and they
/// are no default of a symbol variant or function definition.
pub fn unused_schemes(prj: &Project) -> Vec<&Scheme> {
    prj.property_db.unused_schemes(&prj.scheme_usage())
}

/// Takes the settings of the placed property `from` (text height, horizontal alignment, text, format, text box, alignment
/// box, value and unit, name shown; not its place) into the entries of the scheme that
/// show the same property. Returns whether an entry changed.
pub fn take_settings(scheme: &mut Scheme, from: &PlacedProp) -> bool {
    let mut changed = false;
    for e in scheme.entries.iter_mut().filter(|e| e.key == from.key) {
        let before = e.clone();
        *e = PlacedProp {
            name: from.name,
            size: from.size,
            anchor: from.anchor,
            text: from.text.clone(),
            format: from.format.clone(),
            text_box: from.text_box.clone(),
            fit: from.fit.clone(),
            value: from.value.clone(),
            ..before.clone()
        };
        changed |= *e != before;
    }
    changed
}

/// Changes the schemes `names` (empty: all project schemes) with `edit`, which tells
/// whether it changed the scheme it got, and places every changed scheme again at the
/// symbols using it. All or none: nothing changes when `edit` or the check fails.
/// Returns the names of the schemes changed and the number of symbols updated.
pub fn edit_many(prj: &mut Project, names: &[String], mut edit: impl FnMut(&mut Scheme) -> Result<bool, String>) -> Result<(Vec<String>, usize), String> {
    for n in names {
        if builtin_scheme(n).is_some() {
            return Err(tr_fmt!("{} is a built-in scheme", n));
        }
        if !prj.property_db.schemes.iter().any(|s| &s.name == n) {
            return Err(tr_fmt!("Unknown scheme: {}", n));
        }
    }
    let mut changed = Vec::new();
    let mut edited = prj.property_db.schemes.clone();
    for s in edited.iter_mut().filter(|s| names.is_empty() || names.contains(&s.name)) {
        if edit(s)? {
            changed.push(s.name.clone());
        }
    }
    for s in edited.iter().filter(|s| changed.contains(&s.name)) {
        if let Some(e) = s.entries.iter().find(|e| properties::valid_key(prj, &e.key).is_none()) {
            return Err(tr_fmt!("Unknown property: {}", e.key));
        }
    }
    prj.property_db.schemes = edited;
    let symbols = changed.iter().map(|n| reapply(prj, n)).sum();
    Ok((changed, symbols))
}

/// Adds or replaces a project scheme.
pub fn define_scheme(prj: &mut Project, scheme: Scheme) -> Result<(), String> {
    if scheme.name.trim().is_empty() {
        return Err(tr("The scheme needs a name").into());
    }
    if builtin_scheme(&scheme.name).is_some() {
        return Err(tr_fmt!("{} is a built-in scheme", scheme.name));
    }
    if let Some(e) = scheme.entries.iter().find(|e| properties::valid_key(prj, &e.key).is_none()) {
        return Err(tr_fmt!("Unknown property: {}", e.key));
    }
    let scheme = Scheme { builtin: false, ..scheme };
    match prj.property_db.schemes.iter_mut().find(|s| s.name == scheme.name) {
        Some(s) => *s = scheme,
        None => prj.property_db.schemes.push(scheme),
    }
    Ok(())
}

/// Removes a project scheme; symbols using it keep their placed properties.
pub fn remove_scheme(prj: &mut Project, name: &str) {
    prj.property_db.schemes.retain(|s| s.name != name);
    prj.property_db.symbol_schemes.retain(|_, n| n != name);
    prj.property_db.functions.iter_mut().filter(|d| d.scheme == name).for_each(|d| d.scheme.clear());
    for s in prj.pages.iter_mut().flat_map(|pg| pg.symbols.iter_mut()).filter(|s| s.scheme == name) {
        s.scheme.clear();
    }
}

/// Places the scheme again at all symbols of editable pages that use it. Returns
/// the number of symbols updated.
pub fn reapply(prj: &mut Project, name: &str) -> usize {
    let symbols = prj.symbol_table();
    let Some(scheme) = scheme(prj, name).cloned() else { return 0 };
    let mut n = 0;
    for pg in prj.pages.iter_mut().filter(|pg| pg.is_editable()) {
        for s in pg.symbols.iter_mut().filter(|s| s.scheme == name) {
            apply_scheme(&symbols, s, &scheme);
            n += 1;
        }
    }
    n
}

/// Applies a scheme to symbols by id (on editable pages). Returns the number changed.
pub fn apply_to(prj: &mut Project, name: &str, ids: &[u64]) -> Result<usize, String> {
    let symbols = prj.symbol_table();
    let scheme = scheme(prj, name).cloned().ok_or_else(|| tr_fmt!("Unknown scheme: {}", name))?;
    let mut n = 0;
    for pg in prj.pages.iter_mut().filter(|pg| pg.is_editable()) {
        for s in pg.symbols.iter_mut().filter(|s| ids.contains(&s.id)) {
            apply_scheme(&symbols, s, &scheme);
            n += 1;
        }
    }
    Ok(n)
}

#[cfg(test)]
mod tests;
