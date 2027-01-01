use super::*;
use serde_json::json;

#[test]
fn a_level_is_written_as_its_name_or_its_format() {
    for (by, written) in [
        (LevelKey::Structure, json!({"by": "structure"})),
        (LevelKey::Type, json!({"by": "type"})),
        (LevelKey::PageTree, json!({"by": "page_tree"})),
        (LevelKey::Section, json!({"by": "section"})),
        (LevelKey::PanelLayout, json!({"by": "panel_layout"})),
        (LevelKey::Format("device.location".into()), json!({"by": {"format": "device.location"}})),
    ] {
        let level = ViewLevel { by };
        assert_eq!(serde_json::to_value(&level).unwrap(), written);
        assert_eq!(serde_json::from_value::<ViewLevel>(written).unwrap(), level);
    }
    assert!(serde_json::from_value::<ViewLevel>(json!({"by": "unknown"})).is_err());
}

#[test]
fn forms_without_views_are_written_as_before() {
    let mut forms = Forms::default();
    let written = serde_json::to_value(&forms).unwrap();
    assert!(written.get("view_defs").is_none(), "{written}");
    assert_eq!(serde_json::from_value::<Forms>(written).unwrap(), forms);
    let def: ViewDef = serde_json::from_value(json!({"name": "by_place", "title": "By place", "root": "device", "levels": [{"by": {"format": "device.location"}}]})).unwrap();
    assert_eq!((def.title.as_ref(), &def.root), ("By place", &ReportRoot::Device));
    assert!(serde_json::to_value(&def).unwrap().get("working_section").is_none(), "a view is written as before");
    forms.view_defs.push(ViewDef { name: "part".into(), working_section: true, ..def.clone() });
    forms.view_defs.push(def);
    assert_eq!(serde_json::from_value::<Forms>(serde_json::to_value(&forms).unwrap()).unwrap(), forms);
}

#[test]
fn a_filter_can_be_negated_and_switched_off() {
    let filter = |op, value: &str| RowFilter { column: "Tag".into(), op, value: value.into(), ..Default::default() };
    for op in FilterOp::ALL {
        for cell in ["-K1", "-X1", ""] {
            let plain = filter(op, "-k");
            let negated = RowFilter { negated: true, ..plain.clone() };
            assert_ne!(plain.passes(cell), negated.passes(cell), "{op:?} {cell}");
            assert!(RowFilter { inactive: true, ..plain }.passes(cell) && RowFilter { inactive: true, ..negated }.passes(cell), "{op:?} {cell}");
        }
    }
    let written = serde_json::to_value(filter(FilterOp::StartsWith, "-K")).unwrap();
    assert_eq!(written, json!({"column": "Tag", "op": "StartsWith", "value": "-K"}), "a plain filter is written as before");
    let both = RowFilter { negated: true, inactive: true, ..filter(FilterOp::Equals, "-K1") };
    assert_eq!(serde_json::from_value::<RowFilter>(serde_json::to_value(&both).unwrap()).unwrap(), both);
}
