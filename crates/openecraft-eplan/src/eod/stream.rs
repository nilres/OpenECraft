//! The properties of an object: the number of a property (16 bits) and its value, one after the other, up to the
//! number 0. Neither the kind nor the length of a value is stated. Kinds that are not known are found by trying:
//! behind a value another property has to follow, up to the end of the stream.

use super::types::{Class, Kinds};
use std::collections::{HashMap, HashSet};

/// How a value is stored.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    /// Integers of 1, 2, 4 and 8 bytes.
    U8,
    U16,
    I32,
    I64,
    /// A number of 8 bytes, a point of two and of three, a rectangle of four.
    F64,
    Point,
    Point3,
    Four,
    /// Class and id of an object, also with one more number.
    Ref,
    RefWith,
    Text,
    /// Texts by the number of a user property and an index.
    List,
    /// Bytes behind their length, which counts itself or not.
    Bytes,
    BytesAll,
    /// 16 bytes, an identifier.
    Guid,
    /// 16-bit integers and numbers up to `FFFF`.
    Shorts,
    Floats,
    /// As many numbers as fit: only what follows tells how many.
    Row,
    /// Properties of its own.
    Object,
    /// Behind a stated count.
    Texts,
    Refs,
    Numbers,
    Points,
    Points3,
    /// Parts the properties of the classes an object is derived from.
    Separator,
}

/// A value.
#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Int(i64),
    /// Numbers: one, a point, a rectangle or a row.
    Float(f64),
    Floats(Vec<f64>),
    /// Numbers of a user property.
    Numbers(u32, Vec<f64>),
    Point(f64, f64),
    Points(Vec<(f64, f64)>),
    Points3(Vec<[f64; 3]>),
    Ref(u16, u32),
    RefWith(u16, u32, u32),
    Refs(Vec<(u16, u32)>),
    Text(String),
    Texts(Vec<String>),
    List(Vec<(u16, u16, String)>),
    Bytes(Vec<u8>),
    Shorts(Vec<u16>),
    Object(u16, Vec<Prop>),
    None,
}

/// A property of an object.
#[derive(Clone, Debug, PartialEq)]
pub struct Prop {
    pub id: u16,
    pub kind: Kind,
    pub value: Value,
}

impl Kind {
    pub(super) fn named(name: &str) -> Option<Kind> {
        Some(match name {
            "b1" => Kind::U8,
            "s2" => Kind::U16,
            "i4" => Kind::I32,
            "i8" => Kind::I64,
            "d8" => Kind::F64,
            "p16" => Kind::Point,
            "p24" => Kind::Point3,
            "q32" => Kind::Four,
            "ref" => Kind::Ref,
            "rp" => Kind::RefWith,
            "str" => Kind::Text,
            "kv" => Kind::List,
            "blob" => Kind::Bytes,
            "blobS" => Kind::BytesAll,
            "g16" => Kind::Guid,
            "arr2" => Kind::Shorts,
            "arrd" => Kind::Floats,
            "dN" => Kind::Row,
            "obj" => Kind::Object,
            _ => return None,
        })
    }
}

/// Kinds tried for an unknown property, in this order.
const GUESSES: [Kind; 14] = [
    Kind::U16,
    Kind::Text,
    Kind::Ref,
    Kind::U8,
    Kind::I32,
    Kind::List,
    Kind::Object,
    Kind::F64,
    Kind::Point,
    Kind::RefWith,
    Kind::Four,
    Kind::Shorts,
    Kind::Floats,
    Kind::Bytes,
];
/// Lists with a stated count: number, count and values stand behind their own marks instead of the number of a property.
const TEXTS: u16 = 0x0380;
const NUMBERS: u16 = 0x0381;
const POINTS: u16 = 0x0382;
const REFS: [u16; 2] = [0x0388, 0x038A];
const OF_ANY_SIZE: u16 = 0x0389;
/// Bytes in front of the values of such a list.
const LIST_HEAD: usize = 11;
/// Smallest number of a property.
const FIRST: u16 = 0xE000;
const END: u16 = 0xFFFF;
/// Parameters of a shape: how many there are is told by the property in front of them.
const ROW: u16 = 0xEB1F;
const ROW_COUNT: u16 = 0xEB1E;
const ROW_MOST: usize = 32;
/// Parts an object may have, and with the usual kinds only.
const PARTS: u32 = 6;
const NONE: usize = usize::MAX;

