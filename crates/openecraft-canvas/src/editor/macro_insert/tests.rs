use super::*;
use openecraft_core::macros::{MacroExt, MacroRepresentation, SINGLE_LINE};
use openecraft_core::model::PageKind;
use openecraft_core::sample::demo_project;
use openecraft_core::geom::p;
use serde_json::{from_value, json};

/// The contactor of the demo project as a macro: variant A, B with a text more, C with two.
fn starter(prj: &Project) -> Macro {
    let coil: BTreeSet<u64> = prj.pages[1].symbols.iter().filter(|s| s.tag == "-K1").map(|s| s.id).collect();
    let mut m = macros::capture(prj, 1, Some(&coil), "Starter").unwrap();
    for (name, texts) in [("B", 1), ("C", 2)] {
        let mut clip = m.clip.clone();
        for i in 0..texts {
            clip.texts.push(from_value(json!({"id": 900 + i, "pos": {"x": 10, "y": 10 + i}, "text": name, "size": 2.5})).unwrap());
        }
        m.set_variant(name, String::new(), clip, String::new());
    }
    m
}

fn shown(ed: &Editor) -> &str {
    ed.insert_macro.as_ref().unwrap().variant().unwrap()
}

#[test]
fn a_macro_stays_on_the_cursor_and_every_placement_is_a_box_with_its_own_tags() {
    let mut prj = demo_project();
    let (boxes, m) = (prj.pages[1].macro_boxes.len(), starter(&prj));
    let mut ed = Editor::default();
    ed.start_macro(&prj, 1, m, "", BTreeMap::new(), Default::default()).unwrap();
    for i in 0..3 {
        ed.place_insert(&mut prj, 1, p(100.0 + 40.0 * i as f32, 100.0));
        assert_eq!(ed.tool, Tool::Insert);
        assert!(ed.insert.is_some() && ed.selection.is_empty(), "the keys do not change the one placed");
    }
    let placed = &prj.pages[1].macro_boxes[boxes..];
    assert_eq!(placed.len(), 3);
    let tag = |i: usize| prj.pages[1].symbols.iter().find(|s| placed[i].items.contains(&s.id)).unwrap().tag.clone();
    assert_eq!(BTreeSet::from([tag(0), tag(1), tag(2), "-K1".into()]).len(), 4, "new tags each");
    // The end of the tool selects the last one and lets go of the macro.
    let last: BTreeSet<u64> = placed[2].items.iter().copied().collect();
    ed.set_tool(Tool::Select);
    assert!(ed.selection.is_subset(&last) && !ed.selection.is_empty());
    assert!(ed.insert.is_none() && ed.insert_macro.is_none());
}

#[test]
fn a_macro_that_keeps_its_tags_joins_the_device_in_every_variant() {
    let mut prj = demo_project();
    let (boxes, m) = (prj.pages[1].macro_boxes.len(), starter(&prj));
    let tags = prj.all_tags();
    let mut ed = Editor::default();
    ed.start_macro(&prj, 1, m, "", BTreeMap::new(), PasteTags::Keep.into()).unwrap();
    ed.place_insert(&mut prj, 1, p(100.0, 100.0));
    ed.next_variant(&prj, 1);
    assert!(ed.insert_macro.as_ref().unwrap().keeps_tags());
    ed.place_insert(&mut prj, 1, p(150.0, 100.0));
    let placed = &prj.pages[1].macro_boxes[boxes..];
    assert_eq!(placed.len(), 2);
    for b in placed {
        assert_eq!(prj.pages[1].symbols.iter().find(|s| b.items.contains(&s.id)).unwrap().tag, "-K1");
    }
    assert_eq!(prj.all_tags(), tags, "no new device");
}

