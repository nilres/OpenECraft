//! The position numbers of the legend of an enclosure (roadmap F16.8): stored on the items once
//! they are given, counted for the others, so that the legend and the mounting layout pages name
//! an item by the same number.

use super::{Enclosure, ItemKind, PanelItem};
use crate::model::natural_cmp;
use openecraft_i18n::{tr, tr_const};
use std::collections::BTreeMap;

/// The order the items are numbered in.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum NumberOrder {
    /// By device tag; rails, ducts and busbars, which have none, after the devices.
    Tag,
    /// Row by row from the top, each from the left.
    #[default]
    Rows,
    /// Column by column from the left, each from the top.
    Columns,
}

impl NumberOrder {
    pub const ALL: [NumberOrder; 3] = [NumberOrder::Rows, NumberOrder::Columns, NumberOrder::Tag];

    pub fn key(self) -> &'static str {
        match self {
            NumberOrder::Tag => "tag",
            NumberOrder::Rows => "rows",
            NumberOrder::Columns => "columns",
        }
    }

    pub fn from_key(key: &str) -> Option<NumberOrder> {
        NumberOrder::ALL.into_iter().find(|o| o.key() == key.trim())
    }

    pub fn title(self) -> &'static str {
        tr(match self {
            NumberOrder::Tag => tr_const!("By device tag"),
            NumberOrder::Rows => tr_const!("Row by row"),
            NumberOrder::Columns => tr_const!("Column by column"),
        })
    }
}

/// How the legend of an enclosure is numbered.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Numbering {
    pub start: u32,
    pub step: u32,
    pub order: NumberOrder,
    /// Items of the same part share a number.
    pub same: bool,
}

impl Default for Numbering {
    fn default() -> Self {
        Numbering { start: 1, step: 1, order: NumberOrder::default(), same: false }
    }
}

/// Whether the legend lists the item: devices, and the rails, ducts and busbars cut to length.
pub fn listed(it: &PanelItem) -> bool {
    it.kind == ItemKind::Device || it.kind.is_profile()
}

/// Devices before profiles, these kind by kind.
fn group(it: &PanelItem) -> (bool, u8) {
    (it.kind != ItemKind::Device, if it.kind == ItemKind::Device { 0 } else { it.kind.layer() })
}

/// The items of the legend as it counts them: by group, face and place.
fn by_place(e: &Enclosure) -> Vec<&PanelItem> {
    let mut items: Vec<&PanelItem> = e.items.iter().filter(|i| listed(i)).collect();
    let face = |a: &PanelItem, b: &PanelItem| group(a).cmp(&group(b)).then(a.face.order().cmp(&b.face.order()));
    items.sort_by(|a, b| face(a, b).then(a.y.round().total_cmp(&b.y.round())).then(a.x.total_cmp(&b.x)));
    items
}

/// Items at most this far apart across a row (column) share it, mm.
const LINE: f32 = 50.0;

/// The items of the legend in the order `by`: the devices face by face, then the profiles.
fn ordered(e: &Enclosure, by: NumberOrder) -> Vec<&PanelItem> {
    let mut items = by_place(e);
    if by == NumberOrder::Tag {
        items.sort_by(|a, b| group(a).cmp(&group(b)).then_with(|| natural_cmp(&a.tag, &b.tag)).then_with(|| natural_cmp(&a.terminal, &b.terminal)));
        return items;
    }
    // The lines of each group and face, by the middles of the items: devices of different
    // heights on one rail are one row.
    let middle = |i: &PanelItem| if by == NumberOrder::Rows { (i.center().y, i.x) } else { (i.center().x, i.y) };
    let section = |i: &PanelItem| (group(i), i.face.order());
    let mut out: Vec<&PanelItem> = Vec::with_capacity(items.len());
    for part in items.chunk_by(|a, b| section(a) == section(b)) {
        let mut part = part.to_vec();
        part.sort_by(|a, b| middle(a).0.total_cmp(&middle(b).0));
        let mut from = 0;
        while from < part.len() {
            let first = middle(part[from]).0;
            let to = from + part[from..].iter().take_while(|i| middle(i).0 - first <= LINE).count();
            part[from..to].sort_by(|a, b| middle(a).1.total_cmp(&middle(b).1));
            from = to;
        }
        out.extend(part);
    }
    out
}

/// The items of the legend with their numbers, by number: the stored ones, and for the items
/// without one the next free ones after them. Without any stored number they count from 1 in
/// their places.
pub fn numbered(e: &Enclosure) -> Vec<(u32, &PanelItem)> {
    let items = by_place(e);
    let mut next = items.iter().map(|i| i.legend_number).max().unwrap_or(0);
    let mut out: Vec<(u32, &PanelItem)> = Vec::with_capacity(items.len());
    for it in items {
        out.push((if it.legend_number > 0 { it.legend_number } else { next = next.saturating_add(1); next }, it));
    }
    out.sort_by_key(|(n, _)| *n);
    out
}

/// The numbers of the legend by item once numbers are given; empty while it is only counted.
pub fn given(e: &Enclosure) -> BTreeMap<u64, u32> {
    if e.items.iter().all(|i| i.legend_number == 0) {
        return BTreeMap::new();
    }
    numbered(e).into_iter().map(|(n, i)| (i.id, n)).collect()
}

/// Numbers the legend of the enclosure anew and stores the numbers. Gives how many items have one.
pub fn renumber(e: &mut Enclosure, how: Numbering) -> usize {
    let mut numbers: BTreeMap<u64, u32> = BTreeMap::new();
    let mut of_part: BTreeMap<&str, u32> = BTreeMap::new();
    let mut next = how.start.max(1);
    for it in ordered(e, how.order) {
        let shared = (how.same && !it.part.is_empty()).then_some(it.part.as_str());
        let n = match shared.and_then(|p| of_part.get(p)) {
            Some(n) => *n,
            None => {
                let n = next;
                next = next.saturating_add(how.step.max(1));
                if let Some(part) = shared {
                    of_part.insert(part, n);
                }
                n
            }
        };
        numbers.insert(it.id, n);
    }
    for it in &mut e.items {
        it.legend_number = numbers.get(&it.id).copied().unwrap_or(0);
    }
    numbers.len()
}

/// Forgets the stored numbers: the legend counts its items again.
pub fn clear(e: &mut Enclosure) {
    for it in &mut e.items {
        it.legend_number = 0;
    }
}

#[cfg(test)]
mod tests;
