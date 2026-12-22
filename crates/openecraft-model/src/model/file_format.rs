//! The version of the project file format (`docs/architecture/versions.md`). The formats 0
//! to 11 were counted; every later one is named after the date of the release that
//! introduces it (`2026.12.18`) and orders after all counted ones. A file holds a dated
//! format as the number `20261218`: the builds of the counted formats read it as a
//! format far newer than theirs and refuse the file with their message to update,
//! where a text would be read as format 0 by some of their readers (the merge driver,
//! the check before a file is written over). The text form (`"2026.12.18"`) is read too.

use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::fmt;

/// The newest counted format; every later one is dated.
pub const LAST_COUNTED: u32 = 11;
/// Numbers from here on are dates (`YYYYMMDD`).
const FIRST_DATE: u32 = 10000101;

/// A file format: a counted one (0 to 11) or a dated one (`2026.12.18`), compared in this
/// order. Upgrade steps are keyed by the format they upgrade from.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct FileFormat(u32);

impl FileFormat {
    /// The counted format `n` (0 to 11).
    pub const fn counted(n: u32) -> FileFormat {
        assert!(n <= LAST_COUNTED, "formats after 11 are dated");
        FileFormat(n)
    }

    /// The format named after the release of `year`-`month`-`day`.
    pub const fn dated(year: u32, month: u32, day: u32) -> FileFormat {
        assert!(year >= 1000 && year <= 9999 && month >= 1 && month <= 12 && day >= 1 && day <= 31, "not a date");
        FileFormat(year * 10000 + month * 100 + day)
    }

    /// The number a file holds (`11`, `20261218`).
    pub const fn number(self) -> u32 {
        self.0
    }

    /// The year, month and day of a dated format; none for a counted one and for a number
    /// that is no date.
    pub const fn date(self) -> Option<(u32, u32, u32)> {
        let (y, m, d) = (self.0 / 10000, self.0 / 100 % 100, self.0 % 100);
        if self.0 >= FIRST_DATE && y <= 9999 && m >= 1 && m <= 12 && d >= 1 && d <= 31 {
            Some((y, m, d))
        } else {
            None
        }
    }

    pub const fn is_dated(self) -> bool {
        self.date().is_some()
    }

    /// The format as answers of the command line, the MCP tools and the servers name it: a
    /// counted one as its number, a dated one as its date (`"2026.12.18"`).
    pub fn shown(self) -> serde_json::Value {
        if self.is_dated() { self.to_string().into() } else { self.0.into() }
    }
}

/// `#[serde(with = "shown")]`: a field written as [`FileFormat::shown`] gives it, read as a number or a text.
pub mod shown {
    use super::FileFormat;
    use serde::{Deserialize, Deserializer, Serialize, Serializer};

    pub fn serialize<S: Serializer>(f: &FileFormat, s: S) -> Result<S::Ok, S::Error> {
        f.shown().serialize(s)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<FileFormat, D::Error> {
        FileFormat::deserialize(d)
    }
}

impl From<u32> for FileFormat {
    /// The format a file names by number: a counted one, or a date (`20261218`).
    fn from(n: u32) -> FileFormat {
        FileFormat(n)
    }
}

impl PartialEq<u32> for FileFormat {
    fn eq(&self, n: &u32) -> bool {
        self.0 == *n
    }
}

impl PartialOrd<u32> for FileFormat {
    fn partial_cmp(&self, n: &u32) -> Option<std::cmp::Ordering> {
        Some(self.0.cmp(n))
    }
}

/// The number a file holds.
impl From<FileFormat> for serde_json::Value {
    fn from(f: FileFormat) -> serde_json::Value {
        f.0.into()
    }
}

/// The format `n` numbers after this one (a format newer than every one a build knows, in tests).
impl std::ops::Add<u32> for FileFormat {
    type Output = FileFormat;

    fn add(self, n: u32) -> FileFormat {
        FileFormat(self.0 + n)
    }
}

/// The format `n` numbers before this one (an older counted format).
impl std::ops::Sub<u32> for FileFormat {
    type Output = FileFormat;

    fn sub(self, n: u32) -> FileFormat {
        FileFormat(self.0 - n)
    }
}

impl std::ops::AddAssign<u32> for FileFormat {
    fn add_assign(&mut self, n: u32) {
        self.0 += n;
    }
}

impl std::ops::SubAssign<u32> for FileFormat {
    fn sub_assign(&mut self, n: u32) {
        self.0 -= n;
    }
}

impl From<FileFormat> for u64 {
    fn from(f: FileFormat) -> u64 {
        f.0.into()
    }
}

/// A `format` of a file as JSON is the number a file holds.
impl PartialEq<FileFormat> for serde_json::Value {
    fn eq(&self, f: &FileFormat) -> bool {
        self.as_u64() == Some(f.0.into())
    }
}

impl fmt::Display for FileFormat {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self.date() {
            Some((y, m, d)) => write!(f, "{y:04}.{m:02}.{d:02}"),
            None => write!(f, "{}", self.0),
        }
    }
}

impl std::str::FromStr for FileFormat {
    type Err = String;

    /// A counted format (`11`), a date (`2026.12.18`) or the number of one (`20261218`).
    fn from_str(text: &str) -> Result<FileFormat, String> {
        let text = text.trim();
        let parts: Vec<&str> = text.split('.').collect();
        let number = |s: &str| s.parse::<u32>().ok().filter(|_| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit()));
        let date = |y: u32, m: u32, d: u32| ((1000..=9999).contains(&y) && (1..=12).contains(&m) && (1..=31).contains(&d)).then(|| FileFormat::dated(y, m, d));
        let format = match parts[..] {
            [n] => number(n).and_then(|n| if n < FIRST_DATE { Some(FileFormat(n)) } else { date(n / 10000, n / 100 % 100, n % 100) }),
            [y, m, d] if y.len() == 4 && m.len() == 2 && d.len() == 2 => date(number(y).unwrap_or(0), number(m).unwrap_or(0), number(d).unwrap_or(0)),
            _ => None,
        };
        format.ok_or_else(|| format!("not a file format: {text}"))
    }
}

impl Serialize for FileFormat {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_u32(self.0)
    }
}

impl<'de> Deserialize<'de> for FileFormat {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<FileFormat, D::Error> {
        #[derive(Deserialize)]
        #[serde(untagged)]
        enum Held {
            Number(u32),
            Text(String),
        }
        match Held::deserialize(d)? {
            Held::Number(n) => Ok(FileFormat(n)),
            Held::Text(t) => t.parse().map_err(serde::de::Error::custom),
        }
    }
}

/// The format named by the `format` of a file as JSON: a number or a text (`"2026.12.18"`);
/// none for anything else.
pub fn of_value(value: &serde_json::Value) -> Option<FileFormat> {
    match value {
        serde_json::Value::Number(n) => Some(FileFormat(n.as_u64().map_or(u32::MAX, |n| u32::try_from(n).unwrap_or(u32::MAX)))),
        serde_json::Value::String(t) => t.parse().ok(),
        _ => None,
    }
}

#[cfg(test)]
mod tests;
