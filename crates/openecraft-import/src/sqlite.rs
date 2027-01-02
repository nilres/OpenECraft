//! Reads the tables of an SQLite database (<https://www.sqlite.org/fileformat2.html>), also in the browser, where the
//! library itself does not run. Tables with row ids in UTF-8, with the write-ahead log beside the file; no indexes.

use openecraft_i18n::tr;
use std::collections::{HashMap, HashSet};

#[derive(Clone, Debug, Default, PartialEq)]
pub enum Value {
    #[default]
    Null,
    Integer(i64),
    Real(f64),
    /// Not always UTF-8: some programs write text of the system's code page.
    Text(Vec<u8>),
    Blob(Vec<u8>),
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Table {
    pub columns: Vec<String>,
    /// In the order of the row ids.
    pub rows: Vec<Vec<Value>>,
}

pub struct Database<'a> {
    file: &'a [u8],
    /// Newer pages of the write-ahead log.
    newer: HashMap<usize, &'a [u8]>,
    page: usize,
    usable: usize,
    /// Name, root page and definition of the tables.
    tables: Vec<(String, usize, String)>,
}

/// Deeper than any database of this size.
const MAX_DEPTH: usize = 40;

fn damaged() -> String {
    tr("the database is damaged").into()
}

fn be(b: &[u8], at: usize, n: usize) -> Result<usize, String> {
    Ok(b.get(at..at + n).ok_or_else(damaged)?.iter().fold(0, |v, &c| v << 8 | usize::from(c)))
}

fn varint(b: &[u8], at: &mut usize) -> Result<i64, String> {
    let mut v = 0_u64;
    for i in 0..9 {
        let c = *b.get(*at).ok_or_else(damaged)?;
        *at += 1;
        if i == 8 {
            return Ok((v << 8 | u64::from(c)) as i64);
        }
        v = v << 7 | u64::from(c & 0x7f);
        if c & 0x80 == 0 {
            break;
        }
    }
    Ok(v as i64)
}

fn length(b: &[u8], at: &mut usize) -> Result<usize, String> {
    usize::try_from(varint(b, at)?).map_err(|_| damaged())
}

/// The committed pages of a write-ahead log, the last of each.
fn log(wal: &[u8], page: usize) -> HashMap<usize, &[u8]> {
    let mut out = HashMap::new();
    if wal.len() < 32 || !matches!(be(wal, 0, 4), Ok(0x377f_0682 | 0x377f_0683)) || be(wal, 8, 4) != Ok(page) {
        return out;
    }
    let big = wal[3] & 1 == 1;
    // The checksum runs over the header and all frames: the first that does not fit ends the log.
    let sum = |mut s: (u32, u32), b: &[u8]| {
        for q in b.chunks_exact(8) {
            let word = |i: usize| {
                let w = [q[i], q[i + 1], q[i + 2], q[i + 3]];
                if big { u32::from_be_bytes(w) } else { u32::from_le_bytes(w) }
            };
            s.0 = s.0.wrapping_add(word(0)).wrapping_add(s.1);
            s.1 = s.1.wrapping_add(word(4)).wrapping_add(s.0);
        }
        s
    };
    let is = |s: (u32, u32), at: usize| be(wal, at, 4) == Ok(s.0 as usize) && be(wal, at + 4, 4) == Ok(s.1 as usize);
    let mut s = sum((0, 0), &wal[..24]);
    if !is(s, 24) {
        return out;
    }
    let mut open = Vec::new();
    let mut at = 32;
    while let Some(frame) = wal.get(at..at + 24 + page) {
        s = sum(sum(s, &frame[..8]), &frame[24..]);
        if frame[8..16] != wal[16..24] || !is(s, at + 16) {
            break;
        }
        open.push((be(frame, 0, 4).unwrap_or(0), &frame[24..]));
        if frame[4..8] != [0; 4] {
            out.extend(open.drain(..));
        }
        at += 24 + page;
    }
    out
}

/// What a table can still hold: a page belongs to it once, and its rows are no longer than the file.
struct Unread {
    pages: HashSet<usize>,
    bytes: usize,
}

