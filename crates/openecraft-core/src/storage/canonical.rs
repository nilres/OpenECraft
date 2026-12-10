//! The one writer of the split files (plan 3.25, "Canonical writing"): the same
//! project always gives the same bytes, and a change of one property changes one line.
//!
//! - One property per line, indented by two spaces per level.
//! - A point stays on one line: the object of the numbers `x`, `y` and maybe `z`
//!   (`{"x": 120, "y": 80}`, how `geom::P` is written). So does every list of numbers,
//!   whatever its length (`[120, 80]`, `[12, 15, 18, 21]`), so that a list does not change
//!   its layout when it grows. A list of points has one point per line.
//! - Keys in the order they are serialized (a struct's field order; the maps of the
//!   project are sorted maps), with `id` first and then `name` and `tag`, so the
//!   second line of a record names it.
//! - A whole number without `.0` (`60`, not `60.0`); readers take both. The JSON does
//!   not tell a float of the model from one of a value kept as it was read (unknown
//!   fields, `import_sources`): those come back as whole numbers too, which every reader
//!   of a number takes.
//! - Values at their default are left out ([`crate::model::split_form`]).
//! - `\n` line ends and a final newline.
//!
//! The value is written straight from its `Serialize`: a list or an object is laid out
//! when it ends; the JSON of a `RawValue` (a record kept as it was read) is written as it
//! is read. [`Node`] is JSON read with the order of its keys kept (`serde_json::Value`
//! sorts them: the crate is built without `preserve_order`), for the merge driver.

use serde::de::{DeserializeSeed, MapAccess, SeqAccess, Visitor};
use serde::ser::{SerializeMap, SerializeSeq};
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use serde_json::Value;
use std::cell::Cell;

/// Largest whole number an `f64` holds exactly (2⁵³).
const EXACT: f64 = 9_007_199_254_740_992.0;

/// JSON with the order of the keys kept. A whole number read as a float is held as a
/// whole number, so `60.0` and `60` are the same value.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Node {
    Value(Value),
    List(Vec<Node>),
    Map(Vec<(String, Node)>),
}

impl<'de> Deserialize<'de> for Node {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Node, D::Error> {
        struct V;
        impl<'de> Visitor<'de> for V {
            type Value = Node;
            fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
                f.write_str("JSON")
            }
            fn visit_bool<E>(self, v: bool) -> Result<Node, E> {
                Ok(Node::Value(v.into()))
            }
            fn visit_i64<E>(self, v: i64) -> Result<Node, E> {
                Ok(Node::Value(v.into()))
            }
            fn visit_u64<E>(self, v: u64) -> Result<Node, E> {
                Ok(Node::Value(v.into()))
            }
            fn visit_f64<E>(self, v: f64) -> Result<Node, E> {
                Ok(Node::Value(match whole(v) {
                    Some(n) => n.into(),
                    None => v.into(),
                }))
            }
            fn visit_str<E>(self, v: &str) -> Result<Node, E> {
                Ok(Node::Value(v.into()))
            }
            fn visit_unit<E>(self) -> Result<Node, E> {
                Ok(Node::Value(Value::Null))
            }
            fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Node, A::Error> {
                let mut list = Vec::new();
                while let Some(item) = seq.next_element()? {
                    list.push(item);
                }
                Ok(Node::List(list))
            }
            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Node, A::Error> {
                let mut entries = Vec::new();
                while let Some(entry) = map.next_entry()? {
                    entries.push(entry);
                }
                Ok(Node::Map(entries))
            }
        }
        d.deserialize_any(V)
    }
}

impl Node {
    /// A point: the object of the numbers `x`, `y` and maybe `z`, written on one line.
    pub(crate) fn is_point(&self) -> bool {
        let Node::Map(fields) = self else { return false };
        let keys = || fields.iter().map(|(key, _)| key.as_str());
        (keys().eq(["x", "y"]) || keys().eq(["x", "y", "z"])) && fields.iter().all(|(_, value)| matches!(value, Node::Value(Value::Number(_))))
    }
}

