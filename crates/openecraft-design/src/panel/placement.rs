//! Parametric component placement: anchors that keep an item at a distance from the
//! edges of its face (centred, or stretched between two edges) when the enclosure
//! changes size, rectangular patterns of copies, aligning, distributing and
//! packing items, fitting rails and ducts in and lining devices up on a mounting rail.

use crate::panel::EnclosureExt;
use super::{doors, mounting_area, pairs, snap_to_rail, support, Enclosure, Face, ItemKind, PanelItem, SNAP};
use crate::geom::R;
use crate::model::Project;
use openecraft_i18n::tr;
use std::collections::HashMap;
pub use crate::model::panel::{Align, Anchor};

/// Places one item by its anchor on its face.
pub fn apply_one_anchor(e: &Enclosure, it: &mut PanelItem) {
    if !it.anchor.is_free() {
        let a = it.anchor;
        a.apply(it, e.face_size(it.face));
    }
}

/// Places the anchored items of an enclosure (after it changed its size); devices then
/// snap onto their rails again.
pub fn apply_anchors(e: &mut Enclosure) {
    let before=e.items.clone();let mut explicit=Vec::new();
    for i in 0..e.items.len() {
        if e.items[i].anchor.is_free() {
            continue;
        }
        let mut it = e.items[i].clone();
        explicit.push(it.id);
        apply_one_anchor(e, &mut it);
        snap_to_rail(e, &mut it);
        e.items[i] = it;
    }
    super::carry_mounts(e,&before,&explicit);
}

/// Keeps the anchors of moved items: the same kinds of placement, new distances.
pub fn capture_anchors(e: &mut Enclosure, ids: &[u64]) {
    for i in 0..e.items.len() {
        if ids.contains(&e.items[i].id) && !e.items[i].anchor.is_free() {
            let it = &e.items[i];
            let a = it.anchor.capture(it, e.face_size(it.face));
            e.items[i].anchor = a;
        }
    }
}

/// Copies items in a rectangular pattern: `nx` × `ny` places `px` / `py` apart, the
/// originals in the first. Devices are left out (a device is placed once); groups are
/// copied as new groups. Returns the ids of the copies.
pub fn pattern_copy(prj: &mut Project, enc: usize, ids: &[u64], nx: usize, ny: usize, px: f32, py: f32) -> Vec<u64> {
    let Some(e) = prj.layout.enclosures.get(enc) else { return Vec::new() };
    let selected=super::mounted_items(e,ids);
    let originals: Vec<PanelItem> = e.items.iter().filter(|i| selected.contains(&i.id) && i.kind != ItemKind::Device).cloned().collect();
    let groups = e.groups.clone();
    let mut out = Vec::new();
    for row in 0..ny.max(1) {
        for col in 0..nx.max(1) {
            if row == 0 && col == 0 {
                continue;
            }
            let mut new_groups: HashMap<u64, u64> = HashMap::new();
            let mapping:HashMap<_,_>=originals.iter().map(|o|(o.id,prj.new_id())).collect();
            for o in &originals {
                let group = match o.group {
                    0 => 0,
                    g => *new_groups.entry(g).or_insert_with(|| {
                        let id = prj.new_id();
                        let name = groups.iter().find(|x| x.id == g).map(|x| x.name.clone()).unwrap_or_default();
                        prj.layout.enclosures[enc].groups.push(super::ItemGroup { id, name: format!("{name} ({})", row * nx.max(1) + col + 1), source: String::new() });
                        id
                    }),
                };
                let id = mapping[&o.id];
                let mut copy = PanelItem { id, x: o.x + px * col as f32, y: o.y + py * row as f32, anchor: Default::default(), group, ..o.clone() };
                if copy.mounted_on!=0 {copy.mounted_on=mapping.get(&copy.mounted_on).copied().unwrap_or(0);copy.mounting_explicit=true;}
                copy.unpair_loose();
                prj.layout.enclosures[enc].items.push(copy);
                out.push(id);
            }
        }
    }
    out
}

/// Edge or centre line items are aligned to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AlignTo {
    Left,
    CenterX,
    Right,
    Top,
    CenterY,
    Bottom,
}