/// The number of a property in files of the educational version: two groups of 5 bits have changed places.
pub(super) const fn swapped(id: u16) -> u16 {
    (id & 0xFC00) | ((id & 0x1F) << 5) | ((id >> 5) & 0x1F)
}

/// Reads properties. First with the usual kinds only, then also with those of the class. The last `tail` bytes may be
/// anything.
pub(super) fn parse(data: &[u8], edu: bool, usual: &Kinds, class: Option<&Class>, tail: usize, steps: usize) -> Option<Vec<Prop>> {
    let steps = steps.max(data.len());
    let none = Kinds::new();
    let (known, of_class, strict) = class.map_or((&none, &none, false), |c| (&c.known, &c.kinds, c.strict));
    let mut search = Search { data, edu, known, usual, of_class, strict, loose: false, more: strict, tail, found: HashMap::new(), ends: HashMap::new(), nodes: Vec::new(), outer: Vec::new() };
    if strict {
        return search.run(steps);
    }
    search.run(steps).or_else(|| {
        search.more = true;
        search.run(steps)
    })
}

/// Reads properties like [`parse`], but where the kind of a property does not fit it tries the others too. Also the kinds
/// it found of properties without a known one.
pub(super) fn parse_loose(data: &[u8], edu: bool, kinds: &Kinds, tail: usize, steps: usize) -> Option<(Vec<Prop>, Kinds)> {
    let none = Kinds::new();
    let mut search = Search {
        data,
        edu,
        known: &none,
        usual: kinds,
        of_class: &none,
        strict: false,
        loose: true,
        more: false,
        tail,
        found: HashMap::new(),
        ends: HashMap::new(),
        nodes: Vec::new(),
        outer: Vec::new(),
    };
    let steps = steps.max(data.len());
    let props = search.run(steps).or_else(|| {
        search.more = true;
        search.run(steps)
    })?;
    Some((props, search.found))
}

/// A value read: where it is, the one in front of it and, of an object, its last property.
struct Node {
    id: u16,
    kind: Kind,
    at: usize,
    end: usize,
    before: usize,
    inner: usize,
    /// Count of the last [`ROW_COUNT`] of this object.
    row: Option<usize>,
}

/// What goes on behind an object.
struct Outer {
    term: u16,
    last: usize,
    id: u16,
    level: usize,
    outer: usize,
    /// Where the object starts.
    at: usize,
    /// How many objects are around its content.
    depth: usize,
}

/// The most objects in objects: reading them calls itself for each.
const DEEPEST: usize = 128;

#[derive(Clone, Copy)]
struct State {
    pos: usize,
    /// Number that ends the object.
    term: u16,
    last: usize,
    outer: usize,
    level: usize,
}

/// A way to go on.
#[derive(Clone, Copy)]
enum Way {
    Done,
    Close,
    Part,
    List(Kind, usize),
    Value(Kind),
    Row(usize),
}

/// What a way changed besides the state.
enum Change {
    Nothing,
    Part,
    /// The kind of a property was guessed; what was known before.
    Found(u16, usize),
}

struct Step {
    key: Key,
    state: State,
    ways: Vec<Way>,
    next: usize,
    change: Change,
    nodes: usize,
    outer: usize,
}

/// All that decides whether a state leads to the end.
type Key = (usize, u16, usize, u32, Option<usize>, usize);

struct Search<'a> {
    data: &'a [u8],
    edu: bool,
    known: &'a Kinds,
    usual: &'a Kinds,
    of_class: &'a Kinds,
    strict: bool,
    /// Known kinds are only tried first.
    loose: bool,
    /// Also the kinds of the class and more than one part.
    more: bool,
    tail: usize,
    found: Kinds,
    /// Where a value of a kind at a place ends.
    ends: HashMap<(usize, Kind), Option<usize>>,
    nodes: Vec<Node>,
    outer: Vec<Outer>,
}