#[test]
fn the_variant_changes_on_the_cursor_and_is_the_one_placed() {
    let mut prj = demo_project();
    let (boxes, m) = (prj.pages[1].macro_boxes.len(), starter(&prj));
    let texts = m.clip.texts.len();
    let mut ed = Editor::default();
    ed.start_macro(&prj, 1, m, "B", BTreeMap::new(), Default::default()).unwrap();
    assert_eq!(shown(&ed), "B");
    ed.next_variant(&prj, 1);
    assert_eq!((shown(&ed), ed.insert.as_ref().unwrap().texts.len()), ("C", texts + 2));
    ed.place_insert(&mut prj, 1, p(100.0, 100.0));
    ed.next_variant(&prj, 1);
    assert_eq!((shown(&ed), ed.insert.as_ref().unwrap().texts.len()), ("A", texts), "after the last comes the first");
    ed.place_insert(&mut prj, 1, p(150.0, 100.0));
    // The box of the macro's own variant names none, as when it is placed from the list.
    let variants: Vec<&str> = prj.pages[1].macro_boxes[boxes..].iter().map(|b| b.variant.as_str()).collect();
    assert_eq!(variants, ["C", ""]);
}

#[test]
fn a_macro_with_one_drawing_has_no_variant_to_change() {
    let prj = demo_project();
    let mut m = starter(&prj);
    m.variants.clear();
    let mut ed = Editor::default();
    ed.start_macro(&prj, 1, m, "", BTreeMap::new(), Default::default()).unwrap();
    let clip = ed.insert.clone();
    ed.next_variant(&prj, 1);
    assert!(ed.insert_macro.as_ref().unwrap().variant().is_none());
    assert_eq!(ed.insert, clip);
}

#[test]
fn a_variant_no_combination_has_is_passed_over_and_one_the_parameters_choose_is_not_offered() {
    let prj = demo_project();
    let mut m = starter(&prj);
    m.parameters = from_value(json!([{"name": "size", "kind": "text", "default": "S", "values": ["S", "L"]}])).unwrap();
    m.combinations = from_value(json!([{"values": {"variant": "A", "size": "S"}}, {"values": {"variant": "C", "size": "S"}}])).unwrap();
    let values = BTreeMap::from([("variant".to_string(), "A".to_string())]);
    let mut ed = Editor::default();
    ed.start_macro(&prj, 1, m.clone(), "", values.clone(), Default::default()).unwrap();
    assert_eq!(shown(&ed), "A");
    ed.next_variant(&prj, 1);
    assert_eq!(shown(&ed), "C", "B has no combination");
    ed.next_variant(&prj, 1);
    assert_eq!(shown(&ed), "A");
    // Refused values leave the tool as it is.
    let mut other = Editor::default();
    assert!(other.start_macro(&prj, 1, m.clone(), "B", BTreeMap::new(), Default::default()).is_err());
    assert_eq!(other.tool, Tool::Select);
    // A binding computes the variant.
    m.combinations.clear();
    m.bindings = from_value(json!([{"child": "", "property": "variant", "value": "\"B\""}])).unwrap();
    ed.start_macro(&prj, 1, m, "", BTreeMap::new(), Default::default()).unwrap();
    assert!(ed.insert_macro.as_ref().unwrap().variant().is_none());
}

#[test]
fn over_a_page_of_another_kind_it_takes_the_items_of_that_type() {
    let mut prj = demo_project();
    let mut m = starter(&prj);
    let mut clip = m.clip.clone();
    clip.texts.push(from_value(json!({"id": 990, "pos": {"x": 10, "y": 10}, "text": "single", "size": 2.5})).unwrap());
    m.set_representation(MacroRepresentation { kind: SINGLE_LINE.into(), clip, ..Default::default() }).unwrap();
    prj.pages[2].kind = PageKind::Overview;
    let mut ed = Editor::default();
    ed.start_macro(&prj, 1, m, "B", BTreeMap::new(), Default::default()).unwrap();
    ed.follow_page_kind(&prj, 2);
    assert_eq!(ed.insert_macro.as_ref().unwrap().placing().representation_key(), SINGLE_LINE);
    ed.follow_page_kind(&prj, 1);
    assert_eq!(ed.insert_macro.as_ref().unwrap().placing().representation_key(), macros::MULTI_LINE);
    assert_eq!(shown(&ed), "B");
}
