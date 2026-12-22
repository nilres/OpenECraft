//! Module spaces of the mounting rails (17.5 mm, DIN 43880): how many a rail offers,
//! how many the modular devices on it take and how many stay free. A rail of a
//! distribution panel offers the panel's module spaces per device row (part data
//! `Module spaces`, `Device rows`), another one its length in whole modules.

use super::{part_by_number, Enclosure, Face, ItemKind, PanelItem};
use crate::model::Project;
use openecraft_parts::cabinet;

/// The module spaces of one rail.
#[derive(Clone, Debug, PartialEq)]
pub struct RailFill {
    pub rail: u64,
    /// Module spaces it offers.
    pub modules: f32,
    /// Module spaces the devices on it take.
    pub used: f32,
    /// The rail belongs to a distribution panel of a cabinet's field grid (not to the
    /// connection room of a meter panel).
    pub distribution: bool,
}

impl RailFill {
    pub fn free(&self) -> f32 {
        (self.modules - self.used).max(0.0)
    }
}

/// Module width of a placed device: that of its part, else its width.
pub fn device_modules(prj: &Project, it: &PanelItem) -> f32 {
    part_by_number(prj, &it.part).and_then(|p| cabinet::modules(&p)).unwrap_or(((it.w / cabinet::MODULE) * 2.0).round() / 2.0)
}

/// True if device `it` stands on horizontal rail `rail`.
fn on(rail: &PanelItem, it: &PanelItem) -> bool {
    let c = it.center();
    it.kind == ItemKind::Device && it.face == rail.face && c.x >= rail.x && c.x <= rail.x + rail.w && (c.y - rail.center().y).abs() <= it.h / 2.0
}

/// The horizontal rails of the mounting plate of an enclosure with their module spaces.
pub fn fill(prj: &Project, e: &Enclosure) -> Vec<RailFill> {
    let mut out = Vec::new();
    for rail in e.items.iter().filter(|r| r.kind == ItemKind::Rail && r.face == Face::Plate && r.horizontal()) {
        let panel = e.item(rail.mounted_on).and_then(|p| part_by_number(prj, &p.part)).and_then(|p| cabinet::panel(&p));
        let per_row = panel.as_ref().filter(|d| d.module_spaces > 0 && d.device_rows > 0).map(|d| (d.module_spaces / d.device_rows) as f32);
        let modules = per_row.unwrap_or((rail.w / cabinet::MODULE).floor());
        let used = e.items.iter().filter(|it| on(rail, it)).map(|it| device_modules(prj, it)).sum();
        let distribution = panel.is_some_and(|d| d.role == cabinet::PanelRole::Distribution);
        out.push(RailFill { rail: rail.id, modules, used, distribution });
    }
    out
}

/// The free modules of a rail and where the next device of `width` mm goes on it (its
/// left edge): right of the devices on it, None when it does not fit.
pub fn next_place(e: &Enclosure, rail: &PanelItem, width: f32) -> Option<f32> {
    let end = e.items.iter().filter(|it| on(rail, it)).map(|it| it.x + it.w).fold(rail.x, f32::max);
    (end + width <= rail.x + rail.w + 0.01).then_some(end)
}

#[cfg(test)]
mod tests;
