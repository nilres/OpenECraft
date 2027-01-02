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
