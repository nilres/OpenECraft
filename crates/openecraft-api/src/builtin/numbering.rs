//! Item numbers of the library (roadmap 3.7): the numbering schemes of the kinds of library
//! items (`openecraft_core::item_schemes`) and the shipped items of a kind in number order
//! (`openecraft_core::item_numbers`). Numbers are derived, so both commands only read.

use crate::params::{optional, param, Args, Kind};
use crate::{Info, Plugin, Registry};
use super::{add_ctx_commands, info, CtxSpec};
use openecraft_core::item_number::ItemNumber;
use openecraft_core::{item_numbers, item_schemes};
use openecraft_i18n::{tr, tr_const, tr_fmt};
use serde_json::{json, Value};

pub struct Numbering;

impl Plugin for Numbering {
    fn info(&self) -> Info {
        info("numbering", tr_const!("Item numbers"), tr_const!("Numbering schemes of the library items and the shipped items in number order"))
    }

    fn register(&self, reg: &mut Registry) -> Result<(), String> {
        add_ctx_commands(reg, CTX_COMMANDS)
    }
}

pub static CTX_COMMANDS: &[CtxSpec] = &[
    CtxSpec {
        name: "list_numbering_schemes",
        help: tr_const!("Lists the numbering schemes of the library items: kind, segments and the levels of the tree"),
        params: &[],
        run: |_, _| Ok(schemes()),
    },
    CtxSpec {
        name: "library_items",
        help: tr_const!("Lists the shipped library items of a kind with their item numbers, in number order"),
        params: &[
            param("kind", Kind::Str, tr_const!("Kind of library item, e.g. symbol, function_definition, part, plot_frame")),
            optional("prefix", Kind::Str, tr_const!("Only the items whose number starts with these segments, e.g. 1.10")),
        ],
        run: |_, a| items(a),
    },
];

fn schemes() -> Value {
    let list: Vec<Value> = item_schemes::builtin()
        .iter()
        .map(|s| {
            let segments: Vec<Value> = s.segments.iter().map(|g| json!({ "key": g.key, "name": tr(g.name), "step": g.step })).collect();
            json!({ "kind": s.kind, "segments": segments, "rest": s.rest, "open": s.open, "tree_depth": s.tree_depth })
        })
        .collect();
    json!({ "schemes": list })
}

fn items(a: &Args) -> Result<Value, String> {
    let kind = a.req("kind");
    if item_schemes::scheme(kind).is_none() {
        return Err(tr_fmt!("Unknown kind of library item: {}", kind));
    }
    let prefix = match a.str("prefix").map(str::trim).filter(|p| !p.is_empty()) {
        Some(p) => Some(ItemNumber::parse(p).ok_or_else(|| tr_fmt!("Invalid item number: {}", p))?.to_string()),
        None => None,
    };
    // By the text at a dot: the last segment of a part number (and a macro name) holds dots of
    // its own, so a number printed here and the start of a part number find their items.
    let items: Vec<Value> = item_numbers::shipped(kind)
        .into_iter()
        .map(|(key, n)| (key, n.to_string()))
        .filter(|(_, n)| prefix.as_ref().is_none_or(|p| n == p || n.strip_prefix(p.as_str()).is_some_and(|rest| rest.starts_with('.'))))
        .map(|(key, n)| json!({ "key": key, "number": n }))
        .collect();
    Ok(json!({ "kind": kind, "count": items.len(), "items": items }))
}

#[cfg(test)]
mod tests;
