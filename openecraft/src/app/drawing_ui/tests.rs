use super::*;
use serde_json::json;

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