impl Serialize for Node {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        match self {
            Node::Value(v) => v.serialize(s),
            Node::List(list) => {
                let mut seq = s.serialize_seq(Some(list.len()))?;
                for item in list {
                    seq.serialize_element(item)?;
                }
                seq.end()
            }
            Node::Map(entries) => {
                let mut map = s.serialize_map(Some(entries.len()))?;
                for (key, value) in entries {
                    map.serialize_entry(key, value)?;
                }
                map.end()
            }
        }
    }
}

/// Content of a split file.
pub fn canonical<T: Serialize + ?Sized>(value: &T) -> Result<Vec<u8>, String> {
    crate::model::split_form(|| bytes(value)).map_err(super::unwritable)
}

/// [`canonical`] of a node.
pub(crate) fn written(node: &Node) -> Vec<u8> {
    // A node holds nothing but JSON: it is always written.
    bytes(node).unwrap_or_default()
}

/// The value written by [`Ser`] straight from its `Serialize`, without the text of its JSON
/// in between.
fn bytes<T: Serialize + ?Sized>(value: &T) -> Result<Vec<u8>, Error> {
    let mut w = Writer { levels: LEVELS.with(Cell::take) };
    if w.levels.is_empty() {
        w.levels.push(Level::default());
    }
    w.levels[0].text.clear();
    let written = value.serialize(Ser { w: &mut w, depth: 0 });
    let mut out = std::mem::take(&mut w.levels[0].text);
    // What a large file needed is not kept.
    for level in &mut w.levels {
        level.text.clear();
        level.text.shrink_to(KEPT);
        level.items.clear();
        level.items.shrink_to(KEPT / std::mem::size_of::<Item>());
    }
    LEVELS.with(|levels| levels.set(w.levels));
    written?;
    out.push(b'\n');
    Ok(out)
}

thread_local! {
    /// The levels are kept for the next file: a project is thousands of small files.
    static LEVELS: Cell<Vec<Level>> = const { Cell::new(Vec::new()) };
}

/// Bytes a level keeps of its text (and its items) for the next file.
const KEPT: usize = 64 * 1024;

#[derive(Debug)]
struct Error(String);

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for Error {}

impl serde::ser::Error for Error {
    fn custom<T: std::fmt::Display>(msg: T) -> Self {
        Error(msg.to_string())
    }
}

/// The text of the open lists and objects, one level per depth: a value of depth `d` is
/// written to the text of level `d`; a list or object of depth `d` collects its items in
/// level `d + 1` and lays them out in level `d` when it ends, when it knows whether they
/// are numbers only and where `id`, `name` and `tag` are.
struct Writer {
    levels: Vec<Level>,
}

#[derive(Default)]
struct Level {
    text: Vec<u8>,
    items: Vec<Item>,
}

/// An item of a list (no key) or an object, as ranges of the text of its level.
#[derive(Clone, Copy)]
struct Item {
    key: (usize, usize),
    value: (usize, usize),
    number: bool,
}

/// What a value was: a number (lists of numbers and points stay on one line) or not.
#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Number,
    Other,
}

/// The token of `serde_json::value::RawValue`, which serializes as a struct of one field.
const RAW: &str = "$serde_json::private::RawValue";

fn json<T: Serialize + ?Sized>(text: &mut Vec<u8>, value: &T) {
    // Writing to a `Vec` does not fail; serde_json writes numbers and strings as JSON does.
    let _ = serde_json::to_writer(text, value);
}

/// A whole number of a float as a whole number: `60`, not `60.0`. -0.0 keeps its sign.
pub(crate) fn whole(v: f64) -> Option<i64> {
    (v.is_finite() && v.fract() == 0.0 && v.abs() < EXACT && !(v == 0.0 && v.is_sign_negative())).then_some(v as i64)
}

fn indent(out: &mut Vec<u8>, depth: usize) {
    for _ in 0..depth {
        out.extend_from_slice(b"  ");
    }
}

