//! Parametric component placement: anchors that keep an item at a distance from the
//! edges of its face (centred, or stretched between two edges) when the enclosure
//! changes size, rectangular patterns of copies, aligning and distributing items and
//! lining devices up on a mounting rail.

use crate::panel::EnclosureExt;
use super::{snap_to_rail, Enclosure, ItemKind, PanelItem, SNAP};
use crate::geom::R;
use crate::model::Project;
use openecraft_i18n::tr;
use std::collections::{BTreeMap, HashMap};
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
                        let from = groups.iter().find(|x| x.id == g);
                        let name = from.map(|x| x.name.clone()).unwrap_or_default();
                        let handle = from.and_then(|x| x.handle_among(&|item| mapping.get(&item).copied()));
                        prj.layout.enclosures[enc].groups.push(super::ItemGroup { id, name: format!("{name} ({})", row * nx.max(1) + col + 1), source: String::new(), handle });
                        id
                    }),
                };
                let id = mapping[&o.id];
                let mut copy = PanelItem { id, x: o.x + px * col as f32, y: o.y + py * row as f32, anchor: Default::default(), group, legend_number: 0, ..o.clone() };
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

/// An end of a row of items, or of a rail or duct.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum End {
    Left,
    Right,
    Top,
    Bottom,
}

impl End {
    pub const ALL: [End; 4] = [End::Left, End::Right, End::Top, End::Bottom];

    pub fn key(self) -> &'static str {
        match self {
            End::Left => "left",
            End::Right => "right",
            End::Top => "top",
            End::Bottom => "bottom",
        }
    }

    pub fn pack_title(self) -> &'static str {
        match self {
            End::Left => tr("Pack to the left"),
            End::Right => tr("Pack to the right"),
            End::Top => tr("Pack upwards"),
            End::Bottom => tr("Pack downwards"),
        }
    }

    fn horizontal(self) -> bool {
        matches!(self, End::Left | End::Right)
    }

    /// The end x or y grows towards.
    fn far(self) -> bool {
        matches!(self, End::Right | End::Bottom)
    }
}

/// Where an item begins and ends along x or y.
fn span(it: &PanelItem, horizontal: bool) -> (f32, f32) {
    if horizontal { (it.x, it.x + it.w) } else { (it.y, it.y + it.h) }
}

/// Whether two spans share more than an edge.
fn overlap(a: (f32, f32), b: (f32, f32)) -> bool {
    a.0 < b.1 - 0.01 && b.0 < a.1 - 0.01
}

/// Pushes items together, `gap` apart: the outermost one at the end `to` stays, the others follow it in their order.
/// Items beside each other across that direction, and those of each face, are rows of their own, and so are those on
/// each item that is packed too: they go along with it first.
pub fn pack(e: &mut Enclosure, ids: &[u64], to: End, gap: f32) {
    let on: BTreeMap<u64, u64> = e.items.iter().filter_map(|i| Some((i.id, super::support(e, i)?.id))).collect();
    // What is packed too and carries the item, the nearest first.
    let carriers = |id: u64| {
        let (mut out, mut at) = (Vec::new(), id);
        while let Some(&next) = on.get(&at).filter(|n| **n != id && !out.contains(*n)) {
            out.push(next);
            at = next;
        }
        out.retain(|x| ids.contains(x));
        out
    };
    let mut levels: BTreeMap<usize, Vec<(u64, u64)>> = BTreeMap::new();
    for &id in ids {
        let by = carriers(id);
        levels.entry(by.len()).or_default().push((id, by.first().copied().unwrap_or(0)));
    }
    for level in levels.values() {
        pack_level(e, level, to, gap);
    }
}

