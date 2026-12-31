//! Sides of items that carry other items (roadmap F16.4, [`ItemSurface`]): a device on the side of a duct, a
//! socket on the side of a transformer. Such a side is the face [`Face::Plane`]`(id, 0)` with the ID of its
//! record. Its place and size are read from the item it belongs to, so that what is on it goes along when that is
//! moved, turned or resized. It is no sheet: nothing of it is made, cut or in the way of a wire.

use super::surfaces::{item_surfaces, side_title};
use super::{constraints::turned, device_rotation, face_frame, item_name, in_frame, mirrors, Enclosure, EnclosureExt, Face, ItemKind, PanelItem, PanelRotation};
use crate::model::Project;
use crate::parts::vec3::{add, scale, V3};
use openecraft_i18n::{tr, tr_fmt};

pub use crate::model::panel::{ItemSurface, Side};

/// The record of a face that is the side of an item.
pub fn get(e: &Enclosure, face: Face) -> Option<&ItemSurface> {
    let Face::Plane(id, 0) = face else { return None };
    e.item_surfaces.iter().find(|s| s.id == id)
}

/// The item a face is a side of.
pub fn host(e: &Enclosure, face: Face) -> Option<&PanelItem> {
    e.item(get(e, face)?.item)
}

/// The items a face goes along with: the one it is a side of, that one's in turn, …; `None` where they run in
/// a loop or one is gone.
fn chain(e: &Enclosure, face: Face) -> Option<Vec<u64>> {
    let (mut ids, mut at) = (Vec::new(), face);
    while let Some(s) = get(e, at) {
        let it = e.item(s.item)?;
        if ids.contains(&it.id) {
            return None;
        }
        ids.push(it.id);
        at = it.face;
    }
    Some(ids)
}

/// Whether the item can be put on the face: not on a side of itself or of what it carries.
pub fn can_go_on(e: &Enclosure, id: u64, face: Face) -> bool {
    chain(e, face).is_some_and(|ids| !ids.contains(&id))
}

/// Whether the face is a side of an item that is there.
pub fn is_there(e: &Enclosure, face: Face) -> bool {
    get(e, face).is_some() && chain(e, face).is_some()
}

/// The frame of the side (see [`face_frame`]) and its size.
pub(super) fn shape(e: &Enclosure, face: Face) -> Option<([V3; 4], (f32, f32))> {
    let s = get(e, face).filter(|_| is_there(e, face))?;
    let it = e.item(s.item)?;
    let on = face_frame(e, it.face);
    let quarter = if it.kind.is_profile() {
        if it.horizontal() { PanelRotation::Deg0 } else { PanelRotation::Deg90 }
    } else {
        it.rotation.unwrap_or_default()
    };
    let (sin, cos) = match quarter {
        PanelRotation::Deg0 => (0.0, 1.0),
        PanelRotation::Deg90 => (1.0, 0.0),
        PanelRotation::Deg180 => (0.0, -1.0),
        PanelRotation::Deg270 => (-1.0, 0.0),
    };
    // The item's right and down on its face; right is that of the real thing where the face is mirrored.
    let turn = if mirrors(&on) { -1.0 } else { 1.0 };
    let (r, d) = ([cos * turn, sin * turn], [-sin, cos]);
    let across = |a: [f32; 2]| (a[0] * it.w + a[1] * it.h).abs();
    let (w, h, depth) = (across(r), across(d), it.d);
    let start = |k: usize, lo: f32, len: f32| if r[k] + d[k] < 0.0 { lo + len } else { lo };
    let corner = in_frame(&on, [start(0, it.x, it.w), start(1, it.y, it.h), it.z]);
    let dir = |a: [f32; 2]| add(scale(on[1], a[0]), scale(on[2], a[1]));
    let (right, down, front) = (dir(r), dir(d), on[3]);
    let at = |x: f32, y: f32, z: f32| add(add(corner, scale(right, x)), add(scale(down, y), scale(front, z)));
    let back = |v: V3| scale(v, -1.0);
    Some(match s.side {
        Side::Front => ([at(0.0, 0.0, depth), right, down, front], (w, h)),
        Side::Left => ([at(0.0, 0.0, 0.0), front, down, back(right)], (depth, h)),
        Side::Right => ([at(w, 0.0, depth), back(front), down, right], (depth, h)),
        Side::Top => ([at(0.0, 0.0, 0.0), right, front, back(down)], (w, depth)),
        Side::Bottom => ([at(0.0, h, depth), right, back(front), down], (w, depth)),
    })
}