impl AlignTo {
    pub const ALL: [AlignTo; 6] = [AlignTo::Left, AlignTo::CenterX, AlignTo::Right, AlignTo::Top, AlignTo::CenterY, AlignTo::Bottom];

    pub fn title(self) -> &'static str {
        match self {
            AlignTo::Left => tr("Align left"),
            AlignTo::CenterX => tr("Centre horizontally"),
            AlignTo::Right => tr("Align right"),
            AlignTo::Top => tr("Align top"),
            AlignTo::CenterY => tr("Centre vertically"),
            AlignTo::Bottom => tr("Align bottom"),
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            AlignTo::Left => "left",
            AlignTo::CenterX => "center_x",
            AlignTo::Right => "right",
            AlignTo::Top => "top",
            AlignTo::CenterY => "center_y",
            AlignTo::Bottom => "bottom",
        }
    }
}

fn bounds<'a>(items: impl Iterator<Item = &'a PanelItem>) -> Option<R> {
    items.map(|i| i.rect()).reduce(|mut a, b| {
        a.union(b);
        a
    })
}

/// Aligns items to an edge or the centre line of their common bounds.
pub fn align(e: &mut Enclosure, ids: &[u64], to: AlignTo) {
    let Some(b) = bounds(e.items.iter().filter(|i| ids.contains(&i.id))) else { return };
    let before=e.items.clone();
    for it in e.items.iter_mut().filter(|i| ids.contains(&i.id)) {
        match to {
            AlignTo::Left => it.x = b.min.x,
            AlignTo::CenterX => it.x = (b.min.x + b.max.x - it.w) / 2.0,
            AlignTo::Right => it.x = b.max.x - it.w,
            AlignTo::Top => it.y = b.min.y,
            AlignTo::CenterY => it.y = (b.min.y + b.max.y - it.h) / 2.0,
            AlignTo::Bottom => it.y = b.max.y - it.h,
        }
    }
    capture_anchors(e, ids);
    super::carry_mounts(e,&before,ids);
}

/// Spaces items evenly (equal gaps) between the first and the last one, along x or y.
pub fn distribute(e: &mut Enclosure, ids: &[u64], horizontal: bool) {
    let before=e.items.clone();
    let mut sel: Vec<(u64, f32, f32)> =
        e.items.iter().filter(|i| ids.contains(&i.id)).map(|i| if horizontal { (i.id, i.x, i.w) } else { (i.id, i.y, i.h) }).collect();
    if sel.len() < 3 {
        return;
    }
    sel.sort_by(|a, b| a.1.total_cmp(&b.1));
    let start = sel[0].1;
    let end = sel.last().map(|s| s.1 + s.2).unwrap_or(start);
    let used: f32 = sel.iter().map(|s| s.2).sum();
    let gap = (end - start - used) / (sel.len() - 1) as f32;
    let mut at = start;
    for (id, _, size) in sel {
        if let Some(it) = e.items.iter_mut().find(|i| i.id == id) {
            if horizontal {
                it.x = at;
            } else {
                it.y = at;
            }
        }
        at += size + gap;
    }
    capture_anchors(e, ids);
    super::carry_mounts(e,&before,ids);
}

/// The side items are packed to, an end of a rail or duct, or the way a row of devices goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum End {
    Left,
    Right,
    Top,
    Bottom,
}

impl End {
    pub const ALL: [End; 4] = [End::Left, End::Right, End::Top, End::Bottom];

