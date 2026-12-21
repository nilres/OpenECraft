use super::*;

fn find<'a>(parts: &'a [Part]) -> impl Fn(&str) -> Option<&'a Part> {
    move |n: &str| parts.iter().find(|p| p.number == n)
}

fn base() -> Part {
    Part { number: "T.BASE".into(), manufacturer: "Maker".into(), description: "Contactor".into(), price: 12.5, price_unit: 10, width: 45.0, accessories: vec!["T.AUX".into()], revision: 7, ..Default::default() }
}

#[test]
fn a_variant_takes_what_it_leaves_at_its_default_from_its_base() {
    let parts = vec![base(), Part { number: "T.24V".into(), variant_of: "T.BASE".into(), voltage: "24 V".into(), width: 55.0, ..Default::default() }];
    let v = resolve(&parts[1], &find(&parts));
    assert_eq!((v.number.as_str(), v.variant_of.as_str(), v.manufacturer.as_str(), v.description.as_str()), ("T.24V", "T.BASE", "Maker", "Contactor"));
    assert_eq!((v.price, v.price_unit, v.width, v.voltage.as_str()), (12.5, 10, 55.0, "24 V"));
    assert_eq!((v.accessories.clone(), v.revision), (vec!["T.AUX".to_string()], 0), "the revision stays the variant's own");
    // A part that is no variant, or whose base is unknown, is not copied.
    assert!(matches!(resolve(&parts[0], &find(&parts)), Cow::Borrowed(_)));
    let lone = Part { number: "T.LONE".into(), variant_of: "T.GONE".into(), ..Default::default() };
    assert!(matches!(resolve(&lone, &find(&parts)), Cow::Borrowed(p) if p.manufacturer.is_empty()));
}

#[test]
fn a_chain_of_variants_resolves_in_order_and_a_cycle_ends_it() {
    let parts = vec![
        base(),
        Part { number: "T.24V".into(), variant_of: "T.BASE".into(), voltage: "24 V".into(), ..Default::default() },
        Part { number: "T.24V.AUX".into(), variant_of: "T.24V".into(), price: 20.0, ..Default::default() },
    ];
    let v = resolve(&parts[2], &find(&parts));
    assert_eq!((v.voltage.as_str(), v.price, v.manufacturer.as_str()), ("24 V", 20.0, "Maker"));
    assert_eq!(cycle("T.24V.AUX", &find(&parts)), None);
    let looped = vec![
        Part { number: "T.A".into(), variant_of: "T.B".into(), note: "a".into(), ..Default::default() },
        Part { number: "T.B".into(), variant_of: "T.A".into(), description: "b".into(), ..Default::default() },
        Part { number: "T.C".into(), variant_of: "T.A".into(), ..Default::default() },
    ];
    let a = resolve(&looped[0], &find(&looped));
    assert_eq!((a.note.as_str(), a.description.as_str()), ("a", "b"));
    assert_eq!(cycle("T.A", &find(&looped)), Some(vec!["T.A".to_string(), "T.B".into()]));
    assert_eq!(cycle("T.C", &find(&looped)), None, "T.C leads into the cycle but is not on it");
}

#[test]
fn a_part_file_without_a_base_writes_no_variant_of() {
    let json = serde_json::to_value(base()).unwrap();
    assert!(json.get("variant_of").is_none());
    let v: Part = serde_json::from_value(serde_json::json!({ "number": "T.24V", "variant_of": "T.BASE" })).unwrap();
    assert_eq!(v.variant_of, "T.BASE");
}

#[test]
fn pushing_a_variant_names_the_parts_it_added() {
    let source = [
        Part { number: "T.A".into(), ..Default::default() },
        Part { number: "T.B".into(), variant_of: "T.A".into(), ..Default::default() },
        Part { number: "T.C".into(), variant_of: "T.B".into(), ..Default::default() },
    ];
    let find = |n: &str| source.iter().find(|p| p.number == n).cloned();
    let mut parts = vec![source[2].clone()];
    assert_eq!(push_with_bases(&mut parts, "T.C", &find), ["T.B", "T.A"], "the bases of a part already there");
    assert!(push_with_bases(&mut parts, "T.C", &find).is_empty());
    assert_eq!(parts.len(), 3);
}

#[test]
fn a_whole_part_made_sparse_keeps_only_what_differs_and_resolves_back() {
    let full = Part { number: "T.24V".into(), voltage: "24 V".into(), revision: 3, ..base() };
    let variant = sparse(&base(), &full);
    assert_eq!((variant.variant_of.as_str(), variant.voltage.as_str(), variant.revision), ("T.BASE", "24 V", 3));
    assert_eq!((variant.manufacturer.as_str(), variant.price, variant.price_unit, variant.accessories.len()), ("", 0.0, 1, 0), "shared fields are left at their default");
    let parts = vec![base(), variant];
    let resolved = resolve(&parts[1], &find(&parts));
    assert_eq!(*resolved, Part { variant_of: "T.BASE".into(), ..full });
}
