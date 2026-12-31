//! The surfaces of an enclosure and of the items in it (roadmap F16.4): where each is, and under
//! which name it can be stored ([`SurfaceRef`]). The equipment of two faces is exchanged here, with
//! the list of what does not fit where it is then.

use super::poses::pose;
use super::{allowed_faces, face_frame, item_name, part_by_number, support, types, validate, Enclosure, EnclosureExt, Face, ItemKind, PanelItem};
use crate::issue::Severity;
use crate::model::Project;
use crate::parts::vec3::{add, scale, V3};
use openecraft_i18n::{tr, tr_fmt};
use std::collections::BTreeMap;

pub use crate::model::panel::{Side, SurfaceRef};

/// What a surface is part of.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Of {
    Face(Face),
    Item(u64, Side),
}

/// A surface and where it is in its enclosure.
#[derive(Clone, Debug, PartialEq)]
pub struct Surface {
    pub key: SurfaceRef,
    pub of: Of,
    pub title: String,
    /// Its left top corner, its directions to the right and downwards and the one away from it, as
    /// [`face_frame`] gives them (enclosure coordinates, y down). The faces of a cabinet are drawn
    /// from outside, so that not every frame is right-handed; those of items are.
    pub frame: [V3; 4],
    pub size: (f32, f32),
}

/// The key of a face of an enclosure.
pub fn face_ref(e: &Enclosure, face: Face) -> SurfaceRef {
    let side = |s: u8| if s == 0 { "a" } else { "b" }.to_string();
    if let Some(s) = super::item_surfaces::get(e, face) {
        return SurfaceRef { owner: s.item, surface: s.side.key().into() };
    }
    match face {
        Face::Plane(id, s) | Face::Inner(id, s) => SurfaceRef { owner: id, surface: side(s) },
        f => SurfaceRef { owner: e.id, surface: e.face_key(f) },
    }
}

fn face_surface(e: &Enclosure, face: Face) -> Surface {
    Surface { key: face_ref(e, face), of: Of::Face(face), title: e.face_title(face), frame: face_frame(e, face), size: e.face_size(face) }
}

pub(super) fn side_title(e: &Enclosure, it: &PanelItem, side: Side) -> String {
    let name = item_name(e, it.id);
    match side {
        Side::Front => tr_fmt!("{} from the front", name),
        Side::Left => tr_fmt!("{} from the left", name),
        Side::Right => tr_fmt!("{} from the right", name),
        Side::Top => tr_fmt!("{} from above", name),
        Side::Bottom => tr_fmt!("{} from below", name),
    }
}

/// The sides of an item, but for its back; a cutout has none.
pub fn item_surfaces(prj: &Project, e: &Enclosure, it: &PanelItem) -> Vec<Surface> {
    if it.kind == ItemKind::Cutout {
        return Vec::new();
    }
    let (pose, [w, h, d]) = pose(prj, e, it);
    let point = |x: f32, y: f32, z: f32| {
        let q = pose.apply([x, y, z]);
        [q[0], e.height - q[1], q[2]]
    };
    let origin = point(0.0, 0.0, 0.0);
    let axis = |x: f32, y: f32, z: f32| add(point(x, y, z), scale(origin, -1.0));
    let (right, down, front) = (axis(1.0, 0.0, 0.0), axis(0.0, -1.0, 0.0), axis(0.0, 0.0, 1.0));
    let back = |v: V3| scale(v, -1.0);
    Side::ALL
        .into_iter()
        .map(|side| {
            let (frame, size) = match side {
                Side::Front => ([point(0.0, h, d), right, down, front], (w, h)),
                Side::Left => ([point(0.0, h, 0.0), front, down, back(right)], (d, h)),
                Side::Right => ([point(w, h, d), back(front), down, right], (d, h)),
                Side::Top => ([point(0.0, h, 0.0), right, front, back(down)], (w, d)),
                Side::Bottom => ([point(0.0, 0.0, d), right, back(front), down], (w, d)),
            };
            Surface { key: SurfaceRef { owner: it.id, surface: side.key().into() }, of: Of::Item(it.id, side), title: side_title(e, it, side), frame, size }
        })
        .collect()
}

/// The surfaces of an enclosure: its faces, with the sides of items that carry items, then the other sides of its
/// items.
pub fn surfaces(prj: &Project, e: &Enclosure) -> Vec<Surface> {
    let carries = |s: &Surface| Side::from_key(&s.key.surface).is_some_and(|side| super::item_surfaces::of(e, s.key.owner, side).is_some());
    let items = e.items.iter().flat_map(|it| item_surfaces(prj, e, it)).filter(|s| !carries(s));
    e.faces().into_iter().map(|f| face_surface(e, f)).chain(items).collect()
}

