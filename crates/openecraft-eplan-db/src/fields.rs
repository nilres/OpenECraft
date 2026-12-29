//! The list of fields of a record: a field id, then a value whose length follows from the type the directory gives the
//! field. The numbers are little endian.

use crate::schema::{Directory, FIRST_FIELD};
use crate::ObjectId;

/// The field with the number and type of the record itself, which every list begins with.
pub const OWN_ID: u16 = 60001;
/// Ends an object inside the list, and a set of properties.
const BREAK: u16 = 0xFFFF;
/// Ids of long lists: they hold the high byte of the field number, the byte behind them the low one.
const LISTS: std::ops::Range<u16> = 896..920;
/// How deep objects may stand inside each other.
const MAX_DEPTH: usize = 32;
/// The most values a long list may have.
const MAX_VALUES: usize = 1 << 20;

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
    Whole(i64),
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
    /// An object inside this one: its type and its fields.
    Inside(u16, Vec<Field>),
    /// Several values of one field. A short list is written as the field several times instead.
    List(Vec<Value>),
    /// Bytes of no known meaning.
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
        let bytes = self.take(n)?;
        let sign = if bytes.last()? & 0x80 == 0 { 0 } else { -1 };
        Some(Value::Whole(bytes.iter().rev().fold(sign, |v, b| v << 8 | i64::from(*b))))
    }

    /// A number that is a whole one or a real one of four bytes: whole ones, small as they are, would be no usual real number.
    fn either(&mut self) -> Option<Value> {
        let bytes = self.array()?;
        let real = f32::from_le_bytes(bytes);
        Some(if real.is_normal() { Value::Real(f64::from(real)) } else { Value::Whole(i64::from(i32::from_le_bytes(bytes))) })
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
            1 => self.take(1).map(|b| Value::Whole(i64::from(b[0]))),
            2 => self.whole(1),
            3 => self.whole(2),
            4 => self.whole(4),
            5 => self.either(),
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

    /// The values of the long list `id`, with the number of the field they belong to.
    fn list(&mut self, id: u16, directory: &Directory) -> Option<(u16, Value)> {
        let field = FIRST_FIELD + ((id - LISTS.start) << 8 | u16::from(self.take(1)?[0]));
        let size = self.long()? as usize;
        let mut inner = Reader { data: self.take(size)?, at: 0 };
        let count = inner.long()? as usize;
        let kind = directory.type_of(field)?;
        if matches!(kind, 1 | 2) {
            return (inner.data.len() == count.checked_add(4)?).then(|| (field, Value::Data(inner.data[4..].to_vec())));
        }
        if count > MAX_VALUES {
            return None;
        }
        let values = (0..count).map(|_| inner.value(kind)).collect::<Option<Vec<_>>>()?;
        (inner.at == inner.data.len()).then_some((field, Value::List(values)))
    }
}

/// The type of a field that begins an object inside the list.
const INSIDE: u8 = 13;

/// The fields of a list, and where it stopped if a field is not known or cut off. What stands behind the end of a list is
/// left from earlier and not read.
pub(crate) fn read(data: &[u8], directory: &Directory) -> (Vec<Field>, Option<Stop>) {
    let mut r = Reader { data, at: 0 };
    // The object read, outermost first: the field it stands in, its type and its fields.
    let mut open: Vec<(u16, u16, Vec<Field>)> = vec![(0, 0, Vec::new())];
    let close = |open: &mut Vec<(u16, u16, Vec<Field>)>| {
        let done = open.pop().expect("the record itself is open");
        match open.last_mut() {
            Some(outer) => outer.2.push(Field { id: done.0, value: Value::Inside(done.1, done.2) }),
            None => open.push(done),
        }
    };
    let stop = loop {
        let at = r.at;
        let id = match r.word() {
            Some(0) => break None,
            None => break Some(Stop { at, field: 0, kind: None }),
            Some(BREAK) => {
                close(&mut open);
                continue;
            }
            Some(id) => id,
        };
        let kind = directory.type_of(id);
        let read = if LISTS.contains(&id) {
            r.list(id, directory)
        } else if id < FIRST_FIELD {
            r.property(id).map(|p| (id, Value::Property(p)))
        } else if kind == Some(INSIDE) {
            if let Some(inside) = r.word().filter(|_| open.len() <= MAX_DEPTH) {
                open.push((id, inside, Vec::new()));
                continue;
            }
            None
        } else {
            kind.and_then(|k| r.value(k)).map(|v| (id, v))
        };
        match (read, open.last_mut()) {
            (Some((id, value)), Some(object)) => object.2.push(Field { id, value }),
            _ => break Some(Stop { at, field: id, kind }),
        }
    };
    while open.len() > 1 {
        close(&mut open);
    }
    (open.pop().map(|o| o.2).unwrap_or_default(), stop)
}

#[cfg(test)]
mod tests;
