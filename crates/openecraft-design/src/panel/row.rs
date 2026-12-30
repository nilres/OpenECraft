//! Placing several devices in one go, each beside the one before it (roadmap F16.2).

use super::{device_preview, mounting_area, snap_to_rail, support, Enclosure, Face, ItemKind, PanelItem};
use crate::geom::{p, P};
use crate::model::Project;
use openecraft_i18n::{tr, tr_const};

/// The side of the device before it a device of a row goes to.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum RowDirection {
    #[default]
    Right,
    Left,
    Down,
    Up,
}

impl RowDirection {
    pub const ALL: [RowDirection; 4] = [RowDirection::Right, RowDirection::Left, RowDirection::Down, RowDirection::Up];

    pub fn title(self) -> &'static str {
        tr(match self {
            RowDirection::Right => tr_const!("To the right"),
            RowDirection::Left => tr_const!("To the left"),
            RowDirection::Down => tr_const!("Downwards"),
            RowDirection::Up => tr_const!("Upwards"),
        })
    }

    pub fn key(self) -> &'static str {
        match self {
            RowDirection::Right => "right",
            RowDirection::Left => "left",
            RowDirection::Down => "down",
            RowDirection::Up => "up",
        }
    }

    pub fn from_key(key: &str) -> Option<RowDirection> {
        RowDirection::ALL.into_iter().find(|d| d.key() == key.trim())
    }

    fn horizontal(self) -> bool {
        matches!(self, RowDirection::Right | RowDirection::Left)
    }

    fn forwards(self) -> bool {
        matches!(self, RowDirection::Right | RowDirection::Down)
    }

    /// Where the item is along the row, growing in this direction.
    fn along(self, it: &PanelItem) -> f32 {
        match self {
            RowDirection::Right => it.x,
            RowDirection::Left => -it.x,
            RowDirection::Down => it.y,
            RowDirection::Up => -it.y,
        }
    }
}

/// How a row of devices is placed.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct RowOptions {
    pub direction: RowDirection,
    /// Free space between two devices, mm.
    pub distance: f32,
}

/// What became of a row.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Row {
    /// The devices with their places (without ids).
    pub items: Vec<PanelItem>,
    /// The devices that find no room: past the end of the rail or of the face.
    pub left: Vec<String>,
}

/// The places of the devices `tags`: the first one with its top left corner at `at` (snapped
/// onto a rail there), each other one beside the one before. Places taken by other devices are
/// passed over. On a rail the row ends with the rail, else with the face; a row across its rail has
/// room for one device there.
pub fn row(prj: &Project, enc: usize, tags: &[String], at: P, face: Face, opt: RowOptions) -> Row {
    let Some(e) = prj.layout.enclosures.get(enc) else { return Row { left: tags.to_vec(), ..Default::default() } };
    let mut out = Row::default();
    // A device placed before and given again is no obstacle to itself.
    let taken: Vec<&PanelItem> = e.items.iter().filter(|i| i.kind == ItemKind::Device && i.face == face && !tags.contains(&i.tag)).collect();
    // Where the next device begins, and the rail and the line across the row all of them keep to.
    let mut next: Option<f32> = None;
    let mut line: Option<(Option<u64>, P)> = None;
    // A device on a rail goes back onto it when it is moved across.
    let across = |rail: Option<u64>| rail.and_then(|id| e.item(id)).is_some_and(|r| r.kind == ItemKind::Rail && r.horizontal() != opt.direction.horizontal());
    for tag in tags {
        if line.is_some_and(|(rail, _)| across(rail)) {
            out.left = tags[out.items.len()..].to_vec();
            break;
        }
        let mut it = device_preview(prj, e, tag, at, face);
        if let (Some(start), Some((rail, first))) = (next, line) {
            // Beside the one before, not in the steps of the grid.
            let corner = |it: &PanelItem, start: f32| {
                let along = |size: f32| if opt.direction.forwards() { start } else { start - size };
                if opt.direction.horizontal() { p(along(it.w), first.y) } else { p(first.x, along(it.h)) }
            };
            let q = corner(&it, start);
            (it.x, it.y) = (q.x, q.y);
            sit(e, rail, &mut it);
        } else if let Some(rail) = support(e, &it).filter(|s| s.kind == ItemKind::Rail && !across(Some(s.id))) {
            // The first one put over the end of its rail begins at the end.
            let on = rail.rect();
            match opt.direction {
                RowDirection::Right => it.x = it.x.max(on.min.x),
                RowDirection::Left => it.x = it.x.min(on.max.x - it.w),
                RowDirection::Down => it.y = it.y.max(on.min.y),
                RowDirection::Up => it.y = it.y.min(on.max.y - it.h),
            }
        }
        let mut stuck = false;
        while let Some(other) = taken.iter().find(|o| overlap(o, &it)).filter(|_| !stuck) {
            let from = opt.direction.along(&it);
            shift_past(&mut it, other, opt);
            sit(e, line.map_or_else(|| support(e, &it).map(|r| r.id), |l| l.0), &mut it);
            // Back on a rail across the row: there is no way past.
            stuck = opt.direction.along(&it) <= from + 0.01;
        }
        let rail = support(e, &it).filter(|s| s.kind == ItemKind::Rail);
        if stuck || !line.is_none_or(|(on, _)| on == rail.map(|r| r.id)) || !fits(e, rail, &it) {
            // Those after it would only leave a gap in the row.
            out.left = tags[out.items.len()..].to_vec();
            break;
        }
        line.get_or_insert((rail.map(|r| r.id), p(it.x, it.y)));
        next = Some(match opt.direction {
            RowDirection::Right => it.x + it.w + opt.distance,
            RowDirection::Left => it.x - opt.distance,
            RowDirection::Down => it.y + it.h + opt.distance,
            RowDirection::Up => it.y - opt.distance,
        });
        out.items.push(it);
    }
    out
}

