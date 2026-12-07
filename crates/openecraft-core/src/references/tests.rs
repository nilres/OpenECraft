use super::*;
use crate::geom::p;
use crate::model::Page;
use crate::symlib::UserSymbol;
use crate::symbols::{Anchor, BlockAlign, ContactKind, FieldKind, PropertyBlock};

fn circuit() -> Project {
    let mut prj = Project::default();
    prj.symbols.extend([
        UserSymbol { key: "user:main".into(), func: Func::Main { mirror: false }, ..Default::default() },
        UserSymbol { key: "user:aux".into(), func: Func::Aux(ContactKind::No), show_tag: false,
            prims: vec![Prim::PropertyBlock(PropertyBlock { rows: vec![BlockRow::Field(FieldKind::Tag), BlockRow::Property(PROPERTY.into())],
                pos:p(0.,0.),step:p(0.,3.),size:2.,anchor:Anchor::Left,angle:0.,align:BlockAlign::Start,color:None })], ..Default::default() },
    ]);
    prj.pages = vec![Page { name: "11".into(), symbols: vec![SymbolInst { id: 1, sym: "user:main".into(), tag: "-K1".into(), pos: p(40., 40.), ..Default::default() }], ..Default::default() },
        Page { name: "12".into(), symbols: vec![SymbolInst { id: 2, sym: "user:aux".into(), tag: "-K1".into(), pos: p(80., 40.), ..Default::default() }], ..Default::default() }];
    prj
}

#[test]
fn fields_follow_page_edits_and_missing_main_functions_after_reopen() {
    let mut prj = circuit();
    let expected = Index::build(&prj).devices["-K1"].mains[0].reference_from(&prj, 1);
    assert_eq!(property(&prj, 1, &prj.pages[1].symbols[0]), expected);
    let def = prj.symbol("user:aux").unwrap();
    assert!(has_field(&def, &prj.pages[1].symbols[0]));
    prj.pages[0].name = "37a".into();
    prj = Project::from_json(&prj.to_json()).unwrap();
    let current = property(&prj, 1, &prj.pages[1].symbols[0]);
    assert!(current.contains("37a"));assert!(!current.contains("/11."));
    prj.pages[0].symbols.clear();
    assert_eq!(property(&prj, 1, &prj.pages[1].symbols[0]), "?");
}

#[test]
fn computed_property_cannot_be_frozen_by_stored_values_or_written() {
    let mut prj = circuit();
    prj.pages[1].symbols[0].values.insert(PROPERTY.into(), "old cached sheet".into());
    let object = crate::properties::Object::Function(2);
    assert_eq!(crate::properties::get(&prj, &object, PROPERTY), property(&prj, 1, &prj.pages[1].symbols[0]));
    assert!(crate::properties::set(&mut prj, &object, PROPERTY, "stale").is_err());
}

#[test]
fn placeholders_without_value_take_their_separator_along() {
    let value = |name: &str| match name {
        "a" => Some("A".to_string()),
        "b" | "c" => Some(String::new()),
        _ => None,
    };
    assert_eq!(fill("{a}:{b} {a}", value), "A:A");
    assert_eq!(fill("{b}:{a}", value), "A");
    assert_eq!(fill("{a}:{b}", value), "A");
    assert_eq!(fill("{b}:{c}", value), "");
    assert_eq!(fill("({a}) {x} {a", value), "(A) {x} {a");
    assert_eq!(fill("{{a}}", value), "{A}");
}

