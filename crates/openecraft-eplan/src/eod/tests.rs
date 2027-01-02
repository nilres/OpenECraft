use super::*;
use flate2::{write::ZlibEncoder, Compression};
use std::io::Write;

const LENGTH: usize = 120;
/// Where the properties of a record start.
const AT: usize = 16;

fn zip(data: &[u8]) -> Vec<u8> {
    let mut z = ZlibEncoder::new(Vec::new(), Compression::best());
    z.write_all(data).unwrap();
    z.finish().unwrap()
}

fn prop(id: u16, value: &[u8]) -> Vec<u8> {
    [&id.to_le_bytes()[..], value].concat()
}

fn text(id: u16, t: &str) -> Vec<u8> {
    prop(id, &[t.as_bytes(), &[0]].concat())
}

/// A record of [`LENGTH`] bytes, its status and four more.
fn record(id: u32, class: u16, status: u8, body: &[u8]) -> Vec<u8> {
    let mut r = [&id.to_be_bytes()[..], &class.to_be_bytes()].concat();
    r.resize(AT, 0);
    r.extend(body);
    assert!(r.len() <= LENGTH);
    r.resize(LENGTH, 0);
    r.extend([status, 0, 0, 0, 0]);
    r
}

fn plain(id: u32, class: u16, mark: u16, props: &[u8]) -> Vec<u8> {
    record(id, class, 10, &[&mark.to_le_bytes()[..], &class.to_le_bytes(), &id.to_le_bytes(), props].concat())
}

fn packed(id: u32, class: u16, props: &[u8]) -> Vec<u8> {
    let z = zip(props);
    record(id, class, 10, &[&[1, 0, 0, 0][..], &(z.len() as u32).to_le_bytes(), &z].concat())
}

fn index() -> Vec<u8> {
    let mut x = vec![0xFE, 0x53];
    x.resize(13, 0);
    x.extend((LENGTH as u16).to_be_bytes());
    x
}

fn table(files: Vec<(&str, Vec<u8>)>) -> Table {
    let files: Files = files.into_iter().map(|(name, data)| (name.to_string(), data)).collect();
    Reader::new(&files).table("Page.eod")
}

fn value(table: &Table, id: u32, prop: u16) -> Option<Value> {
    table.get(id)?.props.as_ref()?.iter().find(|p| p.id == prop).map(|p| p.value.clone())
}

fn read(props: &[u8]) -> Option<Vec<Prop>> {
    stream::parse(props, false, &Types::bundled().usual, None, 0, STEPS)
}

#[test]
fn records_are_read_plain_packed_and_not_when_deleted() {
    let end = [0, 0];
    let deleted = record(9, 4, 0, &[]);
    let long: Vec<u8> = [text(0xEB19, "packed"), text(0xEB1A, &"a".repeat(500)), end.to_vec()].concat();
    let data = [plain(7, 4, 0xEA61, &[text(0xEB19, "X1"), end.to_vec()].concat()), packed(8, 4, &long), deleted].concat();
    let t = table(vec![("Page.eod", data), ("PAGE.EOX", index())]);
    assert_eq!((t.records.len(), t.damaged, t.unknown), (2, 0, 0));
    assert_eq!((t.records[0].class, value(&t, 7, 0xEA61)), (4, Some(Value::Ref(4, 7))));
    assert_eq!(value(&t, 7, 0xEB19), Some(Value::Text("X1".into())));
    assert_eq!(value(&t, 8, 0xEB19), Some(Value::Text("packed".into())));
    assert!(table(vec![]).records.is_empty());
}

