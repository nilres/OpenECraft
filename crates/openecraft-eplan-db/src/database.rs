//! A database with its tables: records are found, their lists put together and unpacked.

use crate::fields::{self, Field, Stop, Value};
use crate::files::{large, Files, MAX_UNPACKED};
use crate::isam::Table;
use crate::schema::{self, Columns, Directory};
use openecraft_i18n::tr_fmt;
use std::cell::Cell;
use std::collections::{BTreeMap, HashMap};

/// The most bytes one packed list may unpack to.
const MAX_LIST: usize = 64 << 20;

/// The number and the type of an object, which other records refer to it by.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ObjectId {
    pub kind: u16,
    pub number: u32,
}

/// A record with its fields in the order of the list.
#[derive(Clone, Debug, PartialEq)]
pub struct Record {
    pub id: ObjectId,
    pub fields: Vec<Field>,
    /// Where the list could not be read further, and why. The fields before it are good.
    pub stopped: Option<Stop>,
}

impl Record {
    /// The first value of the field `id`.
    pub fn get(&self, id: u16) -> Option<&Value> {
        self.fields.iter().find(|f| f.id == id).map(|f| &f.value)
    }
}

/// The parts of the long lists of one table, by the number of their record.
type Parts<'a> = HashMap<u32, Vec<(u16, u16, &'a [u8])>>;

/// One database: the project itself, or a library in a folder of it.
pub struct Database<'a> {
    files: &'a Files,
    /// The folder with a slash at its end; empty for the project.
    folder: String,
    directory: Directory,
    columns: BTreeMap<u16, Columns>,
    /// By the code of the table.
    parts: HashMap<u16, Parts<'a>>,
    /// The bytes the lists of its records may still have together: a small file can hold many that unpack to large ones.
    left: Cell<u64>,
}

