//! The one writer of the split files (plan 3.25, "Canonical writing"): the same
//! project always gives the same bytes, and a change of one property changes one line.
//!
//! - One property per line, indented by two spaces per level.
//! - A point stays on one line: a list of two or three numbers (`[120, 80]`) or an
//!   object of the numbers `x`, `y` and maybe `z` (`{"x": 120, "y": 80}`, how
//!   `geom::P` is written); a list of points has one point per line.
//! - Keys in the order they are serialized (a struct's field order; the maps of the
//!   project are sorted maps), with `id` first and then `name` and `tag`, so the
//!   second line of a record names it.
//! - A whole number without `.0` (`60`, not `60.0`); readers take both.
//! - `\n` line ends and a final newline.
//!
//! `serde_json::Value` sorts its keys (the crate is built without `preserve_order`),
//! so the value is read back into a [`Node`], which keeps them as written.

use serde::de::{MapAccess, SeqAccess, Visitor};
use serde::ser::{SerializeMap, SerializeSeq};
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use serde_json::Value;

/// The keys that come first in an object, in this order.
const FIRST: [&str; 3] = ["id", "name", "tag"];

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
                // -0.0 keeps its sign (it is no whole number written as one).
                let whole = v.fract() == 0.0 && v.abs() < EXACT && !(v == 0.0 && v.is_sign_negative());
                Ok(Node::Value(if whole { (v as i64).into() } else { v.into() }))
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
    let text = serde_json::to_string(value).map_err(super::unwritable)?;
    let node: Node = serde_json::from_str(&text).map_err(super::unwritable)?;
    Ok(written(&node))
}

/// [`canonical`] of a node.
pub(crate) fn written(node: &Node) -> Vec<u8> {
    let mut out = String::new();
    write(&mut out, node, 0);
    out.push('\n');
    out.into_bytes()
}

fn write(out: &mut String, node: &Node, depth: usize) {
    match node {
        Node::Value(v) => out.push_str(&v.to_string()),
        Node::List(list) if list.is_empty() => out.push_str("[]"),
        Node::List(list) if is_point(list) => {
            out.push('[');
            for (i, item) in list.iter().enumerate() {
                if i > 0 {
                    out.push_str(", ");
                }
                write(out, item, depth);
            }
            out.push(']');
        }
        Node::List(list) => {
            out.push('[');
            for (i, item) in list.iter().enumerate() {
                out.push_str(if i > 0 { ",\n" } else { "\n" });
                indent(out, depth + 1);
                write(out, item, depth + 1);
            }
            out.push('\n');
            indent(out, depth);
            out.push(']');
        }
        Node::Map(entries) if entries.is_empty() => out.push_str("{}"),
        Node::Map(entries) if is_xy(entries) => {
            out.push('{');
            for (i, (key, value)) in entries.iter().enumerate() {
                if i > 0 {
                    out.push_str(", ");
                }
                out.push_str(&format!("\"{key}\": "));
                write(out, value, depth);
            }
            out.push('}');
        }
        Node::Map(entries) => {
            let mut sorted: Vec<&(String, Node)> = entries.iter().collect();
            sorted.sort_by_key(|(key, _)| FIRST.iter().position(|first| first == key).unwrap_or(FIRST.len()));
            out.push('{');
            for (i, (key, value)) in sorted.into_iter().enumerate() {
                out.push_str(if i > 0 { ",\n" } else { "\n" });
                indent(out, depth + 1);
                out.push_str(&Value::from(key.as_str()).to_string());
                out.push_str(": ");
                write(out, value, depth + 1);
            }
            out.push('\n');
            indent(out, depth);
            out.push('}');
        }
    }
}

/// Two or three numbers: a point (or a size), kept on one line.
fn is_point(list: &[Node]) -> bool {
    (2..=3).contains(&list.len()) && list.iter().all(|item| matches!(item, Node::Value(Value::Number(_))))
}

/// `x`, `y` and maybe `z`, in this order, all numbers: a point written as an object.
fn is_xy(entries: &[(String, Node)]) -> bool {
    let keys: Vec<&str> = entries.iter().map(|(key, _)| key.as_str()).collect();
    matches!(keys.as_slice(), ["x", "y"] | ["x", "y", "z"]) && entries.iter().all(|(_, value)| matches!(value, Node::Value(Value::Number(_))))
}

fn indent(out: &mut String, depth: usize) {
    out.extend(std::iter::repeat_n("  ", depth));
}

#[cfg(test)]
mod tests;
