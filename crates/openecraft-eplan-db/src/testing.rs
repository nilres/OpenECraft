//! Small databases for tests, built field by field.

use crate::schema::{DIRECTORY, FIRST_FIELD};
use crate::Files;

/// The fields a test database knows: number behind [`FIRST_FIELD`] and type.
pub const FIELDS: [(u16, u8); 54] = [(1, 14), (2, 15), (3, 1), (4, 2), (5, 3), (6, 4), (7, 6), (8, 7), (9, 19), (10, 9), (11, 12), (12, 18), (13, 24), (14, 20), (15, 10), (16, 8), (17, 13), (18, 25), (19, 5),
    // Those of a project, with their numbers and types there.
    (47, 2), (81, 3), (82, 9), (83, 6), (84, 15), (133, 9), (150, 12), (185, 9), (241, 9), (242, 3), (401, 15), (531, 7), (532, 7), (761, 13), (762, 7), (821, 15), (822, 2), (823, 13), (861, 3), (862, 7),
    (863, 2), (902, 9), (982, 15), (984, 15), (986, 15), (1101, 10), (1102, 10), (1201, 13), (1261, 3), (1262, 3), (1263, 2), (1381, 3), (1671, 9), (5503, 9), (5522, 9)];
/// The number of fields the directory describes.
const DESCRIBED: u16 = 5600;
/// The columns behind the number and type of every record.
const WIDTH: usize = 6;

pub fn object(kind: u16, number: u32) -> Vec<u8> {
    [&kind.to_le_bytes()[..], &number.to_le_bytes()].concat()
}

/// A field of a list.
pub fn field(number: u16, value: &[u8]) -> Vec<u8> {
    [&(FIRST_FIELD + number).to_le_bytes()[..], value].concat()
}

pub fn text(t: &str) -> Vec<u8> {
    [t.as_bytes(), &[0]].concat()
}

/// A record of a test table: its number, its type and the fields behind its own id.
pub struct Row {
    pub number: u32,
    pub kind: u16,
    pub fields: Vec<u8>,
    pub packed: bool,
    /// Not packed, and going on in `Blob`.
    pub continued: bool,
    pub deleted: bool,
}

impl Row {
    pub fn new(kind: u16, number: u32, fields: Vec<u8>) -> Row {
        Row { number, kind, fields, packed: false, continued: false, deleted: false }
    }

    pub fn list(&self) -> Vec<u8> {
        [&[0xFF, 0xFF], &field(1, &object(self.kind, self.number))[..], &self.fields, &[0xFF, 0xFF, 0, 0]].concat()
    }
}

/// The index and the data file of a table; `tail`: four bytes stand behind the mark of a record.
pub fn table(record: usize, rows: &[(Vec<u8>, bool)], tail: bool) -> (Vec<u8>, Vec<u8>) {
    let mut index = vec![0u8; 64];
    index[..2].copy_from_slice(&[0xFE, 0x53]);
    index[13..15].copy_from_slice(&(record as u16).to_be_bytes());
    index[33..37].copy_from_slice(&(rows.len() as u32).to_be_bytes());
    let mut data = Vec::new();
    for (row, deleted) in rows {
        assert!(row.len() <= record, "a row of {} bytes", row.len());
        data.extend(row);
        data.resize(data.len() + record - row.len(), 0);
        data.push(if *deleted { 0 } else { 0x0A });
        data.extend(vec![0; if tail { 4 } else { 0 }]);
    }
    if rows.is_empty() {
        data.push(0);
    }
    (index, data)
}

fn zlib(data: &[u8]) -> Vec<u8> {
    miniz_oxide::deflate::compress_to_vec_zlib(data, 6)
}

/// The rows of `Blob` that hold `data` for the table `code` and the record `number`.
fn parts(code: u16, number: u32, data: &[u8]) -> Vec<(Vec<u8>, bool)> {
    let chunks: Vec<&[u8]> = data.chunks(244).collect();
    let count = chunks.len() as u16;
    chunks.into_iter().enumerate().map(|(i, c)| ([&code.to_be_bytes()[..], &number.to_be_bytes(), &(i as u16).to_be_bytes(), &count.to_be_bytes(), &[1], c].concat(), false)).collect()
}