impl<'a> Database<'a> {
    /// The database in `folder` of the project (empty: the project itself).
    pub fn open(files: &'a Files, folder: &str) -> Result<Database<'a>, String> {
        let folder = if folder.is_empty() { String::new() } else { format!("{}/", folder.trim_end_matches('/')) };
        let mut parts: HashMap<u16, Parts<'a>> = HashMap::new();
        for name in ["Blob", "XBlob"] {
            let Some(table) = table_of(files, &folder, name)? else { continue };
            for r in table.records() {
                let (Some(head), Some(data)) = (r.get(..10), r.get(11..)) else { return Err(damaged(&folder, name)) };
                let word = |i: usize| u16::from_be_bytes([head[i], head[i + 1]]);
                let number = u32::from_be_bytes([head[2], head[3], head[4], head[5]]);
                parts.entry(word(0)).or_default().entry(number).or_default().push((word(6), word(8), data));
            }
        }
        let mut db = Database { files, folder, directory: Directory::default(), columns: BTreeMap::new(), parts, left: Cell::new(MAX_UNPACKED) };
        let missing = || tr_fmt!("{} is no EPLAN database this program can read: it does not describe its tables", db_name(&db.folder));
        let packed = db.object(schema::DIRECTORY)?.ok_or_else(missing)?;
        let codes: Vec<u16> = db.parts.keys().copied().filter(|c| *c != 0 && *c < schema::DIRECTORY).collect();
        let mut columns = BTreeMap::new();
        for code in codes {
            if let Some(c) = db.object(code)?.and_then(|u| Columns::read(&u)) {
                columns.insert(code, c);
            }
        }
        db.directory = Directory::read(&packed, &columns).ok_or_else(missing)?;
        db.columns = columns;
        Ok(db)
    }

    /// The tables with records, in the order of the directory, with the number of records.
    pub fn tables(&self) -> Result<Vec<(String, usize)>, String> {
        let mut out = Vec::new();
        for name in self.directory.tables.iter().filter(|n| !n.is_empty() && *n != "Blob" && *n != "XBlob") {
            if let Some(t) = table_of(self.files, &self.folder, name)? {
                out.push((name.clone(), t.records().count()));
            }
        }
        Ok(out)
    }

    /// The records of the table `name`; none for one without a file. Refused is a table that does not fit its description
    /// and one with a record whose list is damaged.
    pub fn records(&self, name: &str) -> Result<Vec<Record>, String> {
        let Some(table) = table_of(self.files, &self.folder, name)? else { return Ok(Vec::new()) };
        let code = self.directory.tables.iter().position(|t| t == name).and_then(|i| u16::try_from(i).ok());
        let described = code.and_then(|c| self.columns.get(&c).map(|d| (c, d.width())));
        let Some((code, start)) = described else { return Err(damaged(&self.folder, name)) };
        let read = |r| self.record(code, start, r).ok_or_else(|| if self.left.get() == 0 { large(MAX_UNPACKED) } else { damaged(&self.folder, name) });
        table.records().map(read).collect()
    }

    /// Counts a list of `size` bytes; none when the lists have too many together.
    fn count(&self, size: usize) -> Option<()> {
        self.left.set(self.left.get().saturating_sub(size as u64));
        (self.left.get() > 0).then_some(())
    }

    #[cfg(test)]
    pub(crate) fn limited(self, left: u64) -> Self {
        self.left.set(left);
        self
    }

    fn record(&self, code: u16, start: usize, slot: &[u8]) -> Option<Record> {
        let id = ObjectId { number: u32::from_be_bytes(slot.get(..4)?.try_into().ok()?), kind: u16::from_be_bytes(slot.get(4..6)?.try_into().ok()?) };
        // One byte stands between the columns and the list.
        let rest = slot.get(start + 1..)?;
        let unpacked;
        let list = match u16::from_be_bytes(rest.get(..2)?.try_into().ok()?) {
            0xFFFF => rest,
            1 | 2 => {
                let packed = u32::from_le_bytes(rest.get(6..10)?.try_into().ok()?) as usize;
                let here = rest.get(10..)?;
                unpacked = match here.get(..packed) {
                    Some(all) => unpack(all)?,
                    None => {
                        let mut all = here.to_vec();
                        all.extend(self.joined(code, id.number)?);
                        unpack(all.get(..packed)?)?
                    }
                };
                &unpacked
            }
            // Not packed, and too long for the record.
            3 => {
                unpacked = [rest.get(2..)?, &self.joined(code, id.number)?].concat();
                &unpacked
            }
            _ => return None,
        };
        self.count(list.len())?;
        let (fields, stopped) = fields::read(list, &self.directory);
        // The list names its record: else it was not found where it stands.
        (fields.first().map(|f| (f.id, &f.value)) == Some((fields::OWN_ID, &Value::Object(id)))).then_some(Record { id, fields, stopped })
    }

    /// The parts of a long list one behind the other; none when one is missing. Those of a list that is not packed do not
    /// say how many there are: the list says itself where it ends.
    fn joined(&self, code: u16, number: u32) -> Option<Vec<u8>> {
        let mut parts = self.parts.get(&code)?.get(&number)?.clone();
        parts.sort_by_key(|p| p.0);
        let whole = parts.iter().enumerate().all(|(i, p)| usize::from(p.0) == i && (usize::from(p.1) == parts.len() || p.1 == u16::MAX));
        whole.then(|| parts.iter().flat_map(|p| p.2.iter().copied()).collect())
    }

    /// The object `code` that is in `Blob` alone, unpacked.
    fn object(&self, code: u16) -> Result<Option<Vec<u8>>, String> {
        if !self.parts.get(&code).is_some_and(|p| p.contains_key(&0)) {
            return Ok(None);
        }
        let read = || {
            let all = self.joined(code, 0)?;
            let packed = u32::from_le_bytes(all.get(4..8)?.try_into().ok()?) as usize;
            unpack(all.get(8..)?.get(..packed)?)
        };
        read().map(Some).ok_or_else(|| damaged(&self.folder, "Blob"))
    }
}

/// The folders of `files` that hold a database: the project itself (empty) first, then its libraries.
pub fn databases(files: &Files) -> Vec<String> {
    let mut out: Vec<String> = files.names().filter_map(|n| n.strip_suffix("Blob.eod")).filter(|d| !d.ends_with('X') && d.matches('/').count() < 2).map(|d| d.trim_end_matches('/').to_string()).collect();
    out.sort();
    out.dedup();
    out
}

fn table_of<'a>(files: &'a Files, folder: &str, name: &str) -> Result<Option<Table<'a>>, String> {
    let file = |end: &str| files.get(&format!("{folder}{name}.{end}"));
    match (file("eod"), file("eox")) {
        (None, _) => Ok(None),
        (Some(data), Some(index)) => Table::read(index, data).map(Some).ok_or_else(|| damaged(folder, name)),
        (Some(_), None) => Err(damaged(folder, name)),
    }
}

fn db_name(folder: &str) -> &str {
    if folder.is_empty() { "EPLAN" } else { folder.trim_end_matches('/') }
}

fn damaged(folder: &str, name: &str) -> String {
    tr_fmt!("The table {} of the EPLAN project is damaged or of a kind this program does not know: nothing was read", format!("{folder}{name}"))
}

/// The content of a zlib stream that ends where `data` does.
fn unpack(data: &[u8]) -> Option<Vec<u8>> {
    miniz_oxide::inflate::decompress_to_vec_zlib_with_limit(data, MAX_LIST).ok()
}

#[cfg(test)]
mod tests;