impl<'a> Database<'a> {
    pub fn open(file: &'a [u8], wal: Option<&'a [u8]>) -> Result<Self, String> {
        if !file.starts_with(b"SQLite format 3\0") || file.len() < 100 {
            return Err(tr("not an SQLite database").into());
        }
        let page = match be(file, 16, 2)? {
            1 => 65536,
            n if n.is_power_of_two() && n >= 512 => n,
            _ => return Err(damaged()),
        };
        let mut db = Database { file, newer: wal.map(|w| log(w, page)).unwrap_or_default(), page, usable: page - usize::from(file[20]), tables: Vec::new() };
        if db.usable < 480 {
            return Err(damaged());
        }
        if be(db.page(1)?, 56, 4)? > 1 {
            return Err(tr("the database is not in UTF-8").into());
        }
        let mut rows = Vec::new();
        db.walk(1, 0, &mut db.whole(), &mut rows)?;
        for (_, r) in rows {
            if let [Value::Text(kind), Value::Text(name), _, Value::Integer(root), Value::Text(sql)] = &r[..] {
                if kind == b"table" && *root > 0 {
                    db.tables.push((String::from_utf8_lossy(name).into(), *root as usize, String::from_utf8_lossy(sql).into()));
                }
            }
        }
        Ok(db)
    }

    pub fn tables(&self) -> impl Iterator<Item = &str> {
        self.tables.iter().map(|t| t.0.as_str())
    }

    /// The whole table; `None` where there is none of this name.
    pub fn table(&self, name: &str) -> Result<Option<Table>, String> {
        let Some((_, root, sql)) = self.tables.iter().find(|t| t.0.eq_ignore_ascii_case(name)) else { return Ok(None) };
        let (columns, row_id) = columns(sql);
        let mut rows = Vec::new();
        self.walk(*root, 0, &mut self.whole(), &mut rows)?;
        let rows = rows.into_iter().map(|(id, mut r)| {
            // Columns added later are missing in older rows.
            r.resize(columns.len(), Value::Null);
            if let Some(c) = row_id.filter(|&c| r[c] == Value::Null) {
                r[c] = Value::Integer(id);
            }
            r
        });
        Ok(Some(Table { rows: rows.collect(), columns }))
    }

    fn page(&self, n: usize) -> Result<&'a [u8], String> {
        if let Some(p) = self.newer.get(&n) {
            return Ok(p);
        }
        let at = n.checked_sub(1).and_then(|n| n.checked_mul(self.page)).ok_or_else(damaged)?;
        self.file.get(at..at + self.page).ok_or_else(damaged)
    }

    fn whole(&self) -> Unread {
        Unread { pages: HashSet::new(), bytes: self.file.len().saturating_add(self.newer.len() * self.page) }
    }

    fn walk(&self, n: usize, depth: usize, unread: &mut Unread, rows: &mut Vec<(i64, Vec<Value>)>) -> Result<(), String> {
        if depth > MAX_DEPTH || !unread.pages.insert(n) {
            return Err(damaged());
        }
        let p = self.page(n)?;
        let head = if n == 1 { 100 } else { 0 };
        let cells = be(p, head + 3, 2)?;
        let inner = match p[head] {
            5 => true,
            13 => false,
            _ => return Err(tr("a table without row ids is not read").into()),
        };
        for i in 0..cells {
            let mut at = be(p, head + if inner { 12 } else { 8 } + 2 * i, 2)?;
            if inner {
                self.walk(be(p, at, 4)?, depth + 1, unread, rows)?;
                continue;
            }
            let size = length(p, &mut at)?;
            let id = varint(p, &mut at)?;
            // Rows that lie over each other or lead in circles would hold more than the file.
            unread.bytes = unread.bytes.checked_sub(size.max(1)).ok_or_else(damaged)?;
            rows.push((id, record(&self.payload(p, at, size)?)?));
        }
        if inner {
            self.walk(be(p, head + 8, 4)?, depth + 1, unread, rows)?;
        }
        Ok(())
    }

    fn payload(&self, p: &[u8], at: usize, size: usize) -> Result<Vec<u8>, String> {
        let most = self.usable - 35;
        if size <= most {
            return Ok(p.get(at..at + size).ok_or_else(damaged)?.to_vec());
        }
        let least = (self.usable - 12) * 32 / 255 - 23;
        let here = least + (size - least) % (self.usable - 4);
        let here = if here > most { least } else { here };
        let mut out = p.get(at..at + here).ok_or_else(damaged)?.to_vec();
        let mut next = be(p, at + here, 4)?;
        while out.len() < size {
            let q = self.page(next)?;
            out.extend_from_slice(&q[4..4 + (size - out.len()).min(self.usable - 4)]);
            next = be(q, 0, 4)?;
        }
        Ok(out)
    }
}

