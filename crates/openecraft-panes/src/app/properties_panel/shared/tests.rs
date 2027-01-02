use super::super::super::testkit::{click, click_icon, frame, frame_of, PropertiesKit};
use super::*;
use egui::{Event, Key, Modifiers};
use openecraft_core::properties::{stored, ObjectClass};

const PLACE: &str = "user.place";

/// A page with two contactors, a contact of the first and a terminal; the device property "Place" and the function
/// property "Bay", both without a value.
fn project() -> Project {
    let mut prj = Project::default();
    let symbol = |id: u64, sym: &str, tag: &str| SymbolInst { id, sym: sym.into(), tag: tag.into(), pos: openecraft_core::geom::p(id as f32 * 4.0, 60.0), ..Default::default() };
    prj.pages[0].symbols = vec![symbol(11, "coil", "-K1"), symbol(12, "coil", "-K2"), symbol(13, "no", "-K1"), symbol(14, "term", "-X1")];
    for (key, name, class) in [(PLACE, "Place", ObjectClass::Device), ("user.bay", "Bay", ObjectClass::Function)] {
        let def = PropDef { key: key.into(), name: name.into(), class, group: Group::General, ..Default::default() };
        properties::define(&mut prj, def).unwrap();
    }
    prj
}

fn kit(selection: &[u64]) -> PropertiesKit {
    let mut kit = PropertiesKit::new(project(), 0);
    kit.editor.selection = selection.iter().copied().collect();
    kit
}

fn pane(kit: &mut PropertiesKit, ui: &mut egui::Ui) -> PropertiesOut {
    let idx = kit.session.index.clone();
    properties_pane(kit.state(), &idx, ui)
}

