//! The commands of the surfaces of enclosures and items ([`openecraft_core::panel::surfaces`]).

use crate::builtin::common::enclosure_index;
use crate::params::Args;
use crate::Ctx;
use openecraft_core::model::Project;
use openecraft_core::panel::surfaces::{self, Misfit, Of, Side, Surface, SurfaceRef};
use openecraft_core::panel::{enclosure_part, item_surfaces, similar, types, Enclosure, EnclosureExt};
use openecraft_core::parts::{self, PartsDb};
use openecraft_i18n::tr_fmt;
use serde_json::{json, Value};

fn surface_json(e: &Enclosure, s: &Surface) -> Value {
    let (face, item, takes_items) = match s.of {
        Of::Face(f) => (Some(e.face_key(f)), item_surfaces::host(e, f).map(|i| i.id), types::takes_items(e, f)),
        Of::Item(id, _) => (None, Some(id), false),
    };
    let [origin, right, down, normal] = s.frame;
    json!({
        "key": s.key.to_string(),
        "enclosure": e.name,
        "title": s.title,
        "face": face,
        "item": item,
        "takes_items": takes_items,
        "origin": origin, "right": right, "down": down, "normal": normal,
        "size": [s.size.0, s.size.1],
    })
}

pub(super) fn list(prj: &Project, a: &Args) -> Result<Value, String> {
    if let Some(text) = a.str("key") {
        let found = SurfaceRef::parse(text).and_then(|key| surfaces::find(prj, &key));
        let (ei, s) = found.ok_or_else(|| crate::coded(crate::ErrorKind::NotFound, tr_fmt!("No surface {}", text)))?;
        return Ok(json!([surface_json(&prj.layout.enclosures[ei], &s)]));
    }
    let only = a.str("enclosure").map(|name| enclosure_index(prj, name)).transpose()?;
    let chosen = prj.layout.enclosures.iter().enumerate().filter(|(i, _)| only.is_none_or(|k| k == *i));
    let shown = |s: &Surface| matches!(s.of, Of::Face(_)) || a.flag("items");
    Ok(chosen.flat_map(|(_, e)| surfaces::surfaces(prj, e).into_iter().filter(shown).map(|s| surface_json(e, &s)).collect::<Vec<_>>()).collect())
}

fn misfits_json(list: &[Misfit]) -> Value {
    list.iter().map(|m| json!({ "items": m.items, "reason": m.reason })).collect()
}

pub(super) fn exchange(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    ctx.edit(|prj| {
        let ei = enclosure_index(prj, a.req("enclosure"))?;
        super::moving(prj, ei, |prj| {
            let e = &prj.layout.enclosures[ei];
            let face = |name: &str| e.face_from_key(a.req(name)).ok_or_else(|| crate::coded(crate::ErrorKind::NotFound, tr_fmt!("Unknown face: {}", a.req(name))));
            let done = surfaces::exchange(prj, ei, face("face")?, face("other")?, a.flag("one_way"))?;
            Ok(json!({
                "moved": done.moved,
                "copper_bars_moved": done.bars.len(),
                "misfits": misfits_json(&done.misfits),
            }))
        })
    })
}

pub(super) fn exchange_part(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    ctx.edit(|prj| {
        let ei = enclosure_index(prj, a.req("enclosure"))?;
        let number = a.req("part").trim();
        if !prj.parts.iter().any(|p| p.number == number) {
            parts::ensure_in_project(prj, &PartsDb::new(parts::bundled::default_parts()), number);
        }
        super::moving(prj, ei, |prj| {
            let before = enclosure_part::exchange(prj, ei, number)?;
            let e = &prj.layout.enclosures[ei];
            Ok(json!({
                "enclosure": e.name,
                "part": e.part,
                "part_before": before.part,
                "size": [e.width, e.height, e.depth],
                "misfits": misfits_json(&enclosure_part::misfits(prj, ei, &before)),
            }))
        })
    })
}

/// The item and the side the parameters name.
fn side_arg(a: &Args) -> Result<(u64, Side), String> {
    let side = Side::from_key(a.req("side").trim()).ok_or_else(|| crate::coded(crate::ErrorKind::NotFound, tr_fmt!("Unknown side: {}", a.req("side"))))?;
    Ok((a.int("item").and_then(|v| u64::try_from(v).ok()).unwrap_or(0), side))
}

pub(super) fn add_item_surface(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    ctx.edit(|prj| {
        let ei = enclosure_index(prj, a.req("enclosure"))?;
        let (item, side) = side_arg(a)?;
        let face = item_surfaces::add_surface(prj, ei, item, side)?;
        let e = &prj.layout.enclosures[ei];
        Ok(json!({ "face": e.face_key(face), "title": e.face_title(face), "size": e.face_size(face), "room": e.face_room(face), "key": surfaces::face_ref(e, face).to_string() }))
    })
}

pub(super) fn remove_item_surface(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    ctx.edit(|prj| {
        let ei = enclosure_index(prj, a.req("enclosure"))?;
        let (item, side) = side_arg(a)?;
        let e = &mut prj.layout.enclosures[ei];
        let before = e.items.len();
        let face = item_surfaces::of(e, item, side).ok_or_else(|| crate::coded(crate::ErrorKind::NotFound, tr_fmt!("No surface {}", SurfaceRef { owner: item, surface: side.key().into() })))?;
        item_surfaces::remove_surface(e, face);
        Ok(json!({ "items_removed": before - e.items.len() }))
    })
}

pub(super) fn similar(prj: &Project, a: &Args) -> Result<Value, String> {
    let ei = enclosure_index(prj, a.req("enclosure"))?;
    Ok(similar::rank(prj, ei).iter().map(|s| json!({ "enclosure": prj.layout.enclosures[s.enclosure].name, "percent": s.percent, "pairs": s.pairs, "items": s.items })).collect())
}

pub(super) fn take_over(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    ctx.edit(|prj| {
        let (ei, from) = (enclosure_index(prj, a.req("enclosure"))?, enclosure_index(prj, a.req("template"))?);
        let done = similar::take_over(prj, ei, from)?;
        let e = &prj.layout.enclosures[ei];
        Ok(json!({
            "planes": done.planes,
            "plate": done.plate,
            "surfaces": done.surfaces.iter().map(|f| e.face_key(*f)).collect::<Vec<_>>(),
            "items_changed": done.items,
            "open": misfits_json(&done.open),
        }))
    })
}
