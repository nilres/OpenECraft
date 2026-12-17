//! Where a function appears (roadmap 2.19 PR 1, `docs/roadmap/plans/2-19-placements.md`): the
//! representation types of domain-model.md and the placements of a device, each with
//! the type it is derived from. Nothing is stored: a placed symbol is its own placement,
//! a panel item of a device is the panel layout's.

use crate::model::panel::ItemKind;
use crate::model::{PageKind, Project, SymbolInst};
use crate::symbols::{Category, Func};

/// The kind of container a representation type draws on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Surface {
    Page,
    LayoutSpace,
    PlanningPage,
}

/// A representation type and its rules (domain-model.md, "Functions, placements and representations").
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RepresentationType {
    pub key: &'static str,
    pub surface: Surface,
    /// Its placements take part in the net and connection queries (the rule of the type;
    /// what a placed symbol does today: [`Placement::analysed`]).
    pub analysed: bool,
    /// A function placed in it may be the main function of its device.
    pub main_allowed: bool,
    pub counts_for_cross_reference: bool,
    /// A function may have several placements of the type.
    pub repeatable: bool,
    /// False for drawing items without a function.
    pub has_function: bool,
}

const fn ty(key: &'static str, surface: Surface, flags: [bool; 5]) -> RepresentationType {
    let [analysed, main_allowed, counts_for_cross_reference, repeatable, has_function] = flags;
    RepresentationType { key, surface, analysed, main_allowed, counts_for_cross_reference, repeatable, has_function }
}

/// The built-in types; flags: analysed, main allowed, counts for cross references, repeatable, has a function.
pub static TYPES: [RepresentationType; 12] = [
    ty("multi_line", Surface::Page, [true, true, true, false, true]),
    ty("single_line", Surface::Page, [false, true, true, false, true]),
    ty("pair_cross_reference", Surface::Page, [false, false, true, true, true]),
    ty("overview", Surface::Page, [false, false, true, true, true]),
    ty("graphics", Surface::Page, [false, false, false, true, false]),
    ty("panel_2d", Surface::LayoutSpace, [false, false, false, false, true]),
    ty("layout_3d", Surface::LayoutSpace, [false, false, false, false, true]),
    ty("pid", Surface::Page, [false, true, true, false, true]),
    ty("fluid", Surface::Page, [true, true, true, false, true]),
    ty("topology", Surface::Page, [false, false, false, true, true]),
    ty("functional", Surface::Page, [false, true, true, false, true]),
    ty("preplanning", Surface::PlanningPage, [false, true, false, false, true]),
];

pub fn representation_type(key: &str) -> Option<&'static RepresentationType> {
    TYPES.iter().find(|t| t.key == key)
}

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
    /// The netlist reads its connection points: a symbol other than an overview, a
    /// graphic one or a further placement of a function on a page of an analysed type.
    pub analysed: bool,
}

/// The type of a symbol placed on a page, derived from the page and the symbol's set.
pub fn symbol_type(prj: &Project, page: usize, sym: &str) -> &'static RepresentationType {
    let def = prj.symbol(sym);
    let (category, func) = (def.as_ref().map(|d| d.category), def.as_ref().map(|d| d.func));
    let key = match (&prj.pages[page].kind, category) {
        (PageKind::Overview, _) => "overview",
        (PageKind::Graphic, _) => "graphics",
        (_, Some(Category::SingleLine)) => "single_line",
        (_, Some(Category::Process)) => "pid",
        _ if func == Some(Func::Overview) => "overview",
        (_, Some(Category::Fluid)) => "fluid",
        _ => "multi_line",
    };
    representation_type(key).expect("built-in type")
}

fn of_symbol(prj: &Project, page: usize, s: &SymbolInst) -> Placement {
    let analysed = prj.analysed(&prj.pages[page]) && prj.symbol(&s.sym).is_some_and(|d| !matches!(s.func(&d), Func::Overview | Func::Graphic));
    Placement { ty: symbol_type(prj, page, &s.sym), container: Container::Page(page), id: s.id, x: s.pos.x, y: s.pos.y, analysed }
}

/// The placements of the device `tag`: its symbols in page order, then its panel items. None
/// for an empty tag: what has no tag is no device.
pub fn placements(prj: &Project, tag: &str) -> Vec<Placement> {
    if tag.is_empty() {
        return Vec::new();
    }
    let symbols = prj.pages.iter().enumerate().flat_map(|(i, p)| p.symbols.iter().filter(|s| s.tag == tag).map(move |s| of_symbol(prj, i, s)));
    let panel = representation_type("panel_2d").expect("built-in type");
    let items = prj.layout.enclosures.iter().enumerate().flat_map(|(e, enc)| enc.items.iter().filter(|it| it.kind == ItemKind::Device && it.tag == tag).map(move |it| Placement { ty: panel, container: Container::Enclosure(e), id: it.id, x: it.x, y: it.y, analysed: false }));
    symbols.chain(items).collect()
}

#[cfg(test)]
mod tests;
