use super::*;
use openecraft_api::{Info, Origin, Plugin, Plugins, Registry, Text};
use openecraft_core::model::records::{Record, RecordField};

struct Meter;

fn point() -> RecordKind {
    let field = |kind| RecordField { kind, ..Default::default() };
    let fields = [("device", FieldKind::Object), ("label", FieldKind::Text), ("limit", FieldKind::Number), ("on", FieldKind::Flag), ("tags", FieldKind::List)];
    RecordKind { title: "Measuring point".into(), version: 1, fields: fields.map(|(n, k)| (n.to_string(), field(k))).into() }
}

impl Plugin for Meter {
    fn info(&self) -> Info {
        Info { id: "meter".into(), name: Text::Borrowed("Meter"), version: "1".into(), description: Text::Borrowed("") }
    }

    fn register(&self, reg: &mut Registry) -> Result<(), String> {
        reg.record_kind("point", point());
        Ok(())
    }
}

#[test]
fn what_a_cell_shows_reads_back_as_its_value() {
    let prj = openecraft_core::sample::demo_project();
    let (tag, id) = prj.names.iter().map(|(t, id)| (t.to_string(), *id)).next().expect("a device");
    for (kind, text, value) in [
        (FieldKind::Text, "Pump 1", json!("Pump 1")),
        (FieldKind::Number, "4", json!(4)),
        (FieldKind::Number, "2.5", json!(2.5)),
        (FieldKind::List, "a; b", json!(["a", "b"])),
        (FieldKind::Object, tag.as_str(), json!(id)),
    ] {
        assert_eq!(cell_value(&prj, kind, text), Ok(value.clone()));
        assert_eq!(cell_text(&prj, kind, Some(&value)), text);
    }
    assert_eq!(cell_value(&prj, FieldKind::Number, "2,5"), Ok(json!(2.5)), "a decimal comma");
    assert_eq!(cell_value(&prj, FieldKind::Number, " "), Ok(Value::Null), "nothing typed takes the value away");
    assert!(cell_value(&prj, FieldKind::Number, "many").is_err());
    assert!(cell_value(&prj, FieldKind::Object, "-NONE99").is_err());
}

#[test]
fn the_kinds_of_a_missing_plugin_are_shown_and_not_editable() {
    let mut prj = openecraft_core::sample::demo_project();
    prj.record_kinds.insert("gone.thing".into(), RecordKind::default());
    // The project was edited with a newer version of the plugin.
    prj.record_kinds.insert("meter.point".into(), RecordKind { version: 2, title: "Newer".into(), ..point() });
    let mut plugins = Plugins::new([] as [&str; 0]);
    plugins.add(&Meter, Origin::BuiltIn).unwrap();
    let all = kinds(&plugins, &prj);
    assert_eq!(all.iter().map(|(k, (kind, there))| (k.as_str(), title(k, kind), *there)).collect::<Vec<_>>(), [("gone.thing", "gone.thing", false), ("meter.point", "Newer", true)]);
}

/// The table in a window, with the events of one frame.
fn frame(ctx: &egui::Context, cell: &mut Cell, prj: &Project, editable: bool, events: Vec<egui::Event>) -> Option<Result<(&'static str, Value), String>> {
    let mut out = None;
    let input = egui::RawInput { events, screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1000.0, 600.0))), ..Default::default() };
    ctx.run_ui(input, |ui| out = table(ui, cell, prj, "meter.point", &point(), editable)).drop_without_applying_deltas();
    out
}

fn click(ctx: &egui::Context, cell: &mut Cell, prj: &Project, editable: bool, pos: egui::Pos2) -> Option<Result<(&'static str, Value), String>> {
    let button = |pressed| egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
    frame(ctx, cell, prj, editable, vec![egui::Event::PointerMoved(pos)]);
    let down = frame(ctx, cell, prj, editable, vec![button(true)]);
    down.or(frame(ctx, cell, prj, editable, vec![button(false)]))
}

#[test]
fn the_button_makes_a_record_only_where_it_may() {
    let mut prj = openecraft_core::sample::demo_project();
    prj.records.insert(900_001, Record { kind: "meter.point".into(), fields: [("label".to_string(), json!("P1"))].into(), ..Default::default() });
    for editable in [true, false] {
        let (ctx, mut cell) = (egui::Context::default(), None);
        frame(&ctx, &mut cell, &prj, editable, Vec::new());
        let made = click(&ctx, &mut cell, &prj, editable, egui::pos2(20.0, 12.0));
        assert_eq!(made, editable.then(|| Ok(("set_record", json!({ "kind": "meter.point", "fields": {} })))));
    }
}
