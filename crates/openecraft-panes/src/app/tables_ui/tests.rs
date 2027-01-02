use super::*;
use super::super::testkit::{click, click_icon, frame, PropertiesKit};
use openecraft_api::{Info, Origin, Plugin, PropertyChoice, Registry, Text};
use openecraft_core::model::SymbolInst;
use openecraft_core::properties::{DataType, Object, ObjectClass};

#[test]
fn a_column_that_can_be_edited_is_as_wide_as_its_field_not_as_its_heading() {
    let mut session = Session::new(openecraft_core::sample::demo_project(), None);
    let plugins = Plugins::new(Vec::<String>::new());
    let mut st = TablesUi::default();
    let ctx = egui::Context::default();
    let mut texts: Vec<(String, egui::Pos2)> = Vec::new();
    for _ in 0..3 {
        let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(4000.0, 900.0))), ..Default::default() };
        let out = ctx.run_ui(input, |ui| _ = tables_pane(&mut session, &plugins, &mut st, &[], ui));
        texts = out.shapes.iter().filter_map(|s| if let egui::Shape::Text(t) = &s.shape { Some((t.galley.text().to_string(), t.pos)) } else { None }).collect();
        out.drop_without_applying_deltas();
    }
    let columns = st.kind.columns();
    // The headings stand in one line: the last text of each name that has the next heading beside it.
    let at = |c: usize| texts.iter().filter(|(t, _)| t == tr(columns[c].name)).map(|(_, p)| *p).max_by(|a, b| a.y.total_cmp(&b.y));
    let mut seen = 0;
    for c in (1..columns.len() - 1).filter(|&c| columns[c].editable) {
        let (Some(a), Some(b)) = (at(c), at(c + 1)) else { continue };
        if (a.y - b.y).abs() < 2.0 {
            seen += 1;
            assert!(b.x - a.x >= 130.0, "{}: {}", columns[c].name, b.x - a.x);
        }
    }
    assert!(seen > 0, "no column of {:?}", st.kind);
}

/// Offers a description of a device.
struct Describer;

impl Plugin for Describer {
    fn info(&self) -> Info {
        Info { id: "describer".into(), name: Text::Borrowed("Describer"), version: "1".into(), description: Text::Borrowed("") }
    }

    fn register(&self, reg: &mut Registry) -> Result<(), String> {
        reg.property_choices("descriptions", "Pick a description", &["device.description"], |ask| {
            assert_eq!((ask.objects, ask.value), ([Object::Device("-K2".into())].as_slice(), "Old"));
            Ok(vec![PropertyChoice { value: "Main contactor".into(), ..Default::default() }])
        });
        Ok(())
    }
}

/// The table of devices with the row of -K2, whose description is "Old".
fn devices() -> (PropertiesKit, TablesUi) {
    let mut prj = Project::default();
    let symbol = |id: u64, tag: &str| SymbolInst { id, sym: "coil".into(), tag: tag.into(), pos: openecraft_core::geom::p(id as f32 * 4.0, 60.0), ..Default::default() };
    prj.pages[0].symbols = vec![symbol(11, "-K1"), symbol(12, "-K2")];
    properties::set(&mut prj, &Object::Device("-K2".into()), "device.description", "Old").unwrap();
    let mut kit = PropertiesKit::new(prj, 0);
    kit.plugins.add(&Describer, Origin::BuiltIn).unwrap();
    (kit, TablesUi { filter: "-K2".into(), ..Default::default() })
}

fn pane(kit: &mut PropertiesKit, st: &mut TablesUi, ui: &mut egui::Ui) {
    let out = tables_pane(&mut kit.session, &kit.plugins, st, &[], ui);
    assert!(out.notices.is_empty(), "{:?}", out.notices);
}

/// Opens the list at the cell and waits for its value: where that is drawn.
fn opened(ctx: &egui::Context, kit: &mut PropertiesKit, st: &mut TablesUi) -> egui::Pos2 {
    click_icon(ctx, "Pick a description", &mut |ui| pane(kit, st, ui));
    for _ in 0..2000 {
        let (_, texts) = frame(ctx, Vec::new(), &mut |ui| pane(kit, st, ui));
        if let Some((_, at)) = texts.iter().find(|(t, _)| t == "Main contactor") {
            return at.center();
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    panic!("no answer");
}

fn description(kit: &PropertiesKit, tag: &str) -> String {
    kit.session.prj.devices.get(tag).map(|d| d.description.clone()).unwrap_or_default()
}

#[test]
fn a_value_of_a_property_editor_fills_its_cell_as_one_step_like_a_typed_one() {
    let (mut kit, mut st) = devices();
    let ctx = egui::Context::default();
    let rev = kit.session.history.rev;
    opened(&ctx, &mut kit, &mut st);
    // A text half typed in the cell gives way to the value.
    st.buffer.insert(("-K2".into(), 2), "Half".into());
    click(&ctx, "Main contactor", egui::Modifiers::NONE, &mut |ui| pane(&mut kit, &mut st, ui));
    assert_eq!((description(&kit, "-K1").as_str(), description(&kit, "-K2").as_str()), ("", "Main contactor"));
    assert!(st.buffer.is_empty());
    assert_eq!(kit.session.history.rev, rev + 1, "one undo step");
    assert_eq!(kit.session.history.log().entries().last().unwrap().txn.command, "set_table_cell");
    kit.session.undo();
    assert_eq!(description(&kit, "-K2"), "Old");
}

#[test]
fn a_locked_cell_takes_nothing_from_a_list_that_was_open() {
    let (mut kit, mut st) = devices();
    let ctx = egui::Context::default();
    let pos = opened(&ctx, &mut kit, &mut st);
    kit.session.prj.test_edit().pages[0].locked = true;
    let button = |pressed| egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE };
    for events in [vec![egui::Event::PointerMoved(pos)], vec![button(true)], vec![button(false)], Vec::new()] {
        let (_, texts) = frame(&ctx, events, &mut |ui| pane(&mut kit, &mut st, ui));
        assert!(texts.iter().any(|(t, _)| t == "Old"), "the cell is shown");
        assert!(texts.iter().all(|(t, _)| t != "Main contactor"), "the list is closed");
    }
    assert_eq!(description(&kit, "-K2"), "Old");
}

#[test]
fn a_bare_number_of_an_editor_is_in_the_base_unit_whatever_the_column_shows() {
    let mut prj = openecraft_core::sample::demo_project();
    let def = PropDef { key: "user.drive_power".into(), name: "Drive power".into(), class: ObjectClass::Device, ty: DataType::Quantity, unit_group: "power".into(), unit: "kW".into(), ..Default::default() };
    properties::define(&mut prj, def.clone()).unwrap();
    let mut session = Session::new(prj, None);
    let column = TableKind::Devices.columns().len();
    let step = Step::Set("-K1".into(), column, as_typed(&def, "5500"));
    assert_eq!(tables_step(&mut session, TableKind::Devices, &tables::ViewUnits::new(), step, &[]).unwrap().changed, 1);
    assert_eq!(properties::get(&session.prj, &Object::Device("-K1".into()), "user.drive_power"), "5500");
    assert_eq!(as_typed(&def, "5.5 kW"), "5.5 kW");
}
