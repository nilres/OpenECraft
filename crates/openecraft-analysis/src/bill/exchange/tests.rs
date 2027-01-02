use super::*;
use crate::builtin_analysis;
use openecraft_core::exporters::missing_words::csv;
use openecraft_core::model::{Cable, DeviceData, PlacedProp, SymbolInst};
use openecraft_core::parts::Part;
use openecraft_core::{sample, xlsx};

/// Two devices that share the part `ZZ-1`, the second counting it for the whole device, and a cable of 12.5 m.
fn project() -> Project {
    let mut prj = Project::new_with_id();
    prj.parts.extend([Part { number: "ZZ-1".into(), description: "Relay; 24 V".into(), ..Default::default() }, Part { number: "ZZ-W".into(), quantity_unit: "m".into(), ..Default::default() }]);
    for (tag, count, total) in [("-K1", 2, false), ("-K2", 3, true)] {
        let id = prj.new_id();
        prj.pages[0].symbols.push(SymbolInst { id, sym: "coil".into(), tag: tag.into(), ..Default::default() });
        prj.devices.insert(tag.into(), DeviceData { parts: vec![PartRef { number: "ZZ-1".into(), count, total, ..Default::default() }], ..Default::default() });
    }
    prj.cables.push(Cable { tag: "-W1".into(), part: "ZZ-W".into(), length: 12.5, ..Default::default() });
    prj.sync_device_ids();
    prj
}

fn table(prj: &Project) -> Vec<Vec<String>> {
    rows(prj, &builtin_analysis(prj))
}

fn col(name: &str) -> usize {
    COLUMNS.iter().position(|c| *c == name).unwrap()
}

/// The row of the table that has `text` in the column `device`.
fn at<'a>(table: &'a mut [Vec<String>], device: &str) -> &'a mut Vec<String> {
    table.iter_mut().find(|r| r[col("device")] == device).unwrap()
}

fn read_back(prj: &Project, bytes: &[u8]) -> Proposal {
    propose(prj, &builtin_analysis(prj), bytes).unwrap()
}

/// The proposal of the table with `value` in the column `name` of the row of `device`.
fn with(prj: &Project, device: &str, name: &str, value: &str) -> Proposal {
    let mut t = table(prj);
    at(&mut t, device)[col(name)] = value.into();
    read_back(prj, csv(&t).as_bytes())
}

fn counts(prj: &Project) -> Vec<u32> {
    prj.devices.iter().flat_map(|(_, d)| &d.parts).map(|r| r.count).collect()
}

/// The reason of the only row that is not taken, with nothing to change.
fn skipped(p: &Proposal) -> String {
    assert!(!p.changes_anything(), "{p:?}");
    let rows: Vec<&Row> = p.rows.iter().filter(|r| r.action == Action::Ambiguous).collect();
    assert_eq!(rows.len(), 1, "{p:?}");
    rows[0].reason.clone()
}

#[test]
fn a_table_without_an_edit_changes_nothing() {
    let mut without_id = project();
    without_id.info.id.clear();
    let mut examples = vec![project(), without_id, sample::demo_project()];
    examples.extend(sample::EXAMPLES.iter().take(4).map(|e| (e.build)()));
    for prj in examples {
        let t = table(&prj);
        assert!(t.len() > 1);
        for bytes in [csv(&t).into_bytes(), xlsx::write_exact(&[("Bill".into(), t.clone())])] {
            let p = read_back(&prj, &bytes);
            assert_eq!((p.rows.len(), p.count(Action::Unchanged)), (t.len() - 1, t.len() - 1), "{:?}", p.rows.iter().find(|r| r.action != Action::Unchanged));
            let mut after = prj.clone();
            apply(&mut after, &p);
            assert!(after == prj);
        }
    }
}

#[test]
fn every_place_has_a_row_and_what_is_counted_is_marked() {
    let prj = project();
    let mut t = table(&prj);
    assert_eq!(at(&mut t, "-K1")[col("part_number")..], ["ZZ-1", "Relay; 24 V", "", "", "2", "2", "yes"]);
    assert_eq!(at(&mut t, "-K2")[col("quantity")..], ["3", "3", "yes"]);
    assert_eq!(at(&mut t, "-W1")[col("quantity")..], ["12.50", "12.50", "no"]);
    let ids: HashSet<&String> = t.iter().map(|r| &r[0]).collect();
    assert_eq!(ids.len(), t.len());
}