/// Writes one value of depth `depth`.
struct Ser<'a> {
    w: &'a mut Writer,
    depth: usize,
}

impl<'a> Ser<'a> {
    fn text(&mut self) -> &mut Vec<u8> {
        &mut self.w.levels[self.depth].text
    }

    fn scalar<T: Serialize + ?Sized>(mut self, value: &T, kind: Kind) -> Result<Kind, Error> {
        json(self.text(), value);
        Ok(kind)
    }

    fn float(mut self, v: f64, write: impl FnOnce(&mut Vec<u8>)) -> Result<Kind, Error> {
        match whole(v) {
            Some(n) => json(self.text(), &n),
            None => write(self.text()),
        }
        // NaN and the infinities are written as `null`.
        Ok(if v.is_finite() { Kind::Number } else { Kind::Other })
    }

    fn open(self, map: bool, variant: Option<&'static str>) -> Result<Compound<'a>, Error> {
        let Ser { w, depth } = self;
        let mut c = Compound { w, depth, map, wrapped: false, raw: None };
        if let Some(variant) = variant {
            // `{"Variant": [...]}` or `{"Variant": {...}}`, as serde_json writes it.
            c.begin(depth);
            c.key_at(depth, variant);
            c.depth = depth + 1;
            c.wrapped = true;
        }
        c.begin(c.depth);
        Ok(c)
    }
}

/// An open list or object of depth `depth` (or the inner one of a variant, `wrapped`).
struct Compound<'a> {
    w: &'a mut Writer,
    depth: usize,
    map: bool,
    wrapped: bool,
    /// The value of a `RawValue`, written in place of the struct it serializes as.
    raw: Option<Kind>,
}

impl Compound<'_> {
    fn begin(&mut self, depth: usize) {
        if self.w.levels.len() < depth + 2 {
            self.w.levels.resize_with(depth + 2, Level::default);
        }
        let level = &mut self.w.levels[depth + 1];
        level.text.clear();
        level.items.clear();
    }

    /// Starts an item of the object of depth `depth` with the key `key`.
    fn key_at(&mut self, depth: usize, key: &str) {
        let level = &mut self.w.levels[depth + 1];
        let start = level.text.len();
        json(&mut level.text, key);
        let end = level.text.len();
        level.items.push(Item { key: (start, end), value: (end, end), number: false });
    }

    /// Starts an item of a list.
    fn item(&mut self) {
        let level = &mut self.w.levels[self.depth + 1];
        let at = level.text.len();
        level.items.push(Item { key: (at, at), value: (at, at), number: false });
    }

    /// Writes the value of the item last started.
    fn value<T: Serialize + ?Sized>(&mut self, value: &T) -> Result<(), Error> {
        let depth = self.depth + 1;
        let start = self.w.levels[depth].text.len();
        let kind = value.serialize(Ser { w: &mut *self.w, depth })?;
        let level = &mut self.w.levels[depth];
        let end = level.text.len();
        let item = level.items.last_mut().expect("an item was started");
        item.value = (start, end);
        item.number = kind == Kind::Number;
        Ok(())
    }

    fn key<T: Serialize + ?Sized>(&mut self, key: &T) -> Result<(), Error> {
        let level = &mut self.w.levels[self.depth + 1];
        let start = level.text.len();
        key.serialize(KeySer { text: &mut level.text })?;
        let end = level.text.len();
        level.items.push(Item { key: (start, end), value: (end, end), number: false });
        Ok(())
    }

    fn end(self) -> Result<Kind, Error> {
        if let Some(kind) = self.raw {
            return Ok(kind);
        }
        let Compound { w, depth, map, wrapped, .. } = self;
        let kind = close(w, depth, map);
        if wrapped {
            // The inner value is the value of the one item of the variant's object.
            let outer = depth - 1;
            let level = &mut w.levels[depth];
            let end = level.text.len();
            let item = level.items.last_mut().expect("the variant's key");
            item.value.1 = end;
            item.number = kind == Kind::Number;
            return Ok(close(w, outer, true));
        }
        Ok(kind)
    }
}

