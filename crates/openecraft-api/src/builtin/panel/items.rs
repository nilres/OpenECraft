//! `list_panel_items`: the items of the panel layout chosen by filters ([`openecraft_core::panel_items`]).

use super::{face_arg, item_face_key, item_json, ENCLOSURE, FACE};
use crate::builtin::common::enclosure_index;
use crate::params::{optional, Args, Kind, Param};
use openecraft_core::model::Project;
use openecraft_core::panel::{self, mounting, Enclosure, PanelItem};
use openecraft_core::panel_items::{self, ItemFilter, PropertyFilter, Support};
use openecraft_i18n::{tr, tr_const, tr_fmt};
use serde_json::{json, Value};

pub(super) const PARAMS: &[Param] = &[
    optional("enclosure", Kind::Str, ENCLOSURE),
    optional("kind", Kind::Str, tr_const!("Kinds of items, separated by commas: device, rail, duct, busbar, cutout, accessory, mounting_plate")),
    optional("tag", Kind::Str, tr_const!("Device tag; * stands for any text, ? for one character")),
    optional("part", Kind::Str, tr_const!("Part number; * stands for any text, ? for one character; empty: the items without a part")),
    optional("face", Kind::Str, FACE),
    optional("group", Kind::Int, tr_const!("Assembly id (list_enclosures); 0: the items of no assembly")),
    optional("mounted_on", Kind::Int, tr_const!("Only the items mounted on the item with this id; 0: on the face itself")),
    optional("nested", Kind::Bool, tr_const!("With mounted_on: also what is mounted on those items, at any depth")),
    optional("property", Kind::Str, tr_const!("Only items whose property satisfies a comparison: of their part (part.weight > 1 kg) or of their device (rated_power > 2 kW); an item without the value is left out")),
    optional("details", Kind::Bool, tr_const!("All data of the items, as list_enclosures gives them")),
];

fn no_item(id: impl std::fmt::Display) -> String {
    crate::coded(crate::ErrorKind::NotFound, tr_fmt!("No item {}", id))
}

pub(super) fn list(prj: &Project, a: &Args) -> Result<Value, String> {
    let enclosures: Vec<&Enclosure> = match a.str("enclosure") {
        Some(name) => vec![&prj.layout.enclosures[enclosure_index(prj, name)?]],
        None => prj.layout.enclosures.iter().collect(),
    };
    let carrier = a.int("mounted_on").map(|v| u64::try_from(v).map_err(|_| no_item(v))).transpose()?;
    let mounted_on = carrier.map(|item| Support { item, nested: a.flag("nested") });
    match mounted_on {
        None if a.flag("nested") => return Err(tr("nested needs an item: give mounted_on too").into()),
        Some(s) if s.item != 0 && enclosures.iter().all(|e| e.item(s.item).is_none()) => return Err(no_item(s.item)),
        _ => {}
    }
    let filter = ItemFilter {
        kinds: a.str("kind").map(panel_items::kinds).transpose()?.unwrap_or_default(),
        tag: a.str("tag").map(Into::into),
        part: a.str("part").map(Into::into),
        group: a.int("group").map(|g| u64::try_from(g).unwrap_or(u64::MAX)),
        mounted_on,
        property: a.str("property").map(|text| PropertyFilter::parse(prj, text)).transpose()?,
    };
    // A side of a mounting plane is a face of the cabinets that have the plane.
    let faces: Vec<_> = enclosures.iter().map(|e| face_arg(e, a, "face")).collect();
    if let Some(Err(unknown)) = faces.first().filter(|_| faces.iter().all(Result::is_err)) {
        return Err(unknown.clone());
    }
    let mut out = Vec::new();
    for (e, face) in enclosures.into_iter().zip(faces) {
        let Ok(face) = face else { continue };
        out.extend(filter.items(prj, e, face)?.into_iter().map(|it| row(prj, e, it, a.flag("details"))));
    }
    Ok(Value::Array(out))
}

fn row(prj: &Project, e: &Enclosure, it: &PanelItem, details: bool) -> Value {
    let mut v = if details {
        item_json(prj, it)
    } else {
        json!({
            "id": it.id, "kind": panel::types::item_type(it.kind).key, "tag": it.tag, "terminal": it.terminal, "part": it.part,
            "face": item_face_key(prj, it), "x": it.x, "y": it.y, "z": it.z, "w": it.w, "h": it.h, "d": it.d, "group": it.group,
        })
    };
    v["enclosure"] = e.name.as_str().into();
    v["support"] = mounting::support(e, it).map_or(0, |s| s.id).into();
    v
}