fn own(code: u16, data: &[u8]) -> Vec<(Vec<u8>, bool)> {
    let packed = zlib(data);
    parts(code, 0, &[&(data.len() as u32).to_le_bytes()[..], &(packed.len() as u32).to_le_bytes(), &packed].concat())
}

/// The files of a database in `folder` (with a slash at its end, or empty) with `tables`, each with records of `record` bytes.
pub fn database(folder: &str, record: usize, tables: &[(&str, Vec<Row>)]) -> Vec<(String, Vec<u8>)> {
    let mut files = Vec::new();
    let mut put = |name: &str, (index, data): (Vec<u8>, Vec<u8>)| files.extend([(format!("{folder}{name}.eox"), index), (format!("{folder}{name}.eod"), data)]);
    let mut blob = Vec::new();
    let mut names = b"Blob\0".to_vec();
    for (i, (name, rows)) in tables.iter().enumerate() {
        let code = i as u16 + 1;
        names.extend(text(name));
        let mut columns = [1u16.to_le_bytes(), [0; 2], [1, 0]].concat();
        columns.extend(1u32.to_le_bytes());
        columns.extend([&[14u8][..], &(WIDTH as u32).to_le_bytes(), &(FIRST_FIELD + 1).to_le_bytes()].concat());
        blob.extend(own(code, &columns));
        let mut out = Vec::new();
        for r in rows {
            let mut slot = [&r.number.to_be_bytes()[..], &r.kind.to_be_bytes(), &[0]].concat();
            if r.packed {
                let packed = zlib(&r.list());
                let room = record - slot.len() - 10;
                let (here, rest) = packed.split_at(packed.len().min(room));
                slot.extend(if rest.is_empty() { 2u16 } else { 1 }.to_be_bytes());
                slot.extend((r.list().len() as u32 + 100).to_le_bytes());
                slot.extend((packed.len() as u32).to_le_bytes());
                slot.extend(here);
                if !rest.is_empty() {
                    blob.extend(parts(code, r.number, rest));
                }
            } else if r.continued {
                slot.extend(3u16.to_be_bytes());
                let list = r.list();
                let (here, rest) = list[2..].split_at(record - slot.len());
                slot.extend(here);
                blob.extend(parts(code, r.number, rest).into_iter().map(|(mut p, d)| {
                    p[8..10].copy_from_slice(&[0xFF, 0xFF]);
                    (p, d)
                }));
            } else {
                slot.extend(r.list());
            }
            out.push((slot, r.deleted));
        }
        put(name, table(record, &out, folder.is_empty()));
    }
    let mut directory = [&[0u8; 8][..], &(tables.len() as u32 + 1).to_le_bytes(), &names, &[7, 0, 0, 0]].concat();
    directory.extend(u32::from(DESCRIBED).to_le_bytes());
    for n in 0..DESCRIBED {
        let kind = FIELDS.iter().find(|f| f.0 == n).map_or(127, |f| f.1);
        directory.extend([kind, 0, 0, 0, 0xFF, 0xFF, 0xFF, 0xFF]);
    }
    blob.extend(own(DIRECTORY, &directory));
    put("Blob", table(255, &blob, false));
    files
}

/// A set of properties, each with its id and text.
pub fn properties(number: u16, set: &[(u16, &str)]) -> Vec<u8> {
    let mut out = field(number, &[]);
    set.iter().for_each(|(id, t)| out.extend([&id.to_le_bytes()[..], &[0, 0], &text(t)].concat()));
    out.extend([0xFF, 0xFF]);
    out
}

/// An object of the type `kind` inside a record.
pub fn inside(number: u16, kind: u16, fields: &[Vec<u8>]) -> Vec<u8> {
    [field(number, &kind.to_le_bytes()), fields.concat(), vec![0xFF, 0xFF]].concat()
}

pub fn point(number: u16, x: f64, y: f64) -> Vec<u8> {
    field(number, &[x.to_le_bytes(), y.to_le_bytes()].concat())
}

/// Several texts in one field, as a long list.
pub fn texts(number: u16, list: &[&str]) -> Vec<u8> {
    let values = [(list.len() as u32).to_le_bytes().to_vec(), list.iter().flat_map(|t| text(t)).collect()].concat();
    let [low, high] = number.to_le_bytes();
    [&(896 + u16::from(high)).to_le_bytes()[..], &[low], &(values.len() as u32).to_le_bytes(), &values].concat()
}