#[test]
fn a_part_of_two_devices_changes_only_where_it_was_edited() {
    let mut prj = project();
    let p = with(&prj, "-K2", "quantity", "7");
    assert_eq!((p.count(Action::Change), p.count(Action::Ambiguous)), (1, 0));
    let row = p.rows.iter().find(|r| r.action == Action::Change).unwrap();
    assert_eq!((row.key.as_str(), row.changes.as_slice()), ("-K2 ZZ-1", [change("quantity", "3".into(), 7)].as_slice()));
    apply(&mut prj, &p);
    assert_eq!(counts(&prj), [2, 7]);
}

/// The same part twice at a device: two rows of the preview that can be ticked one by one.
#[test]
fn the_same_part_twice_at_a_device_has_two_keys() {
    let mut prj = project();
    prj.devices.get_mut("-K1").unwrap().parts.push(PartRef { number: "ZZ-1".into(), count: 1, total: true, ..Default::default() });
    prj.sync_device_ids();
    let mut t = table(&prj);
    for r in t.iter_mut().filter(|r| r[col("device")] == "-K1") {
        r[col("quantity")] = "9".into();
    }
    let p = read_back(&prj, csv(&t).as_bytes());
    let keys: BTreeSet<String> = p.rows.iter().filter(|r| r.action == Action::Change).map(|r| r.key.clone()).collect();
    assert_eq!(keys, ["-K1 #1 ZZ-1".to_string(), "-K1 #2 ZZ-1".to_string()].into());
    apply(&mut prj, &p.only(&["-K1 #2 ZZ-1".to_string()].into()));
    assert_eq!(counts(&prj), [2, 9, 3]);
}

#[test]
fn a_file_saved_by_a_spreadsheet_is_read() {
    let prj = project();
    let mut t = table(&prj);
    let ids = [at(&mut t, "-K1")[0].clone(), at(&mut t, "-K2")[0].clone()];
    // Other order of rows and columns, one of its own, no byte order mark, names in capitals, numbers with decimals.
    let semicolons = format!("Note;QUANTITY;part_number;id\r\nmore;5,00;ZZ-1;{}\r\n;3,0;ZZ-1;{}\r\n", ids[1], ids[0]);
    let commas = format!("\u{feff}quantity,id,note,part_number\n\"5,0\",{},more,ZZ-1\n3.00,{},,ZZ-1\n", ids[1], ids[0]);
    let cells = |r: [&str; 3]| r.map(String::from).to_vec();
    let workbook = xlsx::write(&[("Sheet1".into(), vec![cells(["id", "part_number", "quantity"]), cells([&ids[1], "ZZ-1", "5"]), cells([&ids[0], "ZZ-1", "3"])])]);
    for (bytes, ignored) in [(semicolons.into_bytes(), true), (commas.into_bytes(), true), (workbook, false)] {
        let p = read_back(&prj, &bytes);
        assert_eq!((p.count(Action::Change), p.ignored.contains("note")), (2, ignored), "{p:?}");
        let mut after = prj.clone();
        apply(&mut after, &p);
        assert_eq!(counts(&after), [3, 5]);
    }
}

#[test]
fn what_cannot_be_taken_is_listed_with_the_reason() {
    let prj = project();
    for (device, value, why) in [
        ("-K1", "", "The row has no quantity"),
        ("-K1", "two", "two is not a whole number"),
        ("-K1", "2.5", "2.5 is not a whole number"),
        ("-K1", "1.000", "1.000 is not a whole number"),
        ("-K1", "-2", "-2 must not be negative"),
        ("-K1", "0", "Zero quantity requires total counting mode"),
        ("-K1", "99999999999", "Part quantity exceeds the supported range"),
        ("-W1", "20", "This quantity is counted by the program: change what it counts"),
    ] {
        assert_eq!(skipped(&with(&prj, device, "quantity", value)), why, "{value}");
    }
    assert_eq!(with(&prj, "-W1", "quantity", "12,5").count(Action::Ambiguous), 0, "as a spreadsheet writes what was counted");
    assert!(with(&prj, "-K2", "quantity", "0").changes_anything(), "counted for the whole device, it may be none");
    assert_eq!(skipped(&with(&prj, "-K1", "id", "")), "The row has no ID");
    let other = Project { info: Project::new_with_id().info, ..prj.clone() };
    for id in ["5", "ref:5", "part:ZZ-9", "é", &other.guid(prj.devices["-K1"].parts[0].id)] {
        assert!(skipped(&with(&prj, "-K1", "id", id)).starts_with("No part of a device has this ID"), "{id}");
    }
    assert_eq!(skipped(&with(&prj, "-K1", "part_number", "ZZ-0")), "The row is for the part ZZ-0, the project has ZZ-1 there");

    let mut twice = table(&prj);
    let mut again = at(&mut twice, "-K1").clone();
    again[col("quantity")] = "8".into();
    twice.push(again);
    assert!(skipped(&read_back(&prj, csv(&twice).as_bytes())).starts_with("The file has this ID more than once"));

    let formula = quantity_change(&Cell::Formula("=F2*2".into()), &prj.devices["-K1"].parts[0]);
    assert_eq!(formula.unwrap_err(), "The cell holds a formula without a value: =F2*2");

    let an = builtin_analysis(&prj);
    assert_eq!(propose(&prj, &an, b"").unwrap_err(), "The file is empty");
    assert_eq!(propose(&prj, &an, b"id;quantity\n").unwrap_err(), "The file has no column part_number");
}

