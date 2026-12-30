use super::*;

#[test]
fn the_columns_come_from_the_definition() {
    let (names, id) = columns("CREATE TABLE [A b] (ID INTEGER NOT NULL PRIMARY KEY, \"x \"\"y\" VARCHAR(20, 3) DEFAULT 'a,b', -- a, note\n `primary` REAL, UNIQUE (ID, `primary`))");
    assert_eq!((names, id), (vec!["ID".to_owned(), "x \"y".to_owned(), "primary".to_owned()], Some(0)));
    let (names, id) = columns("CREATE TABLE t(a INT, b INTEGER, PRIMARY KEY(\"b\"))");
    assert_eq!((names, id), (vec!["a".to_owned(), "b".to_owned()], Some(1)));
}

#[test]
fn a_record_holds_values_of_every_kind() {
    let b = [8, 0, 1, 2, 7, 9, 15, 14, 0xff, 1, 0, 0x3f, 0xf8, 0, 0, 0, 0, 0, 0, b'k', 7];
    let v = [Value::Null, Value::Integer(-1), Value::Integer(256), Value::Real(1.5), Value::Integer(1), Value::Text(b"k".into()), Value::Blob(vec![7])];
    assert_eq!(record(&b).unwrap(), v);
    assert!(record(&b[..10]).is_err());
}

#[test]
fn a_damaged_file_is_an_error() {
    assert!(Database::open(b"SQLite", None).is_err());
    let mut file = b"SQLite format 3\0".to_vec();
    file.resize(1024, 0);
    file[16] = 2;
    assert!(Database::open(&file, None).is_err());
    // An inner page that leads to itself.
    file[100] = 5;
    file[111] = 1;
    assert!(Database::open(&file, None).is_err());
}

#[test]
fn pages_that_lead_to_each_other_end_the_reading() {
    let mut file = b"SQLite format 3\0".to_vec();
    file.resize(1024, 0);
    file[16] = 2;
    // An inner page whose hundred cells all lead to itself.
    (file[100], file[104], file[111]) = (5, 100, 1);
    for cell in 0..100 {
        file[112 + 2 * cell..114 + 2 * cell].copy_from_slice(&400u16.to_be_bytes());
    }
    file[403] = 1;
    assert!(Database::open(&file, None).is_err());
}
