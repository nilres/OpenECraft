use super::*;
use crate::model::properties::{DataType, Group};
use crate::model::{DeviceData, SymbolInst};
use crate::properties::{define, set};
use crate::units::UnitGroup;

fn power_prop(key: &str, class: ObjectClass) -> PropDef {
    PropDef {
        key: key.into(),
        name: key.into(),
        class,
        group: Group::User,
        ty: DataType::Quantity,
        unit: "kW".into(),
        unit_group: "power".into(),
        ..Default::default()
    }
}

fn project() -> Project {
    let mut prj = Project::default();
    for (id, tag) in [(10, "-M1"), (11, "-M2"), (12, "-M3")] {
        prj.devices.insert(tag.into(), DeviceData::default());
        prj.pages[0].symbols.push(SymbolInst { id, sym: "motor3".into(), tag: tag.into(), ..Default::default() });
    }
    define(&mut prj, power_prop("user.drive_power", ObjectClass::Device)).unwrap();
    prj
}

fn path(text: &str) -> Path {
    Path::parse(text).unwrap()
}

#[test]
fn paths_are_dotted_names_with_an_optional_index() {
    assert_eq!(path("device.rated_power").to_string(), "device.rated_power");
    assert_eq!(path(" function.supplementary[2] ").to_string(), "function.supplementary[2]");
    assert_eq!(path("device.part.manufacturer").kind(), Some(ObjectClass::Device));
    assert_eq!(path("rated_power").kind(), None);
    for bad in ["", ".a", "a.", "a..b", "a[x]", "a[1", "a b", "a[1].b"] {
        assert!(Path::parse(bad).is_err(), "{bad}");
    }
}

#[test]
fn full_and_short_names_resolve_to_the_same_typed_value() {
    let mut prj = project();
    let m1 = Object::Device("-M1".into());
    set(&mut prj, &m1, "user.drive_power", "5,5 kW").unwrap();
    let full = resolve(&prj, &m1, &path("user.drive_power")).unwrap();
    assert_eq!(full, PropValue::Quantity { si: 5500.0, group: UnitGroup::Power });
    assert_eq!(resolve(&prj, &m1, &path("drive_power")).unwrap(), full);
    assert_eq!(resolve(&prj, &Object::Device("-M2".into()), &path("drive_power")).unwrap(), PropValue::None);
}

#[test]
fn an_unknown_name_an_ambiguous_short_name_and_a_foreign_object_are_errors() {
    let mut prj = project();
    let m1 = Object::Device("-M1".into());
    assert!(resolve(&prj, &m1, &path("no_such_property")).is_err());
    assert!(resolve(&prj, &m1, &path("device.part.no_such_property")).is_err());
    assert!(resolve(&prj, &Object::Project, &path("drive_power")).is_err());
    assert!(resolve(&prj, &m1, &path("drive_power[1]")).is_err());
    let mut twin = power_prop("other.drive_power", ObjectClass::Device);
    twin.group = Group::User;
    prj.property_db.properties.push(twin);
    let err = resolve(&prj, &m1, &path("drive_power")).unwrap_err();
    assert!(err.contains("user.drive_power") && err.contains("other.drive_power"), "{err}");
}

#[test]
fn a_property_with_several_kinds_is_read_at_each_of_them() {
    let mut prj = project();
    let mut def = power_prop("user.rating", ObjectClass::Device);
    def.kinds = vec![ObjectClass::Device, ObjectClass::Cable];
    define(&mut prj, def).unwrap();
    prj.cables.push(crate::model::Cable { id: 1, tag: "-W1".into(), ..Default::default() });
    let w1 = Object::Cable("-W1".into());
    set(&mut prj, &w1, "user.rating", "2 kW").unwrap();
    assert_eq!(resolve(&prj, &w1, &path("rating")).unwrap().number(), Some(2000.0));
    assert!(set(&mut prj, &Object::Project, "user.rating", "2 kW").is_err());
}

#[test]
fn indexed_properties_take_their_index() {
    let prj = project();
    let m1 = Object::Device("-M1".into());
    assert!(resolve(&prj, &m1, &path("device.supplementary[1]")).is_ok());
    assert!(resolve(&prj, &m1, &path("device.supplementary[101]")).is_err());
}

#[test]
fn hops_follow_the_relations_and_a_missing_relation_has_no_value() {
    let mut prj = project();
    prj.parts.push(crate::parts::Part { number: "P1".into(), manufacturer: "Acme".into(), ..Default::default() });
    prj.devices.get_mut("-M1").unwrap().parts.push(crate::model::PartRef { number: "P1".into(), ..Default::default() });
    let m1 = Object::Device("-M1".into());
    assert_eq!(resolve(&prj, &m1, &path("device.part.manufacturer")).unwrap(), PropValue::Text("Acme".into()));
    assert_eq!(resolve(&prj, &m1, &path("part.manufacturer")).unwrap(), PropValue::Text("Acme".into()));
    // From a function through its device to the device's value.
    set(&mut prj, &m1, "user.drive_power", "3 kW").unwrap();
    let f = Object::Function(10);
    assert_eq!(resolve(&prj, &f, &path("device.drive_power")).unwrap().number(), Some(3000.0));
    // No part assigned: no value, not an error.
    let m2 = Object::Device("-M2".into());
    assert_eq!(resolve(&prj, &m2, &path("device.part.manufacturer")).unwrap(), PropValue::None);
    assert!(resolve(&prj, &Object::Project, &path("device.drive_power")).is_ok());
}

