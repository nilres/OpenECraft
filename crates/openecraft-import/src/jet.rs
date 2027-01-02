//! Reads the tables of an Access database (`.mdb`, Jet 4), as the packages of WSCAD Universe have one for their parts and
//! a project of SEE Electrical is one.
//!
//! Pages of 4096 bytes: kind 1 has rows, kind 2 the definition of a table. The rows of a table name the page of its
//! definition; the catalogue is the table defined on page 2.

use openecraft_i18n::{tr, tr_fmt};
use serde_json::{json, Map, Value};
use std::collections::{BTreeMap, HashMap, HashSet};

const PAGE: usize = 4096;
const CATALOGUE: u32 = 2;
const MAX_COLUMNS: usize = 4096;
const MAX_INDEXES: usize = 1000;
const SYSTEM_OR_HIDDEN: i64 = 0x8000_0002;

/// The values of a row by the name of their column.
pub type Row = Map<String, Value>;

struct Column {
    name: String,
    kind: u8,
    number: usize,
    /// The place in the row of a column of fixed length, else among the columns of variable length.
    place: Result<(usize, usize), usize>,
}

pub struct Database<'a> {
    data: &'a [u8],
    /// The pages with rows of each table.
    pages: HashMap<u32, Vec<u32>>,
    /// The page of the definition of each table.
    tables: BTreeMap<String, u32>,
}

fn u16_at(b: &[u8], i: usize) -> Option<usize> {
    b.get(i..i + 2).map(|b| usize::from(u16::from_le_bytes([b[0], b[1]])))
}