/// Lays out the items collected in level `depth + 1` in the text of level `depth`.
fn close(w: &mut Writer, depth: usize, map: bool) -> Kind {
    let (head, tail) = w.levels.split_at_mut(depth + 1);
    let (out, own) = (&mut head[depth].text, &tail[0]);
    let part = |(start, end): (usize, usize)| &own.text[start..end];
    let items = &own.items;
    if !map {
        if items.is_empty() {
            out.extend_from_slice(b"[]");
        } else if items.iter().all(|item| item.number) {
            out.push(b'[');
            for (i, item) in items.iter().enumerate() {
                if i > 0 {
                    out.extend_from_slice(b", ");
                }
                out.extend_from_slice(part(item.value));
            }
            out.push(b']');
        } else {
            out.push(b'[');
            for (i, item) in items.iter().enumerate() {
                out.extend_from_slice(if i > 0 { b",\n" } else { b"\n" });
                indent(out, depth + 1);
                out.extend_from_slice(part(item.value));
            }
            out.push(b'\n');
            indent(out, depth);
            out.push(b']');
        }
        return Kind::Other;
    }
    if items.is_empty() {
        out.extend_from_slice(b"{}");
        return Kind::Other;
    }
    let keys = || items.iter().map(|item| part(item.key));
    let xy = (keys().eq([&b"\"x\""[..], b"\"y\""]) || keys().eq([&b"\"x\""[..], b"\"y\"", b"\"z\""])) && items.iter().all(|item| item.number);
    if xy {
        out.push(b'{');
        for (i, item) in items.iter().enumerate() {
            if i > 0 {
                out.extend_from_slice(b", ");
            }
            out.extend_from_slice(part(item.key));
            out.extend_from_slice(b": ");
            out.extend_from_slice(part(item.value));
        }
        out.push(b'}');
        return Kind::Other;
    }
    // `id`, `name` and `tag` first, the others in the order they came.
    let rank = |item: &Item| FIRST_KEYS.iter().position(|first| part(item.key) == *first).unwrap_or(FIRST_KEYS.len());
    let mut i = 0;
    let mut write = |item: &Item, out: &mut Vec<u8>| {
        out.extend_from_slice(if i > 0 { b",\n" } else { b"\n" });
        i += 1;
        indent(out, depth + 1);
        out.extend_from_slice(part(item.key));
        out.extend_from_slice(b": ");
        out.extend_from_slice(part(item.value));
    };
    out.push(b'{');
    for first in 0..FIRST_KEYS.len() {
        for item in items.iter().filter(|item| rank(item) == first) {
            write(item, out);
        }
    }
    for item in items.iter().filter(|item| rank(item) == FIRST_KEYS.len()) {
        write(item, out);
    }
    out.push(b'\n');
    indent(out, depth);
    out.push(b'}');
    Kind::Other
}

/// The keys that come first in an object, in this order, as they are written.
const FIRST_KEYS: [&[u8]; 3] = [b"\"id\"", b"\"name\"", b"\"tag\""];

impl<'a> Serializer for Ser<'a> {
    type Ok = Kind;
    type Error = Error;
    type SerializeSeq = Compound<'a>;
    type SerializeTuple = Compound<'a>;
    type SerializeTupleStruct = Compound<'a>;
    type SerializeTupleVariant = Compound<'a>;
    type SerializeMap = Compound<'a>;
    type SerializeStruct = Compound<'a>;
    type SerializeStructVariant = Compound<'a>;