/// Packs items with what of the packed ones carries each (0: none), which is in its place already.
fn pack_level(e: &mut Enclosure, items: &[(u64, u64)], to: End, gap: f32) {
    let ids: Vec<u64> = items.iter().map(|(id, _)| *id).collect();
    let carrier = |it: &PanelItem| items.iter().find(|(id, _)| *id == it.id).map(|(_, by)| *by);
    let before = e.items.clone();
    let horizontal = to.horizontal();
    let mut sel: Vec<PanelItem> = before.iter().filter(|i| ids.contains(&i.id)).cloned().collect();
    sel.sort_by(|a, b| span(a, !horizontal).0.total_cmp(&span(b, !horizontal).0));
    let mut rows: Vec<Vec<PanelItem>> = Vec::new();
    for it in sel {
        let across = span(&it, !horizontal);
        match rows.iter_mut().find(|r| r[0].face == it.face && carrier(&r[0]) == carrier(&it) && r.iter().any(|i| overlap(span(i, !horizontal), across))) {
            Some(row) => row.push(it),
            None => rows.push(vec![it]),
        }
    }
    for mut row in rows {
        row.sort_by(|a, b| span(a, horizontal).0.total_cmp(&span(b, horizontal).0));
        if to.far() {
            row.reverse();
        }
        // Where the next item goes: its start, or its end when they are packed to the far end.
        let first = span(&row[0], horizontal);
        let mut at = if to.far() { first.1 } else { first.0 };
        for it in &row {
            let (from, end) = span(it, horizontal);
            let start = if to.far() { at - (end - from) } else { at };
            if let Some(i) = e.items.iter_mut().find(|i| i.id == it.id) {
                *(if horizontal { &mut i.x } else { &mut i.y }) = start;
            }
            at = if to.far() { start - gap } else { start + (end - from) + gap };
        }
    }
    capture_anchors(e, &ids);
    super::carry_mounts(e, &before, &ids);
}

/// Lengthens or shortens rails, cable ducts and busbars at the ends `ends` to the nearest cable duct in their way, else
/// to the edge of their face, `gap` before it. What is on them stays where it is. Returns the ids of the items changed.
pub fn fit(e: &mut Enclosure, ids: &[u64], ends: &[End], gap: f32) -> Vec<u64> {
    let mut changed = Vec::new();
    for n in 0..e.items.len() {
        let it = e.items[n].clone();
        if !ids.contains(&it.id) || !it.kind.is_profile() {
            continue;
        }
        let horizontal = it.horizontal();
        let (from, to) = span(&it, horizontal);
        let middle = (from + to) / 2.0;
        let (w, h) = e.face_size(it.face);
        let across = span(&it, !horizontal);
        let ducts = e.items.iter().filter(|d| d.id != it.id && d.kind == ItemKind::Duct && d.face == it.face && overlap(span(d, !horizontal), across)).map(|d| span(d, horizontal));
        let (mut low, mut high) = (0.0f32, if horizontal { w } else { h });
        for (a, b) in ducts {
            // A duct over the middle of the item leaves no side to go to.
            if b <= middle {
                low = low.max(b);
            } else if a >= middle {
                high = high.min(a);
            }
        }
        let has = |far: bool| ends.iter().any(|end| end.horizontal() == horizontal && end.far() == far);
        let start = if has(false) { low + gap } else { from };
        let end = if has(true) { high - gap } else { to };
        if end - start < it.min_length() || ((start - from).abs() < 0.01 && (end - to).abs() < 0.01) {
            continue;
        }
        let i = &mut e.items[n];
        if horizontal {
            (i.x, i.w) = (start, end - start);
        } else {
            (i.y, i.h) = (start, end - start);
        }
        changed.push(it.id);
    }
    capture_anchors(e, &changed);
    changed
}

/// Gives rails, cable ducts and busbars one length; they keep their left or upper end.
pub fn set_lengths(e: &mut Enclosure, ids: &[u64], length: f32) {
    for it in e.items.iter_mut().filter(|i| ids.contains(&i.id) && i.kind.is_profile()) {
        it.set_length(length);
    }
    capture_anchors(e, ids);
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
