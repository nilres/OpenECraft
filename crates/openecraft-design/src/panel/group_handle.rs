//! The handle of a group (assembly) of items (roadmap F16.4): the point the group is moved by. It is one of
//! the nine points of the box around the group, or a handle of one of its items such as a drill hole. The group
//! keeps its ID and its handle when its items change; a handle whose item left the group is not used any more.

use super::pairs::{self, face_points, receivers, MountPoint, SURFACE};
use super::types::{self, PointKind};
use super::{can_mount, carry_mounts, group_members, item_name, mounted_items, move_items, support, Enclosure, ItemKind, PanelItem};
use crate::geom::P;
use crate::model::panel::ConstraintRef;
use crate::parts::Part;
use openecraft_i18n::{tr, tr_fmt};

/// Where the handle of a group goes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Goal<'a> {
    /// A place on the face, mm.
    At([f32; 2]),
    /// A mounting point of another item, or with 0 of the face.
    On(u64, &'a str),
}

/// The item that stands for the group when it is moved, and the key of its handle: the member the handle is on,
/// else one with the box around the group and the ID 0. `None` for a group without items or on several faces.
pub fn held(e: &Enclosure, parts: &[Part], group: u64) -> Option<(PanelItem, String)> {
    let members: Vec<&PanelItem> = e.items.iter().filter(|i| group != 0 && i.group == group).collect();
    let face = members.first()?.face;
    if members.iter().any(|i| i.face != face) {
        return None;
    }
    let chosen = e.group(group).and_then(|g| g.handle.as_ref());
    if let Some(r) = chosen.filter(|r| r.item != 0) {
        if let Some(it) = members.iter().find(|i| i.id == r.item) {
            if pairs::handles(it, it.rail_vertical, parts).iter().any(|h| h.key == r.point) {
                return Some(((*it).clone(), r.point.clone()));
            }
        }
    }
    let low = |f: fn(&PanelItem) -> f32| members.iter().map(|i| f(i)).fold(f32::INFINITY, f32::min);
    let high = |f: fn(&PanelItem) -> f32| members.iter().map(|i| f(i)).fold(f32::NEG_INFINITY, f32::max);
    let (x, y, z) = (low(|i| i.x), low(|i| i.y), low(|i| i.z));
    let (w, h, d) = (high(|i| i.x + i.w) - x, high(|i| i.y + i.h) - y, high(|i| i.z + i.d) - z);
    let key = chosen.filter(|r| r.item == 0 && SURFACE.contains(&r.point.as_str())).map_or(SURFACE[0], |r| &r.point);
    Some((PanelItem { kind: ItemKind::Accessory, face, x, y, z, w, h, d, ..Default::default() }, key.to_string()))
}

/// The point of an item from [`held`] with the key, as in [`MountPoint`].
fn point(item: &PanelItem, parts: &[Part], key: &str) -> Option<MountPoint> {
    pairs::handles(item, item.rail_vertical, parts).into_iter().find(|h| h.key == key)
}

/// Where the handle of the group is: x and y on its face and the distance from it.
pub fn place(e: &Enclosure, parts: &[Part], group: u64) -> Option<[f32; 3]> {
    let (item, key) = held(e, parts, group)?;
    point(&item, parts, &key).map(|h| h.at)
}

/// The handle in use: the item it is on (0: the box around the group) and its key.
pub fn current(e: &Enclosure, parts: &[Part], group: u64) -> Option<ConstraintRef> {
    held(e, parts, group).map(|(item, point)| ConstraintRef { item: item.id, point })
}

/// The points that can be the handle of the group: those of the box around it, then those of its items.
pub fn choices(e: &Enclosure, parts: &[Part], group: u64) -> Vec<ConstraintRef> {
    let of_box = SURFACE.iter().map(|k| ConstraintRef { item: 0, point: k.to_string() });
    let of_items = e.items.iter().filter(|i| group != 0 && i.group == group).flat_map(|it| {
        let id = it.id;
        pairs::handles(it, it.rail_vertical, parts).into_iter().map(move |h| ConstraintRef { item: id, point: h.key.into_owned() })
    });
    of_box.chain(of_items).collect()
}

