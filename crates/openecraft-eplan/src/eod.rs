//! The tables of a project (`.eod`): records of a fixed length with the id and the class of an object and its
//! properties, packed or not. Properties that do not fit in the record continue in `Blob.eod` of the same folder.

mod stream;
#[cfg(test)]
mod tests;
#[cfg(test)]
pub(crate) use tests::{files, Tables};
mod types;

pub use stream::{Kind, Prop, Value};
pub use types::Kinds;

use crate::archive::{folder_of, Files};
use flate2::{Decompress, FlushDecompress, Status};
use std::collections::{BTreeMap, HashMap};
use types::Types;

/// Texts in the definitions of functions that are something else elsewhere.
const DEFINITION_TEXTS: [u16; 2] = [0xEE71, 0xEE72];
/// Marks the properties of a record that are not packed; the educational version writes the other one.
const MARK: [u8; 2] = 0xEA61u16.to_le_bytes();
const MARK_EDU: [u8; 2] = stream::swapped(0xEA61).to_le_bytes();
/// Most the properties of one record unpack to.
const MAX_STREAM: usize = 64 << 20;
/// Blocks of `Blob.eod`: their length and the bytes of a record in them.
const BLOCK: usize = 256;
const BLOCK_DATA: usize = 244;
/// Ways to put the blocks of a record together that are tried.
const MAX_WAYS: usize = 64;
/// Steps to find the types of the properties of a record; long records get one for each of their bytes.
const STEPS: usize = 50_000;
const DRAWING_STEPS: usize = 20_000;

/// An object of a table.
#[derive(Clone, Debug, PartialEq)]
pub struct Record {
    pub id: u32,
    pub class: u16,
    /// `None`: they cannot be read.
    pub props: Option<Vec<Prop>>,
}

/// The objects of a table in the order of the file.
#[derive(Clone, Debug, Default)]
pub struct Table {
    pub records: Vec<Record>,
    by_id: HashMap<u32, usize>,
    /// Records without properties: the packed data is damaged or its rest is missing.
    pub damaged: usize,
    /// Records whose properties have an unknown structure.
    pub unknown: usize,
}

impl Table {
    pub fn get(&self, id: u32) -> Option<&Record> {
        self.by_id.get(&id).map(|&i| &self.records[i])
    }

    pub(crate) fn add(&mut self, record: Record) {
        match self.by_id.get(&record.id) {
            Some(&i) => self.records[i] = record,
            None => {
                self.by_id.insert(record.id, self.records.len());
                self.records.push(record);
            }
        }
    }
}

/// Where the records of a table are and what is where in them.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Layout {
    length: usize,
    /// Properties that are not packed; the packed ones start 8 bytes behind.
    plain: usize,
    /// A byte that is 0 in deleted records.
    status: Option<usize>,
}

/// An object whose properties are not read yet.
#[derive(Clone, Debug)]
pub struct Stored<'a> {
    pub id: u32,
    pub class: u16,
    stream: Option<std::borrow::Cow<'a, [u8]>>,
    plain: bool,
    edu: bool,
}

impl Stored<'_> {
    /// The properties as bytes; `None`: they are damaged.
    pub fn bytes(&self) -> Option<&[u8]> {
        self.stream.as_deref()
    }

    /// The bytes that stand for a property in this object.
    pub fn number(&self, property: u16) -> [u8; 2] {
        if self.edu { stream::swapped(property) } else { property }.to_le_bytes()
    }
}

type Blocks = HashMap<u32, Vec<(usize, usize, Vec<u8>)>>;

/// The kinds properties have in most tables.
pub(crate) fn usual_kinds() -> Kinds {
    Types::bundled().usual
}

/// Reads tables from the files of a project.
pub struct Reader<'a> {
    files: &'a Files,
    types: Types,
    /// `Blob.eod` of each folder: for each object the number of its blocks, the number of the block and its data.
    blocks: HashMap<String, Blocks>,
    /// Whether the tables of a folder were written by the educational version; `None`: some were.
    edu: HashMap<String, Option<bool>>,
}

impl<'a> Reader<'a> {
    pub fn new(files: &'a Files) -> Reader<'a> {
        Reader { files, types: Types::bundled(), blocks: HashMap::new(), edu: HashMap::new() }
    }

    /// Reads these properties always as these kinds.
    pub fn with_kinds(mut self, kinds: &Kinds) -> Reader<'a> {
        self.types.usual.extend(kinds);
        self.types.certain.extend(kinds);
        self
    }