    pub fn pack_title(self) -> &'static str {
        match self {
            End::Left => tr("Pack to the left"),
            End::Right => tr("Pack to the right"),
            End::Top => tr("Pack upwards"),
            End::Bottom => tr("Pack downwards"),
        }
    }

    /// The way a row of devices goes ([`super::row`]).
    pub fn row_title(self) -> &'static str {
        match self {
            End::Left => tr("To the left"),
            End::Right => tr("To the right"),
            End::Top => tr("Upwards"),
            End::Bottom => tr("Downwards"),
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            End::Left => "left",
            End::Right => "right",
            End::Top => "top",
            End::Bottom => "bottom",
        }
    }

    pub(super) fn horizontal(self) -> bool {
        matches!(self, End::Left | End::Right)
    }

    /// The end x or y grows towards.
    pub(super) fn far(self) -> bool {
        matches!(self, End::Right | End::Bottom)
    }

    /// Where an item begins and ends on the way from this end.
    fn run(self, it: &PanelItem) -> (f32, f32) {
        let (a, b) = span(it, self.horizontal());
        if self.far() { (-b, -a) } else { (a, b) }
    }

    /// Moves an item so that it begins at `at` on the way towards this end.
    pub(super) fn begin(self, it: &mut PanelItem, at: f32) {
        let (a, b) = span(it, self.horizontal());
        *(if self.horizontal() { &mut it.x } else { &mut it.y }) = if self.far() { at } else { at - (b - a) };
    }

    /// Where the next item begins behind `it` on the way towards this end.
    pub(super) fn past(self, it: &PanelItem, gap: f32) -> f32 {
        let (a, b) = span(it, self.horizontal());
        if self.far() { b + gap } else { a - gap }
    }
}

/// Where an item begins and ends along x or y.
pub(super) fn span(it: &PanelItem, horizontal: bool) -> (f32, f32) {
    if horizontal { (it.x, it.x + it.w) } else { (it.y, it.y + it.h) }
}

/// Whether two spans share more than an edge.
pub(super) fn overlap(a: (f32, f32), b: (f32, f32)) -> bool {
    a.0 < b.1 - 0.01 && b.0 < a.1 - 0.01
}

/// What each item is mounted on, by id.
pub(super) type Supports = HashMap<u64, u64>;

/// Where an item is packed: its support, its face and the leaf of the door.
type Place = (Option<u64>, Face, usize);

pub(super) fn supports(e: &Enclosure) -> Supports {
    e.items.iter().filter_map(|i| Some((i.id, support(e, i)?.id))).collect()
}

/// What carries the item, the nearest first (supports that run in a loop end it).
pub(super) fn carriers(on: &Supports, id: u64) -> Vec<u64> {
    let mut out: Vec<u64> = Vec::new();
    while let Some(&next) = on.get(out.last().unwrap_or(&id)).filter(|n| **n != id && !out.contains(*n)) {
        out.push(next);
    }
    out
}

/// Whether `o` can stand in the way of `it`: a cable duct, or what reaches the same height. A cutout does not, nor a
/// rail across a rail, nor what one of them carries.
fn in_the_way(on: &Supports, it: &PanelItem, o: &PanelItem) -> bool {
    let crossed = o.kind == it.kind && it.kind.is_profile() && o.horizontal() != it.horizontal();
    o.face == it.face
        && o.id != it.id
        && o.kind != ItemKind::Cutout
        && (o.kind == ItemKind::Duct || (!crossed && overlap((it.z, it.z + it.d), (o.z, o.z + o.d))))
        && !carriers(on, o.id).contains(&it.id)
        && !carriers(on, it.id).contains(&o.id)
}

/// Whether `o` is in the way of `i` where the two are.
pub(super) fn meets(on: &Supports, i: &PanelItem, o: &PanelItem) -> bool {
    [true, false].into_iter().all(|x| overlap(span(i, x), span(o, x))) && in_the_way(on, i, o)
}

/// The free space along x or y round the middle of an item inside `area`, between those of `others` in its way; `None` where
/// one of them is there already.
pub(super) fn free_space(on: &Supports, it: &PanelItem, horizontal: bool, area: (f32, f32), others: &[&PanelItem]) -> Option<(f32, f32)> {
    let (from, to) = span(it, horizontal);
    let middle = (from + to) / 2.0;
    let (mut low, mut high) = area;
    for o in others.iter().filter(|o| overlap(span(o, !horizontal), span(it, !horizontal)) && in_the_way(on, it, o)) {
        let (a, b) = span(o, horizontal);
        if b <= middle {
            low = low.max(b);
        } else if a >= middle {
            high = high.min(a);
        } else {
            return None;
        }
    }
    Some((low, high))
}

