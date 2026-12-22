use super::*;

/// #1211: a default typed as a bare number is in the unit of the quantity, as in the value fields;
/// `check` alone reads it in SI.
#[test]
fn a_quantity_default_typed_as_a_bare_number_is_in_the_unit_of_the_definition() {
    let def = PropDef { key: "user.load".into(), name: "Load".into(), class: ObjectClass::Device, group: Group::User, ty: DataType::Quantity, unit_group: "power".into(), unit: "kW".into(), default: "7".into(), ..Default::default() };
    let mut prj = openecraft_core::sample::demo_project();
    properties::define(&mut prj, draft_definition(Draft { def: def.clone(), ..Default::default() }).unwrap()).unwrap();
    assert_eq!(properties::def(&prj, "user.load").unwrap().default, "7000");
    // One with a unit of its own, as the editor shows an existing default, keeps that unit.
    properties::define(&mut prj, draft_definition(Draft { def: PropDef { default: "750 W".into(), ..def.clone() }, ..Default::default() }).unwrap()).unwrap();
    assert_eq!(properties::def(&prj, "user.load").unwrap().default, "750");
    // Other types keep the text.
    let text = PropDef { ty: DataType::Text, unit_group: String::new(), unit: String::new(), ..def };
    assert_eq!(draft_definition(Draft { def: text, ..Default::default() }).unwrap().default, "7");
}
