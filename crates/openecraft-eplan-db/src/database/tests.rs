use super::*;
use crate::testing::{backup, database, field, files, object, text, Row};

/// Two pages, the second packed, a deleted one, and a long record that goes on in `Blob`.
fn rows() -> Vec<Row> {
    let long: String = (0..4000u32).map(|i| char::from(b'a' + (i.wrapping_mul(2_654_435_761) >> 27) as u8 % 26)).collect();
    vec![
        Row::new(4, 1, field(10, &text("de_DE@Pumpe;en_US@Pump"))),
        Row { packed: true, ..Row::new(4, 2, [field(5, &7u16.to_le_bytes()), field(2, &object(20, 9))].concat()) },
        Row { deleted: true, ..Row::new(4, 3, field(10, &text("old"))) },
        Row { packed: true, ..Row::new(4, 4, field(10, &text(&long))) },
    ]
}

#[test]
fn records_are_read_plain_packed_and_continued() {
    let mut list = database("", 300, &[("Page", rows()), ("Form", Vec::new())]);
    list.extend(database("IEC.sdb/", 200, &[("Symbol", vec![Row::new(20, 9, field(3, &[1]))])]));
    let files = files(list);
    assert_eq!(databases(&files), ["", "IEC.sdb"]);
    let db = Database::open(&files, "").unwrap();
    assert_eq!(db.tables().unwrap(), [("Page".to_string(), 3), ("Form".to_string(), 0)]);
    let pages = db.records("Page").unwrap();
    assert_eq!(pages.iter().map(|r| r.id).collect::<Vec<_>>(), [1, 2, 4].map(|number| ObjectId { kind: 4, number }), "the deleted one is left out");
    assert!(pages.iter().all(|r| r.stopped.is_none()));
    assert_eq!(pages[0].get(60010), Some(&Value::Text("de_DE@Pumpe;en_US@Pump".into())));
    assert_eq!((pages[1].get(60005), pages[1].get(60002)), (Some(&Value::Whole(7)), Some(&Value::Object(ObjectId { kind: 20, number: 9 }))));
    assert!(matches!(pages[2].get(60010), Some(Value::Text(t)) if t.len() == 4000));
    assert!(db.records("Form").unwrap().is_empty() && db.records("Nothing").unwrap().is_empty());
    let library = Database::open(&files, "IEC.sdb").unwrap();
    assert_eq!(library.records("Symbol").unwrap()[0].get(60003), Some(&Value::Whole(1)));
}

#[test]
fn a_long_list_that_is_not_packed_goes_on_in_blob() {
    let row = || Row { continued: true, ..Row::new(4, 1, [field(10, &text(&"x".repeat(500))), field(5, &[3, 0])].concat()) };
    let list = database("", 100, &[("Page", vec![row()])]);
    let read = |list: Vec<(String, Vec<u8>)>| Database::open(&files(list), "").unwrap().records("Page").map(|mut r| r.remove(0));
    let whole = read(list.clone()).unwrap();
    assert_eq!((whole.get(60005), &whole.stopped), (Some(&Value::Whole(3)), &None));
    // Without its last part the list has no end, which is told.
    let mut cut = list;
    let blob = &mut cut.iter_mut().find(|f| f.0 == "Blob.eod").unwrap().1;
    let last = blob.chunks_exact_mut(256).filter(|s| s[..6] == [0, 1, 0, 0, 0, 1]).last().unwrap();
    last[255] = 0;
    assert!(read(cut).unwrap().stopped.is_some());
}

/// What does not fit its own description is refused, never read in part.
#[test]
fn a_damaged_database_is_refused_with_the_name_of_the_table() {
    let good = database("", 300, &[("Page", rows())]);
    let with = |name: &str, change: &dyn Fn(&mut Vec<u8>)| {
        let mut list = good.clone();
        change(&mut list.iter_mut().find(|f| f.0 == name).unwrap().1);
        let files = files(list);
        let db = Database::open(&files, "")?;
        db.records("Page").map(|r| r.len())
    };
    assert_eq!(with("Page.eod", &|_| {}), Ok(3));
    for (name, change) in [
        ("Page.eod", &(|d: &mut Vec<u8>| { d.pop(); }) as &dyn Fn(&mut Vec<u8>)),
        ("Page.eod", &|d| d[300] = 5),
        ("Page.eod", &|d| d[3] = 9),
        ("Page.eod", &|d| d[305 + 40] ^= 0xFF),
        ("Page.eox", &|d| d[0] = 0),
        ("Page.eox", &|d| d.truncate(20)),
    ] {
        let why = with(name, change).unwrap_err();
        assert!(why.contains("Page"), "{why}");
    }
    assert!(with("Blob.eod", &|d| d.iter_mut().for_each(|b| if *b != 0x0A { *b = 0 })).is_err());
    let mut without = good.clone();
    without.retain(|f| f.0 != "Page.eox");
    assert!(Database::open(&files(without), "").unwrap().records("Page").is_err());
}

/// Any one byte changed anywhere gives a result or an error, never a panic.
#[test]
fn no_changed_byte_makes_the_reader_panic() {
    let good = database("", 300, &[("Page", rows())]);
    for k in 0..good.len() {
        for at in (0..good[k].1.len()).step_by(7) {
            for value in [0, 0x7F, 0xFF] {
                let mut list = good.clone();
                list[k].1[at] = value;
                let files = Files::for_tests(list);
                if let Ok(db) = Database::open(&files, "") {
                    let _ = (db.tables(), db.records("Page"));
                }
            }
        }
    }
}

#[test]
fn a_backup_without_a_database_is_refused() {
    assert!(Files::from_backup(&backup(&[("readme.txt".into(), b"x".to_vec())])).is_err());
}

/// Every single list is small enough; together they are not.
#[test]
fn the_lists_of_a_database_have_a_limit_together() {
    let files = files(database("", 300, &[("Page", rows())]));
    let open = || Database::open(&files, "").unwrap();
    assert!(open().records("Page").is_ok());
    let why = open().limited(4050).records("Page").unwrap_err();
    assert!(why.contains("MB"), "{why}");
}