    /// The table of this path; empty when there is no such file.
    pub fn table(&mut self, path: &str) -> Table {
        if let Some(table) = self.files.exported_table(path) {
            return table.clone();
        }
        let mut table = Table::default();
        for raw in self.stored(path) {
            let props = self.props(path, &raw);
            match raw.stream {
                None => table.damaged += 1,
                Some(_) => table.unknown += usize::from(props.is_none()),
            }
            table.add(Record { id: raw.id, class: raw.class, props });
        }
        table
    }

    /// The properties of a record: with the types seen most often in projects, otherwise with those that are certain.
    pub fn props(&self, path: &str, raw: &Stored) -> Option<Vec<Prop>> {
        let bytes = raw.bytes()?;
        let class = self.types.class(&path.rsplit('/').next().unwrap_or_default().to_lowercase(), raw.class);
        let (tail, strict) = (if raw.plain { 8 } else { 0 }, class.is_some_and(|c| c.strict));
        stream::parse(bytes, raw.edu, &self.types.usual, class, tail, STEPS)
            .or_else(|| stream::parse(bytes, raw.edu, &self.types.certain, class.filter(|_| strict), tail, STEPS))
    }

    /// A table of drawings. The kind of a property is the one found most often in the table, starting with those that are
    /// certain; where it does not fit the others are tried.
    pub fn drawings(&mut self, path: &str, kinds: &Kinds) -> Table {
        if let Some(table) = self.files.exported_table(path) {
            return table.clone();
        }
        let mut certain = self.types.certain.clone();
        certain.extend(kinds);
        let all = self.stored(path);
        let read = |raw: &Stored, kinds: &Kinds| stream::parse_loose(raw.bytes()?, raw.edu, kinds, if raw.plain { 8 } else { 0 }, DRAWING_STEPS);
        let mut votes: HashMap<u16, Vec<(Kind, usize)>> = HashMap::new();
        for (id, kind) in all.iter().filter_map(|raw| read(raw, &certain)).flat_map(|r| r.1) {
            let votes = votes.entry(id).or_default();
            match votes.iter_mut().find(|v| v.0 == kind) {
                Some(v) => v.1 += 1,
                None => votes.push((kind, 1)),
            }
        }
        let mut most = certain.clone();
        // Of those found as often the first one.
        most.extend(votes.into_iter().filter_map(|(id, v)| Some((id, v.iter().rev().max_by_key(|v| v.1)?.0))));
        let mut table = Table::default();
        for raw in all {
            let props = read(&raw, &most).or_else(|| read(&raw, &certain)).map(|r| r.0);
            table.unknown += usize::from(props.is_none());
            table.add(Record { id: raw.id, class: raw.class, props });
        }
        table
    }

    /// The definitions of functions of the project: here the kinds of a class come before the usual ones.
    pub fn definitions(&mut self, path: &str) -> Table {
        let mut table = Table::default();
        for raw in self.stored(path) {
            let mut kinds = self.types.usual.clone();
            kinds.extend(DEFINITION_TEXTS.map(|id| (id, Kind::Text)));
            let usual = kinds.clone();
            kinds.extend(self.types.class("fctdeflib.fdb/fctdef.eod", raw.class).into_iter().flat_map(|c| &c.kinds));
            let read = |kinds: &Kinds| stream::parse(raw.bytes()?, raw.edu, kinds, None, if raw.plain { 8 } else { 0 }, STEPS);
            let props = read(&kinds).or_else(|| read(&usual));
            table.unknown += usize::from(props.is_none());
            table.records.push(Record { id: raw.id, class: raw.class, props });
        }
        table
    }

