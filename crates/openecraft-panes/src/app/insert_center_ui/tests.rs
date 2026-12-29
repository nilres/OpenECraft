use super::super::testkit::{click, click_nth, frame};
use super::*;
use openecraft_core::parts::Part;

#[test]
fn a_preset_the_library_has_no_more_is_not_offered() {
    let value_sets = vec![macros::ValueSet { name: "Triple".into(), ..Default::default() }];
    let macro_lib = MacroLibrary { macros: vec![Macro { name: "Socket".into(), value_sets, ..Default::default() }] };
    let (mut prj, parts_db, center) = (Project::default(), PartsDb::default(), InsertCenter::default());
    let title = |prj: &Project, preset: &str| {
        let entries = Entries { prj, macro_lib: &macro_lib, parts_db: &parts_db, center: &center, placing: None };
        entries.entry_texts(&Entry::Preset("Socket".into(), preset.into())).map(|t| t.0)
    };
    assert_eq!((title(&prj, "Triple").as_deref(), title(&prj, "Quad")), (Some("Socket: Triple"), None));
    // The presets are those of the macro that is inserted: here that of a standard.
    let value_sets = vec![macros::ValueSet { name: "Quad".into(), ..Default::default() }];
    prj.standards.libraries.entry("acme".into()).or_default().component_class.push(Macro { name: "Socket".into(), value_sets, ..Default::default() }.into());
    prj.standards.order = vec!["acme".into()];
    assert_eq!((title(&prj, "Triple"), title(&prj, "Quad").as_deref()), (None, Some("Socket: Quad")));
}

#[test]
fn a_click_on_an_entry_is_asked_of_the_window_and_a_favorite_kept_by_the_pane() {
    let mut prj = openecraft_core::sample::demo_project();
    let functions = prj.parts.iter().find(|p| !p.functions.is_empty()).expect("a part with functions").functions.clone();
    prj.parts.push(Part { number: "TEST-4711".into(), functions, ..Default::default() });
    let session = Session::new(prj, None);
    let (macros, db) = (MacroLibrary::default(), PartsDb::default());
    let mut center = InsertCenter { query: "TEST-4711".into(), ..Default::default() };
    let (mut catalog, mut unplaced) = (CatalogCache::default(), Default::default());
    let ctx = egui::Context::default();
    let mut draw = |ui: &mut egui::Ui| {
        let mut st = InsertState { center: &mut center, catalog: &mut catalog, unplaced: &mut unplaced };
        insert_center_pane(&session, &macros, &db, &mut st, None, ui)
    };
    // The first text is the search.
    let texts = frame(&ctx, Vec::new(), &mut draw).1;
    assert_eq!(texts.iter().filter(|(t, _)| t.contains("TEST-4711")).count(), 2, "{texts:?}");
    let entry = Entry::Part("TEST-4711".into());
    let pick = click_nth(&ctx, "TEST-4711", 1, egui::PointerButton::Primary, egui::Modifiers::NONE, &mut draw).pick;
    assert!(matches!(pick, Some(Pick::Insert(e)) if e == entry));
    click_nth(&ctx, "TEST-4711", 1, egui::PointerButton::Secondary, egui::Modifiers::NONE, &mut draw);
    let out = click(&ctx, "Add to favorites", egui::Modifiers::NONE, &mut draw);
    assert!(out.pick.is_none(), "the favorites are the pane's own");
    assert!(center.is_favorite(&entry));
}

#[test]
fn a_favorite_that_is_retired_is_not_offered_until_it_is_taken_back() {
    let mut prj = Project::new_default();
    prj.symbols.push(openecraft_core::symlib::UserSymbol { key: "user:old".into(), name: "Old lamp".into(), retired: true, ..Default::default() });
    let (macros, db, center) = (MacroLibrary::default(), PartsDb::default(), InsertCenter::default());
    let entry = Entry::Symbol("user:old".into());
    let entries = Entries { prj: &prj, macro_lib: &macros, parts_db: &db, center: &center, placing: None };
    assert!(entries.entry_texts(&entry).is_some() && !entries.offered(&entry));
    assert!(entries.offered(&Entry::Symbol("coil".into())));
    prj.symbols[0].retired = false;
    let entries = Entries { prj: &prj, macro_lib: &macros, parts_db: &db, center: &center, placing: None };
    assert!(entries.offered(&entry));
}

