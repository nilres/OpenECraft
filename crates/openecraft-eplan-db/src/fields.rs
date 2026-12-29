//! The list of fields of a record: a field id, then a value whose length follows from the type the directory gives the
//! field. The numbers are little endian.

use crate::schema::{Directory, FIRST_FIELD};
use crate::ObjectId;

/// The field with the number and type of the record itself, which every list begins with.
pub const OWN_ID: u16 = 60001;
/// Parts the list, and ends a set of properties.
const BREAK: u16 = 0xFFFF;
/// Ids of values with a length of their own (lists of points, references, solids).
const SIZED: std::ops::Range<u16> = 890..920;

#[derive(Clone, Debug, PartialEq)]
pub struct Field {
    pub id: u16,
    pub value: Value,
}

/// A property, text whatever it holds; several languages stand in one text (`de_DE@Pumpe;en_US@Pump`).
#[derive(Clone, Debug, PartialEq)]
pub struct Property {
    pub id: u16,
    pub index: u16,
    pub text: String,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    /// A number of one, two, four or eight bytes, as it stands there without a sign.
    Whole(u64),
    Real(f64),
    Point([f64; 2]),
    Point3([f64; 3]),
    Text(String),
    /// This record or a reference to another one.
    Object(ObjectId),
    /// A reference to a part of a record.
    Part(ObjectId, u32),
    Guid([u8; 16]),
    Properties(Vec<Property>),
    /// A property that stands in the list itself.
    Property(Property),
    /// A value of a kind only its length is known of.
    Data(Vec<u8>),
}

/// The place in the list where reading ended before its end; field 0: the list is cut off between two fields.
#[derive(Clone, Debug, PartialEq)]
pub struct Stop {
    pub at: usize,
    pub field: u16,
    /// The type of the field; none: there is no such field, or its value is cut off.
    pub kind: Option<u8>,
}

struct Reader<'a> {
    data: &'a [u8],
    at: usize,
}

impl<'a> Reader<'a> {
    fn take(&mut self, n: usize) -> Option<&'a [u8]> {
        let out = self.data.get(self.at..)?.get(..n)?;
        self.at += n;
        Some(out)
    }

    fn array<const N: usize>(&mut self) -> Option<[u8; N]> {
        self.take(N)?.try_into().ok()
    }

    fn word(&mut self) -> Option<u16> {
        self.array().map(u16::from_le_bytes)
    }

    fn long(&mut self) -> Option<u32> {
        self.array().map(u32::from_le_bytes)
    }

    fn real(&mut self) -> Option<f64> {
        self.array().map(f64::from_le_bytes)
    }

    fn whole(&mut self, n: usize) -> Option<Value> {
        Some(Value::Whole(self.take(n)?.iter().rev().fold(0, |v, b| v << 8 | u64::from(*b))))
    }

    /// A text up to its closing zero.
    fn text(&mut self) -> Option<String> {
        let rest = self.data.get(self.at..)?;
        let end = rest.iter().position(|b| *b == 0)?;
        self.at += end + 1;
        Some(String::from_utf8_lossy(&rest[..end]).into_owned())
    }

    fn object(&mut self) -> Option<ObjectId> {
        Some(ObjectId { kind: self.word()?, number: self.long()? })
    }

    fn property(&mut self, id: u16) -> Option<Property> {
        Some(Property { id, index: self.word()?, text: self.text()? })
    }

    fn properties(&mut self) -> Option<Value> {
        let mut out = Vec::new();
        loop {
            match self.word()? {
                BREAK => return Some(Value::Properties(out)),
                id => out.push(self.property(id)?),
            }
        }
    }

    /// The value of a field of type `kind`.
    fn value(&mut self, kind: u8) -> Option<Value> {
        match kind {
            1 | 2 => self.whole(1),
            3 | 13 => self.whole(2),
            4 | 5 => self.whole(4),
            8 => self.whole(8),
            6 => self.real().map(Value::Real),
            7 => Some(Value::Point([self.real()?, self.real()?])),
            19 => Some(Value::Point3([self.real()?, self.real()?, self.real()?])),
            9 | 10 | 17 => self.text().map(Value::Text),
            12 => self.properties(),
            14 | 15 => self.object().map(Value::Object),
            18 => Some(Value::Part(self.object()?, self.long()?)),
            20 => {
                // The length counts itself.
                let n = (self.long()? as usize).checked_sub(4)?;
                self.take(n).map(|d| Value::Data(d.to_vec()))
            }
            24 | 25 => self.array().map(Value::Guid),
            _ => None,
        }
    }
}

/// The fields of a list, and where it stopped if a field is not known or cut off. What stands behind the end of a list is
/// left from earlier and not read.
pub(crate) fn read(data: &[u8], directory: &Directory) -> (Vec<Field>, Option<Stop>) {
    let mut r = Reader { data, at: 0 };
    let mut out = Vec::new();
    loop {
        let at = r.at;
        let id = match r.word() {
            Some(0) => return (out, None),
            None => return (out, Some(Stop { at, field: 0, kind: None })),
            Some(BREAK) => continue,
            Some(id) => id,
        };
        let kind = directory.type_of(id);
        let value = if SIZED.contains(&id) {
            r.take(1).and_then(|_| r.long()).and_then(|n| r.take(n as usize)).map(|d| Value::Data(d.to_vec()))
        } else if id < FIRST_FIELD {
            r.property(id).map(Value::Property)
        } else {
            kind.and_then(|k| r.value(k))
        };
        match value {
            Some(value) => out.push(Field { id, value }),
            None => return (out, Some(Stop { at, field: id, kind })),
        }
    }
}

#[cfg(test)]
mod tests;