    /// The objects of a table without reading their properties.
    pub fn stored(&mut self, path: &str) -> Vec<Stored<'a>> {
        let files = self.files;
        let path = path.to_lowercase();
        let path = path.as_str();
        let Some(data) = files.get(path) else { return Vec::new() };
        let Some(layout) = layout(files, path, data) else { return Vec::new() };
        let folder = folder_of(path);
        let packed_edu = self.packed_edu(marks(data, layout), folder);
        let mut out = Vec::new();
        for r in valid(data, layout) {
            let (id, class) = head(r);
            let mark = plain_mark(r, layout.plain);
            if let Some(mark) = mark {
                out.push(Stored { id, class, stream: Some(r[layout.plain..].into()), plain: true, edu: mark == MARK_EDU });
                continue;
            }
            // Packed data does not tell its version: with both in one table it is not known.
            let stream = self.packed(folder, id, r, layout.plain + 8).filter(|_| packed_edu.is_some());
            out.push(Stored { id, class, stream: stream.map(Into::into), plain: false, edu: packed_edu == Some(true) });
        }
        out
    }

    /// Whether the packed records of a table were written by the educational version: like the others of the table,
    /// otherwise like those of the folder.
    fn packed_edu(&mut self, marks: (usize, usize), folder: &str) -> Option<bool> {
        let of = |(full, edu): (usize, usize)| match (full > 0, edu > 0) {
            (true, true) => None,
            (_, edu) => Some(edu),
        };
        if marks != (0, 0) {
            return of(marks);
        }
        if let Some(&edu) = self.edu.get(folder) {
            return edu;
        }
        let mut sum = (0, 0);
        for path in self.files.in_folder(folder).filter(|p| p.ends_with(".eod")) {
            let data = self.files.get(path).unwrap_or_default();
            if let Some(layout) = layout(self.files, path, data) {
                let m = self::marks(data, layout);
                sum = (sum.0 + m.0, sum.1 + m.1);
            }
        }
        self.edu.insert(folder.to_string(), of(sum));
        of(sum)
    }

    /// The packed properties that start at `at`.
    fn packed(&mut self, folder: &str, id: u32, r: &[u8], at: usize) -> Option<Vec<u8>> {
        let length = u32::from_le_bytes(r.get(at - 4..at)?.try_into().ok()?) as usize;
        let part = r.get(at..r.len().min(at.saturating_add(length)))?;
        match inflate(part) {
            Ok(out) => Some(out),
            Err(TooLarge(true)) => None,
            Err(_) => self.continued(folder, id, r, at),
        }
    }

    /// Properties that do not fit in the record: the check sum of the packed data tells which blocks belong to it.
    fn continued(&mut self, folder: &str, id: u32, r: &[u8], at: usize) -> Option<Vec<u8>> {
        if !self.blocks.contains_key(folder) {
            let path = if folder.is_empty() { "blob.eod".to_string() } else { format!("{folder}/blob.eod") };
            self.blocks.insert(folder.to_string(), blocks(self.files.get(&path).unwrap_or_default()));
        }
        // The blocks by their count, then by their number.
        let mut groups: BTreeMap<usize, BTreeMap<usize, Vec<&[u8]>>> = BTreeMap::new();
        for (count, number, data) in self.blocks[folder].get(&id)? {
            groups.entry(*count).or_default().entry(*number).or_default().push(data);
        }
        for end in [1, 5] {
            let part = r.get(at..r.len().checked_sub(end)?)?;
            for (count, group) in &groups {
                if group.len() != *count {
                    continue;
                }
                let choices: Vec<&Vec<&[u8]>> = group.values().collect();
                let ways = choices.iter().try_fold(1usize, |n, c| n.checked_mul(c.len())).unwrap_or(MAX_WAYS).min(MAX_WAYS);
                for mut way in 0..ways {
                    // The last block changes first.
                    let mut picked = vec![0; choices.len()];
                    for (i, c) in choices.iter().enumerate().rev() {
                        picked[i] = way % c.len();
                        way /= c.len();
                    }
                    let mut whole = part.to_vec();
                    choices.iter().zip(&picked).for_each(|(c, &i)| whole.extend_from_slice(c[i]));
                    if let Ok(out) = inflate(&whole) {
                        return Some(out);
                    }
                }
            }
        }
        None
    }
}

/// Id and class of a record.
fn head(r: &[u8]) -> (u32, u16) {
    (u32::from_be_bytes([r[0], r[1], r[2], r[3]]), u16::from_be_bytes([r[4], r[5]]))
}

/// The mark in front of properties that are not packed, followed by class and id.
fn plain_mark(r: &[u8], at: usize) -> Option<[u8; 2]> {
    let m = r.get(at..at + 8)?;
    let same = m[2..] == [r[5], r[4], r[3], r[2], r[1], r[0]];
    [MARK, MARK_EDU].into_iter().find(|k| same && m[..2] == *k)
}

/// The records that are not deleted.
fn valid(data: &[u8], layout: Layout) -> impl Iterator<Item = &[u8]> {
    data.chunks_exact(layout.length).filter(move |r| layout.status.is_none_or(|s| r[s] != 0))
}

/// How many records that are not packed were written by the full and by the educational version.
fn marks(data: &[u8], layout: Layout) -> (usize, usize) {
    valid(data, layout).fold((0, 0), |(full, edu), r| match plain_mark(r, layout.plain) {
        Some(MARK) => (full + 1, edu),
        Some(_) => (full, edu + 1),
        None => (full, edu),
    })
}

