use super::*;

fn record(foreign: &str, key: &str, fields: &[(&str, &str)]) -> Record {
    Record { kind: Kind::Device, foreign: foreign.into(), key: key.into(), fields: fields.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect() }
}

fn incoming(records: Vec<Record>) -> Incoming {
    Incoming { system: "erp".into(), records, left_out: Vec::new() }
}

#[test]
fn a_second_import_matches_by_foreign_key_and_proposes_only_changes() {
    let mut prj = Project::default();
    let file = incoming(vec![record("4711", "-K1", &[("description", "Main contactor"), ("part", "3RT2015")]), record("4712", "-F1", &[("part", "5SY6"), ("colour", "grey")])]);
    let first = propose(&prj, &file).unwrap();
    assert_eq!(first.count(Action::Add), 2);
    assert_eq!(first.ignored, BTreeSet::from(["colour".to_string()]));
    apply(&mut prj, &first);
    let k1 = prj.device_id("-K1").unwrap();
    assert_eq!(prj.foreign_keys.object("erp", "4711"), Some(k1));
    assert_eq!(prj.devices.get("-K1").unwrap().parts[0].number, "3RT2015");

    let again = incoming(vec![record("4711", "-K1", &[("description", "Main contactor"), ("part", "3RT2016")]), record("4712", "-F1", &[("part", "5SY6")])]);
    let second = propose(&prj, &again).unwrap();
    assert!(second.rows.iter().all(|r| r.matched == Some(Matched::ForeignKey)), "{second:?}");
    assert_eq!(second.rows[0].changes, [FieldChange { field: "part".into(), old: "3RT2015".into(), new: "3RT2016".into() }]);
    assert_eq!(second.rows[1].action, Action::Unchanged);
    let before = prj.clone();
    apply(&mut prj, &second);
    assert_eq!(prj.devices.get("-K1").unwrap().parts[0].number, "3RT2016");
    assert_eq!(prj.foreign_keys, before.foreign_keys);
}

#[test]
fn a_device_found_by_its_tag_gets_the_foreign_key() {
    let mut prj = Project::default();
    prj.devices.entry("-K1".into()).or_default().description = "Old".into();
    prj.sync_device_ids();
    let p = propose(&prj, &incoming(vec![record("4711", "-K1", &[("description", "")])])).unwrap();
    assert_eq!((p.rows[0].matched, p.rows[0].action, p.rows[0].records_key), (Some(Matched::Key), Action::Unchanged, true), "an empty value keeps the filled one");
    assert!(p.changes_anything());
    apply(&mut prj, &p);
    assert_eq!(prj.foreign_keys.foreign("erp", prj.device_id("-K1").unwrap()), Some("4711"));
    assert_eq!(prj.devices.get("-K1").unwrap().description, "Old");
}

#[test]
fn what_cannot_be_matched_for_sure_is_listed_not_guessed() {
    let mut prj = Project::default();
    for tag in ["-K1", "-K2"] {
        prj.devices.entry(tag.into()).or_default();
    }
    prj.sync_device_ids();
    let k1 = prj.device_id("-K1").unwrap();
    prj.foreign_keys.put("erp", "4711", Some(k1));
    prj.foreign_keys.put("erp", "9", Some(999_999));
    let p = propose(&prj, &incoming(vec![
        // The ID belongs to -K1, the file calls it -K2: a rename is not guessed.
        record("4711", "-K2", &[]),
        // -K1 has another ID of the system already.
        record("5000", "-K1", &[]),
        record("", "-K3", &[]),
        record("", "-K3", &[]),
        // The object of the key was deleted.
        record("9", "-K9", &[]),
        record("1", "", &[]),
    ]))
    .unwrap();
    let actions: Vec<Action> = p.rows.iter().map(|r| r.action).collect();
    assert_eq!(actions, [Action::Ambiguous, Action::Ambiguous, Action::Add, Action::Ambiguous, Action::Ambiguous, Action::Ambiguous]);
    assert!(p.rows.iter().filter(|r| r.action == Action::Ambiguous).all(|r| !r.reason.is_empty() && r.object.is_none()));
    let before = prj.clone();
    apply(&mut prj, &p);
    assert!(prj.devices.get("-K3").is_some());
    assert_eq!(prj.foreign_keys, before.foreign_keys, "ambiguous rows record no key");
}

#[test]
fn a_tag_named_twice_is_ambiguous_the_second_time() {
    let mut prj = Project::default();
    prj.devices.entry("-K1".into()).or_default();
    prj.sync_device_ids();
    let p = propose(&prj, &incoming(vec![record("", "-K1", &[]), record("", "-K1", &[])])).unwrap();
    assert_eq!(p.rows[1].action, Action::Ambiguous);
    assert!(propose(&prj, &Incoming::default()).is_err(), "a system is needed");
}

#[test]
fn a_foreign_id_on_two_tags_is_ambiguous_the_second_time() {
    let mut prj = Project::default();
    prj.devices.entry("-K1".into()).or_default();
    prj.sync_device_ids();
    // A new device and one found by its tag: the second must not take the key of the first.
    for file in [vec![record("4711", "-K2", &[]), record("4711", "-K3", &[])], vec![record("4711", "-K1", &[]), record("4711", "-K2", &[])]] {
        let mut copy = prj.clone();
        let p = propose(&copy, &incoming(file)).unwrap();
        assert_eq!((p.rows[1].action, p.rows[1].records_key), (Action::Ambiguous, false), "{p:?}");
        assert!(!p.rows[1].reason.is_empty());
        apply(&mut copy, &p);
        let first = copy.device_id(&p.rows[0].key);
        assert!(first.is_some());
        assert_eq!(copy.foreign_keys.object("erp", "4711"), first, "the first record keeps the key");
        assert!(copy.devices.get(&p.rows[1].key).is_none(), "an ambiguous record adds nothing");
    }
}

#[test]
fn a_device_list_is_read_from_csv() {
    let csv = "\u{feff}BMK;ID;Description;Part;Colour\n-K1;4711;\"Main; contactor\";3RT2015;grey\n-F1;;Breaker;5SY6;\n";
    let inc = device_csv(csv, "erp").unwrap();
    assert_eq!(inc.records.len(), 2);
    assert_eq!(inc.records[0], record("4711", "-K1", &[("description", "Main; contactor"), ("part", "3RT2015"), ("colour", "grey")]));
    assert_eq!(inc.records[1].foreign, "");
    assert!(device_csv("name;part\nx;y\n", "erp").is_err(), "no tag column");
}

#[test]
fn only_the_chosen_rows_are_applied() {
    let mut prj = Project::default();
    let file = incoming(vec![record("1", "-K1", &[("description", "One")]), record("2", "-K2", &[("description", "Two")]), record("", "", &[])]);
    let p = propose(&prj, &file).unwrap();
    let chosen = p.only(&BTreeSet::from(["-K2".to_string(), String::new()]));
    assert_eq!(chosen.rows.len(), 1, "the ambiguous row is never chosen");
    apply(&mut prj, &chosen);
    assert!(prj.devices.get("-K1").is_none());
    assert_eq!(prj.devices.get("-K2").unwrap().description, "Two");
    assert_eq!(prj.foreign_keys.object("erp", "1"), None);
    assert!(prj.foreign_keys.object("erp", "2").is_some());
}