/// Interruption points `L+` on page 1 (`=SUP+C1`) and page 3 (`=DIS+C1`), where the
/// conductor runs to terminal `1` (connection point `a`) of `=SUP+C1-XD1`.
fn interrupted() -> Project {
    let mut prj = Project::default();
    let id = prj.new_id();
    prj.pages.push(Page::new(id, "3", "", crate::model::PageKind::Schematic));
    for (page, function) in [(0, "SUP"), (1, "DIS")] {
        prj.pages[page].function = function.into();
        prj.pages[page].location = "C1".into();
        prj.pages[page].symbols.push(SymbolInst { id: page as u64 + 1, sym: "intr".into(), pos: p(20., 100.), label: "L+".into(), ..Default::default() });
    }
    prj.pages[1].symbols.push(SymbolInst { id: 3, sym: "term".into(), pos: p(60., 104.), tag: "=SUP+C1-XD1".into(), label: "1".into(), pins: vec!["a".into(), String::new()], ..Default::default() });
    prj.pages[1].wires.push(crate::model::Wire { id: 4, a: p(20., 100.), b: p(60., 100.), ..Default::default() });
    prj
}

fn shown(prj: &Project) -> String {
    let def = prj.symbol("intr").unwrap();
    text(&of_symbol(prj, &Index::build(prj), 0, &def, &prj.pages[0].symbols[0]))
}

#[test]
fn interruption_points_name_the_device_their_conductor_lands_on() {
    let mut prj = interrupted();
    let idx = Index::build(&prj);
    let reference = idx.interruptions["L+"].iter().find(|l| l.page == 1).unwrap().reference_from(&prj, 0);
    assert!(reference.starts_with("=DIS+C1/3."), "{reference}");
    assert_eq!(shown(&prj), reference);
    prj.xref.interruption_text = "{device}:{pin} {ref}".into();
    assert_eq!(shown(&prj), format!("=SUP+C1-XD1:1:a {reference}"));
    prj.xref.interruption_text = "{device.short}:{pin}".into();
    assert_eq!(shown(&prj), "-XD1:1:a");
    let column = crate::frame::of_page(&prj, 1).column_of(p(20., 100.));
    prj.pages[0].symbols[0].values.insert(TEXT_PROPERTY.into(), "{label} {page}.{column}".into());
    assert_eq!(shown(&prj), format!("L+ 3.{column}"));
    prj.pages[0].symbols[0].values.clear();
    // A tag entered on the page of the device gets that page's structure.
    prj.pages[1].symbols[1].tag = "-XD1".into();
    prj.pages[1].symbols[1].level = Some(2);
    prj.pages[1].symbols[1].pins[0].clear();
    prj.xref.interruption_text = "{device}:{pin}".into();
    assert_eq!(shown(&prj), "=DIS+C1-XD1:1@2");
    prj.xref.interruption_text = "{device.short}:{pin}".into();
    assert_eq!(shown(&prj), "=DIS-XD1:1@2");
    // Without a device the reference stands alone.
    prj.pages[1].wires.clear();
    prj.xref.interruption_text = "{device}:{pin} {ref}".into();
    assert_eq!(shown(&prj), reference);
    prj.xref.interruption_text = "{device.short}:{pin}".into();
    assert_eq!(shown(&prj), reference);
}

#[test]
fn the_text_of_interruption_points_is_saved_only_when_it_differs() {
    let mut prj = interrupted();
    assert!(!prj.to_json().contains("interruption_text"));
    prj.xref.interruption_text = "{device.short}:{pin} {ref}".into();
    let back = Project::from_json(&prj.to_json()).unwrap();
    assert_eq!(back.xref.interruption_text, "{device.short}:{pin} {ref}");
    assert_eq!(Project::from_json(&interrupted().to_json()).unwrap().xref.interruption_text, crate::model::DEFAULT_INTERRUPTION_TEXT);
}

/// A PLC card `-A1` drawn as a box on page 1 and its inputs and outputs on page 2.
fn plc_card() -> Project {
    let mut prj = Project::default();
    let id = prj.new_id();
    prj.pages.push(Page::new(id, "2", "", crate::model::PageKind::Schematic));
    prj.pages[0].symbols.push(SymbolInst { id: 10, sym: "plcbox_di8".into(), tag: "-A1".into(), pos: p(60., 80.), ..Default::default() });
    for (id, sym, x, label) in [(11, "plc_out", 200., "Q0.0"), (12, "plc_in", 60., "I0.0")] {
        prj.pages[1].symbols.push(SymbolInst { id, sym: sym.into(), tag: "-A1".into(), label: label.into(), pos: p(x, 180.), ..Default::default() });
    }
    prj
}

