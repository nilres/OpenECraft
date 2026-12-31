use super::*;
use crate::geom::p;
use crate::model::SymbolInst;
use crate::structure::Aspect;

fn project() -> Project {
    let mut prj = Project::default();
    prj.pages[0].function = "A1".into();
    prj.pages[0].location = "CAB1".into();
    for (id, sym, tag, y) in [(11, "coil", "=A1+CAB1-K1", 40.0), (12, "no", "=A1+CAB1-K1", 80.0), (13, "coil", "=A1+CAB1-K2", 120.0)] {
        prj.pages[0].symbols.push(SymbolInst { id, sym: sym.into(), tag: tag.into(), pos: p(40.0, y), ..Default::default() });
    }
    prj.sync_device_ids();
    prj
}

fn tag(prj: &Project, id: u64) -> &str {
    &find_symbol(prj, id).unwrap().1.tag
}

#[test]
fn one_part_moves_the_function_to_the_device_of_the_new_tag() {
    let mut prj = project();
    let mut form = TagForm::of(tag(&prj, 12));
    assert!(!set(&mut prj, 12, &form).unwrap());
    form.device_mut().counter = "2".into();
    assert!(set(&mut prj, 12, &form).unwrap());
    assert_eq!((tag(&prj, 11), tag(&prj, 12)), ("=A1+CAB1-K1", "=A1+CAB1-K2"), "the other functions of the device stay");
}

#[test]
fn an_identifier_left_empty_comes_from_the_page() {
    let mut prj = project();
    let mut form = TagForm::of(tag(&prj, 13));
    *form.structure.get_mut(Aspect::Location) = "FIELD".into();
    set(&mut prj, 13, &form).unwrap();
    assert_eq!(tag(&prj, 13), "=A1+FIELD-K2");
    form.structure.get_mut(Aspect::Location).clear();
    form.structure.get_mut(Aspect::Function).clear();
    assert_eq!(tag_of(&prj, 13, &form), Ok("=A1+CAB1-K2".into()));
}

#[test]
fn a_tag_set_by_its_parts_is_not_adopted_any_more() {
    let mut prj = project();
    prj.pages[0].symbols[1].adopted = true;
    let form = TagForm::of(tag(&prj, 12));
    assert!(set(&mut prj, 12, &form).unwrap(), "the same tag, now its own");
    assert!(!prj.pages[0].symbols[1].adopted);
}

#[test]
fn what_cannot_be_a_tag_changes_nothing() {
    let mut prj = project();
    let before = prj.to_json();
    for letters in ["K;", "K,", "K|", "K?"] {
        let mut form = TagForm::of("-K1");
        form.device_mut().letters = letters.into();
        assert!(set(&mut prj, 11, &form).is_err(), "{letters}");
    }
    assert!(set(&mut prj, 99, &TagForm::of("-K1")).is_err());
    prj.pages[0].locked = true;
    assert!(set(&mut prj, 11, &TagForm::of("-K9")).is_err(), "a released page stays as it is");
    prj.pages[0].locked = false;
    assert_eq!(prj.to_json(), before);
}

#[test]
fn every_part_is_read_and_set_by_its_key() {
    let tag = "=A1+CAB1-U1-2K15.1";
    let form = TagForm::of(tag);
    let read = |k: &str| Part::from_key(k).unwrap().get(&form);
    assert_eq!(["function", "location", "above", "digits", "letters", "counter", "subcounter", "other"].map(read), ["A1", "CAB1", "U1", "2", "K", "15", "1", ""]);
    for part in Part::ALL {
        assert_eq!((Part::from_key(part.key()), Part::of_column(&part.column())), (Some(part), Some(part)));
        let mut same = form.clone();
        part.set(&mut same, &part.get(&form));
        assert_eq!(same, form, "{part:?}");
    }
    assert_eq!((Part::of_column("device.letters"), Part::of_column("tag.nope")), (None, None));
}

#[test]
fn a_part_is_given_to_several_tags_or_to_none() {
    let mut prj = crate::model::Project::default();
    for tag in ["-K1", "-K2", "-Q1"] {
        crate::placement_ops::create_unplaced(&mut prj, tag, "coil", &[], "").unwrap();
    }
    let device = |t: &str| Object::Device(t.to_string());
    assert_eq!(set_part(&mut prj, &[device("-K1"), device("-K2")], Part::Identifier(Aspect::Location), "CAB1"), Ok(2));
    assert!(prj.devices.contains_key("+CAB1-K1") && prj.devices.contains_key("+CAB1-K2"));
    assert_eq!(set_part(&mut prj, &[device("+CAB1-K1")], Part::Letters, "K"), Ok(0));
    assert_eq!(set_part(&mut prj, &[device("+CAB1-K1")], Part::Identifier(Aspect::Location), "+CAB1"), Ok(0), "with its sign too");
    // The same object twice is one change.
    assert_eq!(set_part(&mut prj, &[device("-Q1"), device("-Q1")], Part::Counter, "12"), Ok(1));
    assert!(prj.devices.contains_key("-Q12"));
    // Two that would be one, one that is there already, a counter that is none, and an object without a tag.
    let refused = |prj: &crate::model::Project, objects: &[Object], part: Part, value: &str| set_part(&mut prj.clone(), objects, part, value).is_err();
    assert!(refused(&prj, &[device("+CAB1-K1"), device("+CAB1-K2")], Part::Counter, "5"));
    assert!(refused(&prj, &[device("+CAB1-K1")], Part::Counter, "2"));
    assert!(refused(&prj, &[device("+CAB1-K1")], Part::Counter, "A"));
    assert!(refused(&prj, &[Object::Page(1)], Part::Counter, "2"));
}
