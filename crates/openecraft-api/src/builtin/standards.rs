//! The standards of the project (roadmap 3.6): the ordered list that every lookup of a
//! library item walks down to General, the lists of single kinds, pinned items and the
//! items of the standards other than General (`openecraft_core::model::standards`).

use crate::params::{optional, param, Args, Kind};
use crate::{Info, Plugin, Registry};
use super::{add_ctx_commands, info, CtxSpec};
use openecraft_core::model::standards::{Library, Standards, GENERAL, KINDS};
use openecraft_core::model::Project;
use openecraft_i18n::{tr_const, tr_fmt};
use serde_json::{json, Value};

pub struct StandardsPlugin;

impl Plugin for StandardsPlugin {
    fn info(&self) -> Info {
        info("standards", tr_const!("Standards"), tr_const!("The ordered standards of the project that library items are looked up in, first match down to General"))
    }

    fn register(&self, reg: &mut Registry) -> Result<(), String> {
        add_ctx_commands(reg, CTX_COMMANDS)
    }
}

pub static CTX_COMMANDS: &[CtxSpec] = &[
    CtxSpec {
        name: "list_standards",
        help: tr_const!("Shows the standards of the project in their order, the lists of single kinds, the pinned items and how many items each standard holds"),
        params: &[],
        run: |c, _| Ok(show(c.project())),
    },
    CtxSpec {
        name: "set_standards",
        help: tr_const!("Sets the standards of the project in their order; General always comes last"),
        params: &[
            param("order", Kind::Str, tr_const!("Standards separated by commas, first match wins, e.g. acme, nfpa; empty: General alone")),
            optional("kind", Kind::Str, tr_const!("Only for this kind of library item (e.g. plot_frame); an empty order takes the kind back to the project's list")),
        ],
        run: |c, a| c.edit(|p| set_order(p, a)),
    },
    CtxSpec {
        name: "pin_library_item",
        help: tr_const!("Pins a library item to a standard, so that its key resolves from there whatever stands in front of it"),
        params: &[
            param("kind", Kind::Str, tr_const!("Kind of library item, e.g. symbol, plot_frame, macro")),
            param("key", Kind::Str, tr_const!("Key of the item: its number or name")),
            param("standard", Kind::Str, tr_const!("The standard; empty takes the pin back")),
        ],
        run: |c, a| c.edit(|p| pin(p, a)),
    },
    CtxSpec {
        name: "copy_library_item",
        help: tr_const!("Copies a library item into a standard other than General, as the project resolves it now or from another standard"),
        params: &[
            param("kind", Kind::Str, tr_const!("Kind of library item, e.g. symbol, plot_frame, macro")),
            param("key", Kind::Str, tr_const!("Key of the item: its number or name")),
            param("standard", Kind::Str, tr_const!("The standard to copy it into")),
            optional("from", Kind::Str, tr_const!("The standard to copy it from (default: the one it resolves from)")),
        ],
        run: |c, a| c.edit(|p| copy(p, a)),
    },
    CtxSpec {
        name: "remove_library_item",
        help: tr_const!("Removes a library item from a standard other than General"),
        params: &[
            param("kind", Kind::Str, tr_const!("Kind of library item, e.g. symbol, plot_frame, macro")),
            param("key", Kind::Str, tr_const!("Key of the item: its number or name")),
            param("standard", Kind::Str, tr_const!("The standard to remove it from")),
        ],
        run: |c, a| c.edit(|p| remove(p, a)),
    },
    CtxSpec {
        name: "resolve_library_item",
        help: tr_const!("Shows which standard a key of a library item resolves from and which standards have it"),
        params: &[param("kind", Kind::Str, tr_const!("Kind of library item, e.g. symbol, plot_frame, macro")), param("key", Kind::Str, tr_const!("Key of the item: its number or name"))],
        run: |c, a| resolve(c.project(), a),
    },
];

