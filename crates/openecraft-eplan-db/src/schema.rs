//! What a database says of itself, in objects of its table `Blob`: the fixed columns of each table, and the directory with
//! the names of the tables and the type of every field. The numbers are little endian.

use std::collections::BTreeMap;

/// The code of the directory in `Blob`; the smaller ones are those of the tables.
pub const DIRECTORY: u16 = 100;
/// Field ids from here on are described in the directory; smaller ones are properties.
pub const FIRST_FIELD: u16 = 60000;
/// The type of a field number no field has.
const NO_FIELD: u8 = 127;
/// The highest type there is.
const LAST_TYPE: u8 = 25;

/// The fixed columns of a table: type, width in bytes and field id.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Columns(pub Vec<(u8, u32, u16)>);

impl Columns {
    pub(crate) fn read(data: &[u8]) -> Option<Columns> {
        let keys = usize::from(word(data, 0)?);
        let at = 4 + 2 * keys;
        let count = long(data, at)? as usize;
        let rows = data.get(at + 4..)?.get(..count.checked_mul(7)?)?;
        Some(Columns(rows.chunks_exact(7).map(|r| (r[0], u32::from_le_bytes([r[1], r[2], r[3], r[4]]), u16::from_le_bytes([r[5], r[6]]))).collect()))
    }

    /// The bytes the columns take in a record.
    pub fn width(&self) -> usize {
        self.0.iter().map(|c| c.1 as usize).sum()
    }
}

/// The names of the tables, each at the place of its code, and the types of the fields from [`FIRST_FIELD`] on.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Directory {
    pub tables: Vec<String>,
    types: Vec<u8>,
}

impl Directory {
    /// The directory in `data`; none if it does not agree with the types of the columns, which name some of the fields too.
    pub(crate) fn read(data: &[u8], columns: &BTreeMap<u16, Columns>) -> Option<Directory> {
        let count = long(data, 8)? as usize;
        let mut at = 12;
        let mut tables = Vec::new();
        for _ in 0..count {
            let name = data.get(at..)?;
            let end = name.iter().position(|b| *b == 0)?;
            tables.push(String::from_utf8_lossy(&name[..end]).into_owned());
            at += end + 1;
        }
        let known: Vec<(usize, u8)> = columns.values().flat_map(|c| &c.0).filter_map(|c| Some((usize::from(c.2.checked_sub(FIRST_FIELD)?), c.0))).collect();
        // Some bytes of no known meaning, then the number of fields and eight bytes for each: its type, then its width.
        (at..at + 64).find_map(|at| {
            let fields = long(data, at)? as usize;
            let rows = data.get(at + 4..)?.get(..fields.checked_mul(8)?)?;
            let types: Vec<u8> = rows.chunks_exact(8).map(|r| r[0]).collect();
            // Every record begins with its own id (type 14): bytes that only look like a list have no such field there.
            let sound = types.len() > 100 && types[1] == 14 && types.iter().all(|t| *t == NO_FIELD || *t <= LAST_TYPE);
            // A column can be a field no list has, and a text of a fixed width (17) is another text in a list.
            let agrees = known.iter().all(|(i, t)| types.get(*i).is_none_or(|x| x == t || *x == NO_FIELD || (*t, *x) == (17, 9)));
            (sound && agrees).then(|| Directory { tables: tables.clone(), types })
        })
    }

    /// The type of the field `id`, if there is such a field.
    pub(crate) fn type_of(&self, id: u16) -> Option<u8> {
        self.types.get(usize::from(id.checked_sub(FIRST_FIELD)?)).copied().filter(|t| *t != NO_FIELD)
    }
}

fn word(data: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes(data.get(at..at + 2)?.try_into().ok()?))
}

fn long(data: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(data.get(at..at + 4)?.try_into().ok()?))
}

#[cfg(test)]
mod tests;
