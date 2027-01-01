//! Finds the numbers no file can hold: JSON has no NaN and no infinity, both are written as `null`, which no number
//! field reads. The same walk finds the numbers beyond the limits of a project ([`crate::limits`]).

use serde::ser::{self, Serialize};
use std::fmt::{self, Display, Write};

/// The path of the first number in `value` that is not finite (`pages[1].symbols[0].pos.x`), as the fields are written.
pub fn first_not_finite<T: Serialize + ?Sized>(value: &T) -> Option<String> {
    let mut look = Look { path: Vec::new(), found: Vec::new(), all: false, skip: &[], places: None, beyond: None };
    _ = value.serialize(&mut look);
    look.found.pop()
}

/// The paths of all numbers in `value` that are not finite.
pub fn all_not_finite<T: Serialize + ?Sized>(value: &T) -> Vec<String> {
    let mut look = Look { path: Vec::new(), found: Vec::new(), all: true, skip: &[], places: None, beyond: None };
    _ = value.serialize(&mut look);
    look.found
}

/// [`all_not_finite`], each with whether it is negative.
pub fn all_not_finite_signed<T: Serialize + ?Sized>(value: &T) -> Vec<(String, bool)> {
    let mut look = Look { path: Vec::new(), found: Vec::new(), all: true, skip: &[], places: Some(Vec::new()), beyond: None };
    _ = value.serialize(&mut look);
    look.found.into_iter().zip(look.places.unwrap_or_default().into_iter().map(|(_, negative)| negative)).collect()
}

/// [`all_not_finite`] without looking into the fields named `skip`, at whatever depth they stand.
pub fn all_not_finite_beside<T: Serialize + ?Sized>(value: &T, skip: &'static [&'static str]) -> Vec<String> {
    let mut look = Look { path: Vec::new(), found: Vec::new(), all: true, skip, places: None, beyond: None };
    _ = value.serialize(&mut look);
    look.found
}

/// `value` as JSON with a number too large for its field where one is not finite, which reads back as infinite through
/// [`serde_json::Value`] with its sign; none when it has no such number or cannot be written.
pub fn json_with_odd<T: Serialize + ?Sized>(value: &T) -> Option<serde_json::Value> {
    let mut look = Look { path: Vec::new(), found: Vec::new(), all: true, skip: &[], places: Some(Vec::new()), beyond: None };
    value.serialize(&mut look).ok()?;
    let places = look.places.filter(|places| !places.is_empty())?;
    let mut json = serde_json::to_value(value).ok()?;
    for (steps, negative) in &places {
        let at = steps.iter().try_fold(&mut json, |v, step| match step {
            Step::Field(name) => v.get_mut(*name),
            Step::Key(name) => v.get_mut(name.as_str()),
            Step::Index(i) => v.get_mut(*i),
        })?;
        *at = serde_json::Value::from(if *negative { -TOO_LARGE } else { TOO_LARGE });
    }
    Some(json)
}

/// Reads JSON that may hold numbers too large for their fields ([`json_with_odd`]).
pub fn read_with_odd<T: serde::de::DeserializeOwned>(text: &[u8]) -> Result<T, serde_json::Error> {
    serde_json::from_slice(text).or_else(|e| {
        let odd = std::str::from_utf8(text).is_ok_and(|text| text.contains("1e300") || text.contains("1e+300"));
        if odd { serde_json::from_value(serde_json::from_slice(text)?).map_err(|_| e) } else { Err(e) }
    })
}

/// Whether the JSON `text` may hold the value `null`, which is how a number that is not finite is written; the word in a text
/// (German for zero) is none.
pub fn holds_null(text: &str) -> bool {
    text.match_indices("null").any(|(at, _)| text[..at].trim_end().ends_with([':', ',', '[']) || at == 0)
}

/// What stands for a number that is not finite in the JSON of [`json_with_odd`].
pub const TOO_LARGE: f64 = 1e300;

/// The path of a number that is not finite in `after` and was not in `before`: `None` when each of them stood in such a
/// field before, at whatever place of its lists, so that what holds one already can still be changed.
pub fn first_brought<T: Serialize + ?Sized>(before: Option<&T>, after: &T) -> Option<String> {
    let first = first_not_finite(after)?;
    let Some(before) = before else { return Some(first) };
    let mut had = Had::of(&all_not_finite(before));
    all_not_finite(after).into_iter().find(|path| !had.take(path))
}

/// A number beyond its limit ([`crate::limits`]).
#[derive(Clone, Debug, PartialEq)]
pub struct Beyond {
    pub path: String,
    pub value: f64,
    /// The largest amount its field takes.
    pub most: f64,
}

/// The first number of `after` beyond its limit that `before` had not in such a field, as [`first_brought`].
pub fn first_beyond<T: Serialize + ?Sized>(before: Option<&T>, after: &T) -> Option<Beyond> {
    let found = all_beyond(after);
    if found.is_empty() {
        return None;
    }
    let mut had = Had::of(&before.map(all_beyond).unwrap_or_default().into_iter().map(|b| b.path).collect::<Vec<_>>());
    found.into_iter().find(|b| !had.take(&b.path))
}

