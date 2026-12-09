use super::*;
// uses of the module
use openecraft_core::strips;

#[test]
fn a_number_left_typed_is_handed_over_after_the_selection_changed() {
    // A key being typed for terminal 7 is kept in the slot, as its field keeps it.
    let ctx = egui::Context::default();
    let slot = egui::Id::unique("terminal_number");
    ctx.run_ui(Default::default(), |ui| {
        ui.data_mut(|d| d.insert_temp(slot, (7u64, "3@2".to_string())));
    })
    .drop_without_applying_deltas();
    // The next frame shows terminal 8 (its key 4@2) inside a grid, as the properties do: its field leaves
    // the text of 7 alone, and pending_number hands that text over once.
    let mut shown = None;
    let mut pending = None;
    ctx.run_ui(Default::default(), |ui| {
        egui::CentralPanel::default().show(ui, |ui| {
            egui::Grid::new("sprops").show(ui, |ui| {
                shown = shown.take().or(number_field(ui, slot, 8, "4@2", 50.0));
                // egui may run a frame in two passes: the text is handed over in the first.
                pending = pending.take().or(pending_number(ui, slot, |id| id == 8));
            });
        });
    })
    .drop_without_applying_deltas();
    assert_eq!(shown, None);
    assert_eq!(pending, Some((7, "3@2".to_string())));
    assert!(ctx.data(|d| d.get_temp::<(u64, String)>(slot)).is_none());
}

#[test]
fn a_designation_typed_in_the_strip_window_refits_a_placed_strip() {
    // Terminal 1 drawn on levels 1 and 2 (one block); the lower 1 renamed to 77 makes a
    // block more, and the strip placed whole is as long as its blocks afterwards.
    let mut prj = openecraft_core::sample::demo_project();
    let t = strips::terminals(&prj, "-X1").into_iter().find(|t| t.label == "1").unwrap();
    let mut upper = prj.pages[t.page].symbols[t.sym].clone();
    upper.id = prj.new_id();
    upper.level = Some(2);
    prj.pages[t.page].symbols.push(upper);
    let (ei, item) = prj.layout.find_device("-X1").map(|(e, it)| (e, it.id)).unwrap();
    let before = strips::strip_length(&prj, "-X1");
    prj.layout.enclosures[ei].items.iter_mut().find(|i| i.id == item).unwrap().w = before;
    let id = prj.pages[t.page].symbols[t.sym].id;
    commit_number(&mut prj, id, "77").unwrap();
    let after = strips::strip_length(&prj, "-X1");
    assert!(after > before + 0.01, "{before} -> {after}");
    let w = prj.layout.enclosures[ei].item(item).unwrap().w;
    assert!((w - after).abs() < 0.01, "placed {w}, blocks {after}");
}

#[test]
fn the_values_typed_in_the_macro_list_survive_the_question_about_the_definitions() {
    use openecraft_core::properties::{AcceptProperties, PropDef};
    let ctx = egui::Context::default();
    let mut app = App::new(&eframe::CreationContext::_new_kittest(ctx.clone()));
    let mut prj = openecraft_core::sample::demo_project();
    prj.accept_properties_from_macros = AcceptProperties::Ask;
    app.replace_project(prj, None);
    let mut m = macros::from_page(&app.session.prj.pages[2], "Control");
    m.page_description = "Control {NAME}".into();
    m.properties.push(PropDef { key: "user.colour_code".into(), name: "Colour code".into(), ..Default::default() });
    app.macro_lib.macros.push(m);
    app.eng.macro_values.insert("NAME".into(), "pump".into());
    let rev = app.session.history.rev;
    app.insert_listed_macro(&ctx, 0);
    assert_eq!(app.session.history.rev, rev, "asking changes nothing");
    assert_eq!(app.eng.macro_values.get("NAME").map(String::as_str), Some("pump"));
    let (m, _) = app.eng.accepting.take().expect("the question");
    app.insert_macro_now(&ctx, m, true);
    assert_eq!(app.session.history.rev, rev + 1, "definitions and page are one step");
    assert_eq!(app.session.prj.pages[app.session.page].description, "Control pump");
}