#[test]
fn numbers_of_the_educational_version_are_turned_back() {
    let edu = |id: u16| stream::swapped(id);
    assert_eq!((edu(0xEA61), edu(edu(0xEB19))), (0xE833, 0xEB19));
    let list = [prop(edu(0xEAF6), &[]), edu(1200).to_le_bytes().to_vec(), vec![0, 0], b"S1\0".to_vec(), vec![0xFF, 0xFF, 0, 0]].concat();
    // A packed record does not tell its version: it is that of the others.
    let t = table(vec![("Page.eod", [plain(7, 4, 0xE833, &list), packed(8, 4, &list)].concat()), ("Page.eox", index())]);
    let want = Some(Value::List(vec![(1200, 0, "S1".into())]));
    assert_eq!((value(&t, 7, 0xEAF6), value(&t, 8, 0xEAF6)), (want.clone(), want.clone()));
    // Without such a record in the table it is that of the tables beside it, whatever the case of the names.
    let files: Files = [("Lib.fdb/A.eod", packed(8, 4, &list)), ("LIB.fdb/B.eod", plain(7, 4, 0xE833, &list)), ("Lib.fdb/A.eox", index()), ("Lib.fdb/B.eox", index())]
        .map(|(name, data)| (name.to_string(), data))
        .into_iter()
        .collect();
    assert_eq!(value(&Reader::new(&files).table("Lib.fdb/A.eod"), 8, 0xEAF6), want);
    // With both in one table it is not known.
    let full = plain(9, 4, 0xEA61, &[0, 0]);
    let t = table(vec![("Page.eod", [plain(7, 4, 0xE833, &list), packed(8, 4, &list), full].concat()), ("Page.eox", index())]);
    assert_eq!((t.get(8).unwrap().props.clone(), t.damaged), (None, 1));
}

#[test]
fn long_properties_go_on_in_the_blocks() {
    // Text that hardly packs.
    let mut seed = 7u32;
    let noise: String = (0..600)
        .map(|_| {
            seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
            char::from(b'!' + (seed >> 16) as u8 % 90)
        })
        .collect();
    let z = zip(&[text(0xEB19, &noise), vec![0, 0]].concat());
    let room = LENGTH - AT - 8;
    let (first, rest) = z.split_at(room + 4);
    let rec = |id: u32| {
        let mut r = record(id, 4, 10, &[&[1, 0, 0, 0][..], &(z.len() as u32).to_le_bytes(), &first[..room]].concat());
        r[LENGTH..LENGTH + 4].copy_from_slice(&first[room..]);
        r
    };
    let count = rest.len().div_ceil(BLOCK_DATA);
    let block = |id: u32, number: usize, data: &[u8]| {
        let mut b = [&[0, 5][..], &id.to_be_bytes(), &(number as u16).to_be_bytes(), &(count as u16).to_be_bytes(), &[1], data].concat();
        b.resize(BLOCK, 0);
        b
    };
    let mut blob: Vec<u8> = rest.chunks(BLOCK_DATA).enumerate().flat_map(|(i, c)| block(7, i, c)).collect();
    // A block of another table with the same id.
    blob.extend(block(7, 0, &[0x55; BLOCK_DATA]));
    let t = table(vec![("Page.eod", [rec(7), rec(8)].concat()), ("Page.eox", index()), ("Blob.eod", blob)]);
    assert_eq!(value(&t, 7, 0xEB19), Some(Value::Text(noise)));
    // Without its blocks a record is left out, not guessed.
    assert_eq!((t.get(8).unwrap().props.clone(), t.damaged), (None, 1));
}

#[test]
fn the_length_of_the_records_is_found_without_an_index() {
    let data = [plain(7, 4, 0xEA61, &[text(0xEB19, "X1"), vec![0, 0]].concat()), plain(8, 4, 0xEA61, &[0, 0])].concat();
    let t = table(vec![("Page.eod", data)]);
    assert_eq!((t.records.len(), value(&t, 7, 0xEB19)), (2, Some(Value::Text("X1".into()))));
}

#[test]
fn objects_lists_and_parts() {
    let list = |mark: u16, count: u32, values: &[u8]| [&mark.to_le_bytes()[..], &[1, 2, 3, 4, 0], &count.to_le_bytes(), values].concat();
    let numbers = |v: &[f64]| v.iter().flat_map(|x| x.to_le_bytes()).collect::<Vec<u8>>();
    let place = prop(0xED5A, &numbers(&[12.0, 34.5]));
    let object = [prop(0xEF11, &63u16.to_le_bytes()), place, vec![0xFF, 0xFF]].concat();
    let refs = [18u16.to_le_bytes().to_vec(), 5u32.to_le_bytes().to_vec()].concat();
    let corners = [prop(0xEB1E, &numbers(&[1.0, 2.0])), prop(0xEB1F, &numbers(&[3.0, 4.0]))].concat();
    let data = [
        object,
        list(TEXTS, 2, b"L1\0L2\0"),
        list(TEXTS, 1, &refs),
        list(0x0381, 2, &numbers(&[1.0, 2.0])),
        list(0x0382, 1, &numbers(&[5.0, 6.0])),
        list(0x0388, 1, &refs),
        list(0x0389, 1, &numbers(&[7.0, 8.0, 9.0])),
        vec![0xFF, 0xFF],
        corners,
        vec![0, 0],
    ]
    .concat();
    let got: Vec<Value> = read(&data).unwrap().into_iter().map(|p| p.value).collect();
    let place = Prop { id: 0xED5A, kind: Kind::Point, value: Value::Point(12.0, 34.5) };
    let want = [
        Value::Object(63, vec![place]),
        Value::Texts(vec!["L1".into(), "L2".into()]),
        Value::Refs(vec![(18, 5)]),
        Value::Numbers(0x0403_0201, vec![1.0, 2.0]),
        Value::Points(vec![(5.0, 6.0)]),
        Value::Refs(vec![(18, 5)]),
        Value::Points3(vec![[7.0, 8.0, 9.0]]),
        Value::None,
        Value::Point(1.0, 2.0),
        Value::Point(3.0, 4.0),
    ];
    assert_eq!(got, want);
}

