//! The commands of the constraints between panel items ([`openecraft_core::panel::constraints`]).

use crate::builtin::common::{enclosure_index, num_in, NO_MAX};
use crate::params::Args;
use crate::Ctx;
use openecraft_core::model::panel::{Axis, Constraint, ConstraintKind, ConstraintRef};
use openecraft_core::model::Project;
use openecraft_core::panel::constraints::{self, evaluate, measures, Change, ORIGIN};
use openecraft_core::panel::Enclosure;
use openecraft_i18n::tr_fmt;
use serde_json::{json, Value};

fn constraint_json(prj: &Project, e: &Enclosure, c: &Constraint) -> Value {
    let found = evaluate(prj, e, c);
    json!({
        "id": c.id,
        "kind": c.kind.key(),
        "refs": c.refs,
        "value": measures(c.kind).then_some(c.value),
        "axis": c.axis.map(Axis::key),
        "at": c.at,
        "driving": c.driving,
        "state": if found.is_some_and(|f| f.holds()) { "satisfied" } else { "broken" },
        "measured": found.map(|f| f.measured),
    })
}

/// The changes the arguments name.
fn change_of(a: &Args) -> Result<Change, String> {
    let axis = a.str("axis").map(|text| Axis::ALL.into_iter().find(|x| x.key() == text).ok_or_else(|| tr_fmt!("Unknown axis: {} (x, y or z)", text))).transpose()?;
    Ok(Change { value: num_in(a, "value", -NO_MAX, NO_MAX)?, axis, driving: a.value("driving").and_then(Value::as_bool) })
}

/// The point an argument pair names: the id of the item and the key of its point.
fn reference(e: &Enclosure, id: i64, key: Option<&str>) -> Result<ConstraintRef, String> {
    let item = e.item(id as u64).ok_or_else(|| crate::coded(crate::ErrorKind::NotFound, tr_fmt!("No item {}", id)))?;
    Ok(ConstraintRef { item: item.id, point: key.unwrap_or(ORIGIN).into() })
}

fn position(e: &Enclosure, a: &Args) -> Result<usize, String> {
    let id = a.int("id").unwrap_or(0) as u64;
    e.constraints.iter().position(|c| c.id == id).ok_or_else(|| crate::coded(crate::ErrorKind::NotFound, tr_fmt!("No constraint {}", id)))
}

pub(super) fn list(prj: &Project, a: &Args) -> Result<Value, String> {
    let e = &prj.layout.enclosures[enclosure_index(prj, a.req("enclosure"))?];
    Ok(e.constraints.iter().map(|c| constraint_json(prj, e, c)).collect())
}

pub(super) fn add(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    ctx.edit(|prj| {
        let ei = enclosure_index(prj, a.req("enclosure"))?;
        let e = &prj.layout.enclosures[ei];
        let kind = ConstraintKind::ALL.into_iter().find(|k| k.key() == a.req("kind")).ok_or_else(|| tr_fmt!("Unknown kind of constraint: {}", a.req("kind")))?;
        let mut refs = vec![reference(e, a.int("item").unwrap_or(0), a.str("point"))?];
        if let Some(other) = a.int("other") {
            refs.push(reference(e, other, a.str("other_point"))?);
        }
        let c = constraints::add(prj, ei, kind, refs, change_of(a)?)?;
        Ok(constraint_json(prj, &prj.layout.enclosures[ei], &c))
    })
}

pub(super) fn edit(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    ctx.edit(|prj| {
        let ei = enclosure_index(prj, a.req("enclosure"))?;
        let i = position(&prj.layout.enclosures[ei], a)?;
        let mut c = prj.layout.enclosures[ei].constraints[i].clone();
        constraints::change(&mut c, change_of(a)?)?;
        prj.layout.enclosures[ei].constraints[i] = c.clone();
        Ok(constraint_json(prj, &prj.layout.enclosures[ei], &c))
    })
}

pub(super) fn delete(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    ctx.edit(|prj| {
        let ei = enclosure_index(prj, a.req("enclosure"))?;
        let i = position(&prj.layout.enclosures[ei], a)?;
        let c = prj.layout.enclosures[ei].constraints.remove(i);
        Ok(json!({ "deleted": c.id }))
    })
}
