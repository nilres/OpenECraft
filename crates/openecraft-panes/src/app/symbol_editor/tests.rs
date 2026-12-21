use super::*;

#[test]
fn the_canvas_takes_the_room_the_window_leaves() {
    assert_eq!(canvas_size(vec2(900.0, 700.0), 20.0), vec2(900.0, 680.0));
}

#[test]
fn the_canvas_shrinks_to_the_room_that_is_left() {
    assert_eq!(canvas_size(vec2(50.0, 100.0), 20.0), vec2(50.0, 80.0));
    assert_eq!(canvas_size(vec2(-10.0, 10.0), 20.0), vec2(1.0, 1.0));
}

#[test]
fn the_properties_widen_only_as_far_as_the_list_and_the_canvas_leave() {
    let (min, default, max) = PROPS_WIDTH;
    assert!((min..=max).contains(&default));
    // Wide pane: the upper bound.
    assert_eq!(props_max(1400.0, 8.0), max);
    // Middle pane: the room the list (180), two spacings (16) and a usable canvas (120) leave.
    assert_eq!(props_max(700.0, 8.0), 384.0);
    // Narrow pane: never below the least width.
    assert_eq!(props_max(300.0, 8.0), min);
}

#[test]
fn a_measure_that_is_not_a_number_is_the_same_but_not_an_infinite_one() {
    let line = |x: f32| {
        let mut u = UserSymbol::default();
        u.prims.push(Prim::Line { a: openecraft_core::geom::p(x, 0.0), b: openecraft_core::geom::p(1.0, 1.0), dashed: false });
        u
    };
    assert!(same_symbol(&line(f32::NAN), &line(f32::NAN)));
    for (a, b) in [(f32::NAN, f32::INFINITY), (f32::INFINITY, f32::NEG_INFINITY), (f32::NAN, f32::NEG_INFINITY), (0.0, 1.0)] {
        assert!(!same_symbol(&line(a), &line(b)), "{a} and {b}");
    }
}

#[test]
fn the_copy_tree_is_built_again_only_for_another_search() {
    // An open *Copy built-in…* menu draws the tree in every frame; it is built once per search.
    let mut se = SymbolEditor::default();
    let all = se.copy_tree();
    assert!(Arc::ptr_eq(&all, &se.copy_tree()));
    se.copy_query = "heating".into();
    let found = se.copy_tree();
    assert!(!Arc::ptr_eq(&all, &found));
    assert!(Arc::ptr_eq(&found, &se.copy_tree()));
    let count = |nodes: &[CatalogNode]| nodes.iter().map(|n| n.count).sum::<usize>();
    assert!(count(&found) > 0 && count(&found) < count(&all));
    assert_eq!(count(&all), symbols::library().iter().filter(|d| symbols::alias(d.key).is_none()).count(), "every built-in symbol but the aliases");
}

#[test]
fn the_index_finds_every_built_in_symbol_as_the_library_does() {
    for d in symbols::library() {
        assert!(builtin_def(d.key).is_some_and(|f| std::ptr::eq(f, symbols::builtin(d.key).unwrap())), "{}", d.key);
    }
    assert!(builtin_def("no such symbol").is_none());
}

/// A project with the user symbols `user:used` (placed twice) and `user:spare`, and the built-in `heater` placed once.
fn usage_project() -> Project {
    let mut prj = Project::default();
    for (key, name) in [("user:used", "Used one"), ("user:spare", "Spare one")] {
        prj.symbols.push(UserSymbol { key: key.into(), name: name.into(), library: "Plant".into(), ..Default::default() });
    }
    for (id, sym) in [(1, "user:used"), (2, "user:used"), (3, "heater")] {
        prj.pages[0].symbols.push(SymbolInst { id, sym: sym.into(), ..Default::default() });
    }
    prj
}

fn rows(groups: &[(String, Vec<ListRow>)]) -> Vec<(&str, usize, bool)> {
    groups.iter().flat_map(|(_, rows)| rows.iter().map(|r| (r.key.as_str(), r.count, r.builtin))).collect()
}

#[test]
fn the_list_shows_the_placed_built_in_symbols_with_their_count() {
    let prj = usage_project();
    let counts = symlib::usage_counts(&prj);
    let all = list_groups(&prj, &counts, UsageFilter::All, "");
    assert_eq!(rows(&all), [("user:used", 2, false), ("user:spare", 0, false), ("heater", 1, true)]);
    assert_eq!(all.last().map(|(g, _)| g.as_str()), Some(tr("Built-in symbols")));
    assert_eq!(rows(&list_groups(&prj, &counts, UsageFilter::Used, "")), [("user:used", 2, false), ("heater", 1, true)]);
    assert_eq!(rows(&list_groups(&prj, &counts, UsageFilter::Unused, "")), [("user:spare", 0, false)]);
}

