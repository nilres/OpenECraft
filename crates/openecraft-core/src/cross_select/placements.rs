//! Where a function appears (roadmap 2.19 PR 1, `docs/roadmap/plans/2-19-placements.md`): the
//! placements of a device, each with the representation type it is derived from
//! ([`crate::representation`]). Nothing is stored: a placed symbol is its own placement,
//! a panel item of a device is the panel layout's.

use crate::model::panel::ItemKind;
use crate::model::Project;
pub use crate::representation::{representation_type, symbol_type, RepresentationType, Surface, TYPES};

/// What a placement sits on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Container {
    /// Page index.
    Page(usize),
    /// Enclosure index of the panel layout.
    Enclosure(usize),
}

/// One appearance of a device: a placed symbol or a panel item.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Placement {
    pub ty: &'static RepresentationType,
    pub container: Container,
    /// The symbol's or the panel item's ID.
    pub id: u64,
    pub x: f32,
    pub y: f32,
}

/// The placements of the device `tag`: its symbols in page order, then its panel items.
pub fn placements(prj: &Project, tag: &str) -> Vec<Placement> {
    let symbols = prj.pages.iter().enumerate().flat_map(|(i, p)| p.symbols.iter().filter(|s| s.tag == tag).map(move |s| Placement { ty: symbol_type(prj, i, &s.sym), container: Container::Page(i), id: s.id, x: s.pos.x, y: s.pos.y }));
    let panel = representation_type("panel_2d").expect("built-in type");
    let items = prj.layout.enclosures.iter().enumerate().flat_map(|(e, enc)| enc.items.iter().filter(|it| it.kind == ItemKind::Device && it.tag == tag).map(move |it| Placement { ty: panel, container: Container::Enclosure(e), id: it.id, x: it.x, y: it.y }));
    symbols.chain(items).collect()
}

#[cfg(test)]
mod tests;