/// The area an item has to stay in: its mounting plate, else that of its face, on the door that of the leaf it is on.
pub(super) fn room(e: &Enclosure, it: &PanelItem) -> R {
    if let Some(plate) = support(e, it).filter(|s| s.kind == ItemKind::MountingPlate) {
        return plate.rect();
    }
    let mut area = mounting_area(e, it.face);
    if it.face == Face::Door {
        let leaf = doors::leaf_at(e, it.center().x);
        area.min.x = area.min.x.max(leaf.x);
        area.max.x = area.max.x.min(leaf.x + leaf.w);
    }
    area
}

/// Pushes items together, `gap` apart: each one goes towards the end `to` until it meets one before it in its row, the
/// first of a row stays. Items on another support, face or door leaf are packed for themselves; what an item carries goes
/// along. What is not packed stands in the way. The result does not depend on the order of `ids`. Returns false and changes
/// nothing where an item would leave its face or its rail or run into something.
pub fn pack(e: &mut Enclosure, ids: &[u64], to: End, gap: f32) -> bool {
    let before = e.clone();
    let on = supports(e);
    let mut sel: Vec<&PanelItem> = before.items.iter().filter(|i| ids.contains(&i.id)).collect();
    // What carries others goes first.
    sel.sort_by_key(|i| carriers(&on, i.id).len());
    let mut sets: Vec<(Place, Vec<u64>)> = Vec::new();
    for it in sel {
        let leaf = if it.face == Face::Door { doors::leaf_of(&before, it) } else { 0 };
        let key = (on.get(&it.id).copied(), it.face, leaf);
        match sets.iter_mut().find(|(k, _)| *k == key) {
            Some((_, set)) => set.push(it.id),
            None => sets.push((key, vec![it.id])),
        }
    }
    for (_, set) in &sets {
        pack_set(e, &on, set, to, gap);
    }
    let lost = before.items.iter().zip(&e.items).any(|(was, now)| was != now && displaced(&before, e, &on, was, now));
    if lost {
        *e = before;
    }
    !lost
}

/// Packs items that are on the same support, or on none.
fn pack_set(e: &mut Enclosure, on: &Supports, ids: &[u64], to: End, gap: f32) {
    let before = e.items.clone();
    let across = |i: &PanelItem| span(i, !to.horizontal());
    let mut sel: Vec<PanelItem> = before.iter().filter(|i| ids.contains(&i.id)).cloned().collect();
    sel.sort_by(|a, b| to.run(a).0.total_cmp(&to.run(b).0).then(across(a).0.total_cmp(&across(b).0)).then(a.id.cmp(&b.id)));
    // What one of them carries moves with it.
    let fixed: Vec<&PanelItem> = before.iter().filter(|o| !ids.contains(&o.id) && !carriers(on, o.id).iter().any(|c| ids.contains(c))).collect();
    let mut placed: Vec<PanelItem> = Vec::new();
    for mut it in sel {
        let (start, end) = to.run(&it);
        let last = placed.iter().filter(|o| overlap(across(o), across(&it))).map(|o| to.run(o).1).reduce(f32::max);
        if let Some(last) = last {
            let stop = fixed.iter().filter(|o| to.run(o).1 <= start + 0.01 && overlap(across(o), across(&it)) && in_the_way(on, &it, o)).map(|o| to.run(o).1);
            let at = stop.fold(last, f32::max) + gap;
            let at = if to.far() { start - end - at } else { at };
            *(if to.horizontal() { &mut it.x } else { &mut it.y }) = at;
        }
        placed.push(it);
    }
    for it in placed {
        if let Some(i) = e.items.iter_mut().find(|i| i.id == it.id) {
            (i.x, i.y) = (it.x, it.y);
        }
    }
    capture_anchors(e, ids);
    super::carry_mounts(e, &before, ids);
}

/// Whether an item that was moved left its area, its door leaf or its rail, or ran into something.
fn displaced(before: &Enclosure, e: &Enclosure, on: &Supports, was: &PanelItem, now: &PanelItem) -> bool {
    let inside = |e: &Enclosure, i: &PanelItem| room(e, i).expand(0.01).contains_rect(&i.rect());
    let seated = |e: &Enclosure, i: &PanelItem| on.get(&i.id).and_then(|id| e.item(*id)).is_some_and(|s| i.seated_on(s));
    (inside(before, was) && !inside(e, now))
        || (was.face == Face::Door && doors::leaf_of(before, was) != doors::leaf_of(e, now))
        || (seated(before, was) && !seated(e, now))
        || before.items.iter().zip(&e.items).any(|(old, o)| meets(on, now, o) && !meets(on, was, old))
}