/// Gives the group another handle; nothing moves.
pub fn choose(e: &mut Enclosure, parts: &[Part], group: u64, handle: ConstraintRef) -> Result<(), String> {
    if e.group(group).is_none() {
        return Err(tr_fmt!("No assembly {}", group));
    }
    if handle.item != 0 && !group_members(e, group).contains(&handle.item) {
        return Err(tr_fmt!("Item {} does not belong to the assembly", handle.item));
    }
    if !choices(e, parts, group).contains(&handle) {
        return Err(tr_fmt!("Unknown handle: {}", handle.point));
    }
    if let Some(g) = e.groups.iter_mut().find(|g| g.id == group) {
        // The first point of the box is what a group has without a choice.
        g.handle = (handle.item != 0 || handle.point != SURFACE[0]).then_some(handle);
    }
    Ok(())
}

/// Moves the group with everything mounted on it so that its handle comes to lie at `goal`.
pub fn move_to(e: &mut Enclosure, parts: &[Part], group: u64, goal: Goal) -> Result<(), String> {
    if e.group(group).is_none() {
        return Err(tr_fmt!("No assembly {}", group));
    }
    let (item, key) = held(e, parts, group).ok_or_else(|| tr("The items of the assembly are not all on one surface").to_string())?;
    let handle = point(&item, parts, &key).ok_or_else(|| tr_fmt!("Unknown handle: {}", key))?;
    let ids = group_members(e, group);
    let at = match goal {
        Goal::At(at) => at,
        Goal::On(support, key) => {
            let offered = if support == 0 {
                face_points(e, item.face)
            } else {
                let on = e.item(support).ok_or_else(|| tr_fmt!("No item {}", support))?;
                if on.face != item.face || mounted_items(e, &ids).contains(&support) || types::item_type(on.kind).receivers.is_empty() {
                    return Err(tr_fmt!("{} cannot take the assembly", item_name(e, support)));
                }
                receivers(on, parts)
            };
            let to = offered.into_iter().find(|r| r.key == key && r.to.is_none()).ok_or_else(|| tr_fmt!("Unknown mounting point: {}", key))?;
            [to.at[0], to.at[1]]
        }
    };
    if !at.iter().all(|v| v.is_finite()) {
        return Err(tr("The place must be finite numbers").into());
    }
    let d = P { x: at[0] - handle.at[0], y: at[1] - handle.at[1] };
    let from = e.items.clone();
    move_items(e, &from, &ids, d);
    let was: Vec<(u64, P)> = from.iter().filter(|i| ids.contains(&i.id)).map(|i| (i.id, i.center())).collect();
    let on = if let Goal::On(support, _) = goal { support } else { 0 };
    settle(e, parts, group, &was, on);
    pairs::release_moved(e, &ids, parts);
    Ok(())
}

/// Seats the group after a move from where the middles of its items `was`: those lying on the item `on` it was
/// put on (0: none) are mounted on that, those now beside what they were mounted on go back to the face. What
/// is mounted on another item of the group, or on a rail, stays so.
pub fn settle(e: &mut Enclosure, parts: &[Part], group: u64, was: &[(u64, P)], on: u64) {
    let ids = group_members(e, group);
    for &(id, from) in was {
        let Some(item) = e.item(id) else { continue };
        let by = support(e, item);
        if by.is_some_and(|s| s.kind == ItemKind::Rail || ids.contains(&s.id)) {
            continue;
        }
        let Some(plate) = e.item(on).filter(|s| types::carries(s, PointKind::Surface, item) && s.rect().contains(item.center()) && can_mount(e, id, on)) else {
            pairs::leave_support(e, parts, id, from);
            continue;
        };
        let z = plate.z + plate.d;
        let before = e.items.clone();
        if let Some(it) = e.items.iter_mut().find(|i| i.id == id) {
            (it.z, it.mounted_on, it.mounting_explicit) = (z, on, true);
            (it.seated_on_rail, it.rail_vertical) = (false, false);
        }
        carry_mounts(e, &before, &[id]);
    }
}

#[cfg(test)]
mod tests;
