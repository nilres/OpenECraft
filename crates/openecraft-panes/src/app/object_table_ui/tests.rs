use super::*;
use crate::app::testkit::{click, frame};

/// A session with the functions of `tags` of all pages in the table, page after page.
fn collected(tags: &[&str]) -> (Session, Plugins, ObjectTableUi) {
    let plugins = Plugins::new(Vec::<String>::new());
    let session = Session::new(openecraft_core::sample::demo_project(), None);
    let mut st = ObjectTableUi::default();
    for (i, pg) in session.prj.pages.iter().enumerate() {
        let selection: BTreeSet<u64> = pg.symbols.iter().filter(|s| tags.contains(&s.tag.as_str())).map(|s| s.id).collect();
        st.add_selection(&session.prj, i, &selection);
    }
    (session, plugins, st)
}

#[test]
fn selections_of_several_pages_are_one_table_without_doubles() {
    let (session, _, mut st) = collected(&["-K1", "-Q1"]);
    let devices = st.rows.iter().filter(|r| matches!(r, RowOf::Device(_))).count();
    assert_eq!(devices, 2);
    let pages: BTreeSet<usize> = st.rows.iter().filter_map(|r| if let RowOf::Function(id) = r { session.prj.pages.iter().position(|p| p.symbols.iter().any(|s| s.id == *id)) } else { None }).collect();
    assert!(pages.len() > 1, "{pages:?}");
    let before = st.rows.clone();
    for (i, pg) in session.prj.pages.iter().enumerate() {
        st.add_selection(&session.prj, i, &pg.symbols.iter().filter(|s| s.tag == "-K1").map(|s| s.id).collect());
    }
    assert_eq!(st.rows, before);
    // The cables of selected wires.
    let (page, wire) = session.prj.pages.iter().enumerate().find_map(|(i, p)| Some((i, p.wires.iter().find(|w| !w.cable.is_empty())?))).unwrap();
    st.add_selection(&session.prj, page, &BTreeSet::from([wire.id]));
    assert_eq!(st.rows.last(), Some(&RowOf::Cable(session.prj.cable(&wire.cable).unwrap().id)));
}

#[test]
fn a_column_is_filled_in_one_undo_step_and_only_where_the_property_is() {
    let (mut session, plugins, mut st) = collected(&["-K1", "-Q1"]);
    st.refresh(&session);
    let key = "device.description";
    let c = st.columns.iter().position(|k| k == key).unwrap();
    let (_, objects, _, cells) = st.made.clone().unwrap();
    assert!(cells.iter().any(|r| r[c].is_none()) && cells.iter().any(|r| r[c].is_some()), "functions have no device description");
    let first = objects.iter().zip(&cells).find(|(_, r)| r[c].is_some()).unwrap().0 .1.clone();
    set_cells(&mut session, &plugins, &[first], key, "Spare").unwrap();
    st.refresh(&session);
    let (_, objects, _, cells) = st.made.clone().unwrap();
    let (value, to) = filling(&objects, &cells, c).expect("the other device differs");
    assert_eq!((value.as_str(), to.len()), ("Spare", 1));
    let (before, rev) = (Project::clone(&session.prj), session.history.rev);
    set_cells(&mut session, &plugins, &to, key, &value).unwrap();
    assert_eq!(session.history.rev, rev + 1);
    assert_eq!((session.prj.devices["-K1"].description.as_str(), session.prj.devices["-Q1"].description.as_str()), ("Spare", "Spare"));
    st.refresh(&session);
    let (_, objects, _, cells) = st.made.clone().unwrap();
    assert_eq!(filling(&objects, &cells, c), None, "nothing is left to fill");
    session.undo();
    assert_eq!(Project::clone(&session.prj), before);
}

#[test]
fn drawing_writes_nothing_and_a_renamed_or_deleted_device_is_followed() {
    let (mut session, plugins, mut st) = collected(&["-K1", "-Q1"]);
    let none = BTreeSet::new();
    let ctx = egui::Context::default();
    let (rev, rows) = (session.history.rev, st.rows.len());
    frame(&ctx, Vec::new(), &mut |ui| assert_eq!(object_table_pane(&mut session, &plugins, &mut st, &none, ui), None));
    assert_eq!((session.history.rev, session.has_open_ops()), (rev, false));
    super::super::plugins_ui::run_named(&mut session, &plugins, "rename_device", json!({ "tag": "-K1", "new_tag": "-K77" })).unwrap();
    let (_, texts) = frame(&ctx, Vec::new(), &mut |ui| object_table_pane(&mut session, &plugins, &mut st, &none, ui));
    assert_eq!(st.rows.len(), rows);
    assert!(texts.iter().any(|t| t.0 == tr_fmt!("Device {}", "-K77")));
    super::super::plugins_ui::run_named(&mut session, &plugins, "delete_device", json!({ "tag": "-K77" })).unwrap();
    frame(&ctx, Vec::new(), &mut |ui| object_table_pane(&mut session, &plugins, &mut st, &none, ui));
    assert!(st.rows.len() < rows && st.rows.iter().all(|r| r.object(&session.prj).is_some()));
    click(&ctx, "Empty the table", egui::Modifiers::NONE, &mut |ui| object_table_pane(&mut session, &plugins, &mut st, &none, ui));
    assert!(st.rows.is_empty() && !st.columns.is_empty());
}