/// The rails, cable ducts and busbars among the items `ids`.
fn profiles(e: &Enclosure, ids: &[u64]) -> Vec<PanelItem> {
    e.items.iter().filter(|i| ids.contains(&i.id) && i.kind.is_profile()).cloned().collect()
}

/// Lengthens or shortens rails, cable ducts and busbars at the ends `ends` to the nearest cable duct in their way, else to
/// the edge of their mounting area, `gap` before it. An end that gets longer stops before anything else in its way too.
/// What is mounted on them stays where it is. Ducts go first, of these the vertical ones, and from the top left: the
/// result does not depend on the order of `ids`. Returns the ids of those that stay as they are for want of room, because a
/// duct lies across their middle, because they have no such end, or because something on them would be beyond the end.
pub fn fit(e: &mut Enclosure, ids: &[u64], ends: &[End], gap: f32) -> Vec<u64> {
    let before = e.items.clone();
    let on = supports(e);
    let mut sel = profiles(e, ids);
    let rank = |i: &PanelItem| (i.kind != ItemKind::Duct, i.horizontal());
    sel.sort_by(|a, b| rank(a).cmp(&rank(b)).then(a.y.total_cmp(&b.y)).then(a.x.total_cmp(&b.x)).then(a.id.cmp(&b.id)));
    sel.retain(|it| fitted(e, &on, it, ends, gap).is_none_or(|to| !set_ends(e, it, to)));
    lengths_changed(e, &before);
    sel.iter().map(|i| i.id).collect()
}

/// Where a rail, duct or busbar begins and ends when it is fitted in.
pub(super) fn fitted(e: &Enclosure, on: &Supports, it: &PanelItem, ends: &[End], gap: f32) -> Option<(f32, f32)> {
    let horizontal = it.horizontal();
    let (from, to) = span(it, horizontal);
    let middle = (from + to) / 2.0;
    let area = room(e, it);
    let (mut low, mut high) = if horizontal { (area.min.x, area.max.x) } else { (area.min.y, area.max.y) };
    for o in e.items.iter().filter(|o| overlap(span(o, !horizontal), span(it, !horizontal)) && in_the_way(on, it, o)) {
        let (a, b) = span(o, horizontal);
        // Of other items only those beyond the ends count: one it runs into already does not shorten it.
        let (first, last) = if o.kind == ItemKind::Duct { (middle, middle) } else { (from + 0.01, to - 0.01) };
        if b <= first {
            low = low.max(b);
        } else if a >= last {
            high = high.min(a);
        } else if o.kind == ItemKind::Duct {
            return None;
        }
    }
    let has = |far: bool| ends.iter().any(|end| end.horizontal() == horizontal && end.far() == far);
    let start = if has(false) { low + gap } else { from };
    let end = if has(true) { high - gap } else { to };
    ((has(false) || has(true)) && end - start >= it.min_length()).then_some((start, end))
}

/// Gives a rail, duct or busbar other ends, unless something mounted on it would then be beyond them.
fn set_ends(e: &mut Enclosure, it: &PanelItem, (from, to): (f32, f32)) -> bool {
    let horizontal = it.horizontal();
    let old = span(it, horizontal);
    let within = |(a, b): (f32, f32), i: &PanelItem| {
        let (start, end) = span(i, horizontal);
        (a - 0.01..=b + 0.01).contains(&((start + end) / 2.0))
    };
    let carried = |i: &PanelItem| support(e, i).map(|s| s.id).or_else(|| super::busbar_of(e, i)) == Some(it.id);
    if e.items.iter().any(|i| within(old, i) && !within((from, to), i) && carried(i)) {
        return false;
    }
    let moved = (from - old.0).abs() > 0.01 || (to - old.1).abs() > 0.01;
    if let Some(i) = e.items.iter_mut().find(|i| moved && i.id == it.id) {
        if horizontal {
            (i.x, i.w) = (from, to - from);
        } else {
            (i.y, i.h) = (from, to - from);
        }
    }
    true
}

