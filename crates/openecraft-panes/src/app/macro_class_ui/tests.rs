use super::*;
use serde_json::{from_value, json};

/// A socket outlet with a text in two variants, without parameters.
fn plain() -> Macro {
    let clip = |tag: &str| json!({
        "symbols": [{"id": 1, "sym": "inst_socket_outlet", "tag": tag, "pins": ["1"]}],
        "texts": [{"id": 1, "text": "{outlets} outlets", "size": 2.5}]
    });
    from_value(json!({
        "name": "Socket",
        "clip": clip("-X1"),
        "variants": [{"name": "B", "clip": clip("-X1"), "page_description": "{outlets}"}],
        "value_sets": [{"name": "Triple", "values": {"outlets": "3"}}]
    }))
    .unwrap()
}

/// Makes `changes` one after the other with nothing typed.
fn change(m: &mut Macro, changes: Vec<Change>) {
    for c in changes {
        apply(m, &mut Values::new(), &mut String::new(), c).unwrap();
    }
}

fn number(name: &str) -> Parameter {
    Parameter { name: name.into(), kind: ParameterKind::Number, default: Some("1".into()), values: Vec::new() }
}

/// [`plain`] with the parameter `outlets`, a combination of it and a binding that reads it.
fn socket() -> Macro {
    let mut m = plain();
    let binding = Binding { child: "x1".into(), property: "function.function_text".into(), value: "outlets & \" outlets\"".into() };
    change(&mut m, vec![Change::AddParameter, Change::SetParameter(0, number("outlets")), Change::AddRow, Change::SetPart(0, "SO-1".into()), Change::AddBinding, Change::SetBinding(0, binding)]);
    m
}

#[test]
fn every_kind_of_parameter_has_a_title() {
    for kind in [ParameterKind::Bool, ParameterKind::Number, ParameterKind::Text, ParameterKind::Part, ParameterKind::Macro] {
        assert!(KINDS.iter().any(|(k, title)| *k == kind && !title.is_empty()), "{kind:?}");
    }
}

#[test]
fn a_renamed_parameter_takes_what_reads_it_along() {
    let mut m = socket();
    assert_eq!(m.problems(&Project::default()), [""; 0]);
    m.components = from_value(json!([{"key": "a", "macro": "{outlets}", "count": "outlets", "values": {"outlets": "outlets + 1"}}])).unwrap();
    let mut values = Values::from([("outlets".to_string(), "2".to_string())]);
    apply(&mut m, &mut values, &mut String::new(), Change::SetParameter(0, number("ways"))).unwrap();
    let c = &m.components[0];
    assert_eq!((c.macro_name.as_str(), c.count.as_str(), c.values["outlets"].as_str()), ("{ways}", "ways", "ways + 1"), "the name of a value is the child's own");
    assert_eq!(values, Values::from([("ways".to_string(), "2".to_string())]));
    assert_eq!(m.combinations[0].values, Values::from([("variant".to_string(), "A".to_string()), ("ways".to_string(), "1".to_string())]));
    assert_eq!((m.value_sets[0].values["ways"].as_str(), m.bindings[0].value.as_str()), ("3", "ways & \" outlets\""));
    assert_eq!((m.clip.texts[0].text.as_str(), m.variants[0].clip.texts[0].text.as_str(), m.variants[0].page_description.as_str()), ("{ways} outlets", "{ways} outlets", "{ways}"));
    assert_eq!(m.problems(&Project::default()), [""; 0]);
    // A name that cannot be read, or that there is already, changes nothing.
    let before = m.clone();
    for name in ["two words", "part", "if", "variant", ""] {
        apply(&mut m, &mut values, &mut String::new(), Change::SetParameter(0, number(name))).unwrap_err();
    }
    assert_eq!(m, before);
}

