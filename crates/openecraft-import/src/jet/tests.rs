use super::*;

#[test]
fn packed_and_plain_texts_are_read() {
    assert_eq!(text(b"\xff\xfeAb\x00\xac\x20\x00c"), "Ab\u{20ac}c");
    assert_eq!(text(b"A\0b\0"), "Ab");
    assert_eq!(text(b""), "");
}

#[test]
fn dates_count_from_the_end_of_1899() {
    assert_eq!(date(0.0).unwrap(), "1899-12-30");
    assert_eq!(date(60.0).unwrap(), "1900-02-28");
    assert_eq!(date(45_351.5).unwrap(), "2024-02-29 12:00:00");
    assert_eq!(date(f64::NAN), None);
}

/// A database with one table `t` (a number, a text and a yes/no) and rows given as bytes.
fn database(rows: &[Vec<u8>]) -> Vec<u8> {
    let definition = |columns: &[(u8, bool, u16, u16, &str)]| {
        let mut p = vec![0u8; 0x3f];
        p[..2].copy_from_slice(&[2, 1]);
        p[0x2d..0x2f].copy_from_slice(&(columns.len() as u16).to_le_bytes());
        for (i, &(kind, fixed, place, len, _)) in columns.iter().enumerate() {
            let mut c = [0u8; 25];
            c[0] = kind;
            c[5..7].copy_from_slice(&(i as u16).to_le_bytes());
            c[15] = fixed.into();
            c[if fixed { 21 } else { 7 }..][..2].copy_from_slice(&place.to_le_bytes());
            c[23..25].copy_from_slice(&len.to_le_bytes());
            p.extend(c);
        }
        for c in columns {
            let name: Vec<u8> = c.4.encode_utf16().flat_map(u16::to_le_bytes).collect();
            p.extend((name.len() as u16).to_le_bytes());
            p.extend(name);
        }
        p.resize(PAGE, 0);
        p
    };
    let data = |table: u32, rows: &[Vec<u8>]| {
        let mut p = vec![0u8; PAGE];
        p[..2].copy_from_slice(&[1, 1]);
        p[4..8].copy_from_slice(&table.to_le_bytes());
        p[12..14].copy_from_slice(&(rows.len() as u16).to_le_bytes());
        let mut end = PAGE;
        for (i, r) in rows.iter().enumerate() {
            p[end - r.len()..end].copy_from_slice(r);
            end -= r.len();
            p[14 + 2 * i..16 + 2 * i].copy_from_slice(&(end as u16).to_le_bytes());
        }
        p
    };
    let mut head = vec![0u8; PAGE];
    head[4..19].copy_from_slice(b"Standard Jet DB");
    head[0x14] = 1;
    let entry = row(&[4u32.to_le_bytes(), 0u32.to_le_bytes()].concat(), &[1, 0], b"t\0", 0b1111);
    let mut out = head;
    out.extend(vec![0; PAGE]);
    out.extend(definition(&[(4, true, 0, 4, "Id"), (4, true, 4, 4, "Flags"), (3, true, 8, 2, "Type"), (10, false, 0, 0, "Name")]));
    out.extend(data(2, &[entry]));
    out.extend(definition(&[(4, true, 0, 4, "n"), (10, false, 0, 0, "text"), (1, true, 0, 0, "yes")]));
    out.extend(data(4, rows));
    out
}

/// Fixed columns, one of variable length and the mask of the columns with a value.
fn row(fixed: &[u8], more: &[u8], variable: &[u8], mask: u8) -> Vec<u8> {
    let columns: u16 = if mask > 7 { 4 } else { 3 };
    let mut r = columns.to_le_bytes().to_vec();
    r.extend(fixed);
    r.extend(more);
    let start = r.len();
    r.extend(variable);
    r.extend(((start + variable.len()) as u16).to_le_bytes());
    r.extend((start as u16).to_le_bytes());
    r.extend(1u16.to_le_bytes());
    r.push(mask);
    r
}

#[test]
fn a_table_is_read_by_the_name_of_its_columns() {
    let bytes = database(&[row(&(-5i32).to_le_bytes(), &[], b"\xff\xfeabc", 0b111), row(&[0; 4], &[], b"", 0)]);
    let db = Database::open(&bytes).unwrap();
    let (rows, unread) = db.table("t").unwrap().unwrap();
    assert_eq!(json!(rows), json!([{ "n": -5, "text": "abc", "yes": true }, { "n": null, "text": null, "yes": false }]));
    assert_eq!(unread, 0);
    assert!(db.table("other").unwrap().is_none());
}

#[test]
fn damaged_rows_are_counted_and_damaged_files_refused() {
    let bytes = database(&[vec![9, 9, 9], row(&[1, 0, 0, 0], &[], b"", 0b001)]);
    let (rows, unread) = Database::open(&bytes).unwrap().table("t").unwrap().unwrap();
    assert_eq!((rows.len(), unread), (1, 1));
    assert!(Database::open(&bytes[..2 * PAGE]).is_err());
    assert!(Database::open(&bytes[..3 * PAGE]).unwrap().table("t").unwrap().is_none());
    let mut newer = bytes;
    newer[0x14] = 2;
    assert!(Database::open(&newer).is_err());
}