impl Search<'_> {
    fn number(&self, at: usize) -> u16 {
        let n = u16::from_le_bytes([self.data[at], self.data[at + 1]]);
        if self.edu {
            swapped(n)
        } else {
            n
        }
    }

    fn row_of(&self, node: usize) -> Option<usize> {
        self.nodes.get(node).and_then(|n| n.row)
    }

    /// Depth first, without recursion: records have thousands of properties.
    fn run(&mut self, most: usize) -> Option<Vec<Prop>> {
        (self.nodes, self.outer, self.found) = (Vec::new(), Vec::new(), Kinds::new());
        let mut levels: HashMap<(u16, Option<usize>, usize), usize> = HashMap::new();
        let mut guesses: HashMap<(usize, u16, Kind), usize> = HashMap::new();
        let mut failed: HashSet<Key> = HashSet::new();
        let (mut parts, mut guess, mut steps) = (0, 0, 0);
        let mut stack: Vec<Step> = Vec::new();
        let mut state = State { pos: 0, term: 0, last: NONE, outer: NONE, level: 0 };
        loop {
            let key = (state.pos, state.term, state.level, parts, self.row_of(state.last), guess);
            if !failed.contains(&key) {
                steps += 1;
                if steps > most {
                    return None;
                }
                let ways = self.ways(state, parts);
                stack.push(Step { key, state, ways, next: 0, change: Change::Nothing, nodes: self.nodes.len(), outer: self.outer.len() });
            }
            loop {
                let step = stack.last_mut()?;
                match std::mem::replace(&mut step.change, Change::Nothing) {
                    Change::Nothing => {}
                    Change::Part => parts -= 1,
                    Change::Found(id, before) => {
                        self.found.remove(&id);
                        guess = before;
                    }
                }
                self.nodes.truncate(step.nodes);
                self.outer.truncate(step.outer);
                let Some(&way) = step.ways.get(step.next) else {
                    failed.insert(step.key);
                    stack.pop();
                    continue;
                };
                step.next += 1;
                let from = step.state;
                if let Way::Done = way {
                    return Some(self.list(from.last));
                }
                let Some(to) = self.go(from, way, &mut levels) else { continue };
                step.change = match way {
                    Way::Part => {
                        parts += 1;
                        Change::Part
                    }
                    Way::Value(_) | Way::Row(_) => {
                        let id = self.number(from.pos);
                        if [self.known, self.usual, &self.found].iter().any(|kinds| kinds.contains_key(&id)) {
                            Change::Nothing
                        } else {
                            let kind = if let Way::Value(kind) = way { kind } else { Kind::Row };
                            let (before, next) = (guess, guesses.len() + 1);
                            self.found.insert(id, kind);
                            guess = *guesses.entry((before, id, kind)).or_insert(next);
                            Change::Found(id, before)
                        }
                    }
                    _ => Change::Nothing,
                };
                state = to;
                break;
            }
        }
    }

    /// The ways to go on, the most likely one first.
    fn ways(&mut self, s: State, parts: u32) -> Vec<Way> {
        let length = self.data.len();
        if s.pos + 2 > length {
            return Vec::new();
        }
        let id = self.number(s.pos);
        if id == s.term {
            if s.outer != NONE {
                return vec![Way::Close];
            }
            let rest = self.data.get(s.pos + 2..length.saturating_sub(self.tail)).unwrap_or_default();
            return if rest.iter().any(|&b| b != 0) { Vec::new() } else { vec![Way::Done] };
        }
        if id == END && s.term == 0 && parts < if self.more { PARTS } else { 1 } {
            return vec![Way::Part];
        }
        if id < FIRST {
            return self.lists(id, s.pos);
        }
        if id == END {
            return Vec::new();
        }
        let of_class = self.of_class.get(&id).copied();
        let known = [self.known, self.usual, &self.found].into_iter().find_map(|kinds| kinds.get(&id)).copied();
        let of_class = of_class.filter(|_| self.more);
        let kinds: Vec<Kind> = match (known, of_class) {
            (Some(k), _) if self.loose => std::iter::once(k).chain(GUESSES.into_iter().filter(|&g| g != k)).collect(),
            (_, Some(c)) if self.strict || c == Kind::BytesAll => vec![c],
            (Some(k), Some(c)) if c != k => vec![k, c],
            (Some(k), _) => vec![k],
            (None, Some(c)) => std::iter::once(c).chain(GUESSES.into_iter().filter(|&g| g != c)).collect(),
            (None, None) if self.strict => Vec::new(),
            (None, None) => GUESSES.to_vec(),
        };
        kinds
            .into_iter()
            .flat_map(|kind| match (kind, self.row_of(s.last).filter(|_| id == ROW)) {
                (Kind::Row, Some(n)) => vec![Way::Row(n)],
                (Kind::Row, None) => (0..=ROW_MOST).map(Way::Row).collect(),
                _ => vec![Way::Value(kind)],
            })
            .collect()
    }

    fn lists(&self, id: u16, pos: usize) -> Vec<Way> {
        let from = pos + LIST_HEAD;
        let Some(h) = self.data.get(pos..from) else { return Vec::new() };
        let count = u32::from_le_bytes([h[7], h[8], h[9], h[10]]) as usize;
        if count > if id == TEXTS { 512 } else { 4096 } {
            return Vec::new();
        }
        let sized = |kind: Kind| {
            let size = match kind {
                Kind::Refs => 6,
                Kind::Points => 16,
                Kind::Points3 => 24,
                _ => 8,
            };
            Some(from + size * count).filter(|&end| end <= self.data.len()).map(|end| Way::List(kind, end))
        };
        let texts = || (0..count).try_fold(from, |at, _| text_end(self.data, at)).map(|end| Way::List(Kind::Texts, end));
        match id {
            TEXTS => [texts(), sized(Kind::Refs)].into_iter().flatten().collect(),
            NUMBERS => sized(Kind::Numbers).into_iter().collect(),
            POINTS => [Kind::Points, Kind::Numbers].into_iter().filter_map(sized).collect(),
            OF_ANY_SIZE => [Kind::Points3, Kind::Refs, Kind::Points, Kind::Numbers].into_iter().filter_map(sized).collect(),
            _ if REFS.contains(&id) => sized(Kind::Refs).into_iter().collect(),
            _ => Vec::new(),
        }
    }

    /// Whether a property, a list or the end can be here.
    fn goes_on(&self, at: usize, end: bool) -> bool {
        let n = self.number(at);
        n >= FIRST || end && n == 0 || matches!(n, TEXTS | NUMBERS | POINTS | OF_ANY_SIZE) || REFS.contains(&n)
    }

    fn go(&mut self, s: State, way: Way, levels: &mut HashMap<(u16, Option<usize>, usize), usize>) -> Option<State> {
        let length = self.data.len();
        let (id, at) = (self.number(s.pos), s.pos + 2);
        let node = |kind, at, end| Node { id, kind, at, end, before: s.last, inner: NONE, row: None };
        let (new, end) = match way {
            Way::Done => return None,
            Way::Close => {
                let Outer { term, last, id, level, outer, at, .. } = self.outer[s.outer];
                let row = if id == ROW_COUNT { Some(2) } else { self.row_of(last) };
                self.nodes.push(Node { id, kind: Kind::Object, at, end: at, before: last, inner: s.last, row });
                return Some(State { pos: s.pos + 2, term, last: self.nodes.len() - 1, outer, level });
            }
            Way::Part => (node(Kind::Separator, at, at), at),
            Way::List(kind, end) => (node(kind, s.pos, end), end),
            Way::Value(Kind::Object) => {
                if at + 2 > length || at + 4 <= length && !self.goes_on(at + 2, false) {
                    return None;
                }
                let depth = self.outer.get(s.outer).map_or(1, |o| o.depth + 1);
                if depth > DEEPEST {
                    return None;
                }
                let next = levels.len() + 1;
                let level = *levels.entry((s.term, self.row_of(s.last), s.level)).or_insert(next);
                self.outer.push(Outer { term: s.term, last: s.last, id, level: s.level, outer: s.outer, at, depth });
                return Some(State { pos: at + 2, term: END, last: NONE, outer: self.outer.len() - 1, level });
            }
            Way::Row(n) => {
                let end = at + 8 * n;
                if end + 2 > length {
                    return None;
                }
                let next = self.number(end);
                let sound = |x: f64| x == 0.0 || x.is_infinite() || (1e-300..1e7).contains(&x.abs()) && x.abs() > 1e-300 || (x.abs() - UNSET).abs() < 1e40;
                if next < FIRST && next != 0 || !floats(&self.data[at..end]).all(sound) {
                    return None;
                }
                (node(Kind::Row, at, end), end)
            }
            Way::Value(kind) => {
                let end = match self.ends.get(&(at, kind)) {
                    Some(&end) => end,
                    None => {
                        let end = value_end(self.data, at, kind);
                        self.ends.insert((at, kind), end);
                        end
                    }
                }?;
                if end + 2 <= length && !self.goes_on(end, true) {
                    return None;
                }
                (node(kind, at, end), end)
            }
        };
        let row = if id == ROW_COUNT { values_of(self.data, &new).or(self.row_of(s.last)) } else { self.row_of(s.last) };
        self.nodes.push(Node { row, ..new });
        Some(State { pos: end, last: self.nodes.len() - 1, ..s })
    }

    /// The properties up to this one.
    fn list(&self, last: usize) -> Vec<Prop> {
        let mut out = Vec::new();
        let mut at = last;
        while let Some(n) = self.nodes.get(at) {
            let value = match n.kind {
                Kind::Object => Value::Object(u16_at(self.data, n.at), self.list(n.inner)),
                _ => value(self.data, n.at, n.end, n.kind, self.edu),
            };
            out.push(Prop { id: n.id, kind: n.kind, value });
            at = n.before;
        }
        out.reverse();
        out
    }
}

