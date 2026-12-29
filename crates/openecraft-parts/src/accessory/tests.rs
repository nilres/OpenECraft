use super::*;

fn part(number: &str, accessories: &[&str], fits: &[&str]) -> Part {
    Part { number: number.into(), accessories: accessories.iter().map(|s| s.to_string()).collect(), fits: fits.iter().map(|s| s.to_string()).collect(), ..Default::default() }
}

#[test]
fn either_side_makes_a_pair() {
    // The RCCB lists the signal contact, the signal contact lists a second RCCB.
    let parts = vec![part("HAG.CDA440D", &["HAG.CZ001"], &[]), part("HAG.CCA216D", &[], &[]), part("HAG.CZ001", &[], &["HAG.CCA216D"]), part("HAG.MBN106", &[], &[])];
    let [cda, cca, cz, mbn] = [&parts[0], &parts[1], &parts[2], &parts[3]];
    assert!(fits(cz, cda) && fits(cz, cca) && !fits(cz, mbn) && !fits(cda, cz));
    let mains: Vec<&str> = mains_of(&parts, cz).iter().map(|p| p.number.as_str()).collect();
    assert_eq!(mains, ["HAG.CCA216D", "HAG.CDA440D"]);
    assert_eq!(accessories_of(&parts, cca).len(), 1);
    assert!(accessories_of(&parts, mbn).is_empty());
    // A part is never its own accessory.
    assert!(!fits(&part("A", &["A"], &[]), &part("A", &["A"], &[])));
}

#[test]
fn listed_accessories_keep_their_order() {
    let parts = vec![part("M", &["B", "A"], &[]), part("A", &[], &[]), part("B", &[], &[]), part("C", &[], &["M"])];
    let acc: Vec<&str> = accessories_of(&parts, &parts[0]).iter().map(|p| p.number.as_str()).collect();
    assert_eq!(acc, ["B", "A", "C"]);
}

#[test]
fn mounts_read_keys_and_names() {
    for m in AccessoryMount::ALL {
        assert_eq!(AccessoryMount::from_key(m.key()), Some(m));
        assert_eq!(serde_json::from_str::<AccessoryMount>(&format!("\"{}\"", m.key())).unwrap(), m);
    }
    assert_eq!(AccessoryMount::from_key("Left"), Some(AccessoryMount::Left));
    assert_eq!(AccessoryMount::from_key(""), Some(AccessoryMount::Auto));
    assert_eq!(AccessoryMount::from_key("roof"), None);
    assert!(AccessoryMount::Right.is_side() && !AccessoryMount::Front.is_side());
    assert_eq!(AccessoryMount::from_key("Behind"), Some(AccessoryMount::Behind));
    assert!(!AccessoryMount::Behind.is_side() && !AccessoryMount::Inside.is_side());
}

#[test]
fn a_list_fits_its_accessories_to_the_parts_that_refer_to_it() {
    let list = Part { components: vec![crate::Component { number: "A".into(), quantity: 2.0, ..Default::default() }], ..new_list("LIST.1".into(), "Contacts") };
    let parts = vec![part("M1", &["LIST.1"], &[]), part("M2", &["LIST.1"], &[]), part("M3", &[], &[]), part("A", &[], &[]), list];
    let find = |n: &str| parts.iter().find(|p| p.number == n);
    assert!(fits_with(&parts[3], &parts[0], &find) && !fits_with(&parts[3], &parts[2], &find) && !fits(&parts[3], &parts[0]));
    assert_eq!(mains_of(&parts, &parts[3]).iter().map(|p| p.number.as_str()).collect::<Vec<_>>(), ["M1", "M2"]);
    assert_eq!(list_positions(&parts[4]).collect::<Vec<_>>(), [("A", 2)]);
    // Neither a list nor an accessory holds accessories; what an accessory names in `fits` stays.
    let acc = Part { accessory: true, ..part("M", &["A"], &[]) };
    assert!(!can_hold(&parts[4]) && !can_hold(&acc) && can_hold(&parts[0]));
    assert!(accessories_of(&parts, &acc).is_empty());
    assert_eq!(accessories_of(&[part("B", &[], &["M"])], &acc).len(), 1);
}

#[test]
fn a_list_is_kept_in_json_and_csv_and_a_part_of_an_older_file_is_none() {
    let old: Part = serde_json::from_str(r#"{"number":"A","accessories":["B"]}"#).unwrap();
    assert!(!old.is_accessory_list() && !serde_json::to_string(&old).unwrap().contains("accessory_list"));
    let list = Part { accessory_list: AccessoryList::Complete, components: vec![crate::Component { number: "A".into(), quantity: 1.0, ..Default::default() }], ..new_list("LIST.1".into(), "Contacts") };
    let back: Part = serde_json::from_str(&serde_json::to_string(&list).unwrap()).unwrap();
    assert_eq!(back, list);
    let back = crate::from_csv(&crate::to_csv(&[list.clone(), old])).unwrap();
    assert_eq!((back[0].accessory_list, back[0].description.as_str(), &back[0].components), (AccessoryList::Complete, "Contacts", &list.components));
    assert!(!back[1].is_accessory_list());
}