/// Gives rails, cable ducts and busbars one length; they keep their left or upper end. Returns the ids of those that stay
/// as they are: too short for them, or something mounted on them would be beyond the end.
pub fn set_lengths(e: &mut Enclosure, ids: &[u64], length: f32) -> Vec<u64> {
    let before = e.items.clone();
    let mut sel = profiles(e, ids);
    sel.retain(|it| {
        let from = span(it, it.horizontal()).0;
        length < it.min_length() || !set_ends(e, it, (from, from + length))
    });
    lengths_changed(e, &before);
    sel.iter().map(|i| i.id).collect()
}

/// Keeps the anchors of the rails, ducts and busbars that got other ends; a pair of mounting points that lie apart now ends.
fn lengths_changed(e: &mut Enclosure, before: &[PanelItem]) {
    let changed: Vec<u64> = e.items.iter().zip(before).filter(|(now, was)| now != was).map(|(now, _)| now.id).collect();
    capture_anchors(e, &changed);
    let on = supports(e);
    let paired = e.items.iter().map(|i| i.id).filter(|id| changed.contains(id) || on.get(id).is_some_and(|s| changed.contains(s))).collect();
    pairs::release_carried(e, before, &paired);
}

/// Lines devices up along a rail, `gap` apart. Returns false if they do not fit.
pub fn arrange_on_rail(e: &mut Enclosure, rail: u64, ids: &[u64], gap: f32) -> bool {
    let Some(r) = e.item(rail).filter(|r| r.kind == ItemKind::Rail).cloned() else { return false };
    let before=e.items.clone();
    let mut sel: Vec<(u64, f32)> =
        e.items.iter().filter(|i| ids.contains(&i.id) && i.kind == ItemKind::Device && i.face == r.face).map(|i| (i.id, if r.horizontal() {i.x} else {i.y})).collect();
    sel.sort_by(|a, b| a.1.total_cmp(&b.1));
    let mut at = if r.horizontal() {r.x+gap} else {r.y+gap};
    for (id, _) in sel {
        if let Some(it) = e.items.iter_mut().find(|i| i.id == id) {
            if r.horizontal() {it.x=at;} else {it.y=at;}
            it.seat_on(&r);
            at += if r.horizontal() {it.w+gap} else {it.h+gap};
        }
    }
    capture_anchors(e, ids);
    super::carry_mounts(e,&before,ids);
    at <= if r.horizontal() {r.x+r.w+0.01} else {r.y+r.h+0.01}
}

/// Behaviour of [`Anchor`] that needs more than the model.
pub trait AnchorExt {
    /// Moves (and stretches) an item on a face of size `face`.
    fn apply(&self, it: &mut PanelItem, face: (f32, f32));

    /// The anchor of the same kinds for an item where it is now (after moving it).
    fn capture(&self, it: &PanelItem, face: (f32, f32)) -> Anchor;
}

impl AnchorExt for Anchor {
    fn apply(&self, it: &mut PanelItem, face: (f32, f32)) {
        (it.x, it.w) = self.x.place(face.0, it.x, it.w);
        (it.y, it.h) = self.y.place(face.1, it.y, it.h);
    }

    fn capture(&self, it: &PanelItem, face: (f32, f32)) -> Anchor {
        Anchor { x: self.x.capture(face.0, it.x, it.w), y: self.y.capture(face.1, it.y, it.h) }
    }
}

/// Behaviour of [`Align`] that needs more than the model.
pub trait AlignExt {
    /// Position and length along an axis of length `len` for an item at `pos` of length
    /// `size`.
    fn place(self, len: f32, pos: f32, size: f32) -> (f32, f32);
}

impl AlignExt for Align {
    fn place(self, len: f32, pos: f32, size: f32) -> (f32, f32) {
        match self {
            Align::Free => (pos, size),
            Align::Start(m) => (m, size),
            Align::Center(o) => ((len - size) / 2.0 + o, size),
            Align::End(m) => (len - m - size, size),
            Align::Stretch(a, b) => (a, (len - a - b).max(SNAP)),
        }
    }
}
