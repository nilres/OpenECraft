use super::*;

/// Runs the commands of one frame of the Layers pane on a project with layers B and A.
fn after_frame(rename: Option<(&str, &str)>, remove: Option<&str>, moved: Option<(usize, bool)>) -> Vec<String> {
    let mut prj = openecraft_core::sample::demo_project();
    prj.layers = ["B", "A"].map(Layer::new).to_vec();
    let names: Vec<String> = prj.layers.iter().map(|l| l.name.clone()).collect();
    let mut s = crate::session::Session::new(prj, None);
    let plugins = openecraft_api::Plugins::new(Vec::<String>::new());
    for (name, args) in layer_commands(&names, rename.map(|(a, b)| (a.into(), b.into())), remove.map(Into::into), moved) {
        super::super::plugins_ui::run_named(&mut s, &plugins, name, args).unwrap_or_else(|e| panic!("{name}: {e}"));
    }
    s.prj.layers.iter().map(|l| l.name.clone()).collect()
}

/// #577 review: a click on a row's button also ends the editing of its name, so a rename
/// and a move or a delete come in one frame; the move and the delete took the old name.
#[test]
fn a_rename_and_a_move_or_delete_in_one_frame_both_happen() {
    assert_eq!(after_frame(Some(("A", "Walls")), None, Some((1, true))), ["Walls", "B"]);
    assert_eq!(after_frame(Some(("B", "Walls")), None, Some((1, true))), ["A", "Walls"]);
    assert_eq!(after_frame(Some(("A", "Walls")), Some("A"), None), ["B"]);
    assert_eq!(after_frame(None, None, Some((0, false))), ["A", "B"]);
}

/// #577 review: the cable navigator listed the wires of a designation the cable has twice
/// at both of its cores.
#[test]
fn the_wires_of_a_repeated_core_designation_are_listed_once() {
    let list: Vec<String> = ["BK", "BK", "GY", "BN"].map(String::from).to_vec();
    let used: Vec<(String, usize, u64)> = vec![("BK".to_string(), 0, 7), ("GY".to_string(), 1, 8), ("GY".to_string(), 1, 9)];
    let rows = core_wires(&list, &used);
    assert_eq!(rows.iter().map(Vec::len).collect::<Vec<_>>(), [1, 0, 2, 0]);
    assert_eq!(rows[0][0].2, 7);
}

#[test]
fn a_drawn_item_is_edited_as_a_copy_and_written_back() {
    let mut pg = Page::new(1, "1", "", PageKind::Schematic);
    pg.graphics_mut().shapes_mut().push(Shape { id: 2, width: 0.5, ..Default::default() });
    assert!(edit_drawn(&mut pg, 2, |g| g.shapes(), |g| g.shapes_mut(), |x| x.id, |s| s.width = 1.0));
    assert_eq!(pg.graphics().shapes()[0].width, 1.0, "the changed copy is written back");
    assert!(edit_drawn(&mut pg, 2, |g| g.shapes(), |g| g.shapes_mut(), |x| x.id, |_| ()), "unchanged");
    assert_eq!(pg.graphics().shapes()[0].width, 1.0);
    let mut called = false;
    assert!(!edit_drawn(&mut pg, 3, |g| g.shapes(), |g| g.shapes_mut(), |x| x.id, |_| called = true), "no such shape");
    assert!(!edit_drawn(&mut pg, 2, |g| g.images(), |g| g.images_mut(), |x| x.id, |_| called = true), "not an image");
    assert!(!called, "no panel without the item");
}
