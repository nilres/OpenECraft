use super::*;
use crate::{Component, Discrepancy, FunctionTemplate};

fn source() -> Part {
    Part {
        number: "T.A".into(), manufacturer: "T".into(), order_number: "1".into(), erp_number: "E1".into(), description: "Contactor".into(), price: 5.0,
        voltage: "400 V".into(), tech_data: "Coil voltage: 24 V DC\nPoles: 3".into(), width: 45.0, functions: vec![FunctionTemplate::default()],
        accessories: vec!["T.X".into(), "T.B".into()], components: vec![Component { number: "T.B".into(), ..Default::default() }], picture: "AAAA".into(), successor: "T.B".into(), ..Default::default()
    }
}

#[test]
fn every_field_of_the_file_is_in_one_area_or_kept() {
    let listed: Vec<&str> = Area::ALL.iter().flat_map(|a| a.fields()).chain(KEPT).copied().collect();
    let mut once = listed.clone();
    once.sort_unstable();
    once.dedup();
    assert_eq!(once.len(), listed.len());
    for key in crate::part_json_keys() {
        assert!(listed.contains(&key.as_str()), "{key}");
    }
    for a in Area::ALL {
        assert_eq!(Area::from_code(a.code()), Some(*a));
    }
}

#[test]
fn an_area_is_pasted_as_a_whole_and_the_rest_stays() {
    let from = source();
    let mut to = Part { number: "T.B".into(), order_number: "2".into(), power: "4 kW".into(), price: 7.0, width: 10.0, ..Default::default() };
    assert_eq!(paste(&from, &mut to, &[Area::Technical, Area::Mounting]), [Area::Technical, Area::Mounting]);
    assert_eq!((to.voltage.as_str(), to.power.as_str(), to.width), ("400 V", "", 45.0), "what the source leaves empty is empty");
    assert_eq!((to.number.as_str(), to.order_number.as_str(), to.price, to.functions.len()), ("T.B", "2", 7.0, 0));
    assert!(paste(&from, &mut to, &[Area::Technical]).is_empty(), "nothing left to change");
}

#[test]
fn a_part_is_not_made_its_own_accessory_component_or_successor() {
    let mut to = Part { number: "T.B".into(), ..Default::default() };
    paste(&source(), &mut to, Area::ALL);
    assert_eq!((to.accessories.as_slice(), to.components.len(), to.successor.as_str()), (["T.X".to_string()].as_slice(), 0, ""));
    assert_eq!((to.number.as_str(), to.erp_number.as_str(), to.manufacturer.as_str()), ("T.B", "", ""));
}

#[test]
fn claims_about_a_replaced_value_go() {
    let claim = |field: &str| Discrepancy { field: field.into(), ..Default::default() };
    let mut to = Part { number: "T.B".into(), voltage: "230 V".into(), discrepancies: vec![claim("voltage"), claim("weight"), claim("mounting_data.hole_thread")], ..Default::default() };
    paste(&source(), &mut to, &[Area::Technical]);
    assert_eq!(to.discrepancies.iter().map(|d| d.field.as_str()).collect::<Vec<_>>(), ["weight", "mounting_data.hole_thread"]);
    paste(&source(), &mut to, &[Area::Mounting]);
    assert!(to.discrepancies.is_empty());
}

#[test]
fn parts_are_compared_value_by_value() {
    let a = source();
    let b = Part { number: "T.B".into(), tech_data: "poles: 3\nCoil voltage: 230 V AC\nscrew terminals".into(), width: 45.0, ..Default::default() };
    let rows = compare(&[&a, &b]);
    let row = |field: &str, key: &str| rows.iter().find(|r| r.field == field && r.key == key).unwrap_or_else(|| panic!("{field} {key}"));
    assert_eq!((rows[0].field, rows[0].area, rows[0].differs), ("number", None, true));
    assert!(row("tech_data", "Coil voltage").differs && !row("tech_data", "Poles").differs && !row("width", "").differs);
    assert_eq!(row("tech_data", "").values, [Value::Null, "screw terminals".into()]);
    assert_eq!((row("picture", "").values.clone(), row("picture", "").differs), (vec![Value::Bool(true), Value::Null], true), "not the picture itself");
    assert!(!rows.iter().any(|r| r.field == "power" || r.field == "revision"), "no part has it, or it is of the record");
}