/// How far items may stand out of the side: up to the wall, the mounting plate or the door.
pub(super) fn room(e: &Enclosure, face: Face) -> Option<f32> {
    let ([o, _, _, n], _) = shape(e, face)?;
    let t = e.wall();
    let back = if e.no_implicit_plate || super::is_rack(e) { t } else { e.mounting_z().max(t) };
    let inside = ([t, t, back], [e.width - t, e.height - t, e.depth - t - e.door_clearance]);
    let k = (0..3).find(|&k| n[k].abs() > 0.5)?;
    Some((if n[k] > 0.0 { inside.1[k] - o[k] } else { o[k] - inside.0[k] }).max(0.0))
}

pub(super) fn title(e: &Enclosure, face: Face) -> Option<String> {
    let s = get(e, face)?;
    Some(e.item(s.item).map_or_else(|| tr("Side of an item that is gone").to_string(), |it| side_title(e, it, s.side)))
}

/// The key on the command line: `item12_left`.
pub(super) fn key(e: &Enclosure, face: Face) -> Option<String> {
    get(e, face).map(|s| format!("item{}_{}", s.item, s.side.key()))
}

pub(super) fn from_key(e: &Enclosure, key: &str) -> Option<Face> {
    let (item, side) = key.strip_prefix("item")?.split_once('_')?;
    let (item, side) = (item.parse().ok()?, Side::from_key(side)?);
    of(e, item, side)
}

/// The face of a side that carries items.
pub fn of(e: &Enclosure, item: u64, side: Side) -> Option<Face> {
    e.item_surfaces.iter().find(|s| s.item == item && s.side == side).map(|s| Face::Plane(s.id, 0))
}

/// The sides of items that carry items, in their order.
pub fn faces(e: &Enclosure) -> Vec<Face> {
    e.item_surfaces.iter().map(|s| Face::Plane(s.id, 0)).filter(|f| is_there(e, *f)).collect()
}

/// Makes a side of an item a surface items can be mounted on, and gives its face; the one there already if it is
/// one. In cabinets, not on what is on the door and not on devices standing on the bottom.
pub fn add_surface(prj: &mut Project, ei: usize, item: u64, side: Side) -> Result<Face, String> {
    let e = prj.layout.enclosures.get(ei).ok_or_else(|| tr_fmt!("No enclosure {}", ei))?;
    let it = e.item(item).ok_or_else(|| tr_fmt!("No item {}", item))?;
    if let Some(face) = of(e, item, side) {
        return Ok(face);
    }
    let refused = tr_fmt!("Nothing can be mounted on the sides of {}", item_name(e, item));
    if e.is_room() || e.is_assembly() || it.kind == ItemKind::Cutout || it.face == Face::Door {
        return Err(refused);
    }
    let Some(asked) = item_surfaces(prj, e, it).into_iter().find(|s| s.key.surface == side.key()) else { return Err(refused) };
    // How the item lies is kept with it: the surface turns with that alone.
    let rotation = (!it.kind.is_profile() && it.rotation.is_none() && turned(prj, it) != 0.0).then(|| device_rotation(prj, it));
    let id = prj.new_id();
    let e = &mut prj.layout.enclosures[ei];
    let before = e.item(item).and_then(|i| i.rotation);
    let set = |e: &mut Enclosure, to: Option<PanelRotation>| {
        if let Some(it) = e.items.iter_mut().find(|i| i.id == item) {
            it.rotation = to;
        }
    };
    if rotation.is_some() {
        set(e, rotation);
    }
    e.item_surfaces.push(ItemSurface { id, item, side });
    let face = Face::Plane(id, 0);
    let near = |a: V3, b: V3| (0..3).all(|k| (a[k] - b[k]).abs() < 0.1);
    let same = shape(e, face).is_some_and(|(f, _)| (0..4).all(|k| near(f[k], asked.frame[k])));
    if !same {
        e.item_surfaces.pop();
        set(e, before);
        return Err(refused);
    }
    Ok(face)
}

/// Takes the surface away with everything mounted on it.
pub fn remove_surface(e: &mut Enclosure, face: Face) -> bool {
    let Some(id) = get(e, face).map(|s| s.id) else { return false };
    e.item_surfaces.retain(|s| s.id != id);
    let gone: Vec<u64> = e.items.iter().filter(|i| i.face == face).map(|i| i.id).collect();
    super::remove_items(e, &gone);
    e.face_dimensions.retain(|d| d.face != face);
    true
}

/// The surfaces of items that were deleted go with everything mounted on them.
pub(super) fn drop_orphans(e: &mut Enclosure) {
    while let Some(face) = e.item_surfaces.iter().find(|s| e.item(s.item).is_none()).map(|s| Face::Plane(s.id, 0)) {
        e.item_surfaces.retain(|s| Face::Plane(s.id, 0) != face);
        e.items.retain(|i| i.face != face);
        e.face_dimensions.retain(|d| d.face != face);
    }
}

#[cfg(test)]
mod tests;