fn show(prj: &Project) -> Value {
    let s = &prj.standards;
    let count = |lib: &Library| -> serde_json::Map<String, Value> { lib.shelf().keys().into_iter().filter(|(_, keys)| !keys.is_empty()).map(|(kind, keys)| (kind.to_string(), json!(keys.len()))).collect() };
    json!({
        "order": s.list(""),
        "kinds": s.kinds.keys().map(|k| (k.clone(), json!(s.list(k)))).collect::<serde_json::Map<_, _>>(),
        "pins": s.pins,
        "items": s.libraries.iter().map(|(name, lib)| (name.clone(), Value::Object(count(lib)))).collect::<serde_json::Map<_, _>>(),
    })
}

fn kind_of(a: &Args, name: &str) -> Result<&'static str, String> {
    let kind = a.req(name).trim();
    KINDS.iter().copied().find(|k| *k == kind).ok_or_else(|| tr_fmt!("Unknown kind of library item: {} (one of {})", kind, KINDS.join(", ")))
}

fn standard_of(text: &str) -> Result<String, String> {
    Standards::name(text).ok_or_else(|| tr_fmt!("Not a name of a standard: {}", text.trim()))
}

fn set_order(prj: &mut Project, a: &Args) -> Result<Value, String> {
    let mut order: Vec<String> = Vec::new();
    for name in a.req("order").split(',').filter(|n| !n.trim().is_empty()) {
        let name = standard_of(name)?;
        if name != GENERAL && !order.contains(&name) {
            order.push(name);
        }
    }
    let s = &mut prj.standards;
    match a.str("kind").filter(|k| !k.trim().is_empty()) {
        Some(_) => {
            let kind = kind_of(a, "kind")?;
            if order.is_empty() {
                s.kinds.remove(kind);
            } else {
                s.kinds.insert(kind.to_string(), order);
            }
        }
        None => s.order = order,
    }
    Ok(show(prj))
}

fn pin(prj: &mut Project, a: &Args) -> Result<Value, String> {
    let kind = kind_of(a, "kind")?;
    let key = a.req("key").to_string();
    let standard = a.req("standard");
    if standard.trim().is_empty() {
        if let Some(pins) = prj.standards.pins.get_mut(kind) {
            pins.remove(&key);
            if pins.is_empty() {
                prj.standards.pins.remove(kind);
            }
        }
        return Ok(show(prj));
    }
    let standard = standard_of(standard)?;
    if !prj.shelf(&standard).is_some_and(|s| s.has(kind, &key)) {
        return Err(tr_fmt!("The standard {} has no {} {}", standard, kind, key));
    }
    prj.standards.pins.entry(kind.to_string()).or_default().insert(key, standard);
    Ok(show(prj))
}

/// The name of the field of an item of a list kind that holds its key.
fn key_field(kind: &str) -> &'static str {
    match kind {
        "part" => "number",
        "symbol" | "function_definition" | "property" => "key",
        _ => "name",
    }
}

/// The item `key` of `kind` of the standard `standard` as JSON.
fn item_json(prj: &Project, kind: &str, key: &str, standard: &str) -> Result<Option<Value>, String> {
    let shelf = prj.shelf(standard);
    let Some(shelf) = shelf.filter(|s| s.has(kind, key)) else { return Ok(None) };
    let value = match kind {
        "report_form" => serde_json::to_value(shelf.report_form.iter().find(|(r, _)| r.as_str() == key).map(|(_, f)| f)),
        "plot_style_table" => serde_json::to_value(shelf.plot_style_table),
        "dictionary" => serde_json::to_value(shelf.dictionary),
        _ => {
            let list = match kind {
                "part" => serde_json::to_value(shelf.part),
                "symbol" => serde_json::to_value(shelf.symbol),
                "title_block" => serde_json::to_value(shelf.title_block),
                "plot_frame" => serde_json::to_value(shelf.plot_frame),
                "macro" => serde_json::to_value(shelf.macros),
                "report_scheme" => serde_json::to_value(shelf.report_scheme),
                "property_scheme" => serde_json::to_value(shelf.property_scheme),
                "function_definition" => serde_json::to_value(shelf.function_definition),
                "property" => serde_json::to_value(shelf.property),
                "table" => serde_json::to_value(shelf.table),
                "page_template" => serde_json::to_value(shelf.page_template),
                "layer" => serde_json::to_value(shelf.layer),
                _ => serde_json::to_value(shelf.rule_set),
            }
            .map_err(|e| e.to_string())?;
            let field = key_field(kind);
            Ok(list.as_array().and_then(|items| items.iter().find(|x| x[field] == key)).cloned().unwrap_or(Value::Null))
        }
    };
    value.map(Some).map_err(|e| e.to_string())
}