fn all_beyond<T: Serialize + ?Sized>(value: &T) -> Vec<Beyond> {
    let mut look = Look { path: Vec::new(), found: Vec::new(), all: true, skip: &[], places: None, beyond: Some(Vec::new()) };
    _ = value.serialize(&mut look);
    look.beyond.unwrap_or_default()
}

/// The fields a value had odd numbers in, each as often as it had one.
struct Had(Vec<String>);

impl Had {
    fn of(paths: &[String]) -> Had {
        Had(paths.iter().map(|path| field_of(path)).collect())
    }

    /// Whether one of them stood in the field of `path`; it counts once.
    fn take(&mut self, path: &str) -> bool {
        let field = field_of(path);
        self.0.iter().position(|had| *had == field).map(|i| self.0.swap_remove(i)).is_some()
    }
}

/// `path` without the places in its lists.
fn field_of(path: &str) -> String {
    let mut inside = false;
    path.chars().filter(|c| {
        inside = *c == '[' || inside && *c != ']';
        !inside
    }).collect()
}

#[derive(Clone)]
enum Step {
    Field(&'static str),
    Key(String),
    Index(usize),
}

/// Goes over a value and notes the first number that is not finite, or `all`; `path` leads to where it is.
struct Look {
    path: Vec<Step>,
    found: Vec<String>,
    all: bool,
    /// Names of fields it does not look into.
    skip: &'static [&'static str],
    /// The places found and whether the number is negative, where they are asked for.
    places: Option<Vec<(Vec<Step>, bool)>>,
    /// The numbers beyond their limits, where these are asked for instead of those that are not finite.
    beyond: Option<Vec<Beyond>>,
}

impl Look {
    fn number(&mut self, v: f64) -> Result<(), Stop> {
        if self.beyond.is_some() {
            self.limit(v);
            return Ok(());
        }
        if v.is_finite() {
            return Ok(());
        }
        if let Some(places) = &mut self.places {
            places.push((self.path.clone(), v < 0.0));
        }
        self.found.push(self.text());
        if self.all { Ok(()) } else { Err(Stop::Found) }
    }

    /// Notes `v` when it is beyond the limit of its field: the last name on the way to it (`points[3][0]`: `points`).
    fn limit(&mut self, v: f64) {
        let name = self.path.iter().rev().find_map(|step| match step {
            Step::Field(name) => Some(*name),
            Step::Key(name) => Some(name.as_str()),
            Step::Index(_) => None,
        });
        if let Some(most) = name.and_then(|name| crate::limits::exceeded(name, v)) {
            let path = self.text();
            self.beyond.get_or_insert_default().push(Beyond { path, value: v, most });
        }
    }

    fn text(&self) -> String {
        let mut out = String::new();
        for step in &self.path {
            let dot = if out.is_empty() { "" } else { "." };
            let _ = match step {
                Step::Field(name) => write!(out, "{dot}{name}"),
                Step::Key(name) => write!(out, "{dot}{name}"),
                Step::Index(i) => write!(out, "[{i}]"),
            };
        }
        out
    }

    fn at<T: Serialize + ?Sized>(&mut self, step: Step, value: &T) -> Result<(), Stop> {
        let name = match &step {
            Step::Field(name) => name,
            Step::Key(name) => name.as_str(),
            Step::Index(_) => "",
        };
        if self.skip.contains(&name) {
            return Ok(());
        }
        self.path.push(step);
        value.serialize(&mut *self)?;
        self.path.pop();
        Ok(())
    }
}

#[derive(Debug)]
enum Stop {
    Found,
    /// The value itself cannot be written: told by the writer.
    Other,
}

impl Display for Stop {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Stop::Found => "a number that is not finite",
            Stop::Other => "a value that cannot be written",
        })
    }
}

impl std::error::Error for Stop {}

impl ser::Error for Stop {
    fn custom<T: Display>(_: T) -> Stop {
        Stop::Other
    }
}

macro_rules! nothing {
    ($($name:ident: $ty:ty),*) => { $(fn $name(self, _: $ty) -> Result<(), Stop> { Ok(()) })* };
}

impl<'a> ser::Serializer for &'a mut Look {
    type Ok = ();
    type Error = Stop;
    type SerializeSeq = Items<'a>;
    type SerializeTuple = Items<'a>;
    type SerializeTupleStruct = Items<'a>;
    type SerializeTupleVariant = Items<'a>;
    type SerializeMap = Items<'a>;
    type SerializeStruct = Items<'a>;
    type SerializeStructVariant = Items<'a>;

