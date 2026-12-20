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
    assert_eq!(count(&all), symbols::library().len());
}

#[test]
fn the_index_finds_every_built_in_symbol_as_the_library_does() {
    for d in symbols::library() {
        assert!(builtin_def(d.key).is_some_and(|f| std::ptr::eq(f, symbols::builtin(d.key).unwrap())), "{}", d.key);
    }
    assert!(builtin_def("no such symbol").is_none());
}
