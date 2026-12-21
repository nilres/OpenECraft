use super::*;

fn map(pairs: &[(&str, &str)]) -> Values {
    pairs.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect()
}

#[test]
fn page_flags_are_fields_and_write_the_same_bytes() {
    let text = map(&[("page.cable_per_connection", "true"), ("page.checked_by", "A"), ("page.explicit_wire_junctions", "false"), ("page.use_drawn_wire_targets", "true"), ("zz", "1")]);
    let json = serde_json::to_string(&text).unwrap();
    let v: PageValues = serde_json::from_str(&json).unwrap();
    assert!(v.cable_per_connection() && v.use_drawn_wire_targets() && !v.explicit_wire_junctions());
    assert_eq!(v.get("page.explicit_wire_junctions").map(String::as_str), Some("false"));
    assert_eq!(v.get("page.use_drawn_wire_targets").map(String::as_str), Some("true"));
    assert_eq!(v.len(), 5);
    assert_eq!(serde_json::to_string(&v).unwrap(), json);
    assert_eq!(v.to_map(), text);
}

#[test]
fn page_flags_follow_insert_and_remove() {
    let mut v = PageValues::default();
    v.insert("page.explicit_wire_junctions".into(), "true".into());
    assert!(v.explicit_wire_junctions() && v.rest().is_empty());
    v.insert("page.explicit_wire_junctions".into(), "false".into());
    assert!(!v.explicit_wire_junctions());
    assert_eq!(v.rest().get("page.explicit_wire_junctions").map(String::as_str), Some("false"));
    v.insert("page.explicit_wire_junctions".into(), "true".into());
    assert_eq!(v.remove("page.explicit_wire_junctions").as_deref(), Some("true"));
    assert!(v.is_empty());
}

#[test]
fn symbol_model_keys_are_fields_and_write_the_same_bytes() {
    let text = map(&[
        ("function.cable", "-W1"),
        ("function.connection_scope", "page"),
        ("function.note", "x"),
        ("function.plc_address[10]", "I0.10"),
        ("function.plc_address[2]", "I0.2"),
        ("function.plc_address[02]", "odd"),
        ("function.plc_comment[1]", "c"),
        ("function.plc_data_type[3]", ""),
        ("function.plc_other[1]", "o"),
        ("function.plc_symbol[1025]", "high"),
        ("function.unused_pins", ""),
        ("function.zz", "z"),
    ]);
    let json = serde_json::to_string(&text).unwrap();
    let v: SymbolValues = serde_json::from_str(&json).unwrap();
    assert_eq!(v.cable(), "-W1");
    assert_eq!(v.connection_scope(), "page");
    assert!(v.unused_pins().is_empty());
    assert_eq!(v.plc_value(PlcField::Address, 10).map(String::as_str), Some("I0.10"));
    assert_eq!(v.plc.len(), 3);
    assert_eq!(v.rest().len(), 7);
    assert_eq!(v.get("function.unused_pins").map(String::as_str), Some(""));
    assert_eq!(v.get("function.plc_address[02]").map(String::as_str), Some("odd"));
    assert_eq!(serde_json::to_string(&v).unwrap(), json);
    assert_eq!(v.to_map(), text);
    assert_eq!(v.len(), text.len());
}

#[test]
fn symbol_fields_follow_insert_and_remove() {
    let mut v = SymbolValues::default();
    v.insert("function.cable".into(), "-W1".into());
    v.insert("function.plc_symbol[4]".into(), "Start".into());
    assert_eq!((v.cable(), v.plc_value(PlcField::Symbol, 4).map(String::as_str)), ("-W1", Some("Start")));
    v.get_mut("function.cable").unwrap().push('0');
    assert_eq!(v.cable(), "-W10");
    v.insert("function.cable".into(), String::new());
    assert!(v.cable().is_empty() && v.contains_key("function.cable"));
    assert_eq!(v.remove("function.plc_symbol[4]").as_deref(), Some("Start"));
    v.remove("function.cable");
    assert!(v.is_empty());
    assert_eq!(PlcField::of_key("function.plc_data_type[1024]"), Some((PlcField::DataType, 1024)));
    assert_eq!(PlcField::of_key("function.plc_address[0]"), None);
}

#[test]
fn a_project_with_model_keys_saves_the_same_bytes() {
    use crate::model::{Page, PageKind, Project, SymbolInst};
    let mut prj = Project::default();
    let mut pg = Page::new(5, "1", "", PageKind::Schematic);
    pg.values = map(&[("page.cable_per_connection", "true"), ("page.explicit_wire_junctions", "false"), ("page.zz", "kept")]).into();
    let values = map(&[("function.cable", "-W1"), ("function.plc_address[10]", "I1.2"), ("function.plc_address[2]", "I0.1"), ("function.plc_b", "kept"), ("function.unused_pins", "13 14")]);
    pg.symbols.push(SymbolInst { id: 6, values: values.clone().into(), ..Default::default() });
    prj.pages.push(pg);
    // Opened once, so the counter of the ids is the one a file holds.
    let json = Project::from_json(&prj.to_json()).unwrap().to_json();
    // Written as the map was: every key in the order of the map.
    let at: Vec<usize> = values.iter().map(|(k, v)| json.find(&format!("\"{k}\": \"{v}\"")).expect("written")).collect();
    assert!(at.windows(2).all(|w| w[0] < w[1]), "{json}");
    let back = Project::from_json(&json).unwrap();
    assert_eq!(back.to_json(), json);
    let pg = back.pages.iter().find(|p| p.id == 5).expect("the page");
    let s = &pg.symbols[0];
    assert!(pg.values.cable_per_connection() && !pg.values.explicit_wire_junctions());
    assert_eq!(s.values.cable(), "-W1");
    assert_eq!((s.values.unused_pins(), s.values.plc_value(PlcField::Address, 10).map(String::as_str)), ("13 14", Some("I1.2")));
}