/// Stands for a parameter that is not set.
const UNSET: f64 = f64::MAX / 1e256;

/// How many values a property has, if it has more than one.
fn values_of(data: &[u8], n: &Node) -> Option<usize> {
    Some(match n.kind {
        Kind::Row => (n.end - n.at) / 8,
        Kind::Ref | Kind::Point => 2,
        Kind::RefWith | Kind::Point3 => 3,
        Kind::Four => 4,
        Kind::Shorts => (n.end - n.at) / 2 - 1,
        Kind::Floats => (n.end - n.at) / 8,
        Kind::List => match value(data, n.at, n.end, n.kind, false) {
            Value::List(l) => l.len(),
            _ => return None,
        },
        _ => return None,
    })
}

fn u16_at(data: &[u8], at: usize) -> u16 {
    u16::from_le_bytes([data[at], data[at + 1]])
}

fn u32_at(data: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([data[at], data[at + 1], data[at + 2], data[at + 3]])
}

fn floats(data: &[u8]) -> impl Iterator<Item = f64> + '_ {
    data.chunks_exact(8).map(|c| f64::from_le_bytes([c[0], c[1], c[2], c[3], c[4], c[5], c[6], c[7]]))
}

/// The end of a text: UTF-8 without control characters up to a zero.
fn text_end(data: &[u8], at: usize) -> Option<usize> {
    let rest = data.get(at..)?;
    let text = &rest[..rest.iter().position(|&b| b == 0)?];
    let ok = text.iter().all(|&b| b >= 32 || matches!(b, b'\t' | b'\r' | b'\n')) && std::str::from_utf8(text).is_ok();
    ok.then_some(at + text.len() + 1)
}