#[test]
fn a_built_in_symbol_leaves_the_list_with_its_last_placement() {
    let mut prj = usage_project();
    prj.pages[0].symbols.retain(|s| s.sym != "heater");
    let counts = symlib::usage_counts(&prj);
    assert!(rows(&list_groups(&prj, &counts, UsageFilter::All, "")).iter().all(|(key, ..)| *key != "heater"));
    assert!(rows(&list_groups(&prj, &counts, UsageFilter::Unused, "")).iter().all(|(key, ..)| *key != "heater"));
}

#[test]
fn a_copy_of_a_built_in_symbol_is_based_on_it_and_listed_as_a_project_symbol() {
    let mut prj = usage_project();
    let def = openecraft_core::symbols::builtin("heater").unwrap();
    let copy = symlib::from_def(def, &prj.symbols);
    prj.symbols.push(copy);
    let copy = prj.symbols.last().unwrap();
    assert_eq!(copy.based_on, "heater");
    assert!(copy.key.starts_with("user:") && copy.key != "heater");
    let counts = symlib::usage_counts(&prj);
    let all = list_groups(&prj, &counts, UsageFilter::All, "");
    let row = all.iter().flat_map(|(_, rows)| rows).find(|r| r.key == copy.key).unwrap();
    assert!(!row.builtin);
    assert_eq!(row.based_on, "heater");
}

#[test]
fn the_quick_filter_keeps_the_rows_its_words_match() {
    let prj = usage_project();
    let counts = symlib::usage_counts(&prj);
    assert_eq!(rows(&list_groups(&prj, &counts, UsageFilter::All, "spare")), [("user:spare", 0, false)]);
    assert_eq!(rows(&list_groups(&prj, &counts, UsageFilter::All, "heat*")), [("heater", 1, true)]);
    assert_eq!(rows(&list_groups(&prj, &counts, UsageFilter::All, "plant used")), [("user:used", 2, false)]);
    assert!(list_groups(&prj, &counts, UsageFilter::Used, "spare").is_empty());
}

#[test]
fn the_quick_filter_and_a_refused_name_are_dropped_when_the_pane_was_not_shown() {
    let mut se = SymbolEditor::default();
    let ctx = egui::Context::default();
    let draft = egui::Id::unique("draft");
    ctx.data_mut(|d| d.insert_temp(draft, NameDraft { name: "Taken".into(), until: 9.0 }));
    se.shown(&ctx, 10);
    se.list_query = "heat".into();
    se.shown(&ctx, 11);
    assert_eq!(se.list_query, "heat", "kept while the pane is drawn in every frame");
    se.shown(&ctx, 11);
    assert_eq!(se.list_query, "heat", "kept when drawn twice in a frame");
    se.shown(&ctx, 15);
    assert!(se.list_query.is_empty(), "emptied after frames without the pane");
    assert!(ctx.data_mut(|d| d.get_temp::<NameDraft>(draft)).is_none(), "a name not taken over is dropped with it");
}

#[test]
fn a_name_another_symbol_has_is_told() {
    let prj = usage_project();
    let mut u = prj.symbols[1].clone();
    assert!(!name_taken(&prj, &u), "its own name");
    u.name = " Used one ".into();
    assert!(name_taken(&prj, &u));
}

#[test]
fn a_name_is_unique_in_its_library_only() {
    let prj = usage_project();
    let mut u = prj.symbols[1].clone();
    u.name = "Used one".into();
    assert!(name_taken(&prj, &u));
    u.library = "Other".into();
    assert!(!name_taken(&prj, &u), "another library may have the name");
}

#[test]
fn what_stays_drawn_with_the_built_in_symbol_is_told() {
    let mut done = openecraft_core::ops::CopiedForAll { key: "user:heater".into(), drawn: 2, ..Default::default() };
    assert_eq!(left_message(&done), None);
    done.locked = 1;
    done.held = 3;
    let told = left_message(&done).unwrap();
    assert!(told.contains(&tr_fmt!("{} on released pages were left as they are", 1)), "{told}");
    assert!(told.contains(&tr_fmt!("{} on pages locked by other users were left as they are", 3)), "{told}");
}
