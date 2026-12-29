//! Small databases for tests, built field by field.

use crate::schema::{DIRECTORY, FIRST_FIELD};
use crate::Files;

/// The fields a test database knows: number behind [`FIRST_FIELD`] and type.
pub const FIELDS: [(u16, u8); 18] = [(1, 14), (2, 15), (3, 1), (4, 2), (5, 3), (6, 4), (7, 6), (8, 7), (9, 19), (10, 9), (11, 12), (12, 18), (13, 24), (14, 20), (15, 10), (16, 8), (17, 13), (18, 25)];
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
    directory.extend(200u32.to_le_bytes());
    for n in 0..200u16 {
        let kind = FIELDS.iter().find(|f| f.0 == n).map_or(127, |f| f.1);
        directory.extend([kind, 0, 0, 0, 0xFF, 0xFF, 0xFF, 0xFF]);
    }
    blob.extend(own(DIRECTORY, &directory));
    put("Blob", table(255, &blob, false));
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