const TEXTS: u16 = 0x0380;

#[test]
fn unknown_properties_are_found_by_what_follows() {
    let types = Types::bundled();
    let unknown = (0xE000..0xFFFF).rev().find(|id| !types.usual.contains_key(id)).unwrap();
    let data = [prop(unknown, &1234.5f64.to_le_bytes()), text(0xEB19, "X1"), vec![0, 0]].concat();
    let got = read(&data).unwrap();
    assert_eq!((got.len(), &got[1].value), (2, &Value::Text("X1".into())));
    // Damaged properties are refused and end.
    assert_eq!(read(&data[..data.len() - 6]), None);
    assert_eq!(read(&[]), None);
    // A strict class: nothing is guessed.
    let class = types::Class { kinds: [(unknown, Kind::F64)].into(), strict: true, ..Default::default() };
    let strict = |class: &types::Class| stream::parse(&data, false, &types.usual, Some(class), 0, STEPS);
    assert_eq!(strict(&class).unwrap()[0].value, Value::Float(1234.5));
    assert_eq!(strict(&types::Class { strict: true, ..Default::default() }), None);
}

#[test]
fn damaged_tables_do_not_stop_the_import() {
    let props: Vec<u8> = [text(0xEB19, "packed"), text(0xEB1A, &"a".repeat(500)), vec![0, 0]].concat();
    let good = [plain(7, 4, 0xEA61, &props[..60]), packed(8, 4, &props)].concat();
    let mut seed = 1u32;
    for _ in 0..300 {
        let mut data = good.clone();
        for _ in 0..4 {
            seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
            let at = (seed >> 8) as usize % data.len();
            data[at] = seed as u8;
        }
        data.truncate(data.len() - seed as usize % 3);
        table(vec![("Page.eod", data.clone()), ("Page.eox", index())]);
        table(vec![("Page.eod", data)]);
    }
}

/// The name of a table and its records: id, class and properties.
pub(crate) type Tables<'a> = [(&'a str, Vec<(u32, u16, Vec<u8>)>)];

/// Tables and their index files for tests of what is made of them.
pub(crate) fn files(tables: &Tables) -> Files {
    let mut out = Vec::new();
    for (name, rows) in tables {
        let length = 40 + rows.iter().map(|r| r.2.len()).max().unwrap_or_default();
        let mut data = Vec::new();
        for (id, class, props) in rows {
            let mut r = [&id.to_be_bytes()[..], &class.to_be_bytes(), &MARK, &class.to_le_bytes(), &id.to_le_bytes(), props, &[0, 0]].concat();
            r.resize(length, 0);
            r.extend([10, 0, 0, 0, 0]);
            data.extend(r);
        }
        let mut index = vec![0xFE, 0x53];
        index.resize(13, 0);
        index.extend((length as u16).to_be_bytes());
        out.extend([(format!("{name}.eod"), data), (format!("{name}.eox"), index)]);
    }
    out.into_iter().collect()
}

#[test]
fn objects_in_objects_are_read_to_a_limit() {
    let nested = |n: usize| [prop(0xEB17, &63u16.to_le_bytes()).repeat(n), vec![0xFF; 2 * n], vec![0, 0]].concat();
    let mut props = read(&nested(128)).unwrap();
    let mut depth = 0;
    while let Some(Prop { value: Value::Object(63, inner), .. }) = props.pop() {
        props = inner;
        depth += 1;
    }
    assert_eq!(depth, 128);
    assert_eq!(read(&nested(129)), None);
    assert_eq!(read(&nested(50_000)), None);
}