#[test]
fn blanks_of_the_fields_replace_no_value_and_make_none() {
    let mut m = plain();
    let blank = || Values::from([("parameter1".to_string(), String::new())]);
    let (mut values, mut variant) = (blank(), "B".to_string());
    values.insert("outlets".into(), "2".into());
    apply(&mut m, &mut values, &mut variant, Change::AddParameter).unwrap();
    m.value_sets[0].values.extend(blank());
    let text = |name: &str, default: Option<&str>| Parameter { name: name.into(), kind: ParameterKind::Text, default: default.map(String::from), values: Vec::new() };
    apply(&mut m, &mut values, &mut variant, Change::SetParameter(0, text("outlets", Some("1")))).unwrap();
    assert_eq!((m.value_sets[0].values.clone(), values.clone()), (Values::from([("outlets".to_string(), "3".to_string())]), Values::from([("outlets".to_string(), "2".to_string())])));
    // A new combination has the variant chosen, the default for a blank and nothing for a blank without one.
    values.insert("outlets".into(), String::new());
    apply(&mut m, &mut values, &mut variant, Change::AddRow).unwrap();
    assert_eq!(m.combinations[0].values, Values::from([("outlets".to_string(), "1".to_string()), ("variant".to_string(), "B".to_string())]));
    change(&mut m, vec![Change::SetParameter(0, text("outlets", None))]);
    apply(&mut m, &mut values, &mut variant, Change::AddRow).unwrap();
    assert_eq!(m.combinations[1].values, Values::from([("variant".to_string(), "B".to_string())]));
}

#[test]
fn a_removed_parameter_leaves_the_combinations_and_what_reads_it_is_listed() {
    let mut m = socket();
    change(&mut m, vec![Change::RemoveParameter(0)]);
    assert_eq!(m.combinations[0].values, Values::from([("variant".to_string(), "A".to_string())]));
    // The texts still ask for it as a placeholder.
    assert_eq!(m.value_sets[0].values["outlets"], "3");
    let problems = m.problems(&Project::default());
    assert!(problems.len() == 1 && problems[0].contains("outlets"), "{problems:?}");
    change(&mut m, vec![Change::RemoveBinding(0)]);
    assert_eq!(m.problems(&Project::default()), [""; 0]);
}

#[test]
fn a_text_gets_a_key_when_a_binding_writes_it() {
    let mut m = socket();
    let text = Child { kind: ChildKind::Text, item: 1 };
    change(&mut m, vec![Change::AddBinding, Change::BindItem(1, "B".into(), text)]);
    assert_eq!((m.bindings[1].child.as_str(), m.bindings[1].property.as_str(), m.variants[0].children["text1"]), ("text1", "text", text));
    assert!(!m.children.contains_key("text1"));
    change(&mut m, vec![Change::AddBinding, Change::BindItem(2, "A".into(), text)]);
    assert_eq!((m.bindings[2].child.as_str(), m.children["text2"]), ("text2", text));
}

#[test]
fn a_combination_shown_gives_the_values_and_the_variant() {
    let mut m = socket();
    change(&mut m, vec![Change::AddRow, Change::SetValue(1, "variant".into(), Some("B".into())), Change::SetValue(1, "outlets".into(), Some("3".into()))]);
    let (mut values, mut variant) = (Values::from([("ROOM".to_string(), "Kitchen".to_string())]), String::new());
    let before = m.clone();
    apply(&mut m, &mut values, &mut variant, Change::ShowRow(1)).unwrap();
    assert_eq!((values.clone(), variant.as_str(), &m), (Values::from([("ROOM".to_string(), "Kitchen".to_string()), ("outlets".to_string(), "3".to_string())]), "B", &before));
    let (prj, mut checked) = (Project::default(), Checked::default());
    checked.update(&prj, 1, &m, &variant, &values);
    let placed = checked.placed.as_ref().unwrap().as_ref().unwrap();
    assert_eq!((placed.variant.as_str(), placed.clip.symbols[0].sym.as_str()), ("B", "inst_socket_outlet?outlets=3"));
    // A free value is left out, and other values are refused with a reason.
    change(&mut m, vec![Change::SetValue(1, "outlets".into(), None)]);
    assert!(!m.combinations[1].values.contains_key("outlets"));
    values.insert("outlets".into(), "x".into());
    checked.update(&prj, 1, &m, &variant, &values);
    assert!(checked.placed.as_ref().unwrap().is_err());
}

#[test]
fn a_new_name_of_a_parameter_reaches_the_further_representation_types() {
    let mut m = socket();
    m.representations = from_value(json!([
        {"kind": "single_line", "clip": {"texts": [{"id": 1, "text": "{outlets} outlets", "size": 2.5}]}},
        {"kind": "preplanning", "planned": [{"tag": "-X{outlets}"}]}
    ]))
    .unwrap();
    change(&mut m, vec![Change::SetParameter(0, number("ways"))]);
    assert_eq!((m.representations[0].clip.texts[0].text.as_str(), m.representations[1].planned[0].tag.as_str()), ("{ways} outlets", "-X{ways}"));
}