    fn serialize_bool(self, v: bool) -> Result<Kind, Error> {
        self.scalar(&v, Kind::Other)
    }
    fn serialize_i8(self, v: i8) -> Result<Kind, Error> {
        self.scalar(&v, Kind::Number)
    }
    fn serialize_i16(self, v: i16) -> Result<Kind, Error> {
        self.scalar(&v, Kind::Number)
    }
    fn serialize_i32(self, v: i32) -> Result<Kind, Error> {
        self.scalar(&v, Kind::Number)
    }
    fn serialize_i64(self, v: i64) -> Result<Kind, Error> {
        self.scalar(&v, Kind::Number)
    }
    fn serialize_i128(self, v: i128) -> Result<Kind, Error> {
        self.scalar(&v, Kind::Number)
    }
    fn serialize_u8(self, v: u8) -> Result<Kind, Error> {
        self.scalar(&v, Kind::Number)
    }
    fn serialize_u16(self, v: u16) -> Result<Kind, Error> {
        self.scalar(&v, Kind::Number)
    }
    fn serialize_u32(self, v: u32) -> Result<Kind, Error> {
        self.scalar(&v, Kind::Number)
    }
    fn serialize_u64(self, v: u64) -> Result<Kind, Error> {
        self.scalar(&v, Kind::Number)
    }
    fn serialize_u128(self, v: u128) -> Result<Kind, Error> {
        self.scalar(&v, Kind::Number)
    }
    fn serialize_f32(self, v: f32) -> Result<Kind, Error> {
        self.float(v as f64, |text| json(text, &v))
    }
    fn serialize_f64(self, v: f64) -> Result<Kind, Error> {
        self.float(v, |text| json(text, &v))
    }
    fn serialize_char(self, v: char) -> Result<Kind, Error> {
        self.scalar(&v, Kind::Other)
    }
    fn serialize_str(self, v: &str) -> Result<Kind, Error> {
        self.scalar(v, Kind::Other)
    }
    fn serialize_bytes(self, v: &[u8]) -> Result<Kind, Error> {
        let mut seq = self.serialize_seq(Some(v.len()))?;
        for byte in v {
            SerializeSeq::serialize_element(&mut seq, byte)?;
        }
        SerializeSeq::end(seq)
    }
    fn serialize_none(self) -> Result<Kind, Error> {
        self.serialize_unit()
    }
    fn serialize_some<T: Serialize + ?Sized>(self, value: &T) -> Result<Kind, Error> {
        value.serialize(self)
    }
    fn serialize_unit(mut self) -> Result<Kind, Error> {
        self.text().extend_from_slice(b"null");
        Ok(Kind::Other)
    }
    fn serialize_unit_struct(self, _name: &'static str) -> Result<Kind, Error> {
        self.serialize_unit()
    }
    fn serialize_unit_variant(self, _name: &'static str, _index: u32, variant: &'static str) -> Result<Kind, Error> {
        self.serialize_str(variant)
    }
    fn serialize_newtype_struct<T: Serialize + ?Sized>(self, _name: &'static str, value: &T) -> Result<Kind, Error> {
        value.serialize(self)
    }
    fn serialize_newtype_variant<T: Serialize + ?Sized>(self, _name: &'static str, _index: u32, variant: &'static str, value: &T) -> Result<Kind, Error> {
        let mut c = self.open(true, None)?;
        c.key_at(c.depth, variant);
        c.value(value)?;
        c.end()
    }
    fn serialize_seq(self, _len: Option<usize>) -> Result<Compound<'a>, Error> {
        self.open(false, None)
    }
    fn serialize_tuple(self, len: usize) -> Result<Compound<'a>, Error> {
        self.serialize_seq(Some(len))
    }
    fn serialize_tuple_struct(self, _name: &'static str, len: usize) -> Result<Compound<'a>, Error> {
        self.serialize_seq(Some(len))
    }
    fn serialize_tuple_variant(self, _name: &'static str, _index: u32, variant: &'static str, _len: usize) -> Result<Compound<'a>, Error> {
        self.open(false, Some(variant))
    }
    fn serialize_map(self, _len: Option<usize>) -> Result<Compound<'a>, Error> {
        self.open(true, None)
    }
    fn serialize_struct(self, name: &'static str, _len: usize) -> Result<Compound<'a>, Error> {
        let mut c = self.open(true, None)?;
        if name == RAW {
            c.raw = Some(Kind::Other);
        }
        Ok(c)
    }
    fn serialize_struct_variant(self, _name: &'static str, _index: u32, variant: &'static str, _len: usize) -> Result<Compound<'a>, Error> {
        self.open(true, Some(variant))
    }
}

