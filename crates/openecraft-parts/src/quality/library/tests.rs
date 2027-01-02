use super::*;
use crate::Component;

fn part(number: &str) -> Part {
    let rest = number.split_once('.').map_or(number, |(_, rest)| rest);
    Part { number: number.into(), description: "Contactor".into(), manufacturer: "ACME".into(), order_number: rest.into(), type_number: rest.into(), ..Default::default() }
}

fn found(parts: &[Part]) -> Vec<(usize, &'static str, String)> {
    check_library(parts, false, &Manufacturers::default(), &BTreeSet::new()).into_iter().map(|(i, f)| (i, f.check, f.message)).collect()
}

#[test]
fn a_number_no_part_has_is_reported_once_for_each_way_it_is_named() {
    let all = Part {
        accessories: vec!["ACME.2".into(), "ACME.9".into()],
        required_accessories: vec!["ACME.9".into()],
        components: vec![Component { number: "ACME.8".into(), quantity: 2.0 }],
        fits: vec!["ACME.7".into()],
        successor: "ACME.6".into(),
        variant_of: "ACME.5".into(),
        variant: "2".into(),
        ..part("ACME.1")
    };
    let messages: Vec<String> = found(&[all, part("acme.2")]).into_iter().filter(|(i, check, _)| *i == 0 && *check == "reference").map(|(_, _, m)| m).collect();
    assert_eq!(
        messages,
        [
            "the accessory ACME.9 is not in the parts library",
            "the component ACME.8 is not in the parts library",
            "the part ACME.7 this accessory fits is not in the parts library",
            "the replacement ACME.6 is not in the parts library",
            "the part ACME.5 this is a variant of is not in the parts library",
        ]
    );
}

#[test]
fn an_assembly_that_contains_itself_is_reported_at_every_part_of_the_circle() {
    let of = |number: &str, component: &str| Part { components: vec![Component { number: component.into(), quantity: 1.0 }], ..part(number) };
    // `ACME.4` holds the circle without being in it.
    let parts = [of("ACME.1", "ACME.2"), of("ACME.2", "ACME.1"), of("ACME.3", "ACME.3"), of("ACME.4", "ACME.1")];
    let circles: Vec<(usize, String)> = found(&parts).into_iter().map(|(i, _, m)| (i, m)).collect();
    assert_eq!(
        circles,
        [
            (0, "the assembly contains itself through its component ACME.2".to_string()),
            (1, "the assembly contains itself through its component ACME.1".to_string()),
            (2, "the assembly contains itself through its component ACME.3".to_string()),
        ]
    );
}

#[test]
fn a_number_of_another_system_on_several_parts_names_the_others() {
    let with = |number: &str, erp: &str, pdm: &str| Part { erp_number: erp.into(), pdm_number: pdm.into(), ..part(number) };
    let mut parts = vec![with("ACME.1", "100", ""), with("ACME.2", " 100", "P1"), with("ACME.3", "101", "P1"), with("ACME.4", "", "")];
    assert_eq!(
        found(&parts),
        [
            (0, "system_number", "the ERP number 100 is also that of ACME.2".to_string()),
            (1, "system_number", "the ERP number 100 is also that of ACME.1".to_string()),
            (1, "system_number", "the PDM number P1 is also that of ACME.3".to_string()),
            (2, "system_number", "the PDM number P1 is also that of ACME.2".to_string()),
        ]
    );
    // A long list is cut off.
    parts = (1..9).map(|i| with(&format!("ACME.{i}"), "100", "")).collect();
    assert_eq!(found(&parts)[0].2, "the ERP number 100 is also that of ACME.2, ACME.3, ACME.4, ACME.5, ACME.6, …");
    // A variant without a number of its own shares that of its base by intent.
    let variant = Part { number: "ACME.1-V".into(), variant_of: "ACME.1".into(), ..Default::default() };
    assert_eq!(found(&[with("ACME.1", "100", ""), variant]).into_iter().filter(|(_, check, _)| *check == "system_number").count(), 0);
}

#[test]
fn a_discontinued_part_needs_a_replacement_that_is_still_made() {
    let old = |number: &str, successor: &str| Part { lifecycle: Lifecycle::Discontinued, successor: successor.into(), ..part(number) };
    assert_eq!(found(&[old("ACME.1", "")]), [(0, "lifecycle", "the part is discontinued and names no replacement".to_string())]);
    // Replaced twice, the last one is made.
    assert_eq!(found(&[old("ACME.1", "ACME.2"), old("ACME.2", "ACME.3"), part("ACME.3")]), []);
    assert_eq!(
        found(&[old("ACME.1", "ACME.2"), old("ACME.2", "")]),
        [(0, "lifecycle", "the last replacement ACME.2 is discontinued too".to_string()), (1, "lifecycle", "the part is discontinued and names no replacement".to_string())]
    );
    let circle = found(&[old("ACME.1", "ACME.2"), old("ACME.2", "ACME.1")]);
    assert_eq!(circle[0], (0, "lifecycle", "the replacements lead back to ACME.1".to_string()));
    assert_eq!(circle.len(), 2);
    // A replacement the library lacks is one finding, not two.
    assert_eq!(found(&[old("ACME.1", "ACME.9")]), [(0, "reference", "the replacement ACME.9 is not in the parts library".to_string())]);
}

#[test]
fn a_check_can_be_left_out_and_a_variant_is_checked_with_its_base() {
    let parts = [Part { description: String::new(), erp_number: "1".into(), lifecycle: Lifecycle::Discontinued, accessories: vec!["ACME.9".into()], ..part("ACME.1") }, Part { erp_number: "1".into(), ..part("ACME.2") }];
    let checks = |without: &[&str]| -> BTreeSet<&'static str> { check_library(&parts, false, &Manufacturers::default(), &without.iter().map(|w| w.to_string()).collect()).into_iter().map(|(_, f)| f.check).collect() };
    assert_eq!(checks(&[]), BTreeSet::from(["part", "reference", "system_number", "lifecycle"]));
    assert_eq!(checks(&["part", "lifecycle"]), BTreeSet::from(["reference", "system_number"]));
    assert_eq!(checks(&["reference", "system_number"]), BTreeSet::from(["part", "lifecycle"]));
    // The variant takes description and manufacturer from its base.
    let variant = Part { number: "ACME.3-V".into(), order_number: "3-V".into(), variant_of: "ACME.3".into(), ..Default::default() };
    assert_eq!(found(&[part("ACME.3"), variant]), []);
}

#[test]
fn every_check_and_text_is_listed() {
    assert!(CHECKS.iter().all(|c| !super::super::CHECKS.contains(c)));
    assert!(TEXTS.iter().all(|t| !super::super::TEXTS.contains(t)));
}