/// The surface a key names, with the index of its enclosure; `None` once it is no longer there.
pub fn find(prj: &Project, key: &SurfaceRef) -> Option<(usize, Surface)> {
    prj.layout.enclosures.iter().enumerate().find_map(|(ei, e)| {
        let face = e.faces().into_iter().find(|f| face_ref(e, *f) == *key).map(|f| face_surface(e, f));
        let side = || item_surfaces(prj, e, e.item(key.owner)?).into_iter().find(|s| s.key == *key);
        Some((ei, face.or_else(side)?))
    })
}

/// Something that does not fit where it is after an exchange.
#[derive(Clone, Debug, PartialEq)]
pub struct Misfit {
    pub items: Vec<u64>,
    pub reason: String,
}

/// What an exchange did.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Exchanged {
    /// The items on another face now.
    pub moved: Vec<u64>,
    /// The copper bars on another face now.
    pub bars: Vec<u64>,
    pub misfits: Vec<Misfit>,
}

/// Whether the equipment of a face can be exchanged for that of another.
fn exchangeable(e: &Enclosure, face: Face) -> Result<(), String> {
    if !e.faces().contains(&face) {
        return Err(tr_fmt!("{} has no such mounting surface", e.name));
    }
    if !types::takes_items(e, face) {
        return Err(tr_fmt!("{} carries nothing", e.face_title(face)));
    }
    Ok(())
}

/// Exchanges everything on two faces of an enclosure, cutouts, dimensions and copper bars too; with `one_way`
/// only what is on `a` goes to `b`. All keep their place from the left top corner. Nothing is refused
/// for want of room: what does not fit is listed.
pub fn exchange(prj: &mut Project, ei: usize, a: Face, b: Face, one_way: bool) -> Result<Exchanged, String> {
    let e = prj.layout.enclosures.get(ei).ok_or_else(|| tr_fmt!("No enclosure {}", ei))?;
    exchangeable(e, a)?;
    exchangeable(e, b)?;
    if a == b {
        return Err(tr("Choose two different mounting surfaces").into());
    }
    let to = |f: Face| if f == a { Some(b) } else { (f == b && !one_way).then_some(a) };
    if let Some(it) = e.items.iter().find(|i| to(i.face).is_some_and(|f| !super::item_surfaces::can_go_on(e, i.id, f))) {
        return Err(tr_fmt!("{} cannot go on a side of itself", item_name(e, it.id)));
    }
    let name = e.name.clone();
    // What carries each item stays what carries it, also where that is only seen from its place.
    let carriers: BTreeMap<u64, u64> = e.items.iter().filter(|i| to(i.face).is_some()).map(|i| (i.id, support(e, i).map_or(0, |s| s.id))).collect();
    let mut out = Exchanged { moved: carriers.keys().copied().collect(), ..Default::default() };
    let e = &mut prj.layout.enclosures[ei];
    for it in &mut e.items {
        it.face = to(it.face).unwrap_or(it.face);
    }
    for d in &mut e.face_dimensions {
        d.face = to(d.face).unwrap_or(d.face);
    }
    for k in 0..e.items.len() {
        let it = &e.items[k];
        let Some(&on) = carriers.get(&it.id) else { continue };
        if support(e, it).map_or(0, |s| s.id) != on {
            let it = &mut e.items[k];
            (it.mounted_on, it.mounting_explicit) = (on, true);
        }
    }
    super::pairs::release_moved(e, &out.moved, &prj.parts);
    super::capture_anchors(e, &out.moved);
    for bar in prj.layout.manufacturing.bars.iter_mut().filter(|x| x.enclosure == name) {
        if let Some((place, face)) = bar.place.as_mut().and_then(|p| to(p.face).map(|f| (p, f))) {
            place.face = face;
            out.bars.push(bar.id);
        }
    }
    out.misfits = misfits(prj, ei, &[out.moved.as_slice(), &out.bars].concat());
    Ok(out)
}

/// What is wrong with the place of the items and copper bars `ids`: the warnings of the checks of the layout, and
/// accessories on a face their part is not made for.
pub fn misfits(prj: &Project, ei: usize, ids: &[u64]) -> Vec<Misfit> {
    let e = &prj.layout.enclosures[ei];
    let mut out: Vec<Misfit> = validate(prj, e)
        .into_iter()
        .filter(|f| f.severity != Severity::Info && f.items.iter().any(|i| ids.contains(i)))
        .map(|f| Misfit { items: f.items, reason: f.message })
        .collect();
    for it in e.items.iter().filter(|i| i.kind == ItemKind::Accessory && ids.contains(&i.id) && Face::ALL.contains(&i.face)) {
        if part_by_number(prj, &it.part).is_some_and(|p| !allowed_faces(&p).contains(&it.face)) {
            out.push(Misfit { items: vec![it.id], reason: tr_fmt!("{}: {} is not made for this surface: {}", e.name, item_name(e, it.id), e.face_title(it.face)) });
        }
    }
    out
}

#[cfg(test)]
mod tests;