#[test]
fn plc_points_and_the_main_function_of_their_card_refer_to_each_other() {
    let prj = plc_card();
    let idx = Index::build(&prj);
    let refs = |page: usize, i: usize| {
        let s = &prj.pages[page].symbols[i];
        of_symbol(&prj, &idx, page, &prj.symbol(&s.sym).unwrap(), s)
    };
    let card = idx.devices["-A1"].mains[0].reference_from(&prj, 1);
    assert_eq!(refs(1, 0), [Reference { text: card.clone(), page: Some(0) }]);
    assert_eq!(refs(1, 1), [Reference { text: card, page: Some(0) }]);
    // The card lists its points in schematic order, like the contacts of a coil.
    let points: Vec<String> = [12, 11].map(|id| {
        let loc = idx.devices["-A1"].plc_points.iter().find(|l| l.sym_id == id).unwrap();
        loc.reference_from(&prj, 0)
    }).into();
    assert_eq!(refs(0, 0).iter().map(|r| r.text.clone()).collect::<Vec<_>>(), points);
    assert!(refs(0, 0).iter().all(|r| r.page == Some(1)));
    // Without a main function the points refer to nothing (and ask for nothing).
    let mut alone = plc_card();
    alone.pages[0].symbols.clear();
    let idx = Index::build(&alone);
    let s = &alone.pages[1].symbols[0];
    assert!(of_symbol(&alone, &idx, 1, &alone.symbol(&s.sym).unwrap(), s).is_empty());
}

#[test]
fn the_card_shows_its_plc_points_in_its_tag_block() {
    let prj = plc_card();
    let idx = Index::build(&prj);
    let s = &prj.pages[0].symbols[0];
    let links = crate::render::symbol_links(&prj, &idx, 0, &prj.symbol(&s.sym).unwrap(), s);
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
    let links = crate::render::symbol_links(&prj, &idx, 0, &def, s);
    assert_eq!(links.iter().map(|(_, page)| *page).collect::<Vec<_>>(), [1, 1]);
}

#[test]
fn a_plc_point_draws_its_reference_to_the_page_of_the_card() {
    let prj = plc_card();
    let idx = Index::build(&prj);
    for s in &prj.pages[1].symbols {
        let links = crate::render::symbol_links(&prj, &idx, 1, &prj.symbol(&s.sym).unwrap(), s);
        assert_eq!(links.iter().map(|(_, page)| *page).collect::<Vec<_>>(), [0], "{}", s.sym);
    }
    // The text drawn is the reference of the card, once per point.
    struct Texts(Vec<String>);
    impl crate::render::Draw for Texts {
        fn line(&mut self, _: crate::geom::P, _: crate::geom::P, _: f32, _: crate::render::Ink, _: bool) {}
        fn poly(&mut self, _: &[crate::geom::P], _: bool, _: f32, _: crate::render::Ink, _: bool) {}
        fn circle(&mut self, _: crate::geom::P, _: f32, _: f32, _: crate::render::Ink, _: bool) {}
        fn text(&mut self, _: crate::geom::P, text: &str, _: f32, _: Anchor, _: crate::model::VAnchor, _: crate::render::Ink) {
            self.0.push(text.to_string());
        }
    }
    let an = crate::analysis::Analysis::build(&prj);
    let mut drawn = Texts(Vec::new());
    crate::render::draw_page(&mut drawn, &prj, &an.index, &an, 1, &crate::render::Opts::default());
    let card = idx.devices["-A1"].mains[0].reference_from(&prj, 1);
    assert_eq!(drawn.0.iter().filter(|t| **t == card).count(), 2, "{:?}", drawn.0);
}
