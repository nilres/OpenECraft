#![allow(unused_imports)]
use openecraft_core::references::*;
// uses of the module
use openecraft_core::geom::p;
use openecraft_core::index::Index;
use openecraft_core::model::{Page, Project, SymbolInst};
use openecraft_core::symbols::{Anchor, Func};
use openecraft_core::symlib::UserSymbol;

/// A PLC card `-A1` drawn as a box on page 1 and its inputs and outputs on page 2.
fn plc_card() -> Project {
    let mut prj = Project::default();
    let id = prj.new_id();
    prj.pages.push(Page::new(id, "2", "", openecraft_core::model::PageKind::Schematic));
    prj.pages[0].symbols.push(SymbolInst { id: 10, sym: "plcbox_di8".into(), tag: "-A1".into(), pos: p(60., 80.), ..Default::default() });
    for (id, sym, x, label) in [(11, "plc_out", 200., "Q0.0"), (12, "plc_in", 60., "I0.0")] {
        prj.pages[1].symbols.push(SymbolInst { id, sym: sym.into(), tag: "-A1".into(), label: label.into(), pos: p(x, 180.), ..Default::default() });
    }
    prj
}

#[test]
fn the_card_shows_its_plc_points_in_its_tag_block() {
    let prj = plc_card();
    let idx = Index::build(&prj);
    let s = &prj.pages[0].symbols[0];
    let links = openecraft_core::render::symbol_links(&prj, &idx, 0, &prj.symbol(&s.sym).unwrap(), s);
    assert_eq!(links.iter().map(|(_, page)| *page).collect::<Vec<_>>(), [1, 1]);
}

#[test]
fn a_card_with_a_contact_image_draws_the_plc_points_it_lists() {
    let mut prj = plc_card();
    prj.symbols.push(UserSymbol { key: "user:card".into(), func: Func::Main { mirror: true }, ..Default::default() });
    prj.pages[0].symbols[0].sym = "user:card".into();
    let idx = Index::build(&prj);
    let s = &prj.pages[0].symbols[0];
    let def = prj.symbol(&s.sym).unwrap();
    assert_eq!(of_symbol(&prj, &idx, 0, &def, s).iter().map(|r| r.page).collect::<Vec<_>>(), [Some(1), Some(1)]);
    let links = openecraft_core::render::symbol_links(&prj, &idx, 0, &def, s);
    assert_eq!(links.iter().map(|(_, page)| *page).collect::<Vec<_>>(), [1, 1]);
}

#[test]
fn a_plc_point_draws_its_reference_to_the_page_of_the_card() {
    let prj = plc_card();
    let idx = Index::build(&prj);
    for s in &prj.pages[1].symbols {
        let links = openecraft_core::render::symbol_links(&prj, &idx, 1, &prj.symbol(&s.sym).unwrap(), s);
        assert_eq!(links.iter().map(|(_, page)| *page).collect::<Vec<_>>(), [0], "{}", s.sym);
    }
    // The text drawn is the reference of the card, once per point.
    struct Texts(Vec<String>);
    impl openecraft_core::render::Draw for Texts {
        fn line(&mut self, _: openecraft_core::geom::P, _: openecraft_core::geom::P, _: f32, _: openecraft_core::render::Ink, _: bool) {}
        fn poly(&mut self, _: &[openecraft_core::geom::P], _: bool, _: f32, _: openecraft_core::render::Ink, _: bool) {}
        fn circle(&mut self, _: openecraft_core::geom::P, _: f32, _: f32, _: openecraft_core::render::Ink, _: bool) {}
        fn text(&mut self, _: openecraft_core::geom::P, text: &str, _: f32, _: Anchor, _: openecraft_core::model::VAnchor, _: openecraft_core::render::Ink) {
            self.0.push(text.to_string());
        }
    }
    let an = openecraft_core::analysis::Analysis::build(&prj);
    let mut drawn = Texts(Vec::new());
    openecraft_core::render::draw_page(&mut drawn, &prj, &an.index, &an, 1, &openecraft_core::render::Opts::default());
    let card = idx.devices["-A1"].mains[0].reference_from(&prj, 1);
    assert_eq!(drawn.0.iter().filter(|t| **t == card).count(), 2, "{:?}", drawn.0);
}