impl SerializeSeq for Compound<'_> {
    type Ok = Kind;
    type Error = Error;
    fn serialize_element<T: Serialize + ?Sized>(&mut self, value: &T) -> Result<(), Error> {
        self.item();
        self.value(value)
    }
    fn end(self) -> Result<Kind, Error> {
        Compound::end(self)
    }
}

impl serde::ser::SerializeTuple for Compound<'_> {
    type Ok = Kind;
    type Error = Error;
    fn serialize_element<T: Serialize + ?Sized>(&mut self, value: &T) -> Result<(), Error> {
        SerializeSeq::serialize_element(self, value)
    }
    fn end(self) -> Result<Kind, Error> {
        Compound::end(self)
    }
}

impl serde::ser::SerializeTupleStruct for Compound<'_> {
    type Ok = Kind;
    type Error = Error;
    fn serialize_field<T: Serialize + ?Sized>(&mut self, value: &T) -> Result<(), Error> {
        SerializeSeq::serialize_element(self, value)
    }
    fn end(self) -> Result<Kind, Error> {
        Compound::end(self)
    }
}

impl serde::ser::SerializeTupleVariant for Compound<'_> {
    type Ok = Kind;
    type Error = Error;
    fn serialize_field<T: Serialize + ?Sized>(&mut self, value: &T) -> Result<(), Error> {
        SerializeSeq::serialize_element(self, value)
    }
    fn end(self) -> Result<Kind, Error> {
        Compound::end(self)
    }
}

impl SerializeMap for Compound<'_> {
    type Ok = Kind;
    type Error = Error;
    fn serialize_key<T: Serialize + ?Sized>(&mut self, key: &T) -> Result<(), Error> {
        self.key(key)
    }
    fn serialize_value<T: Serialize + ?Sized>(&mut self, value: &T) -> Result<(), Error> {
        self.value(value)
    }
    fn end(self) -> Result<Kind, Error> {
        Compound::end(self)
    }
}

impl serde::ser::SerializeStruct for Compound<'_> {
    type Ok = Kind;
    type Error = Error;
    fn serialize_field<T: Serialize + ?Sized>(&mut self, key: &'static str, value: &T) -> Result<(), Error> {
        if self.raw.is_some() {
            // The JSON of a `RawValue`: read with the whole numbers of its floats as whole
            // numbers and written in this form.
            let Value::String(raw) = serde_json::to_value(value).map_err(|e| Error(e.to_string()))? else {
                return Err(Error("a raw value without its JSON".into()));
            };
            // In place of the struct: in the text of the struct's own depth.
            let mut de = serde_json::Deserializer::from_str(&raw);
            let kind = Ser { w: &mut *self.w, depth: self.depth }.deserialize(&mut de).and_then(|kind| de.end().map(|()| kind)).map_err(|e| Error(e.to_string()))?;
            self.raw = Some(kind);
            return Ok(());
        }
        self.key_at(self.depth, key);
        self.value(value)
    }
    fn end(self) -> Result<Kind, Error> {
        Compound::end(self)
    }
}

impl serde::ser::SerializeStructVariant for Compound<'_> {
    type Ok = Kind;
    type Error = Error;
    fn serialize_field<T: Serialize + ?Sized>(&mut self, key: &'static str, value: &T) -> Result<(), Error> {
        self.key_at(self.depth, key);
        self.value(value)
    }
    fn end(self) -> Result<Kind, Error> {
        Compound::end(self)
    }
}

/// Writes JSON as it is read, without a [`Node`] in between: the JSON of a `RawValue`.
impl<'de> DeserializeSeed<'de> for Ser<'_> {
    type Value = Kind;
    fn deserialize<D: Deserializer<'de>>(self, d: D) -> Result<Kind, D::Error> {
        d.deserialize_any(Transcode(self))
    }
}

struct Transcode<'a>(Ser<'a>);

