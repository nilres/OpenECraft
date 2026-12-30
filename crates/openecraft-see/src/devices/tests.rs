use super::*;
use crate::pages::{page_of, pin, row, symbol, tables};

/// The strip X1 with two terminals 4, one of them drawn, and terminal 5 without a symbol.
fn project() -> (Tables, Pages) {
    let mut t = tables();
    for (n, name, order) in [(2, "4", 1), (6, "4", 2), (7, "5", 3)] {
        t.components.insert(n, row(json!({ "Counter": n, "Name": format!("X1:{name}"), "HigherName": "X1", "LowerName": name, "SortOrder": order, "DeviceLocationCounter": 1 })));
        t.component_texts.insert(n, [(160_040, "UT 4".to_owned())].into());
        t.connections.insert(12 + n * 10, row(json!({ "CompCounter": n, "ObjectType": TERMINAL, "ConnectionNumber": 0, "PageCounter": 1 })));
    }
    t.component_texts.insert(1, [(160_040, "M100; F1".to_owned()), (160_041, "F1".to_owned())].into());
    t.types = vec![row(json!({ "Counter": 1, "Type": "M100", "Description": "Motor", "Supplier": 3 }))];
    t.suppliers = [(3, "Supplier".to_owned())].into();
    let p = page_of(&t, 1000, vec![symbol(18_000, 1, vec![pin(1, 10, [100.0, 200.0])]), symbol(18_000, 1, vec![pin(1, 11, [100.0, 150.0])]), symbol(16_000, 2, vec![pin(1, 12, [50.0, 50.0])])]);
    (t, p)
}

#[test]
fn a_strip_has_its_terminals_once_and_counts_its_spares() {
    let (t, mut p) = project();
    devices(&t, &mut p);
    let strip = &p.out.strips["=A1+S1-X1"];
    assert_eq!((&strip.terminals[..], &strip.ambiguous_names[..], strip.spares), (&["4".to_owned()][..], &["4".to_owned()][..], 1));
}

#[test]
fn each_text_of_a_type_is_a_piece() {
    let (t, mut p) = project();
    devices(&t, &mut p);
    assert_eq!(p.out.devices["=A1+S1-M1"].parts, [("M100".to_owned(), json!(1)), ("F1".to_owned(), json!(2))]);
    assert_eq!((&p.out.parts["M100"]["supplier"], &p.out.parts["F1"]["description"]), (&json!("Supplier"), &json!("")));
    // The spare terminal is a device of its own, without a symbol.
    assert_eq!(p.out.devices["=A1+S1-X1:4"].parts, [("UT 4".to_owned(), json!(2))]);
    assert_eq!(p.out.devices["=A1+S1-X1:4"].totals, ["UT 4"]);
    assert_eq!(p.out.devices["=A1+S1-X1:5"].parts, [("UT 4".to_owned(), json!(1))]);
}

#[test]
fn a_device_drawn_twice_has_one_main_function() {
    let (t, mut p) = project();
    devices(&t, &mut p);
    let auxiliary: Vec<bool> = p.out.pages[0].placements.iter().map(|q| q.auxiliary).collect();
    assert_eq!(auxiliary, [false, true, false]);
}

#[test]
fn a_second_row_of_a_device_is_a_part_where_the_bill_has_it() {
    let (t, mut p) = project();
    p.out.devices.insert("=A1+S1-M1".into(), Device { parts: vec![("M100".into(), json!(1))], ..Default::default() });
    let line = |kind: &str, quantity| Line { kind: 3100, page: "1".into(), cells: ["M1".to_owned(), kind.to_owned()].into(), quantity };
    let again = |types: &[&str]| vec![Left { component: 1, tag: "=A1+S1-M1".into(), types: types.iter().map(|t| (*t).to_owned()).collect(), why: Why::Again }];
    let rest = from_bill(&mut p, &t, again(&["K7", "K8"]), &[line("M100", 1000), line("K7", 3000)]);
    assert_eq!(p.out.devices["=A1+S1-M1"].parts[1], ("K7".to_owned(), json!(3)));
    assert_eq!((rest[0].types.as_slice(), rest[0].why == Why::NotInBill), (&["K8".to_owned()][..], true));
    assert!(from_bill(&mut p, &t, again(&["K9"]), &[])[0].why == Why::NoBill);
}

#[test]
fn quantities_are_numbers_only() {
    assert_eq!([quantity("3,00"), quantity("1.5"), quantity("9/5170"), quantity("")], [Some(3000), Some(1500), None, None]);
    assert_eq!([of_thousandths(3000), of_thousandths(1500)], [json!(3), json!(1.5)]);
}