#[test]
fn a_part_of_the_tag_is_a_column_that_renames_and_is_filled_in_one_step() {
    let (mut session, plugins, mut st) = collected(&["-K1", "-Q1"]);
    let rows = st.rows.clone();
    st.columns = vec!["tag.letters".into(), "tag.subcounter".into()];
    st.refresh(&session);
    let (_, objects, _, cells) = st.made.clone().unwrap();
    let k1 = objects.iter().position(|o| o.1 == Object::Device("-K1".into())).unwrap();
    assert_eq!(cells[k1].iter().map(|c| c.as_ref().unwrap().value.as_str()).collect::<Vec<_>>(), ["K", ""]);
    let (before, rev) = (Project::clone(&session.prj), session.history.rev);
    set_cells(&mut session, &plugins, &[objects[k1].1.clone()], "tag.subcounter", "7").unwrap();
    st.refresh(&session);
    let (_, objects, _, cells) = st.made.clone().unwrap();
    // The other device and its functions follow with the fill, its functions by the rename alone.
    let (value, to) = filling(&objects, &cells, 1).unwrap();
    set_cells(&mut session, &plugins, &to, "tag.subcounter", &value).unwrap();
    assert_eq!(session.history.rev, rev + 2);
    assert!(["-K1.7", "-Q1.7"].iter().all(|t| session.prj.devices.contains_key(*t)) && !session.prj.devices.contains_key("-Q1"));
    st.refresh(&session);
    assert_eq!(st.rows, rows, "the rows stay");
    session.undo();
    session.undo();
    assert_eq!(Project::clone(&session.prj), before);
}

#[test]
fn a_column_is_named_and_gets_its_title_back() {
    let (mut session, plugins, mut st) = collected(&["-K1"]);
    st.columns = vec!["tag.letters".into()];
    let (ctx, none) = (egui::Context::default(), BTreeSet::new());
    let mut shown = |st: &mut ObjectTableUi| frame(&ctx, Vec::new(), &mut |ui| object_table_pane(&mut session, &plugins, st, &none, ui)).1.into_iter().map(|t| t.0).collect::<Vec<_>>();
    assert!(shown(&mut st).contains(&"Tag: Letters".to_string()));
    st.names.insert("tag.letters".into(), "Kind".into());
    let texts = shown(&mut st);
    assert!(texts.contains(&"Kind".to_string()) && !texts.contains(&"Tag: Letters".to_string()));
    st.naming = Some(("tag.letters".into(), "Code".into()));
    assert!(shown(&mut st).contains(&"Code".to_string()));
}

#[test]
fn the_columns_are_saved_as_a_scheme_and_come_back_in_another_project() {
    let (mut session, plugins, mut st) = collected(&["-K1"]);
    st.columns = vec!["tag.letters".into(), "device.description".into()];
    st.names.insert("tag.letters".into(), "Kind".into());
    st.scheme = "My columns".into();
    scheme_step(&mut session, &plugins, &st, false).unwrap();
    let kept = openecraft_core::interchange::profile(&session.prj, "My columns").unwrap().clone();
    // Another project with the profile.
    let mut other = openecraft_core::sample::demo_project();
    openecraft_core::interchange::put_profile(&mut other, kept).unwrap();
    let mut there = ObjectTableUi::default();
    there.take_scheme(&other, "My columns").unwrap();
    assert_eq!((&there.columns, &there.names), (&st.columns, &st.names));
    scheme_step(&mut session, &plugins, &st, true).unwrap();
    assert!(scheme::object_schemes(&session.prj).is_empty());
    session.undo();
    assert_eq!(scheme::object_schemes(&session.prj).len(), 1);
    // The bar lists it, and drawing writes nothing.
    let (ctx, none, rev) = (egui::Context::default(), BTreeSet::new(), session.history.rev);
    let (_, texts) = frame(&ctx, Vec::new(), &mut |ui| object_table_pane(&mut session, &plugins, &mut st, &none, ui));
    assert!(texts.iter().any(|t| t.0 == "My columns") && session.history.rev == rev);
}

#[test]
fn a_column_is_moved_beside_its_neighbour_and_a_scheme_keeps_the_order() {
    let (mut session, plugins, mut st) = collected(&["-K1"]);
    st.columns = vec!["tag.letters".into(), "tag.counter".into(), "device.description".into()];
    let (ctx, none) = (egui::Context::default(), BTreeSet::new());
    // The buttons beside the heading: fill, left, right, remove.
    let mut press = |st: &mut ObjectTableUi, title: &str, button: f32| {
        let mut show = |events| frame(&ctx, events, &mut |ui| (object_table_pane(&mut session, &plugins, st, &none, ui), ui.spacing().item_spacing.x, ui.spacing().interact_size.y));
        show(Vec::new());
        let ((_, gap, size), texts) = show(Vec::new());
        let at = texts.iter().find(|t| t.0 == title).unwrap().1.right_center() + egui::vec2((button + 1.0) * gap + (button + 0.5) * size, 0.0);
        for pressed in [true, false] {
            show(vec![egui::Event::PointerMoved(at), egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE }]);
        }
        st.columns.clone()
    };
    assert_eq!(press(&mut st, "Tag: Counter", 1.0), ["tag.counter", "tag.letters", "device.description"]);
    assert_eq!(press(&mut st, "Tag: Letters", 2.0), ["tag.counter", "device.description", "tag.letters"]);
    // The first one cannot go further.
    assert_eq!(press(&mut st, "Tag: Counter", 1.0), ["tag.counter", "device.description", "tag.letters"]);
    st.scheme = "Order".into();
    scheme_step(&mut session, &plugins, &st, false).unwrap();
    let mut there = ObjectTableUi::default();
    there.take_scheme(&session.prj, "Order").unwrap();
    assert_eq!(there.columns, st.columns);
}