/// Puts `item` (`None`: takes the item out) as the item `key` of `kind` into `lib`.
fn put(lib: &mut Library, kind: &str, key: &str, item: Option<Value>) -> Result<(), String> {
    let mut all = serde_json::to_value(&*lib).map_err(|e| e.to_string())?;
    let map = all.as_object_mut().ok_or("library")?;
    match kind {
        "report_form" => {
            let forms = map.entry(kind).or_insert_with(|| json!({}));
            let forms = forms.as_object_mut().ok_or("report_form")?;
            match item {
                Some(item) => forms.insert(key.to_string(), item),
                None => forms.remove(key),
            };
        }
        "plot_style_table" | "dictionary" => match item {
            Some(item) => {
                map.insert(kind.to_string(), item);
            }
            None => {
                map.remove(kind);
            }
        },
        _ => {
            let field = key_field(kind);
            let list = map.entry(kind).or_insert_with(|| json!([]));
            let list = list.as_array_mut().ok_or("list")?;
            match (list.iter().position(|x| x[field] == key), item) {
                (Some(i), Some(item)) => list[i] = item,
                (None, Some(item)) => list.push(item),
                (Some(i), None) => {
                    list.remove(i);
                }
                (None, None) => {}
            }
        }
    }
    *lib = serde_json::from_value(all).map_err(|e| e.to_string())?;
    Ok(())
}

fn other_standard(a: &Args) -> Result<String, String> {
    let standard = standard_of(a.req("standard"))?;
    if standard == GENERAL {
        return Err(tr_fmt!("The items of General are the project's own: edit them where they are"));
    }
    Ok(standard)
}

fn copy(prj: &mut Project, a: &Args) -> Result<Value, String> {
    let kind = kind_of(a, "kind")?;
    let key = a.req("key");
    let standard = other_standard(a)?;
    let from = match a.str("from").filter(|f| !f.trim().is_empty()) {
        Some(from) => standard_of(from)?,
        None => prj.resolve(kind, key).map(|r| r.standard.to_string()).ok_or_else(|| tr_fmt!("No standard of the project has {} {}", kind, key))?,
    };
    let item = item_json(prj, kind, key, &from)?.ok_or_else(|| tr_fmt!("The standard {} has no {} {}", from, kind, key))?;
    put(prj.standards.libraries.entry(standard).or_default(), kind, key, Some(item))?;
    resolve_of(prj, kind, key)
}

fn remove(prj: &mut Project, a: &Args) -> Result<Value, String> {
    let kind = kind_of(a, "kind")?;
    let key = a.req("key");
    let standard = other_standard(a)?;
    let lib = prj.standards.libraries.get_mut(&standard).filter(|l| l.shelf().has(kind, key)).ok_or_else(|| tr_fmt!("The standard {} has no {} {}", standard, kind, key))?;
    put(lib, kind, key, None)?;
    if lib.is_empty() {
        prj.standards.libraries.remove(&standard);
    }
    resolve_of(prj, kind, key)
}

fn resolve(prj: &Project, a: &Args) -> Result<Value, String> {
    resolve_of(prj, kind_of(a, "kind")?, a.req("key"))
}

fn resolve_of(prj: &Project, kind: &str, key: &str) -> Result<Value, String> {
    let at = prj.resolve(kind, key);
    let list = prj.standards.list(kind);
    let have: Vec<&str> = list.iter().copied().filter(|s| prj.shelf(s).is_some_and(|shelf| shelf.has(kind, key))).collect();
    Ok(json!({
        "kind": kind,
        "key": key,
        "standard": at.as_ref().map(|r| r.standard),
        "pinned": at.as_ref().is_some_and(|r| r.pinned),
        "list": list,
        "in": have,
    }))
}

#[cfg(test)]
mod tests;
