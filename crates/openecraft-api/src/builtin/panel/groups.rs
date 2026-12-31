//! The commands of the handle of an assembly ([`openecraft_core::panel::group_handle`]).

use crate::builtin::common::enclosure_index;
use crate::params::Args;
use crate::Ctx;
use openecraft_core::model::panel::ConstraintRef;
use openecraft_core::model::Project;
use openecraft_core::panel::group_handle::{self, Goal};
use openecraft_core::panel::{self, Enclosure};
use openecraft_i18n::tr;
use serde_json::{json, Value};

/// An assembly with its items and its handle: `item` 0 for the box around it.
pub(super) fn group_json(prj: &Project, e: &Enclosure, group: u64) -> Value {
    let handle = group_handle::current(e, &prj.parts, group).map(|r| json!({ "item": r.item, "point": r.point, "at": group_handle::place(e, &prj.parts, group) }));
    json!({ "id": group, "name": e.group(group).map(|g| &g.name), "items": panel::group_members(e, group), "handle": handle })
}

fn id(a: &Args, name: &str) -> u64 {
    a.int(name).and_then(|v| u64::try_from(v).ok()).unwrap_or(0)
}

pub(super) fn set_handle(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    ctx.edit(|prj| {
        let ei = enclosure_index(prj, a.req("enclosure"))?;
        let group = id(a, "group");
        group_handle::choose(&mut prj.layout.enclosures[ei], &prj.parts, group, ConstraintRef { item: id(a, "item"), point: a.req("handle").into() })?;
        Ok(group_json(prj, &prj.layout.enclosures[ei], group))
    })
}

pub(super) fn move_group(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    ctx.edit(|prj| {
        let ei = enclosure_index(prj, a.req("enclosure"))?;
        let group = id(a, "group");
        let goal = match (a.str("receiver"), a.num("x"), a.num("y")) {
            (Some(receiver), None, None) => Goal::On(id(a, "support"), receiver),
            (None, Some(x), Some(y)) if a.int("support").is_none() => Goal::At([x, y]),
            _ => return Err(tr("Give x and y, or a mounting point").into()),
        };
        super::moving(prj, ei, |prj| {
            group_handle::move_to(&mut prj.layout.enclosures[ei], &prj.parts, group, goal)?;
            Ok(group_json(prj, &prj.layout.enclosures[ei], group))
        })
    })
}