/// Puts the item where it lies: on the rail `rail`, otherwise on what is under it.
fn sit(e: &Enclosure, rail: Option<u64>, it: &mut PanelItem) {
    match rail.and_then(|id| e.item(id)).filter(|r| r.kind == ItemKind::Rail) {
        Some(r) => it.seat_on(r),
        None => snap_to_rail(e, it),
    }
}

fn overlap(a: &PanelItem, b: &PanelItem) -> bool {
    let (a, b) = (a.rect(), b.rect());
    a.min.x < b.max.x - 0.01 && b.min.x < a.max.x - 0.01 && a.min.y < b.max.y - 0.01 && b.min.y < a.max.y - 0.01
}

fn shift_past(it: &mut PanelItem, other: &PanelItem, opt: RowOptions) {
    match opt.direction {
        RowDirection::Right => it.x = other.x + other.w + opt.distance,
        RowDirection::Left => it.x = other.x - opt.distance - it.w,
        RowDirection::Down => it.y = other.y + other.h + opt.distance,
        RowDirection::Up => it.y = other.y - opt.distance - it.h,
    }
}

/// Whether the item lies on its rail as wide as it is, and inside the face.
fn fits(e: &Enclosure, rail: Option<&PanelItem>, it: &PanelItem) -> bool {
    const TOL: f32 = 0.05;
    let r = it.rect();
    if let Some(rail) = rail {
        let on = rail.rect();
        return if rail.horizontal() { r.min.x >= on.min.x - TOL && r.max.x <= on.max.x + TOL } else { r.min.y >= on.min.y - TOL && r.max.y <= on.max.y + TOL };
    }
    mounting_area(e, it.face).expand(TOL).contains_rect(&r)
}

/// Places the devices as [`row`] lays them out; one placed before moves here. Gives the ids of
/// the items and the devices that found no room, which stay as they were.
pub fn place_row(prj: &mut Project, enc: usize, tags: &[String], at: P, face: Face, opt: RowOptions) -> (Vec<u64>, Vec<String>) {
    let Row { items, left } = row(prj, enc, tags, at, face, opt);
    let mut ids = Vec::new();
    for mut it in items {
        let old = prj.layout.find_device(&it.tag).map(|(e, i)| (e, i.id));
        it.id = prj.new_id();
        ids.push(it.id);
        if let Some((oe, oid)) = old {
            super::remove_items(&mut prj.layout.enclosures[oe], &[oid]);
            if oe == enc {
                super::constraints::replace_item(&mut prj.layout.enclosures[enc], oid, it.id);
            }
        }
        prj.layout.enclosures[enc].items.push(it);
    }
    (ids, left)
}

#[cfg(test)]
mod tests;
