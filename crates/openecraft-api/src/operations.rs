//! Operation kinds of plugins (roadmap 2.47, [`Registry::operation_kind`]): commands whose steps name their kind and
//! parameters, held to what they declare to change.

use crate::Registry;
use openecraft_core::changes::{ChangeSet, Input};
use openecraft_core::engine::{FieldValue, Op, TypedOp};
use openecraft_core::model::Project;
use openecraft_i18n::tr_fmt;
use std::sync::Arc;

/// Gives the operation kinds of `registry` their keys and holds each to its declaration. An error names a declared
/// change that is neither a record kind of the plugin nor a field of the project.
pub(crate) fn declare(plugin: &str, registry: &mut Registry) -> Result<(), String> {
    let kinds: Vec<String> = registry.record_kinds.iter().map(|(name, _)| name.clone()).collect();
    for c in &mut registry.commands {
        let (Some(o), Some(run)) = (&mut c.operation, c.ctx.clone()) else { continue };
        o.key = format!("{plugin}.{}", c.name);
        if let Some(bad) = o.changes.iter().find(|x| !kinds.contains(x) && !FieldValue::NAMES.contains(&x.as_str())) {
            return Err(tr_fmt!("Plugin {}: the operation {} declares to change {}, which is neither a record kind of the plugin nor a part of the project", plugin, c.name, bad));
        }
        let (records, fields): (Vec<String>, Vec<String>) = o.changes.iter().cloned().partition(|x| kinds.contains(x));
        let records: Vec<String> = records.iter().map(|r| format!("{plugin}.{r}")).collect();
        let name = c.name.clone();
        let held: Arc<crate::CtxFn> = Arc::new(move |ctx, args| {
            let answer = run(ctx, args)?;
            match undeclared(ctx.ops(), ctx.project(), &records, &fields) {
                Some(what) => Err(tr_fmt!("The operation {} changes {}, which it does not declare", name, what)),
                None => Ok(answer),
            }
        });
        let plain = held.clone();
        c.run = Arc::new(move |prj, args| plain(&mut crate::Ctx::new(prj), args));
        c.ctx = Some(held);
    }
    Ok(())
}

/// The first thing `ops` change that is neither a record of the kinds `records` nor in the `fields`.
fn undeclared(ops: &[Op], prj: &Project, records: &[String], fields: &[String]) -> Option<String> {
    let mut rest = Vec::new();
    for op in ops {
        match op {
            Op::Typed(TypedOp::Record { before, after, .. }) => {
                if let Some(r) = before.iter().chain(after).find(|r| !records.contains(&r.kind)) {
                    return Some(r.kind.clone());
                }
            }
            op => rest.push(op.clone()),
        }
    }
    let declared = |field: &str| {
        // What the host writes along: the definitions of the kinds, the ids of devices and the next id.
        let along = match field {
            "record_kinds" => !records.is_empty(),
            "names" => fields.iter().any(|f| f == "devices" || f == "pages"),
            "next_id" => true,
            _ => false,
        };
        along || fields.iter().any(|f| f == field)
    };
    ChangeSet::of_ops_in(&rest, prj).iter().find_map(|input| {
        let field = match input {
            Input::Page(_) | Input::Pages => "pages",
            Input::Enclosure(_) | Input::Layout => "layout",
            Input::Area(name) => name,
            // Beside the area of their field.
            Input::Device(_) | Input::Record(..) => return None,
            Input::All => return Some("everything".into()),
        };
        (!declared(field)).then(|| field.to_string())
    })
}

#[cfg(test)]
mod tests;