/// Length of the records from the index file of the same name (`.eox`).
pub(crate) fn stated_length(files: &Files, path: &str) -> Option<usize> {
    let head = files.get(&format!("{}.eox", path.strip_suffix(".eod").or_else(|| path.strip_suffix(".EOD")).unwrap_or(path)))?;
    (head.len() >= 15 && head.starts_with(&[0xFE, 0x53])).then(|| usize::from(u16::from_be_bytes([head[13], head[14]])) + 5)
}

/// Start of a packed stream; most have the first one.
const PACKED: [[u8; 2]; 4] = [[0x78, 0xDA], [0x78, 0x9C], [0x78, 0x01], [0x78, 0x5E]];

fn position(r: &[u8], what: &[u8]) -> Option<usize> {
    r.windows(what.len()).position(|w| w == what)
}

/// Where the mark, the class and the id are in a record.
fn marked_at(r: &[u8]) -> Option<usize> {
    let key = |m: [u8; 2]| [m[0], m[1], r[5], r[4], r[3], r[2], r[1], r[0]];
    position(r, &key(MARK)).or_else(|| position(r, &key(MARK_EDU)))
}

fn layout(files: &Files, path: &str, data: &[u8]) -> Option<Layout> {
    if data.len() < 16 {
        return None;
    }
    let stated = stated_length(files, path);
    let length = stated.filter(|&l| l >= 16 && data.len().is_multiple_of(l)).or_else(|| guessed_length(data))?;
    let (mut plain, mut packed) = (Votes::default(), Votes::default());
    for r in data.chunks_exact(length) {
        if let Some(at) = marked_at(r) {
            plain.add(at);
        } else if let Some(at) = PACKED.iter().filter_map(|p| position(r, p)).min() {
            packed.add(at);
        }
    }
    let plain = plain.most().or_else(|| packed.most()?.checked_sub(8))?;
    (plain + 8 <= length).then_some(Layout { length, plain, status: (stated == Some(length)).then(|| length - 5) })
}

/// Without an index file: the shortest length with which every record has properties.
fn guessed_length(data: &[u8]) -> Option<usize> {
    let ok = |r: &[u8]| marked_at(r).is_some() || position(r, &PACKED[0]).is_some();
    (16..=data.len().min(20_000)).filter(|&l| data.len().is_multiple_of(l)).find(|&l| data.chunks_exact(l).take(50).all(ok))
}

/// Counts values; of those seen equally often the first one wins.
#[derive(Default)]
struct Votes(Vec<(usize, usize)>);

impl Votes {
    fn add(&mut self, value: usize) {
        match self.0.iter_mut().find(|v| v.0 == value) {
            Some(v) => v.1 += 1,
            None => self.0.push((value, 1)),
        }
    }

    fn most(&self) -> Option<usize> {
        self.0.iter().rev().max_by_key(|v| v.1).map(|v| v.0)
    }
}

fn blocks(data: &[u8]) -> Blocks {
    let mut out = Blocks::new();
    for block in data.chunks(BLOCK) {
        // In the folder of the project a byte 0A stands in front, in that of a library not.
        for start in [0, 1] {
            if start == 1 && block[0] != 0x0A {
                continue;
            }
            let Some(h) = block.get(start..start + 11) else { continue };
            let id = u32::from_be_bytes([h[2], h[3], h[4], h[5]]);
            let (number, count) = (usize::from(u16::from_be_bytes([h[6], h[7]])), usize::from(u16::from_be_bytes([h[8], h[9]])));
            if (1..=400).contains(&count) && number < count && block.len() == BLOCK {
                let from = start + 11;
                out.entry(id).or_default().push((count, number, block[from..from + BLOCK_DATA].to_vec()));
                break;
            }
        }
    }
    out
}

/// Why data was not unpacked: it is too large or (`false`) damaged.
struct TooLarge(bool);

/// Unpacks a stream; bytes behind its end do not matter.
fn inflate(data: &[u8]) -> Result<Vec<u8>, TooLarge> {
    let (mut z, mut out) = (Decompress::new(true), Vec::with_capacity(data.len().saturating_mul(4).min(1 << 20) + 64));
    loop {
        let (read, written) = (z.total_in() as usize, out.len());
        match z.decompress_vec(&data[read..], &mut out, FlushDecompress::None) {
            Ok(Status::StreamEnd) => return if out.len() > MAX_STREAM { Err(TooLarge(true)) } else { Ok(out) },
            Err(_) => return Err(TooLarge(false)),
            Ok(_) => {}
        }
        if out.len() > MAX_STREAM {
            return Err(TooLarge(true));
        }
        if out.len() == out.capacity() {
            out.reserve(out.len().max(256));
        } else if z.total_in() as usize == read && out.len() == written {
            return Err(TooLarge(false));
        }
    }
}