#[test]
fn objects_of_a_kind_are_listed_and_can_be_named() {
    let prj = project();
    let tags: Vec<String> = objects(&prj, ObjectClass::Device).iter().map(|o| reference(&prj, o)).collect();
    assert_eq!(tags, ["device:-M1", "device:-M2", "device:-M3"]);
    assert_eq!(objects(&prj, ObjectClass::Function).len(), 3);
    assert_eq!(objects(&prj, ObjectClass::Project), [Object::Project]);
    for o in objects(&prj, ObjectClass::Device) {
        assert_eq!(Object::parse(&prj, &reference(&prj, &o)).unwrap(), o);
    }
}

#[test]
fn comparisons_read_the_operand_in_the_type_of_the_value() {
    let kw = |x: f64| PropValue::Quantity { si: x * 1000.0, group: UnitGroup::Power };
    let c = |t: &str| Comparison::parse(t).unwrap();
    assert!(c("> 5 kW").matches(&kw(5.5), None).unwrap());
    assert!(!c("> 5 kW").matches(&kw(5.0), None).unwrap());
    assert!(c(">= 5000 W").matches(&kw(5.0), None).unwrap());
    assert!(c("5 kW").matches(&kw(5.0), None).unwrap());
    assert!(c("= 5,0 kW").matches(&kw(5.0), None).unwrap());
    assert!(c("!= 5 kW").matches(&kw(4.0), None).unwrap());
    assert!(c("< 1 MW").matches(&kw(5.0), None).unwrap());
    assert!(!c("> 5 kW").matches(&PropValue::None, None).unwrap());
    assert!(c("> 5 m").matches(&kw(5.0), None).is_err());
    assert!(c("> lots").matches(&kw(5.0), None).is_err());
    assert!(c("> 2").matches(&PropValue::Int(3), None).unwrap());
    assert!(c("<= 2.5").matches(&PropValue::Real(2.5), None).unwrap());
    assert!(c("yes").matches(&PropValue::Bool(true), None).unwrap());
    assert!(c("= false").matches(&PropValue::Bool(true), None).is_ok_and(|m| !m));
    assert!(c("> true").matches(&PropValue::Bool(true), None).is_err());
    assert!(c("= acme").matches(&PropValue::Text("ACME".into()), None).unwrap());
    assert!(c("~ cm").matches(&PropValue::Text("Acme".into()), None).unwrap());
    assert!(c("< 2025-01-01").matches(&PropValue::Date("2024-06-01".into()), None).unwrap());
    assert!(c("~ 5").matches(&PropValue::Int(5), None).unwrap());
    assert!(Comparison::parse(">").is_err() && Comparison::parse("").is_err());
}

#[test]
fn a_kind_and_a_short_name_reach_properties_of_any_kind_and_names_may_have_dashes() {
    use crate::model::Cable;
    let mut prj = project();
    prj.cables.push(Cable { id: 50, tag: "-W1".into(), ..Default::default() });
    let mut cable = power_prop("user.code", ObjectClass::Cable);
    cable.ty = DataType::Text;
    cable.unit.clear();
    cable.unit_group.clear();
    define(&mut prj, cable).unwrap();
    let mut page = cable_page_prop();
    page.kinds = vec![ObjectClass::Page];
    define(&mut prj, page).unwrap();
    let w1 = Object::Cable("-W1".into());
    set(&mut prj, &w1, "user.code", "X7").unwrap();
    assert_eq!(resolve(&prj, &w1, &path("cable.code")).unwrap(), PropValue::Text("X7".into()));
    assert_eq!(resolve(&prj, &w1, &path("code")).unwrap(), PropValue::Text("X7".into()));
    let page = Object::Page(prj.pages[0].id);
    set(&mut prj, &page, "user.sheet-tag", "S1").unwrap();
    assert_eq!(resolve(&prj, &page, &path("page.sheet-tag")).unwrap(), PropValue::Text("S1".into()));
    // A kind the object does not have is not a way to a property.
    assert!(resolve(&prj, &w1, &path("page.sheet-tag")).is_err());
}

fn cable_page_prop() -> PropDef {
    PropDef { key: "user.sheet-tag".into(), name: "Sheet tag".into(), class: ObjectClass::Page, group: Group::User, ..Default::default() }
}

#[test]
fn built_in_numbers_with_a_unit_compare_with_a_quantity_operand() {
    let mut prj = project();
    let m1 = Object::Device("-M1".into());
    set(&mut prj, &m1, "device.rated_power", "7.5 kW").unwrap();
    let (value, unit) = resolve_with_unit(&prj, &m1, &path("device.rated_power")).unwrap();
    let c = |t: &str| Comparison::parse(t).unwrap();
    assert!(c("> 5 kW").matches(&value, unit).unwrap());
    assert!(c("> 5000 W").matches(&value, unit).unwrap());
    assert!(!c("> 8 kW").matches(&value, unit).unwrap());
    // A bare number is SI (#1211).
    assert!(c("= 7500").matches(&value, unit).unwrap());
    assert!(c("> 5 V").matches(&value, unit).is_err());
}
