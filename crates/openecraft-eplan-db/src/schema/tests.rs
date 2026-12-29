use super::*;

fn directory(types: &[u8]) -> Vec<u8> {
    let mut d = [&[0u8; 8][..], &2u32.to_le_bytes(), b"Blob\0Page\0", &[9; 6], &(types.len() as u32).to_le_bytes()].concat();
    for t in types {
        d.extend([*t, 0, 0, 0, 1, 0, 0, 0]);
    }
    d
}

fn columns(list: &[(u8, u32, u16)]) -> BTreeMap<u16, Columns> {
    [(1, Columns(list.to_vec()))].into()
}

#[test]
fn the_directory_is_found_by_its_count_and_agrees_with_the_columns() {
    let mut types = vec![NO_FIELD; 150];
    (types[1], types[2]) = (14, 9);
    let data = directory(&types);
    let read = |c: &[(u8, u32, u16)]| Directory::read(&data, &columns(c));
    let d = read(&[(14, 6, 60001), (17, 64, 60002), (3, 2, 60005)]).unwrap();
    assert_eq!((d.tables.as_slice(), d.type_of(60001), d.type_of(60005), d.type_of(500)), (&["Blob".to_string(), "Page".into()][..], Some(14), None, None));
    assert!(read(&[(4, 4, 60001)]).is_none(), "another type than the column has");
    types[7] = 90;
    assert!(Directory::read(&directory(&types), &BTreeMap::new()).is_none(), "a type there is not");
    assert!(Directory::read(&data[..60], &BTreeMap::new()).is_none());
}

#[test]
fn columns_give_the_width_of_the_fixed_part() {
    let data = [&2u16.to_le_bytes()[..], &[0; 6], &2u32.to_le_bytes(), &[14, 6, 0, 0, 0, 0x61, 0xEA], &[3, 2, 0, 0, 0, 0x68, 0xEA]].concat();
    let c = Columns::read(&data).unwrap();
    assert_eq!((c.width(), c.0[1]), (8, (3, 2, 60008)));
    assert!(Columns::read(&data[..20]).is_none());
}