fn value_end(data: &[u8], at: usize, kind: Kind) -> Option<usize> {
    let sized = |n: usize| at.checked_add(n).filter(|&end| end <= data.len());
    match kind {
        Kind::U8 => sized(1),
        Kind::U16 => sized(2),
        Kind::I32 => sized(4),
        Kind::I64 | Kind::F64 => sized(8),
        Kind::Ref => sized(6),
        Kind::RefWith => sized(10),
        Kind::Point | Kind::Guid => sized(16),
        Kind::Point3 => sized(24),
        Kind::Four => sized(32),
        Kind::Text => text_end(data, at),
        Kind::Bytes => sized(4).and_then(|_| sized(4 + u32_at(data, at) as usize)),
        Kind::BytesAll => sized(4).map(|_| u32_at(data, at) as usize).filter(|&n| n >= 4).and_then(sized),
        Kind::List => {
            let mut at = at;
            while u16::from_le_bytes([*data.get(at)?, *data.get(at + 1)?]) != END {
                at = text_end(data, at + 4)?;
            }
            Some(at + 2)
        }
        Kind::Shorts | Kind::Floats => {
            let (size, mut at) = (if kind == Kind::Shorts { 2 } else { 8 }, at);
            while u16::from_le_bytes([*data.get(at)?, *data.get(at + 1)?]) != END {
                at += size;
            }
            Some(at + 2)
        }
        _ => None,
    }
}