fn u32_at(b: &[u8], i: usize) -> Option<u32> {
    b.get(i..i + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
}

fn utf16(b: &[u8]) -> String {
    let units: Vec<u16> = b.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
    String::from_utf16_lossy(&units)
}

/// A text in UTF-16, or packed: behind `FF FE` one byte for a letter, and a zero byte switches between both.
fn text(b: &[u8]) -> String {
    let Some(mut b) = b.strip_prefix(b"\xff\xfe") else { return utf16(b) };
    let (mut out, mut packed) = (String::new(), true);
    while let Some(&first) = b.first() {
        if first == 0 {
            packed = !packed;
            b = &b[1..];
        } else if packed {
            out.push(char::from(first));
            b = &b[1..];
        } else {
            let n = b.len().min(2);
            out.push_str(&utf16(&b[..n]));
            b = &b[n..];
        }
    }
    out
}

/// Days since the end of 1899 as a date, with the time where there is one.
fn date(days: f64) -> Option<String> {
    let whole = days.trunc();
    if !days.is_finite() || whole.abs() > 3_000_000.0 {
        return None;
    }
    // Days since 0000-03-01 in years of March to February.
    let z = whole as i64 + 693_899;
    let (era, day) = (z.div_euclid(146_097), z.rem_euclid(146_097));
    let year = (day - day / 1460 + day / 36_524 - day / 146_096) / 365;
    let of_year = day - (365 * year + year / 4 - year / 100);
    let m = (5 * of_year + 2) / 153;
    let (d, month) = (of_year - (153 * m + 2) / 5 + 1, if m < 10 { m + 3 } else { m - 9 });
    let year = year + era * 400 + i64::from(month <= 2);
    let seconds = (days.fract().abs() * 86_400.0).round() as i64;
    let time = if seconds == 0 { String::new() } else { format!(" {:02}:{:02}:{:02}", seconds / 3600, seconds / 60 % 60, seconds % 60) };
    Some(format!("{year:04}-{month:02}-{d:02}{time}"))
}

impl<'a> Database<'a> {
    pub fn open(data: &'a [u8]) -> Result<Self, String> {
        if data.len() < 3 * PAGE || data.get(4..19) != Some(b"Standard Jet DB") {
            return Err(tr("not an Access database").into());
        }
        if data[0x14] != 1 {
            return Err(tr_fmt!("Access database of version {}, only that of Access 2000 to 2003 can be read", data[0x14]));
        }
        let mut pages: HashMap<u32, Vec<u32>> = HashMap::new();
        for (i, page) in data.chunks_exact(PAGE).enumerate().filter(|(_, p)| p.starts_with(&[1, 1])) {
            pages.entry(u32_at(page, 4).unwrap_or(0)).or_default().push(i as u32);
        }
        let mut db = Database { data, pages, tables: BTreeMap::new() };
        for r in db.rows_of(CATALOGUE)?.0 {
            let number = |k: &str| r.get(k).and_then(Value::as_i64).unwrap_or(0);
            if let (1, 0, Some(name)) = (number("Type"), number("Flags") & SYSTEM_OR_HIDDEN, r.get("Name").and_then(Value::as_str)) {
                db.tables.insert(name.to_owned(), (number("Id") & 0x00ff_ffff) as u32);
            }
        }
        Ok(db)
    }

    /// The names of its tables.
    pub fn names(&self) -> impl Iterator<Item = &str> {
        self.tables.keys().map(String::as_str)
    }

    /// The rows of a table and how many of them could not be read; `None` without such a table.
    pub fn table(&self, name: &str) -> Result<Option<(Vec<Row>, usize)>, String> {
        self.tables.get(name).map(|&at| self.rows_of(at)).transpose()
    }

    /// The rows of a table with the binary data of one of their columns (empty where a row has none); none
    /// without such a table.
    pub fn table_with_data(&self, name: &str, column: &str) -> Result<Vec<(Row, Vec<u8>)>, String> {
        let Some(&at) = self.tables.get(name) else { return Ok(Vec::new()) };
        let mut out = Vec::new();
        self.each_row(at, |row, columns| {
            let values = self.values(row, columns)?;
            let data = columns.iter().find(|c| c.name == column).and_then(|c| match c.kind {
                9 => field(row, c).map(<[u8]>::to_vec),
                11 => self.long(field(row, c)?),
                _ => None,
            });
            out.push((values, data.unwrap_or_default()));
            Some(())
        })?;
        Ok(out)
    }

    fn page(&self, n: u32) -> Result<&'a [u8], String> {
        let at = n as usize * PAGE;
        self.data.get(at..at + PAGE).ok_or_else(|| tr_fmt!("the database is damaged: it has no page {}", n))
    }

    fn columns(&self, at: u32) -> Result<Vec<Column>, String> {
        let first = self.page(at)?;
        if first[0] != 2 {
            return Err(tr_fmt!("the database is damaged: page {} does not define a table", at));
        }
        let (mut b, mut next, mut seen) = (first.to_vec(), u32_at(first, 4).unwrap_or(0), HashSet::from([at]));
        while next != 0 && seen.insert(next) {
            let page = self.page(next)?;
            b.extend(&page[8..]);
            next = u32_at(page, 4).unwrap_or(0);
        }
        self::columns(&b).ok_or_else(|| tr_fmt!("the database is damaged: the table of page {} is not readable", at))
    }

    fn rows_of(&self, at: u32) -> Result<(Vec<Row>, usize), String> {
        let mut out = Vec::new();
        let unread = self.each_row(at, |row, columns| {
            out.push(self.values(row, columns)?);
            Some(())
        })?;
        Ok((out, unread))
    }

    /// Calls `read` with every row that is there: how many it could not read.
    fn each_row(&self, at: u32, mut read: impl FnMut(&[u8], &[Column]) -> Option<()>) -> Result<usize, String> {
        let columns = self.columns(at)?;
        let mut unread = 0;
        for &n in self.pages.get(&at).into_iter().flatten() {
            let page = self.page(n)?;
            for i in 0..u16_at(page, 12).unwrap_or(0) {
                let Some((flags, row)) = row_at(page, i) else { break };
                // Deleted, or read from where a row that has grown leads to it.
                if flags & 0x8000 != 0 || row.is_empty() {
                    continue;
                }
                let row = if flags & 0x4000 != 0 { self.moved(row, at) } else { Some(row) };
                if row.and_then(|r| read(r, &columns)).is_none() {
                    unread += 1;
                }
            }
        }
        Ok(unread)
    }

    /// The row a reference (place, page) leads to, within the same table.
    fn moved(&self, mut row: &'a [u8], table: u32) -> Option<&'a [u8]> {
        for _ in 0..8 {
            let to = u32_at(row, 0)?;
            if !self.pages.get(&table)?.contains(&(to >> 8)) {
                return None;
            }
            let page = self.page(to >> 8).ok()?;
            let (flags, next) = row_at(page, (to & 0xff) as usize)?;
            if flags & 0x4000 == 0 {
                return Some(next);
            }
            row = next;
        }
        None
    }

    fn values(&self, row: &[u8], columns: &[Column]) -> Option<Row> {
        let (count, mask) = (u16_at(row, 0)?, mask(row)?);
        u16_at(row, (row.len() - mask.len()).checked_sub(2)?)?;
        Some(columns.iter().map(|c| {
            let set = is_set(c, count, mask);
            let value = match c.kind {
                1 => set.into(),
                _ if !set => Value::Null,
                kind => field(row, c).and_then(|b| self.value(kind, b)).unwrap_or(Value::Null),
            };
            (c.name.clone(), value)
        }).collect())
    }

    fn value(&self, kind: u8, b: &[u8]) -> Option<Value> {
        let eight = || b.get(..8)?.try_into().ok();
        Some(match kind {
            2 => (*b.first()?).into(),
            3 => (u16_at(b, 0)? as u16 as i16).into(),
            4 => (u32_at(b, 0)? as i32).into(),
            5 => json!(i64::from_le_bytes(eight()?) as f64 / 10_000.0),
            6 => json!(f32::from_bits(u32_at(b, 0)?)),
            7 => json!(f64::from_le_bytes(eight()?)),
            8 => date(f64::from_le_bytes(eight()?))?.into(),
            10 => text(b).into(),
            12 => text(&self.long(b)?).into(),
            // Binary data and kinds without a value for this program.
            _ => return None,
        })
    }

    /// A long text: behind its head, in one row of another page, or in a chain of rows.
    fn long(&self, b: &[u8]) -> Option<Vec<u8>> {
        let (head, mut next) = (u32_at(b, 0)?, u32_at(b, 4)?);
        let len = (head & 0x3fff_ffff) as usize;
        if head & 0x8000_0000 != 0 {
            return b.get(12..).map(|b| b[..len.min(b.len())].to_vec());
        }
        let (mut out, mut seen) = (Vec::new(), HashSet::new());
        while next != 0 && out.len() < len && seen.insert(next) {
            let (_, piece) = row_at(self.page(next >> 8).ok()?, (next & 0xff) as usize)?;
            if head & 0x4000_0000 != 0 {
                out.extend(piece);
                break;
            }
            next = u32_at(piece, 0)?;
            out.extend(&piece[4..]);
        }
        out.truncate(len);
        Some(out)
    }
}

/// Which columns of a row have a value: the bits at its end.
fn mask(row: &[u8]) -> Option<&[u8]> {
    row.get(row.len().checked_sub(u16_at(row, 0)?.div_ceil(8))?..)
}

fn is_set(c: &Column, count: usize, mask: &[u8]) -> bool {
    c.number < count && mask[c.number / 8] >> (c.number % 8) & 1 == 1
}

/// The bytes of a column of a row, `None` where it is empty.
fn field<'r>(row: &'r [u8], c: &Column) -> Option<&'r [u8]> {
    let mask = mask(row)?;
    if !is_set(c, u16_at(row, 0)?, mask) {
        return None;
    }
    let end = row.len() - mask.len();
    let offset = |k: usize| u16_at(row, end.checked_sub(4 + 2 * k)?);
    match c.place {
        Ok((at, len)) => row.get(2 + at..2 + at + len),
        Err(k) if k < u16_at(row, end.checked_sub(2)?)? => row.get(offset(k)?..offset(k + 1)?),
        Err(_) => None,
    }
}