fn de_error<E: serde::de::Error>(e: Error) -> E {
    E::custom(e)
}

impl<'de> Visitor<'de> for Transcode<'_> {
    type Value = Kind;
    fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str("JSON")
    }
    fn visit_bool<E: serde::de::Error>(self, v: bool) -> Result<Kind, E> {
        self.0.serialize_bool(v).map_err(de_error)
    }
    fn visit_i64<E: serde::de::Error>(self, v: i64) -> Result<Kind, E> {
        self.0.serialize_i64(v).map_err(de_error)
    }
    fn visit_u64<E: serde::de::Error>(self, v: u64) -> Result<Kind, E> {
        self.0.serialize_u64(v).map_err(de_error)
    }
    fn visit_f64<E: serde::de::Error>(self, v: f64) -> Result<Kind, E> {
        self.0.serialize_f64(v).map_err(de_error)
    }
    fn visit_str<E: serde::de::Error>(self, v: &str) -> Result<Kind, E> {
        self.0.serialize_str(v).map_err(de_error)
    }
    fn visit_unit<E: serde::de::Error>(self) -> Result<Kind, E> {
        self.0.serialize_unit().map_err(de_error)
    }
    fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Kind, A::Error> {
        let mut c = self.0.open(false, None).map_err(de_error)?;
        while seq.next_element_seed(Element(&mut c, false))?.is_some() {}
        c.end().map_err(de_error)
    }
    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Kind, A::Error> {
        let mut c = self.0.open(true, None).map_err(de_error)?;
        while map.next_key_seed(Key(&mut c))?.is_some() {
            map.next_value_seed(Element(&mut c, true))?;
        }
        c.end().map_err(de_error)
    }
}

/// An item of a list, or (`true`) the value of the key last read.
struct Element<'c, 'a>(&'c mut Compound<'a>, bool);

impl<'de> DeserializeSeed<'de> for Element<'_, '_> {
    type Value = ();
    fn deserialize<D: Deserializer<'de>>(self, d: D) -> Result<(), D::Error> {
        let Element(c, value_of_key) = self;
        if !value_of_key {
            c.item();
        }
        let depth = c.depth + 1;
        let start = c.w.levels[depth].text.len();
        let kind = Ser { w: &mut *c.w, depth }.deserialize(d)?;
        let level = &mut c.w.levels[depth];
        let end = level.text.len();
        let item = level.items.last_mut().expect("an item was started");
        item.value = (start, end);
        item.number = kind == Kind::Number;
        Ok(())
    }
}

/// The key of an object.
struct Key<'c, 'a>(&'c mut Compound<'a>);

impl<'de> DeserializeSeed<'de> for Key<'_, '_> {
    type Value = ();
    fn deserialize<D: Deserializer<'de>>(self, d: D) -> Result<(), D::Error> {
        d.deserialize_str(self)
    }
}

impl<'de> Visitor<'de> for Key<'_, '_> {
    type Value = ();
    fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str("a key")
    }
    fn visit_str<E: serde::de::Error>(self, v: &str) -> Result<(), E> {
        let depth = self.0.depth;
        self.0.key_at(depth, v);
        Ok(())
    }
}

/// Writes the key of an object: a text, or a number or a character as a text, as
/// serde_json does.
struct KeySer<'a> {
    text: &'a mut Vec<u8>,
}

impl KeySer<'_> {
    fn quoted(self, value: impl std::fmt::Display) -> Result<(), Error> {
        json(self.text, &value.to_string());
        Ok(())
    }
}

fn key_error() -> Error {
    Error("a key of an object must be a text".into())
}

