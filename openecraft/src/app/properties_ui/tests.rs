use super::*;
// uses of the module
use openecraft_core::properties::{ObjectClass, PropDef};

fn def(class: ObjectClass, kinds: Vec<ObjectClass>) -> PropDef {
    PropDef { key: "user.x".into(), class, kinds, ..Default::default() }
}

#[test]
fn a_new_class_takes_the_place_of_the_old_one_in_the_kinds() {
    let mut d = def(ObjectClass::Cable, vec![ObjectClass::Device]);
    d.class = ObjectClass::Cable;
    change_class(&mut d, ObjectClass::Device);
    assert_eq!(d.kinds, [ObjectClass::Cable]);
    let mut d = def(ObjectClass::Page, vec![ObjectClass::Device, ObjectClass::Cable]);
    change_class(&mut d, ObjectClass::Device);
    assert_eq!(d.kinds, [ObjectClass::Page, ObjectClass::Cable]);
    let draft = Draft { def: d, ..Default::default() };
    assert!(draft_definition(draft).unwrap().kinds.len() == 2);
}

#[test]
fn a_new_draft_applies_to_its_class_alone_and_an_unchanged_class_adds_nothing() {
    let mut d = def(ObjectClass::Device, vec![ObjectClass::Device]);
    change_class(&mut d, ObjectClass::Device);
    assert_eq!(d.kinds, [ObjectClass::Device]);
    let saved = draft_definition(Draft { def: d, ..Default::default() }).unwrap();
    assert!(saved.kinds.is_empty());
    let mut e = def(ObjectClass::Device, vec![]);
    open_kinds(&mut e);
    assert_eq!(e.kinds, [ObjectClass::Device]);
    // A definition whose kinds leave its class out keeps them.
    let mut f = def(ObjectClass::Device, vec![ObjectClass::Cable]);
    open_kinds(&mut f);
    assert_eq!(f.kinds, [ObjectClass::Cable]);
}
