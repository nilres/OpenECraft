//! Placing several devices in one go, each beside the one before it (roadmap F16.2).

use super::placement::{carriers, meets, room, span, supports, End};
use super::{busbar_of, carry_mounts, constraints, device_preview, dimensions, remove_items, snap_to_rail, support, Enclosure, Face, ItemKind, PanelItem};
use crate::geom::P;
use crate::model::Project;

/// How far a device may be off its place, mm.
const TOLERANCE: f32 = 0.05;

/// How a row of devices is placed.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RowOptions {
    /// The side of the device before it each one goes to.
    pub to: End,
    /// Free space between two devices, mm.
    pub gap: f32,
}

impl Default for RowOptions {
    fn default() -> Self {
        RowOptions { to: End::Right, gap: 0.0 }
    }
}

/// What becomes of a row.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Row {
    /// The devices with their places (without ids).
    pub items: Vec<PanelItem>,
    /// The devices that find no room.
    pub left: Vec<String>,
}

/// The places of the devices `tags` (each one named once): the first one with its top left corner at `at` (snapped onto a
/// rail there), each other one beside the one before. What stands in the way is passed over. A row stays on what carries
/// the first one: along a rail or busbar system it ends with it, across one it has only this device, else it ends with the
/// face.
pub fn row(prj: &Project, enc: usize, tags: &[String], at: P, face: Face, opt: RowOptions) -> Row {
    let Some(e) = prj.layout.enclosures.get(enc) else { return Row { left: tags.to_vec(), ..Default::default() } };
    let mut moving = tags.len();
    loop {
        let items = laid(prj, e, tags, moving, at, face, opt);
        if items.len() >= moving {
            return Row { left: tags[items.len()..].to_vec(), items };
        }
        // One placed before that finds no room stays where it is, in the way of the others.
        moving = items.len();
    }
}

/// The devices of `tags` that find room, the first `moving` of them no obstacles where they stand now.
fn laid(prj: &Project, e: &Enclosure, tags: &[String], moving: usize, at: P, face: Face, opt: RowOptions) -> Vec<PanelItem> {
    let RowOptions { to, gap } = opt;
    let mut on = supports(e);
    let own: Vec<u64> = tags[..moving].iter().filter_map(|t| prj.layout.find_device(t)).map(|(_, i)| i.id).collect();
    let goes = |id: u64| own.contains(&id) || carriers(&on, id).iter().any(|c| own.contains(c));
    let others: Vec<&PanelItem> = e.items.iter().filter(|o| o.kind != ItemKind::MountingPlate && !goes(o.id)).collect();
    let mut out: Vec<PanelItem> = Vec::new();
    let mut base = None;
    for tag in tags {
        let mut it = device_preview(prj, e, tag, at, face);
        let carrier = *base.get_or_insert_with(|| carrier_of(e, &it));
        let along = carrier.and_then(|id| e.item(id)).filter(|c| c.kind.is_profile() && c.horizontal() == to.horizontal());
        if let (Some(first), Some(last)) = (out.first(), out.last()) {
            (it.x, it.y) = (first.x, first.y);
            to.begin(&mut it, to.past(last, gap));
            match along.filter(|c| c.kind == ItemKind::Rail) {
                Some(rail) => it.seat_on(rail),
                None => snap_to_rail(e, &mut it),
            }
        } else if let Some(c) = along {
            // Put down over the end of its rail it begins at the end.
            let ((from, end), (a, b)) = (span(c, to.horizontal()), span(&it, to.horizontal()));
            to.begin(&mut it, if to.far() { a.max(from) } else { b.min(end) });
        }
        match support(e, &it) {
            Some(s) => on.insert(it.id, s.id),
            None => on.remove(&it.id),
        };
        while let Some(o) = others.iter().find(|o| meets(&on, &it, o)) {
            to.begin(&mut it, to.past(o, gap));
        }
        let mut seated = it.clone();
        snap_to_rail(e, &mut seated);
        let moved = (seated.x - it.x).abs().max((seated.y - it.y).abs()).max((seated.z - it.z).abs());
        let inside = match along {
            Some(c) => {
                let ((from, end), (a, b)) = (span(c, to.horizontal()), span(&it, to.horizontal()));
                a >= from - TOLERANCE && b <= end + TOLERANCE
            }
            None => room(e, &it).expand(TOLERANCE).contains_rect(&it.rect()),
        };
        // Across a rail a device whose clip is far off its middle snaps back over the one before it.
        let back = out.last().is_some_and(|last| {
            let ((a, b), (from, end)) = (span(&it, to.horizontal()), span(last, to.horizontal()));
            a < end - TOLERANCE && from < b - TOLERANCE
        });
        // Those after it would only leave a hole in the row.
        if moved > TOLERANCE || carrier_of(e, &seated) != carrier || !inside || back {
            break;
        }
        out.push(it);
    }
    out
}

/// The rail or busbar system a device is on.
fn carrier_of(e: &Enclosure, it: &PanelItem) -> Option<u64> {
    support(e, it).map(|s| s.id).or_else(|| busbar_of(e, it))
}

/// The device `id` just placed in the enclosure `ei` replaces `was`, its item until now in the enclosure `oe`: in the same
/// enclosure it keeps its group, constraints and dimensions, and on the same face what is mounted on it goes along, as when
/// it is dragged.
pub fn take_place(prj: &mut Project, ei: usize, id: u64, oe: usize, was: PanelItem) {
    let was_id = was.id;
    if oe != ei {
        dimensions::release(&mut prj.layout.enclosures[oe], &prj.parts, &[was_id]);
    }
    prj.layout.enclosures[oe].items.retain(|i| i.id != was_id);
    if oe == ei {
        let e = &mut prj.layout.enclosures[ei];
        constraints::replace_item(e, was_id, id);
        let same_face = e.item(id).is_some_and(|i| i.face == was.face);
        for it in &mut e.items {
            if it.id == id {
                it.group = was.group;
            }
            if it.mounted_on == was_id && same_face {
                it.mounted_on = id;
            }
        }
        let mut before = e.items.clone();
        if let Some(it) = before.iter_mut().find(|it| it.id == id) {
            *it = PanelItem { id, ..was };
        }
        carry_mounts(e, &before, &[id]);
    }
    // What stays behind is on nothing now.
    remove_items(&mut prj.layout.enclosures[oe], &[was_id]);
}

#[cfg(test)]
mod tests;