/// The flags and the bytes of row `i` of a page: the rows stand from its end, their places at its start.
fn row_at(page: &[u8], i: usize) -> Option<(usize, &[u8])> {
    if i >= u16_at(page, 12)? {
        return None;
    }
    let place = u16_at(page, 14 + 2 * i)?;
    let end = if i == 0 { PAGE } else { u16_at(page, 12 + 2 * i)? & 0x1fff };
    Some((place & !0x1fff, page.get(place & 0x1fff..end).unwrap_or(&[])))
}

fn columns(b: &[u8]) -> Option<Vec<Column>> {
    let (count, indexes) = (u16_at(b, 0x2d)?, u32_at(b, 0x33)? as usize);
    if count > MAX_COLUMNS || indexes > MAX_INDEXES {
        return None;
    }
    let first = 0x3f + indexes * 12;
    let mut name = first + count * 25;
    (0..count).map(|i| {
        let c = b.get(first + i * 25..first + (i + 1) * 25)?;
        let len = u16_at(b, name)?;
        let text = utf16(b.get(name + 2..name + 2 + len)?);
        name += 2 + len;
        let place = if c[15] & 1 == 1 { Ok((u16_at(c, 21)?, u16_at(c, 23)?)) } else { Err(u16_at(c, 7)?) };
        Some(Column { name: text, kind: c[0], number: u16_at(c, 5)?, place })
    }).collect()
}

#[cfg(test)]
mod tests;