/// The part was replaced or removed after the file was written, and a row is missing in the file.
#[test]
fn a_place_that_changed_since_and_a_missing_row_change_nothing() {
    let was = project();
    let mut t = table(&was);
    at(&mut t, "-K1")[col("quantity")] = "9".into();
    t.retain(|r| r[col("device")] != "-K2");
    let mut replaced = was.clone();
    replaced.devices.get_mut("-K1").unwrap().parts[0].number = "ZZ-2".into();
    assert_eq!(skipped(&read_back(&replaced, csv(&t).as_bytes())), "The row is for the part ZZ-1, the project has ZZ-2 there");
    let mut removed = was.clone();
    removed.devices.get_mut("-K1").unwrap().parts.clear();
    assert!(skipped(&read_back(&removed, csv(&t).as_bytes())).starts_with("No part of a device has this ID"));
    let mut now = was;
    let p = read_back(&now, csv(&t).as_bytes());
    apply(&mut now, &p);
    assert_eq!(counts(&now), [9, 3]);
}

/// One change the project refuses does not hold up the others.
#[test]
fn a_released_page_and_a_protected_device_keep_their_quantity() {
    let mut released = project();
    released.pages[0].symbols[0].props.push(PlacedProp { key: "device.part_count".into(), ..Default::default() });
    released.pages[0].locked = true;
    let mut protected = project();
    let id = protected.device_id("-K1").unwrap();
    protected.protection.devices.insert(id, protection::Source::Manual);
    for (mut prj, why) in [(released, "released pages"), (protected, "protected")] {
        let mut t = table(&prj);
        at(&mut t, "-K1")[col("quantity")] = "8".into();
        at(&mut t, "-K2")[col("quantity")] = "9".into();
        let p = read_back(&prj, csv(&t).as_bytes());
        assert_eq!((p.count(Action::Change), p.count(Action::Ambiguous)), (1, 1), "{p:?}");
        let left = p.rows.iter().find(|r| r.action == Action::Ambiguous).unwrap();
        assert!(left.key == "-K1 ZZ-1" && left.reason.contains(why), "{}", left.reason);
        apply(&mut prj, &p);
        assert_eq!(counts(&prj), [2, 9]);
    }
}

#[test]
fn the_position_number_belongs_to_the_part() {
    let mut prj = project();
    // Written before the parts were numbered: its empty positions take no number away.
    let before = csv(&table(&prj));
    prj.bill_numbers.numbers = [("ZZ-1".to_string(), 1), ("ZZ-W".to_string(), 2)].into();
    assert!(!read_back(&prj, before.as_bytes()).changes_anything());

    let p = with(&prj, "-K2", "position", "10");
    assert_eq!(p.rows.iter().filter(|r| r.action == Action::Change).map(|r| r.key.as_str()).collect::<Vec<_>>(), ["ZZ-1"]);
    let mut after = prj.clone();
    apply(&mut after, &p);
    assert_eq!((after.bill_numbers.numbers["ZZ-1"], counts(&after)), (10, vec![2, 3]));
    let mut after = prj.clone();
    apply(&mut after, &with(&prj, "-W1", "position", "20"));
    assert_eq!(after.bill_numbers.numbers["ZZ-W"], 20, "also of a part that is only counted");

    assert!(skipped(&with(&prj, "-K1", "position", "0")).contains("1000000"));
    assert_eq!(skipped(&with(&prj, "-K1", "position", "first")), "first is not a whole number");
    let mut t = table(&prj);
    at(&mut t, "-K1")[col("position")] = "5".into();
    at(&mut t, "-K2")[col("position")] = "6".into();
    assert_eq!(skipped(&read_back(&prj, csv(&t).as_bytes())), "The rows of the part have different position numbers: 5, 6");
}