#[test]
fn drawing_the_lists_changes_nothing_and_keeps_a_value_of_a_parameter_that_is_gone() {
    let ctx = egui::Context::default();
    let mut gone = socket();
    gone.combinations[0].values.insert("gone".into(), "1".into());
    for m in [plain(), socket(), gone] {
        let problems = m.problems(&Project::default());
        for _ in 0..3 {
            let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, vec2(1200.0, 900.0))), ..Default::default() };
            let mut changes = Vec::new();
            ctx.run_ui(input, |ui| changes = class_cards(ui, &Project::default(), &m, &problems)).drop_without_applying_deltas();
            assert_eq!(changes, []);
        }
    }
}

/// Draws the lists of `m` and makes their changes: the names of the parameters, the parts of the combinations and the
/// expressions of the bindings after it.
fn draw(m: &mut Macro, values: &mut Values, ui: &mut egui::Ui) -> [Vec<String>; 3] {
    for c in class_cards(ui, &Project::default(), m, &[]) {
        apply(m, values, &mut String::new(), c).unwrap();
    }
    [m.parameters.iter().map(|p| p.name.clone()).collect(), m.combinations.iter().map(|c| c.part.clone()).collect(), m.bindings.iter().map(|b| b.value.clone()).collect()]
}

/// [`socket`] with two parameters, combinations and bindings.
fn two_of_each() -> Macro {
    let mut m = socket();
    let binding = Binding { child: String::new(), property: VARIANT.into(), value: "\"B\"".into() };
    change(&mut m, vec![Change::AddParameter, Change::AddRow, Change::SetPart(1, "SO-2".into()), Change::SetValue(1, "outlets".into(), Some("3".into())), Change::AddBinding, Change::SetBinding(1, binding)]);
    m
}

#[test]
fn the_menu_of_a_row_acts_on_that_parameter_combination_or_binding() {
    use crate::test_steps::{choose, row_menu};
    let (ctx, mut m, mut values) = (egui::Context::default(), two_of_each(), Values::new());
    let first = "outlets & \" outlets\"";
    let mut pane = |ui: &mut egui::Ui| (draw(&mut m, &mut values, ui), values.get("outlets").cloned());
    let left = |parameters: &[&str], parts: &[&str], bindings: &[&str]| [parameters, parts, bindings].map(|list| list.iter().map(|s| s.to_string()).collect::<Vec<_>>());
    let (show, remove) = (tr("Show the macro with these values"), tr("Remove"));
    assert_eq!(row_menu(&ctx, "SO-2", 0, &mut pane), [show, remove]);
    let shown = choose(&ctx, show, &mut pane).pop().unwrap();
    assert_eq!(shown, (left(&["outlets", "parameter1"], &["SO-1", "SO-2"], &[first, "\"B\""]), Some("3".to_string())));
    assert_eq!(row_menu(&ctx, "SO-1", 0, &mut pane), [show, remove]);
    assert_eq!(choose(&ctx, remove, &mut pane).pop().unwrap().0, left(&["outlets", "parameter1"], &["SO-2"], &[first, "\"B\""]));
    assert_eq!(row_menu(&ctx, first, 0, &mut pane), [remove]);
    assert_eq!(choose(&ctx, remove, &mut pane).pop().unwrap().0, left(&["outlets", "parameter1"], &["SO-2"], &["\"B\""]));
    // The first text of this name is the field of the parameter, the next one the column of the combinations.
    assert_eq!(row_menu(&ctx, "parameter1", 0, &mut pane), [tr("Delete parameter")]);
    assert_eq!(choose(&ctx, tr("Delete parameter"), &mut pane).pop().unwrap().0, left(&["outlets"], &["SO-2"], &["\"B\""]));
}

#[test]
fn the_menu_of_a_parameter_closes_when_another_macro_is_shown() {
    use crate::test_steps::{row_menu, shown_now};
    let (ctx, mut m, mut values) = (egui::Context::default(), two_of_each(), Values::new());
    let delete = tr("Delete parameter");
    assert_eq!(row_menu(&ctx, "outlets", 0, &mut |ui: &mut egui::Ui| draw(&mut m, &mut values, ui)), [delete]);
    assert!(shown_now(&ctx, &mut |ui: &mut egui::Ui| draw(&mut m, &mut values, ui)).iter().any(|t| t == delete), "it stays open");
    m.name = "Socket 2".into();
    assert!(!shown_now(&ctx, &mut |ui: &mut egui::Ui| draw(&mut m, &mut values, ui)).iter().any(|t| t == delete));
}