impl Serializer for KeySer<'_> {
    type Ok = ();
    type Error = Error;
    type SerializeSeq = serde::ser::Impossible<(), Error>;
    type SerializeTuple = serde::ser::Impossible<(), Error>;
    type SerializeTupleStruct = serde::ser::Impossible<(), Error>;
    type SerializeTupleVariant = serde::ser::Impossible<(), Error>;
    type SerializeMap = serde::ser::Impossible<(), Error>;
    type SerializeStruct = serde::ser::Impossible<(), Error>;
    type SerializeStructVariant = serde::ser::Impossible<(), Error>;

    fn serialize_str(self, v: &str) -> Result<(), Error> {
        json(self.text, v);
        Ok(())
    }
    fn serialize_char(self, v: char) -> Result<(), Error> {
        self.quoted(v)
    }
    fn serialize_bool(self, v: bool) -> Result<(), Error> {
        self.quoted(v)
    }
    fn serialize_i8(self, v: i8) -> Result<(), Error> {
        self.quoted(v)
    }
    fn serialize_i16(self, v: i16) -> Result<(), Error> {
        self.quoted(v)
    }
    fn serialize_i32(self, v: i32) -> Result<(), Error> {
        self.quoted(v)
    }
    fn serialize_i64(self, v: i64) -> Result<(), Error> {
        self.quoted(v)
    }
    fn serialize_i128(self, v: i128) -> Result<(), Error> {
        self.quoted(v)
    }
    fn serialize_u8(self, v: u8) -> Result<(), Error> {
        self.quoted(v)
    }
    fn serialize_u16(self, v: u16) -> Result<(), Error> {
        self.quoted(v)
    }
    fn serialize_u32(self, v: u32) -> Result<(), Error> {
        self.quoted(v)
    }
    fn serialize_u64(self, v: u64) -> Result<(), Error> {
        self.quoted(v)
    }
    fn serialize_u128(self, v: u128) -> Result<(), Error> {
        self.quoted(v)
    }
    fn serialize_f32(self, _v: f32) -> Result<(), Error> {
        Err(key_error())
    }
    fn serialize_f64(self, _v: f64) -> Result<(), Error> {
        Err(key_error())
    }
    fn serialize_bytes(self, _v: &[u8]) -> Result<(), Error> {
        Err(key_error())
    }
    fn serialize_none(self) -> Result<(), Error> {
        Err(key_error())
    }
    fn serialize_some<T: Serialize + ?Sized>(self, _value: &T) -> Result<(), Error> {
        Err(key_error())
    }
    fn serialize_unit(self) -> Result<(), Error> {
        Err(key_error())
    }
    fn serialize_unit_struct(self, _name: &'static str) -> Result<(), Error> {
        Err(key_error())
    }
    fn serialize_unit_variant(self, _name: &'static str, _index: u32, variant: &'static str) -> Result<(), Error> {
        self.serialize_str(variant)
    }
    fn serialize_newtype_struct<T: Serialize + ?Sized>(self, _name: &'static str, value: &T) -> Result<(), Error> {
        value.serialize(self)
    }
    fn serialize_newtype_variant<T: Serialize + ?Sized>(self, _name: &'static str, _index: u32, _variant: &'static str, _value: &T) -> Result<(), Error> {
        Err(key_error())
    }
    fn serialize_seq(self, _len: Option<usize>) -> Result<Self::SerializeSeq, Error> {
        Err(key_error())
    }
    fn serialize_tuple(self, _len: usize) -> Result<Self::SerializeTuple, Error> {
        Err(key_error())
    }
    fn serialize_tuple_struct(self, _name: &'static str, _len: usize) -> Result<Self::SerializeTupleStruct, Error> {
        Err(key_error())
    }
    fn serialize_tuple_variant(self, _name: &'static str, _index: u32, _variant: &'static str, _len: usize) -> Result<Self::SerializeTupleVariant, Error> {
        Err(key_error())
    }
    fn serialize_map(self, _len: Option<usize>) -> Result<Self::SerializeMap, Error> {
        Err(key_error())
    }
    fn serialize_struct(self, _name: &'static str, _len: usize) -> Result<Self::SerializeStruct, Error> {
        Err(key_error())
    }
    fn serialize_struct_variant(self, _name: &'static str, _index: u32, _variant: &'static str, _len: usize) -> Result<Self::SerializeStructVariant, Error> {
        Err(key_error())
    }
}

#[cfg(test)]
mod tests;