    nothing!(serialize_bool: bool, serialize_i8: i8, serialize_i16: i16, serialize_i32: i32, serialize_i64: i64, serialize_u8: u8,
        serialize_u16: u16, serialize_u64: u64, serialize_char: char, serialize_str: &str, serialize_bytes: &[u8],
        serialize_unit_struct: &'static str);

    fn serialize_u32(self, v: u32) -> Result<(), Stop> {
        self.number(f64::from(v))
    }

    fn serialize_f32(self, v: f32) -> Result<(), Stop> {
        self.number(f64::from(v))
    }

    fn serialize_f64(self, v: f64) -> Result<(), Stop> {
        self.number(v)
    }

    fn serialize_none(self) -> Result<(), Stop> {
        Ok(())
    }

    fn serialize_some<T: Serialize + ?Sized>(self, value: &T) -> Result<(), Stop> {
        value.serialize(self)
    }

    fn serialize_unit(self) -> Result<(), Stop> {
        Ok(())
    }

    fn serialize_unit_variant(self, _: &'static str, _: u32, _: &'static str) -> Result<(), Stop> {
        Ok(())
    }

    fn serialize_newtype_struct<T: Serialize + ?Sized>(self, _: &'static str, value: &T) -> Result<(), Stop> {
        value.serialize(self)
    }

    fn serialize_newtype_variant<T: Serialize + ?Sized>(self, _: &'static str, _: u32, variant: &'static str, value: &T) -> Result<(), Stop> {
        self.at(Step::Field(variant), value)
    }

    fn serialize_seq(self, _: Option<usize>) -> Result<Items<'a>, Stop> {
        Ok(Items::of(self))
    }

    fn serialize_tuple(self, _: usize) -> Result<Items<'a>, Stop> {
        Ok(Items::of(self))
    }

    fn serialize_tuple_struct(self, _: &'static str, _: usize) -> Result<Items<'a>, Stop> {
        Ok(Items::of(self))
    }

    fn serialize_tuple_variant(self, _: &'static str, _: u32, variant: &'static str, _: usize) -> Result<Items<'a>, Stop> {
        Ok(Items::of_variant(self, variant))
    }

    fn serialize_map(self, _: Option<usize>) -> Result<Items<'a>, Stop> {
        Ok(Items::of(self))
    }

    fn serialize_struct(self, _: &'static str, _: usize) -> Result<Items<'a>, Stop> {
        Ok(Items::of(self))
    }

    fn serialize_struct_variant(self, _: &'static str, _: u32, variant: &'static str, _: usize) -> Result<Items<'a>, Stop> {
        Ok(Items::of_variant(self, variant))
    }
}

/// The items of an open list, map or struct.
struct Items<'a> {
    look: &'a mut Look,
    next: usize,
    key: String,
    variant: bool,
}

impl<'a> Items<'a> {
    fn of(look: &'a mut Look) -> Items<'a> {
        Items { look, next: 0, key: String::new(), variant: false }
    }

    fn of_variant(look: &'a mut Look, variant: &'static str) -> Items<'a> {
        look.path.push(Step::Field(variant));
        Items { look, next: 0, key: String::new(), variant: true }
    }

    fn item<T: Serialize + ?Sized>(&mut self, value: &T) -> Result<(), Stop> {
        self.next += 1;
        self.look.at(Step::Index(self.next - 1), value)
    }

    fn close(self) -> Result<(), Stop> {
        if self.variant {
            self.look.path.pop();
        }
        Ok(())
    }
}

macro_rules! lists {
    ($($kind:ident $add:ident),*) => { $(
        impl ser::$kind for Items<'_> {
            type Ok = ();
            type Error = Stop;

            fn $add<T: Serialize + ?Sized>(&mut self, value: &T) -> Result<(), Stop> {
                self.item(value)
            }

            fn end(self) -> Result<(), Stop> {
                self.close()
            }
        }
    )* };
}

lists!(SerializeSeq serialize_element, SerializeTuple serialize_element, SerializeTupleStruct serialize_field, SerializeTupleVariant serialize_field);

macro_rules! structs {
    ($($kind:ident),*) => { $(
        impl ser::$kind for Items<'_> {
            type Ok = ();
            type Error = Stop;

            fn serialize_field<T: Serialize + ?Sized>(&mut self, name: &'static str, value: &T) -> Result<(), Stop> {
                self.look.at(Step::Field(name), value)
            }

            fn end(self) -> Result<(), Stop> {
                self.close()
            }
        }
    )* };
}

structs!(SerializeStruct, SerializeStructVariant);

impl ser::SerializeMap for Items<'_> {
    type Ok = ();
    type Error = Stop;

    fn serialize_key<T: Serialize + ?Sized>(&mut self, key: &T) -> Result<(), Stop> {
        self.key = match serde_json::to_value(key) {
            Ok(serde_json::Value::String(s)) => s,
            Ok(v) => v.to_string(),
            Err(_) => return Err(Stop::Other),
        };
        Ok(())
    }

    fn serialize_value<T: Serialize + ?Sized>(&mut self, value: &T) -> Result<(), Stop> {
        let key = std::mem::take(&mut self.key);
        self.look.at(Step::Key(key), value)
    }

    fn end(self) -> Result<(), Stop> {
        self.close()
    }
}

#[cfg(test)]
mod tests;