/// A symbol of the project with the variants A and B, B the default.
fn with_variants() -> (Project, String) {
    use openecraft_core::symbol_inputs;
    let mut prj = Project::new_default();
    let key = "user:lamp".to_string();
    let prims = vec![openecraft_core::symbols::Prim::Line { a: openecraft_core::geom::p(0.0, 0.0), b: openecraft_core::geom::p(8.0, 0.0), dashed: Default::default(), color: None, width: 0.0 }];
    prj.symbols.push(symlib::UserSymbol { key: key.clone(), name: "Lamp".into(), prims, ..Default::default() });
    symbol_inputs::make_symbol_variant(&mut prj, &key, None, None, 1, false).unwrap();
    symbol_inputs::set_default_symbol_variant(&mut prj, &key, "B").unwrap();
    (prj, key)
}

#[test]
fn the_variants_of_a_symbol_are_chosen_in_its_context_menu() {
    let (prj, key) = with_variants();
    let session = Session::new(prj, None);
    let (macros, db) = (MacroLibrary::default(), PartsDb::default());
    let mut center = InsertCenter { query: "Lamp".into(), ..Default::default() };
    let (mut catalog, mut unplaced) = (CatalogCache::default(), Default::default());
    let ctx = egui::Context::default();
    let mut draw = |ui: &mut egui::Ui| {
        let mut st = InsertState { center: &mut center, catalog: &mut catalog, unplaced: &mut unplaced };
        insert_center_pane(&session, &macros, &db, &mut st, None, ui)
    };
    for (letter, placed) in [("A", format!("{key}?variant=A")), ("B", key.clone())] {
        // The first text is the search, the next one the symbol of the project.
        click_nth(&ctx, "Lamp", 1, egui::PointerButton::Secondary, egui::Modifiers::NONE, &mut draw);
        // The menu is drawn last; a click counts the texts that contain the letter.
        let texts = frame(&ctx, Vec::new(), &mut draw).1;
        assert!(texts.iter().any(|(t, _)| t == "Variants"), "{texts:?}");
        let at = texts.iter().filter(|(t, _)| t.contains(letter)).collect::<Vec<_>>().iter().rposition(|(t, _)| t == letter).unwrap();
        let pick = click_nth(&ctx, letter, at, egui::PointerButton::Primary, egui::Modifiers::NONE, &mut draw).pick;
        assert!(matches!(&pick, Some(Pick::Insert(Entry::Symbol(k))) if *k == placed), "{letter}");
        assert_eq!(session.prj.next_picker_symbol(&placed), session.prj.symbol(&placed).map(|d| d.key), "it is placed in that variant");
    }
}

#[test]
fn a_symbol_with_one_drawing_has_no_variants_to_choose_and_a_retired_one_none_at_all() {
    let (mut prj, key) = with_variants();
    let (macros, db, center) = (MacroLibrary::default(), PartsDb::default(), InsertCenter::default());
    let variant = Entry::Symbol(format!("{key}?variant=A"));
    let entries = Entries { prj: &prj, macro_lib: &macros, parts_db: &db, center: &center, placing: None };
    assert_eq!(entries.variants(&Entry::Symbol(key.clone())), ["A", "B"]);
    assert!(entries.variants(&Entry::Symbol("coil".into())).is_empty() && entries.offered(&variant));
    prj.symbols[0].retired = true;
    let entries = Entries { prj: &prj, macro_lib: &macros, parts_db: &db, center: &center, placing: None };
    assert!(!entries.offered(&variant), "a variant used lately goes with its symbol");
}