/// Draws the pane until the rows of the cards are those of the project as it is.
fn settle(ctx: &egui::Context, kit: &mut PropertiesKit) -> Vec<(String, egui::Rect)> {
    for _ in 0..2000 {
        let (_, texts) = frame(ctx, Vec::new(), &mut |ui| pane(kit, ui));
        let generation = kit.session.prj.generation();
        let shared = &kit.grids.shared;
        let waits = |g: &SharedGrid| g.job.is_some() || g.rows.as_ref().is_some_and(|(of, _)| of.1 != generation);
        if !waits(&shared.devices) && !waits(&shared.functions) {
            return texts;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    panic!("the rows do not come");
}

/// The row of the device property `PLACE`, and what stands in its field.
fn place(kit: &PropertiesKit) -> &Row {
    kit.grids.shared.devices.rows.as_ref().expect("rows").1.iter().find(|r| r.key == PLACE).expect("Place")
}

fn stored_place(kit: &PropertiesKit, tag: &str) -> String {
    stored(&kit.session.prj, &Object::Device(tag.into()), PLACE).unwrap_or_default().into_owned()
}

/// Clicks into the field below the name "Place" and types `text`.
fn type_place(ctx: &egui::Context, kit: &mut PropertiesKit, text: &str) {
    kit.grids.shared.devices.filter = "place".into();
    let texts = settle(ctx, kit);
    let name = texts.iter().find(|(t, _)| t == "Place").unwrap_or_else(|| panic!("no Place among {texts:?}")).1;
    let pos = name.left_bottom() + egui::vec2(20.0, 14.0);
    let button = |pressed| Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Modifiers::NONE };
    for events in [vec![Event::PointerMoved(pos)], vec![button(true)], vec![button(false)], vec![Event::Text(text.into())]] {
        frame(ctx, events, &mut |ui| pane(kit, ui));
    }
    assert_eq!(kit.grids.shared.typed.as_ref().map(|t| t.text.as_str()), Some(text), "the field has the keyboard");
}

fn press(ctx: &egui::Context, kit: &mut PropertiesKit, key: Key) -> PropertiesOut {
    let event = |pressed| Event::Key { key, physical_key: None, pressed, repeat: false, modifiers: Modifiers::NONE };
    let out = frame(ctx, vec![event(true)], &mut |ui| pane(kit, ui)).0;
    frame(ctx, vec![event(false)], &mut |ui| pane(kit, ui));
    out
}

#[test]
fn one_entry_is_written_to_every_device_in_one_undo_step() {
    let mut kit = kit(&[11, 12, 13]);
    let ctx = egui::Context::default();
    let (rev, before) = (kit.session.history.rev, Project::clone(&kit.session.prj));
    // The card of the functions stands in sight below a short one.
    kit.grids.shared.devices.filter = "place".into();
    let texts = settle(&ctx, &mut kit);
    for title in ["Properties of 2 devices", "Properties of 3 functions"] {
        assert!(texts.iter().any(|(t, _)| t == title), "{title} is not among {texts:?}");
    }
    assert_eq!((kit.session.history.rev, kit.session.has_open_ops()), (rev, false), "drawing writes nothing");
    type_place(&ctx, &mut kit, "Hall");
    assert_eq!(stored_place(&kit, "-K1"), "", "nothing before the field is left");
    let out = press(&ctx, &mut kit, Key::Enter);
    assert!(out.messages.is_empty(), "{:?}", out.messages);
    assert_eq!([stored_place(&kit, "-K1"), stored_place(&kit, "-K2")], ["Hall", "Hall"]);
    assert_eq!(kit.session.history.rev, rev + 1);
    kit.session.undo();
    assert_eq!(*kit.session.prj, before);
}

#[test]
fn values_that_differ_are_marked_and_go_only_by_the_button() {
    let mut prj = project();
    properties::set(&mut prj, &Object::Device("-K1".into()), PLACE, "Hall").unwrap();
    let mut kit = PropertiesKit::new(prj, 0);
    kit.editor.selection = [11, 12].into();
    kit.grids.shared.devices.filter = "place".into();
    kit.grids.shared.functions.filter = "bay".into();
    let ctx = egui::Context::default();
    let texts = settle(&ctx, &mut kit);
    assert!(texts.iter().any(|(t, _)| t == "(several)"), "{texts:?}");
    assert_eq!((place(&kit).own.as_deref(), place(&kit).any), (None, true));
    // A character typed and deleted again says nothing about the values.
    type_place(&ctx, &mut kit, "x");
    press(&ctx, &mut kit, Key::Backspace);
    press(&ctx, &mut kit, Key::Enter);
    assert_eq!([stored_place(&kit, "-K1"), stored_place(&kit, "-K2")], ["Hall", ""]);
    settle(&ctx, &mut kit);
    click_icon(&ctx, "Remove the value", &mut |ui| pane(&mut kit, ui));
    assert_eq!(stored_place(&kit, "-K1"), "");
    settle(&ctx, &mut kit);
    assert_eq!((place(&kit).own.as_deref(), place(&kit).any), (Some(""), false));
}

#[test]
fn a_text_half_typed_goes_to_the_symbols_it_was_typed_for() {
    let mut kit = kit(&[11, 12]);
    let ctx = egui::Context::default();
    type_place(&ctx, &mut kit, "Hall");
    // Something else is selected while the field is open.
    kit.editor.selection = [12, 14].into();
    frame(&ctx, Vec::new(), &mut |ui| pane(&mut kit, ui));
    assert_eq!(["-K1", "-K2", "-X1"].map(|t| stored_place(&kit, t)), ["Hall", "Hall", ""]);
    assert!(kit.grids.shared.typed.is_none());
}

#[test]
fn a_text_half_typed_is_dropped_by_esc_and_in_another_project() {
    let mut kit = kit(&[11, 12]);
    let ctx = egui::Context::default();
    let rev = kit.session.history.rev;
    type_place(&ctx, &mut kit, "Hall");
    press(&ctx, &mut kit, Key::Escape);
    assert!(kit.grids.shared.typed.is_none());
    type_place(&ctx, &mut kit, "Hall");
    let idx = kit.session.index.clone();
    frame(&ctx, Vec::new(), &mut |ui| properties_pane(PropertiesState { project: 7, ..kit.state() }, &idx, ui));
    assert!(kit.grids.shared.typed.is_none());
    assert_eq!((stored_place(&kit, "-K1"), kit.session.history.rev), (String::new(), rev));
}

#[test]
fn a_refused_value_changes_none_of_the_objects() {
    let mut kit = kit(&[11, 12]);
    let (before, rev) = (Project::clone(&kit.session.prj), kit.session.history.rev);
    let objects = [Object::Device("-K1".into()), Object::Device("-K9".into())];
    let edits = Edits { steps: vec![step(&objects, PLACE.into(), "Hall".into())], ..Default::default() };
    let done = steps::apply(&mut kit.session, &kit.plugins, &kit.parts_db, edits);
    assert_eq!(done.errors.len(), 1);
    assert_eq!((&*kit.session.prj, kit.session.history.rev), (&before, rev));
}

#[test]
fn a_project_only_to_view_or_a_released_page_takes_no_entry() {
    let mut kit = kit(&[11, 12]);
    let own = kit.session.prj.pages[0].symbols.clone();
    let symbols: Vec<&SymbolInst> = own.iter().take(2).collect();
    assert_eq!(kit.state().shared_held(0, &symbols, Of::Devices), None);
    let viewed = PropertiesState { view_only: true, ..kit.state() };
    assert_eq!(viewed.shared_held(0, &symbols, Of::Functions).as_deref(), Some("Read only"));
    let mut prj = project();
    prj.pages[0].locked = true;
    let mut released = PropertiesKit::new(prj, 0);
    assert_eq!(released.state().shared_held(0, &symbols, Of::Devices).as_deref(), Some("Released page – read only"));
    // What was typed before the project became read only is not written, and the user is told.
    let ctx = egui::Context::default();
    type_place(&ctx, &mut kit, "Hall");
    let idx = kit.session.index.clone();
    kit.editor.selection.clear();
    let (out, _) = frame(&ctx, Vec::new(), &mut |ui| properties_pane(PropertiesState { view_only: true, ..kit.state() }, &idx, ui));
    assert_eq!(out.messages.len(), 1);
    assert_eq!(stored_place(&kit, "-K1"), "");
}

#[test]
fn a_narrow_pane_cuts_no_text_off() {
    let mut kit = kit(&[11, 12]);
    let ctx = egui::Context::default();
    settle(&ctx, &mut kit);
    let width = 220.0;
    let mut narrow = |ui: &mut egui::Ui| {
        ui.set_max_width(width);
        pane(&mut kit, ui);
        ui.min_rect()
    };
    // High enough for every property: one more of them does not push the last one off the screen.
    let screen = egui::vec2(900.0, 5000.0);
    frame_of(&ctx, screen, Vec::new(), &mut narrow);
    let (drawn, texts) = frame_of(&ctx, screen, Vec::new(), &mut narrow);
    assert!(texts.iter().any(|(t, _)| t == "Place"), "{texts:?}");
    let top = texts.iter().find(|(t, _)| t == "Properties of 2 devices").expect("the card of the devices").1.top();
    for (text, rect) in texts.iter().filter(|(_, rect)| rect.top() >= top) {
        assert!(rect.right() <= drawn.left() + width + 1.0, "{text} ends at {} of {width}", rect.right());
    }
}

/// A property editor gives its value to all objects of the card, in one undo step (F11.2).
#[test]
fn a_value_offered_by_an_editor_goes_to_every_device() {
    const SITE: &str = "device.mounting_site";
    let mut prj = project();
    properties::set(&mut prj, &Object::Device("-X1".into()), SITE, "Hall 7").unwrap();
    let mut kit = PropertiesKit::new(prj, 0);
    kit.editor.selection = [11, 12].into();
    kit.grids.shared.devices.filter = SITE.into();
    kit.grids.shared.functions.filter = "bay".into();
    let ctx = egui::Context::default();
    settle(&ctx, &mut kit);
    let rev = kit.session.history.rev;
    click_icon(&ctx, "Mounting sites the project uses", &mut |ui| pane(&mut kit, ui));
    let offered = (0..2000).any(|_| {
        std::thread::sleep(std::time::Duration::from_millis(5));
        settle(&ctx, &mut kit).iter().any(|(t, _)| t == "Hall 7")
    });
    assert!(offered, "the editor does not answer");
    click(&ctx, "Hall 7", Modifiers::NONE, &mut |ui| pane(&mut kit, ui));
    let sites = ["-K1", "-K2"].map(|t| stored(&kit.session.prj, &Object::Device(t.into()), SITE).unwrap_or_default().into_owned());
    assert_eq!((sites, kit.session.history.rev), (["Hall 7".to_string(), "Hall 7".to_string()], rev + 1));
}