fn value(data: &[u8], at: usize, end: usize, kind: Kind, edu: bool) -> Value {
    let d = &data[at..end];
    let text = |t: &[u8]| String::from_utf8_lossy(t).into_owned();
    let refs = |d: &[u8]| d.chunks_exact(6).map(|c| (u16_at(c, 0), u32_at(c, 2))).collect();
    match kind {
        Kind::U8 => Value::Int(d[0].into()),
        Kind::U16 => Value::Int(u16_at(d, 0).into()),
        Kind::I32 => Value::Int((u32_at(d, 0) as i32).into()),
        Kind::I64 => Value::Int((u64::from(u32_at(d, 0)) | u64::from(u32_at(d, 4)) << 32) as i64),
        Kind::F64 => Value::Float(floats(d).next().unwrap_or_default()),
        Kind::Point => {
            let v: Vec<f64> = floats(d).collect();
            Value::Point(v[0], v[1])
        }
        Kind::Point3 | Kind::Four | Kind::Row | Kind::Floats => Value::Floats(floats(d).collect()),
        Kind::Ref => Value::Ref(u16_at(d, 0), u32_at(d, 2)),
        Kind::RefWith => Value::RefWith(u16_at(d, 0), u32_at(d, 2), u32_at(d, 6)),
        Kind::Text => Value::Text(text(&d[..d.len() - 1])),
        Kind::Bytes | Kind::BytesAll => Value::Bytes(d[4..].to_vec()),
        Kind::Guid => Value::Bytes(d.to_vec()),
        Kind::Shorts => Value::Shorts(d[..d.len() - 2].chunks_exact(2).map(|c| u16_at(c, 0)).collect()),
        Kind::List => {
            let (mut out, mut at) = (Vec::new(), 0);
            while at + 4 < d.len() {
                let end = text_end(d, at + 4).unwrap_or(d.len());
                let id = u16_at(d, at);
                out.push((if edu { swapped(id) } else { id }, u16_at(d, at + 2), text(&d[at + 4..end - 1])));
                at = end;
            }
            Value::List(out)
        }
        Kind::Texts => Value::Texts(d[LIST_HEAD..].split_inclusive(|&b| b == 0).map(|t| text(&t[..t.len() - 1])).collect()),
        Kind::Refs => Value::Refs(refs(&d[LIST_HEAD..])),
        Kind::Numbers => Value::Numbers(u32_at(d, 2), floats(&d[LIST_HEAD..]).collect()),
        Kind::Points => Value::Points(d[LIST_HEAD..].chunks_exact(16).filter_map(|c| floats(c).next().zip(floats(&c[8..]).next())).collect()),
        Kind::Points3 => {
            let v: Vec<f64> = floats(&d[LIST_HEAD..]).collect();
            Value::Points3(v.chunks_exact(3).map(|c| [c[0], c[1], c[2]]).collect())
        }
        Kind::Object | Kind::Separator => Value::None,
    }
}