fn record(b: &[u8]) -> Result<Vec<Value>, String> {
    let mut at = 0;
    let mut data = length(b, &mut at)?;
    let head = data;
    let mut out = Vec::new();
    while at < head {
        let kind = length(b, &mut at)?;
        let size = match kind {
            0 | 8 | 9 => 0,
            1..=4 => kind,
            5 => 6,
            6 | 7 => 8,
            10 | 11 => return Err(damaged()),
            _ => (kind - 12) / 2,
        };
        let v = data.checked_add(size).and_then(|end| b.get(data..end)).ok_or_else(damaged)?;
        data += size;
        out.push(match kind {
            0 => Value::Null,
            8 | 9 => Value::Integer(kind as i64 - 8),
            7 => Value::Real(f64::from_bits(v.iter().fold(0, |n, &c| n << 8 | u64::from(c)))),
            1..=6 => Value::Integer(v[1..].iter().fold(i64::from(v[0] as i8), |n, &c| n << 8 | i64::from(c))),
            _ if kind % 2 == 0 => Value::Blob(v.to_vec()),
            _ => Value::Text(v.to_vec()),
        });
    }
    Ok(out)
}

/// The columns of a `CREATE TABLE`, and the one that stands for the row id.
fn columns(sql: &str) -> (Vec<String>, Option<usize>) {
    let mut parts: Vec<Vec<String>> = vec![Vec::new()];
    let (mut depth, mut word) = (0, String::new());
    let mut chars = sql.chars().peekable();
    while let Some(c) = chars.next() {
        let close = match c {
            '"' | '`' | '\'' => Some(c),
            '[' => Some(']'),
            _ => None,
        };
        if let Some(close) = close {
            // A quoted name is a word of its own, marked so that it is no keyword.
            let mut name = String::from("\"");
            while let Some(d) = chars.next() {
                if d == close && (close == ']' || chars.next_if_eq(&close).is_none()) {
                    break;
                }
                name.push(d);
            }
            if depth == 1 {
                parts.last_mut().unwrap().push(name);
            }
            continue;
        }
        if c == '-' && chars.next_if_eq(&'-').is_some() {
            while chars.next().is_some_and(|d| d != '\n') {}
            continue;
        }
        if depth == 1 && !c.is_whitespace() && !matches!(c, '(' | ')' | ',') {
            word.push(c);
            continue;
        }
        if !word.is_empty() {
            parts.last_mut().unwrap().push(std::mem::take(&mut word));
        }
        match c {
            '(' => depth += 1,
            ')' if depth == 1 => break,
            ')' => depth -= 1,
            ',' if depth == 1 => parts.push(Vec::new()),
            _ => {}
        }
    }
    let is = |w: Option<&String>, key: &str| w.is_some_and(|w| w.eq_ignore_ascii_case(key));
    let constraint = |p: &Vec<String>| p.is_empty() || ["CONSTRAINT", "PRIMARY", "UNIQUE", "CHECK", "FOREIGN"].iter().any(|k| is(p.first(), k));
    let name = |w: &String| w.strip_prefix('"').unwrap_or(w).to_owned();
    let fields: Vec<&Vec<String>> = parts.iter().filter(|p| !constraint(p)).collect();
    let integer = |p: &Vec<String>| is(p.get(1), "INTEGER");
    let own = fields.iter().position(|p| integer(p) && p.windows(2).any(|w| is(w.first(), "PRIMARY") && is(w.get(1), "KEY")));
    // `PRIMARY KEY (ID)` on its own: the list in brackets is not kept, a table of one integer key is found by its text.
    let apart = || {
        let upper = sql.to_ascii_uppercase();
        let list = upper.rsplit_once("PRIMARY KEY")?.1.trim_start().strip_prefix('(')?.split(')').next()?.to_owned();
        let key = list.trim().trim_matches(|c| matches!(c, '"' | '`' | '[' | ']' | '\'')).to_owned();
        fields.iter().position(|p| integer(p) && name(&p[0]).eq_ignore_ascii_case(&key))
    };
    (fields.iter().map(|p| name(&p[0])).collect(), own.or_else(apart))
}

#[cfg(test)]
mod tests;