/// A project with two pages, which stand in the wrong order: page 2 and page 1, on the sheet `F1` of the settings. Page 1
/// has two lamps above each other and a terminal of four connection points, drawn with the symbol 20 of the library `LIB`,
/// which draws two; and a lamp of a symbol the library does not have.
pub fn project() -> Vec<(String, Vec<u8>)> {
    let number = |n: u16, v: u16| field(n, &v.to_le_bytes());
    let named = |n: u16, t: &str| field(n, &text(t));
    let page = |id, no: &str, title: &str| Row::new(4, id, [named(1101, no), field(982, &object(6, 1)), properties(11, &[(11011, title)])].concat());
    let placed = |id, symbol: u16, letter: &str, x: f64, y: f64, more: Vec<u8>| {
        let place = [field(401, &object(4, 9)), number(1261, 1), number(1262, symbol)].concat();
        Row::new(17, id, [place, more, properties(150, &[(20013, letter), (20014, "1")]), inside(1201, 40, &[point(762, x, y)])].concat())
    };
    let two = || [named(185, "x1"), named(185, "x2")].concat();
    let terminal = [texts(185, &["1", "2", "", ""]), number(1381, 100), properties(11, &[(20030, "7")])].concat();
    let mut files = database(
        "",
        900,
        &[
            ("Location", vec![Row::new(6, 1, [number(81, 1101), named(82, "F1"), field(83, &1f64.to_le_bytes()), field(84, &object(6, 2))].concat()), Row::new(6, 2, [number(81, 1100), named(82, "A")].concat())]),
            ("Function", vec![placed(1, 20, "P", 100.0, 200.0, two()), placed(2, 20, "Q", 100.0, 150.0, two()), placed(3, 20, "X", 200.0, 100.0, terminal), placed(4, 21, "R", 300.0, 100.0, two())]),
            ("Page", vec![page(8, "2", "Second"), page(9, "1", "First & <last>")]),
            ("Instance", vec![Row::new(31, 1, [field(401, &object(4, 9)), point(531, 10.0, 20.0), point(532, 30.0, 20.0)].concat())]),
            ("Article", vec![Row::new(117, 1, properties(11, &[(22001, "ACME.1"), (22007, "ACME")]))]),
            ("Form", vec![Row::new(21, 1, [named(902, "F1"), properties(11, &[(12033, "420"), (12034, "297")])].concat())]),
            ("Project", vec![Row::new(14, 1, named(133, "Plant@17"))]),
        ],
    );
    let drawn = |id, y: f64| inside(823, 48, &[number(861, id), point(862, 0.0, y), field(863, &[if y > 0.0 { 1 } else { 4 }])]);
    files.extend(database(
        "LIB.sdb/",
        400,
        &[
            ("Symbol", vec![Row::new(20, 5, [number(242, 20), named(241, "Lamp")].concat()), Row::new(20, 6, [number(242, 22), named(241, "Unused")].concat())]),
            ("Variant", vec![Row::new(45, 2, [field(821, &object(20, 5)), field(822, &[2])].concat()), Row::new(45, 1, [field(821, &object(20, 5)), drawn(0, 4.0), drawn(1, -4.0)].concat())]),
            ("Instance", vec![Row::new(31, 1, [field(401, &object(45, 1)), point(531, 0.0, 4.0), point(532, 0.0, -4.0)].concat())]),
        ],
    ));
    let setting = |id, name: &str, value: Vec<u8>| Row::new(60000, id, [named(5503, name), value].concat());
    let libraries = setting(1, "TrDMProject.EmbeddedMasterDataLibraries.SymbolLibs", texts(5522, &["SPECIAL", "LIB", ""]));
    files.extend(database("Settings.xdb/", 300, &[("Setting", vec![libraries, setting(2, "TrDMProject.Frame", named(5522, "F1"))])]));
    files
}

/// A backup of `files`.
pub fn backup(files: &[(String, Vec<u8>)]) -> Vec<u8> {
    let mut w = sevenz_rust2::ArchiveWriter::new(std::io::Cursor::new(Vec::new())).unwrap();
    for (name, data) in files {
        w.push_archive_entry(sevenz_rust2::ArchiveEntry::new_file(name), Some(&data[..])).unwrap();
    }
    w.finish().unwrap().into_inner()
}

pub fn files(list: Vec<(String, Vec<u8>)>) -> Files {
    Files::from_backup(&backup(&list)).unwrap()
}
