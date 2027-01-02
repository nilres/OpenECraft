//! A network in LAD or FBD as statements.
//!
//! The parts are worked through in the order of the file, the order in which the PLC does, each with the values its
//! inputs have at that moment. A value goes on as an expression; where one of its variables is written before the value
//! is used, the program keeps it in a variable. What depends on a part that is not known is left out: a statement with
//! a guess in it would switch wrongly.

use crate::blocks::Member;
use crate::tags::Address;
use crate::text;
use crate::variables::{type_of, Scope, Variable, Variables};
use openecraft_base::xml::Element;
use openecraft_i18n::{tr, tr_fmt};
use std::collections::{HashMap, HashSet};

/// Parts that are blocks of the program, each with an instance.
const BLOCKS: [&str; 7] = ["TON", "TOF", "TP", "CTU", "CTD", "R_TRIG", "F_TRIG"];

/// Longer expressions go into a variable.
const LONG: usize = 400;

/// Deepest search for the part a value comes from.
const DEEP: usize = 200;

fn comparison(name: &str) -> Option<&'static str> {
    Some(match name {
        "Eq" => "=",
        "Ne" => "<>",
        "Gt" => ">",
        "Lt" => "<",
        "Ge" => ">=",
        "Le" => "<=",
        _ => return None,
    })
}

fn arithmetic(name: &str) -> Option<&'static str> {
    Some(match name {
        "Add" => "+",
        "Sub" => "-",
        "Mul" => "*",
        "Div" => "/",
        "Mod" => "MOD",
        _ => return None,
    })
}

/// How strongly the outermost operator of an expression binds.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Bind {
    Or,
    Xor,
    And,
    Atom,
}

#[derive(Clone, Debug)]
struct Value {
    text: String,
    bind: Bind,
    /// The variables in it.
    reads: Vec<usize>,
    /// Statements before it.
    born: usize,
    kind: Option<&'static str>,
}

impl Value {
    fn is(&self, text: &str) -> bool {
        self.text == text
    }

    fn within(&self, bind: Bind) -> String {
        if self.bind < bind { format!("({})", self.text) } else { self.text.clone() }
    }

    fn not(mut self) -> Value {
        self.text = match self.text.as_str() {
            "TRUE" => "FALSE".into(),
            "FALSE" => "TRUE".into(),
            _ => format!("NOT {}", self.within(Bind::Atom)),
        };
        self.bind = Bind::Atom;
        self
    }

    /// `self` and `other` in one expression.
    fn with(mut self, other: Value, text: String, bind: Bind) -> Value {
        self.born = self.born.max(other.born);
        self.reads.extend(other.reads);
        (self.text, self.bind) = (text, bind);
        self
    }

    /// The statement while the value is true.
    fn enables(&self, line: String) -> String {
        if self.is("TRUE") { line } else { format!("IF {} THEN {line} END_IF;", self.text) }
    }

    fn and(self, other: Value) -> Value {
        if other.is("TRUE") || self.is("FALSE") {
            self
        } else if self.is("TRUE") || other.is("FALSE") {
            other
        } else {
            let text = format!("{} AND {}", self.within(Bind::And), other.within(Bind::And));
            Value { kind: Some("BOOL"), ..self.with(other, text, Bind::And) }
        }
    }

    fn or(self, other: Value) -> Value {
        if other.is("FALSE") || self.is("TRUE") {
            self
        } else if self.is("FALSE") || other.is("TRUE") {
            other
        } else {
            let text = format!("{} OR {}", self.within(Bind::Or), other.within(Bind::Or));
            Value { kind: Some("BOOL"), ..self.with(other, text, Bind::Or) }
        }
    }

    fn xor(self, other: Value) -> Value {
        let text = format!("{} XOR {}", self.within(Bind::Xor), other.within(Bind::Xor));
        Value { kind: Some("BOOL"), ..self.with(other, text, Bind::Xor) }
    }
}

struct Part<'a> {
    name: &'a str,
    negated: Vec<&'a str>,
    /// The type a box works with.
    kind: Option<&'static str>,
    instance: Option<(bool, String)>,
}

#[derive(Clone, Copy)]
enum From<'a> {
    Rail,
    Operand(&'a Element),
    Part(usize, &'a str),
}

#[derive(Clone, Copy, PartialEq)]
enum State {
    Open,
    Working,
    Done,
}

type Pin<'a> = (usize, &'a str);

/// What a block brings to its networks.
pub struct Around<'a> {
    pub scope: Scope,
    pub name: &'a str,
    pub members: &'a [Member],
    /// Values of the constants by their names in capitals.
    pub constants: &'a HashMap<String, String>,
}

pub struct Net<'a, 'v> {
    vars: &'v mut Variables,
    around: &'v Around<'a>,
    number: usize,
    parts: Vec<Part<'a>>,
    from: HashMap<Pin<'a>, From<'a>>,
    /// Operands and parts that take an output.
    operands: HashMap<Pin<'a>, Vec<&'a Element>>,
    taken: HashSet<Pin<'a>>,
    state: Vec<State>,
    values: HashMap<Pin<'a>, Option<Value>>,
    written: HashMap<usize, usize>,
    /// Outputs with a variable of their own.
    kept: HashMap<Pin<'a>, usize>,
    /// Parts without an instance in the file have one here.
    instances: HashMap<usize, usize>,
    /// A value turned out to need a variable: once more from the start.
    again: bool,
    out: Vec<String>,
    open: Vec<String>,
    dropped: usize,
}

/// A constant as the program writes it.
pub fn literal(written: &str) -> Option<(String, &'static str)> {
    let s = written.trim();
    let upper = s.to_uppercase();
    if matches!(upper.as_str(), "TRUE" | "FALSE") {
        return Some((upper, "BOOL"));
    }
    if let Some((before, value)) = upper.split_once('#') {
        let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_');
        return match before {
            "T" | "TIME" | "LT" | "LTIME" => value.starts_with(|c: char| c.is_ascii_digit() || c == '-').then(|| (format!("T#{}", value.to_lowercase()), "TIME")),
            "BOOL" => literal(value),
            "2" | "8" | "16" if digits(value) => Some((upper.clone(), "INT")),
            _ if type_of(before).is_some() => literal(value).filter(|v| v.1 != "BOOL").map(|v| (v.0, if before.ends_with("REAL") { "REAL" } else { v.1 })),
            _ => None,
        };
    }
    let number = upper.strip_prefix('-').unwrap_or(&upper);
    if !number.starts_with(|c: char| c.is_ascii_digit()) || upper.parse::<f64>().is_err() {
        return None;
    }
    // `1.` is no number of the language.
    let whole = number.bytes().all(|b| b.is_ascii_digit());
    Some(if whole { (upper, "INT") } else { (format!("{:?}", upper.parse::<f64>().ok()?), "REAL") })
}

/// The name of an operand with the names of its structures, `Data.Pump[1].Run`; the error says why there is none.
fn path(symbol: &Element) -> Result<String, String> {
    let mut out = String::new();
    for c in symbol.children("Component") {
        let name = c.attr("Name").unwrap_or_default();
        if c.attr("SliceAccessModifier").is_some_and(|s| !s.is_empty() && s != "undef") {
            return Err(tr_fmt!("single bits or bytes of {}", name));
        }
        if !out.is_empty() {
            out.push('.');
        }
        out += name;
        for index in c.children("Access") {
            let value = text(index.child("Constant"), "ConstantValue");
            if value.is_empty() || value.parse::<i64>().is_err() {
                return Err(tr_fmt!("{} with an index that changes", name));
            }
            out += &format!("[{value}]");
        }
    }
    let plain = out.strip_suffix(":P").map(str::to_owned);
    Ok(plain.unwrap_or(out))
}

/// The word an operand takes a single bit of, `Word.%X3`, and the value of that bit.
fn bit(operand: &Element) -> Option<(Element, i64)> {
    let mut word = operand.clone();
    let symbol = word.children.iter_mut().find(|e| e.name == "Symbol")?;
    let last = symbol.children.iter_mut().rfind(|e| e.name == "Component")?;
    let at = last.attrs.iter().position(|a| a.0 == "SliceAccessModifier")?;
    let number: u32 = last.attrs[at].1.strip_prefix(['x', 'X'])?.parse().ok().filter(|n| *n < 63)?;
    last.attrs.remove(at);
    Some((word, 1 << number))
}

/// The name without the indexes, as the interface has it.
fn without_index(path: &str) -> String {
    let mut inside = false;
    path.chars().filter(|c| {
        inside |= *c == '[';
        let keep = !inside;
        inside &= *c != ']';
        keep
    }).collect()
}

fn instance(part: &Element) -> Option<(bool, String)> {
    let i = part.child("Instance")?;
    Some((i.attr("Scope") == Some("LocalVariable"), path(i).ok().filter(|p| !p.is_empty())?))
}

/// The timers and counters of a network, before any network is read: others may ask for their outputs.
pub fn declare_instances(graph: &Element, around: &Around, vars: &mut Variables) {
    for part in graph.child("Parts").into_iter().flat_map(|p| p.children("Part")) {
        let Some(kind) = BLOCKS.iter().find(|b| part.attr("Name") == Some(**b)) else { continue };
        let Some((local, name)) = instance(part) else { continue };
        let scope = around.scope.filter(|_| local);
        if vars.find(scope, &name).is_none() {
            vars.add(scope, around.name, Variable { written: name, kind: Some(kind), block: true, ..Default::default() });
        }
    }
}

/// The statements of a network and what of it is not among them.
pub fn statements(graph: &Element, number: usize, around: &Around, vars: &mut Variables) -> (Vec<String>, Vec<String>) {
    let mut net = Net::new(graph, number, around, vars);
    loop {
        net.run();
        if !net.again {
            break;
        }
    }
    let dropped = net.dropped;
    let mut open = net.open;
    if dropped > 0 {
        open.push(tr_fmt!("{} statements that depend on it", dropped));
    }
    (net.out, open)
}

impl<'a, 'v> Net<'a, 'v> {
    fn new(graph: &'a Element, number: usize, around: &'v Around<'a>, vars: &'v mut Variables) -> Self {
        let mut net = Net {
            vars, around, number, parts: Vec::new(), from: HashMap::new(), operands: HashMap::new(), taken: HashSet::new(), state: Vec::new(), values: HashMap::new(),
            written: HashMap::new(), kept: HashMap::new(), instances: HashMap::new(), again: false, out: Vec::new(), open: Vec::new(), dropped: 0,
        };
        let (mut operands, mut parts) = (HashMap::new(), HashMap::new());
        for e in graph.child("Parts").into_iter().flat_map(|p| &p.children) {
            let id = e.attr("UId").unwrap_or_default();
            if e.name == "Access" {
                operands.insert(id, e);
                continue;
            }
            parts.insert(id, net.parts.len());
            let kind = e.children("TemplateValue").find(|t| t.attr("Type") == Some("Type")).and_then(|t| type_of(&t.text));
            net.parts.push(Part {
                name: if e.name == "Part" { e.attr("Name").unwrap_or_default() } else { "" },
                negated: e.children("Negated").filter_map(|n| n.attr("Name")).collect(),
                kind,
                instance: instance(e),
            });
        }
        for wire in graph.child("Wires").into_iter().flat_map(|w| w.children("Wire")) {
            let Some((first, rest)) = wire.children.split_first() else { continue };
            let end = |e: &'a Element| parts.get(e.attr("UId").unwrap_or_default()).copied().zip(e.attr("Name"));
            let from = match first.name.as_str() {
                "Powerrail" => Some(From::Rail),
                "IdentCon" => operands.get(first.attr("UId").unwrap_or_default()).map(|e| From::Operand(e)),
                "NameCon" => end(first).map(|(p, pin)| From::Part(p, pin)),
                _ => None,
            };
            let Some(from) = from else { continue };
            for e in rest {
                if let (From::Part(p, pin), "IdentCon", Some(operand)) = (from, e.name.as_str(), operands.get(e.attr("UId").unwrap_or_default())) {
                    net.operands.entry((p, pin)).or_default().push(operand);
                } else if let ("NameCon", Some(to)) = (e.name.as_str(), end(e)) {
                    net.from.insert(to, from);
                    if let From::Part(p, pin) = from {
                        net.taken.insert((p, pin));
                    }
                }
            }
        }
        net
    }

    fn run(&mut self) {
        self.state = vec![State::Open; self.parts.len()];
        self.values.clear();
        self.written.clear();
        self.out.clear();
        self.open.clear();
        (self.again, self.dropped) = (false, 0);
        for i in 0..self.parts.len() {
            self.work(i, 0);
        }
    }

    fn missing(&mut self, what: String) {
        if !self.open.contains(&what) {
            self.open.push(what);
        }
    }

    fn constant(&self, text: &str, kind: &'static str) -> Value {
        Value { text: text.into(), bind: Bind::Atom, reads: Vec::new(), born: self.out.len(), kind: Some(kind) }
    }

    fn read(&self, i: usize) -> Value {
        Value { text: self.vars.all[i].name.clone(), bind: Bind::Atom, reads: vec![i], born: self.out.len(), kind: self.vars.all[i].kind }
    }

    /// The variable of an operand; `None`, and said, where the program can have none.
    fn variable(&mut self, operand: &Element) -> Option<usize> {
        if let Some(a) = operand.child("Address") {
            let kind = match a.attr("Type").unwrap_or_default() {
                "" => Some("BOOL"),
                t => type_of(t),
            };
            let bits: Option<usize> = a.attr("BitOffset").and_then(|b| b.parse().ok());
            let area = match a.attr("Area") {
                Some("Input") => "I",
                Some("Output") => "Q",
                Some("Memory") => "M",
                _ => "",
            };
            let size = match kind {
                Some("BOOL") => Some(""),
                Some("BYTE" | "SINT" | "USINT") => Some("B"),
                Some("WORD" | "INT" | "UINT") => Some("W"),
                Some("DWORD" | "DINT" | "UDINT" | "REAL" | "TIME") => Some("D"),
                _ => None,
            };
            let address = bits.zip(size).filter(|_| !area.is_empty()).map(|(b, size)| if size.is_empty() { format!("{area}{}.{}", b / 8, b % 8) } else { format!("{area}{size}{}", b / 8) });
            let Some(address) = address.and_then(|a| Address::read(&a)) else {
                self.missing(tr_fmt!("an address in {} of type {}", a.attr("Area").unwrap_or("?"), a.attr("Type").unwrap_or("?")));
                return None;
            };
            return Some(self.vars.at(&address).unwrap_or_else(|| {
                let written = address.text.trim_start_matches('%').to_owned();
                self.vars.add(None, "", Variable { written, kind, address: Some(address), ..Default::default() })
            }));
        }
        let Some(symbol) = operand.child("Symbol") else {
            self.missing(tr_fmt!("an operand of the kind {}", operand.attr("Scope").unwrap_or("?")));
            return None;
        };
        let path = match path(symbol) {
            Ok(p) if !p.is_empty() => p,
            Ok(_) => return None,
            Err(why) => {
                self.missing(why);
                return None;
            }
        };
        let scope = self.around.scope.filter(|_| operand.attr("Scope") == Some("LocalVariable"));
        let i = self.vars.find(scope, &path).unwrap_or_else(|| {
            let plain = without_index(&path);
            let member = self.around.members.iter().find(|m| scope.is_some() && m.path.eq_ignore_ascii_case(&plain));
            let kind = member.and_then(|m| type_of(&m.data_type));
            let unknown = member.filter(|_| kind.is_none()).map(|m| m.data_type.clone());
            self.vars.add(scope, self.around.name, Variable { written: path.clone(), kind, unknown, ..Default::default() })
        });
        let v = &self.vars.all[i];
        if v.block || v.unknown.is_some() {
            let what = tr_fmt!("{} of type {}", path, v.unknown.as_deref().or(v.kind).unwrap_or("?"));
            self.missing(what);
            return None;
        }
        Some(i)
    }

    /// The value of an operand now.
    fn operand(&mut self, operand: &Element) -> Option<Value> {
        if let Some(c) = operand.child("Constant") {
            let named = c.attr("Name").map(|n| n.trim_matches('"').to_uppercase());
            let written = named.as_ref().map_or(Some(text(Some(c), "ConstantValue")), |n| self.around.constants.get(n).map(String::as_str));
            let found = written.and_then(literal).map(|(value, kind)| {
                let value = if value.starts_with('-') { format!("({value})") } else { value };
                self.constant(&value, kind)
            });
            if found.is_none() {
                self.missing(tr_fmt!("the constant {}", c.attr("Name").or(written).unwrap_or("?")));
            }
            return found;
        }
        if let Some((word, value)) = bit(operand) {
            let i = self.variable(&word)?;
            let v = &mut self.vars.all[i];
            if matches!(v.kind.get_or_insert("WORD"), &mut ("BOOL" | "REAL" | "LREAL" | "TIME" | "LTIME")) {
                let what = tr_fmt!("single bits of {} of type {}", v.written, v.kind.unwrap_or("?"));
                self.missing(what);
                return None;
            }
            let word = self.read(i);
            return Some(Value { text: format!("(({} AND {value}) <> 0)", word.text), kind: Some("BOOL"), ..word });
        }
        // The output of a timer or counter through its instance.
        if let Some(path) = operand.child("Symbol").and_then(|s| path(s).ok()) {
            let scope = self.around.scope.filter(|_| operand.attr("Scope") == Some("LocalVariable"));
            if let Some((i, field)) = path.rsplit_once('.').and_then(|(of, field)| Some((self.vars.find(scope, of).filter(|i| self.vars.all[*i].block)?, field.to_uppercase()))) {
                let (name, of) = (self.vars.all[i].name.clone(), self.vars.all[i].kind.unwrap_or_default());
                let timer = matches!(of, "TON" | "TOF" | "TP");
                let (field, kind) = match field.as_str() {
                    "Q" => ("Q", "BOOL"),
                    "QU" if of == "CTU" => ("Q", "BOOL"),
                    "QD" if of == "CTD" => ("Q", "BOOL"),
                    "ET" if timer => ("ET", "TIME"),
                    "CV" if of.starts_with("CT") => ("CV", "INT"),
                    _ => {
                        self.missing(path);
                        return None;
                    }
                };
                return Some(self.output(i, &name, field, kind));
            }
        }
        self.variable(operand).map(|i| self.read(i))
    }

    fn output(&self, i: usize, name: &str, field: &str, kind: &'static str) -> Value {
        Value { text: format!("{name}.{field}"), bind: Bind::Atom, reads: vec![i], born: self.out.len(), kind: Some(kind) }
    }

    /// The value at an input now: `None` without a wire, `Some(None)` if it is not known.
    fn input(&mut self, part: usize, pin: &'a str, depth: usize) -> Option<Option<Value>> {
        let value = match *self.from.get(&(part, pin))? {
            From::Rail => Some(self.constant("TRUE", "BOOL")),
            From::Operand(e) => self.operand(e),
            From::Part(p, out) => {
                self.work(p, depth + 1);
                let value = self.values.get(&(p, out)).cloned().flatten();
                if let Some(v) = &value {
                    if self.stale(v) {
                        self.again |= self.keep((p, out), v.kind).is_some();
                    }
                }
                value
            }
        };
        // It holds now: what is written from here on counts.
        let value = value.map(|v| Value { born: self.out.len(), ..v });
        Some(value.map(|v| if self.parts[part].negated.contains(&pin) { v.not() } else { v }))
    }

    /// The variable for an output; `None` where it has one.
    fn keep(&mut self, pin: Pin<'a>, kind: Option<&'static str>) -> Option<usize> {
        if self.kept.contains_key(&pin) {
            return None;
        }
        let written = format!("N{}_{}_{}", self.number, pin.0 + 1, pin.1);
        let i = self.vars.add(None, self.around.name, Variable { written, kind, comment: format!("{}, network {}", self.around.name, self.number), ..Default::default() });
        self.kept.insert(pin, i);
        Some(i)
    }

    fn needed(&mut self, part: usize, pin: &'a str, depth: usize) -> Option<Value> {
        self.input(part, pin, depth).flatten()
    }

    /// The value at an input that may stay open.
    fn or(&mut self, part: usize, pin: &'a str, open: &str, kind: &'static str, depth: usize) -> Option<Value> {
        self.input(part, pin, depth).unwrap_or_else(|| Some(self.constant(open, kind)))
    }

    /// The variable of a value that is one, also negated.
    fn plain(&self, v: &Value) -> Option<usize> {
        let [i] = v.reads[..] else { return None };
        (self.vars.all[i].name == v.text.strip_prefix("NOT ").unwrap_or(&v.text)).then_some(i)
    }

    /// One of the variables of the value has been written since.
    fn stale(&self, v: &Value) -> bool {
        v.reads.iter().any(|r| self.written.get(r).is_some_and(|w| *w > v.born))
    }

    /// A value as one of type `kind`.
    fn typed(&mut self, value: Option<Value>, kind: Option<&'static str>) -> Option<Value> {
        if let (Some(v), Some(kind)) = (&value, kind) {
            if let Some(i) = self.plain(v) {
                self.vars.used_as(i, kind);
            }
        }
        value.map(|v| Value { kind: v.kind.or(kind), ..v })
    }

    /// The same type for both where the box does not say it.
    fn alike(&mut self, a: &Value, b: &Value) {
        for (a, b) in [(a, b), (b, a)] {
            let Some(i) = self.plain(a) else { continue };
            if let Some(j) = self.plain(b) {
                self.vars.alike(i, j);
            } else if let Some(kind) = b.kind {
                self.vars.used_as(i, kind);
            }
        }
    }

    fn state_all(&mut self, line: String, written: &[usize]) {
        self.out.push(line);
        for i in written {
            self.written.insert(*i, self.out.len());
        }
    }

    /// The operand the part writes.
    fn target(&mut self, part: usize) -> Option<usize> {
        match self.from.get(&(part, "operand")) {
            Some(From::Operand(e)) => self.variable(e),
            _ => None,
        }
    }

    /// A value goes out at `pin`, `on` its condition.
    fn give(&mut self, part: usize, pin: &'a str, value: Option<Value>, on: Option<&Value>) {
        let at = (part, pin);
        let operands = self.operands.get(&at).cloned().unwrap_or_default();
        let taken = self.taken.contains(&at);
        if !taken && operands.is_empty() {
            return;
        }
        let changed = value.iter().chain(on).any(|v| self.stale(v));
        if changed {
            self.missing(tr_fmt!("{}, which changes its own inputs", self.parts[part].name));
        }
        let Some(mut value) = value.filter(|_| !changed) else {
            self.dropped += operands.len();
            self.values.insert(at, None);
            return;
        };
        if self.parts[part].negated.contains(&pin) {
            value = value.not();
        }
        let always = on.is_none_or(|c| c.is("TRUE"));
        let when = |line: String| on.map_or(line.clone(), |c| c.enables(line));
        if taken && (!always || value.text.len() > LONG) {
            self.keep(at, value.kind);
        }
        if let Some(&i) = self.kept.get(&at) {
            let from = value.clone();
            self.state_all(when(format!("{} := {};", self.vars.all[i].name, value.text)), &[i]);
            value = self.read(i);
            self.alike(&value, &from);
        }
        // All of them get what it was before the first of them is written.
        let mut done = Vec::new();
        for operand in operands {
            let Some(i) = self.variable(operand) else {
                self.dropped += 1;
                continue;
            };
            if value.reads.iter().any(|r| done.contains(r)) {
                self.again |= self.keep(at, value.kind).is_some();
            }
            let target = self.read(i);
            self.alike(&target, &value);
            self.state_all(when(format!("{} := {};", target.text, value.text)), &[i]);
            done.push(i);
        }
        if value.reads.iter().any(|r| done.contains(r)) && taken {
            self.again |= self.keep(at, value.kind).is_some();
        }
        value.born = self.out.len();
        self.values.insert(at, Some(value));
    }

    /// The inputs `in1`, `in2`, … in their order.
    fn numbered(&self, part: usize) -> Vec<&'a str> {
        let mut pins: Vec<(u32, &str)> = self.from.keys().filter(|k| k.0 == part).filter_map(|k| Some((k.1.strip_prefix("in")?.parse().ok()?, k.1))).collect();
        pins.sort_unstable();
        pins.into_iter().map(|p| p.1).collect()
    }

    /// The instance of a block; `None` where the name belongs to one of another kind.
    fn block(&mut self, part: usize, kind: &'static str) -> Option<usize> {
        if let Some((local, name)) = self.parts[part].instance.clone() {
            let scope = self.around.scope.filter(|_| local);
            let found = self.vars.find(scope, &name).filter(|i| self.vars.all[*i].kind == Some(kind));
            if found.is_none() {
                self.missing(tr_fmt!("{} with the instance {} of another kind", kind, name));
            }
            return found;
        }
        if let Some(i) = self.instances.get(&part) {
            return Some(*i);
        }
        let written = format!("{kind}_N{}_{}", self.number, part + 1);
        let i = self.vars.add(None, self.around.name, Variable { written, kind: Some(kind), block: true, ..Default::default() });
        self.instances.insert(part, i);
        Some(i)
    }

    fn work(&mut self, i: usize, depth: usize) {
        if self.state[i] != State::Open || depth > DEEP {
            return;
        }
        self.state[i] = State::Working;
        self.part(i, depth);
        self.state[i] = State::Done;
    }

    fn part(&mut self, i: usize, depth: usize) {
        let (name, kind) = (self.parts[i].name, self.parts[i].kind);
        let bool = Some("BOOL");
        match name {
            "Contact" => {
                let (before, operand) = (self.needed(i, "in", depth), self.needed(i, "operand", depth));
                let operand = self.typed(operand, bool);
                self.give(i, "out", before.zip(operand).map(|(a, b)| a.and(b)), None);
            }
            "Not" => {
                let value = self.needed(i, "in", depth).map(Value::not);
                self.give(i, "out", value, None);
            }
            "A" | "O" | "X" => {
                let mut all = Some(self.constant(if name == "A" { "TRUE" } else { "FALSE" }, "BOOL"));
                let mut first = true;
                for pin in self.numbered(i) {
                    let value = self.needed(i, pin, depth);
                    let value = self.typed(value, bool);
                    all = all.zip(value).map(|(a, b)| match name {
                        "A" => a.and(b),
                        "O" => a.or(b),
                        _ if first => b,
                        _ => a.xor(b),
                    });
                    first = false;
                }
                self.give(i, "out", all.filter(|_| !first), None);
            }
            "Coil" | "SCoil" | "RCoil" => {
                let on = self.needed(i, "in", depth);
                let on = self.typed(on, bool);
                let to = self.target(i);
                if let (Some(on), Some(to)) = (&on, to) {
                    self.vars.used_as(to, "BOOL");
                    let v = self.vars.all[to].name.clone();
                    // The coil hands on what comes in, also where it is its own operand.
                    if self.taken.contains(&(i, "out")) && on.reads.contains(&to) {
                        self.again |= self.keep((i, "out"), bool).is_some();
                    }
                    self.give(i, "out", Some(on.clone()), None);
                    let on = self.values.get(&(i, "out")).cloned().flatten().unwrap_or(on.clone());
                    let line = match name {
                        "Coil" if self.parts[i].negated.contains(&"operand") => format!("{v} := {};", on.not().text),
                        "Coil" => format!("{v} := {};", on.text),
                        _ => on.enables(format!("{v} := {};", if name == "SCoil" { "TRUE" } else { "FALSE" })),
                    };
                    self.state_all(line, &[to]);
                } else {
                    self.dropped += 1;
                    self.give(i, "out", on, None);
                }
            }
            "Sr" | "Rs" => {
                let (set, reset) = if name == "Sr" { ("s", "r1") } else { ("s1", "r") };
                let (set, reset) = (self.or(i, set, "FALSE", "BOOL", depth), self.or(i, reset, "FALSE", "BOOL", depth));
                let (set, reset) = (self.typed(set, bool), self.typed(reset, bool));
                let Some(((set, reset), to)) = set.zip(reset).zip(self.target(i)) else {
                    self.dropped += 1;
                    self.give(i, "q", None, None);
                    return;
                };
                self.vars.used_as(to, "BOOL");
                let own = self.read(to);
                let value = if name == "Sr" { own.or(set).and(reset.not()) } else { set.or(own.and(reset.not())) };
                self.state_all(format!("{} := {};", self.vars.all[to].name, value.text), &[to]);
                let q = self.read(to);
                self.give(i, "q", Some(q), None);
            }
            "PContact" | "NContact" | "PBox" | "NBox" => {
                let contact = name.ends_with("Contact");
                // The wire in front of the contact ends at `pre`.
                let front = if self.from.contains_key(&(i, "pre")) { "pre" } else { "in" };
                let before = if contact { self.needed(i, front, depth) } else { Some(self.constant("TRUE", "BOOL")) };
                let now = self.needed(i, if contact { "operand" } else { "in" }, depth);
                let now = self.typed(now, bool);
                let rising = name.starts_with('P');
                let edge = match (now, self.from.get(&(i, "bit")).copied()) {
                    (None, _) => None,
                    (Some(now), Some(From::Operand(bit))) => self.variable(bit).map(|bit| {
                        self.vars.used_as(bit, "BOOL");
                        self.keep((i, "edge"), bool);
                        let to = self.kept[&(i, "edge")];
                        let old = self.read(bit);
                        let name = old.text.clone();
                        let edge = if rising { now.clone().and(old.not()) } else { old.and(now.clone().not()) };
                        self.state_all(format!("{} := {}; {name} := {};", self.vars.all[to].name, edge.text, now.text), &[to, bit]);
                        self.read(to)
                    }),
                    (Some(now), _) => self.block(i, if rising { "R_TRIG" } else { "F_TRIG" }).map(|at| {
                        let name = self.vars.all[at].name.clone();
                        self.state_all(format!("{name}(CLK := {});", now.text), &[at]);
                        self.output(at, &name, "Q", "BOOL")
                    }),
                };
                if edge.is_none() {
                    self.dropped += 1;
                }
                // What is in front of the contact has the edge memory in it.
                let before = before.filter(|v| !self.stale(v));
                self.give(i, "out", before.zip(edge).map(|(a, b)| a.and(b)), None);
            }
            "TON" | "TOF" | "TP" | "CTU" | "CTD" | "R_TRIG" | "F_TRIG" => self.call(i, name, depth),
            "Move" => {
                let on = self.or(i, "en", "TRUE", "BOOL", depth);
                let value = self.needed(i, "in", depth);
                let outs: Vec<&str> = self.operands.keys().chain(&self.taken).filter(|k| k.0 == i && k.1 != "eno").map(|k| k.1).collect::<std::collections::BTreeSet<_>>().into_iter().collect();
                self.boxed(i, on, value, &outs);
            }
            "Inc" | "Dec" => {
                let on = self.or(i, "en", "TRUE", "BOOL", depth);
                let to = self.target(i);
                if let Some((on, to)) = on.clone().zip(to) {
                    let on = self.held(i, on, &[to]);
                    self.vars.used_as(to, kind.unwrap_or("INT"));
                    let v = self.vars.all[to].name.clone();
                    let line = format!("{v} := {v} {} 1;", if name == "Inc" { "+" } else { "-" });
                    self.state_all(on.enables(line), &[to]);
                    self.give(i, "eno", Some(on), None);
                } else {
                    self.dropped += 1;
                    self.give(i, "eno", on, None);
                }
            }
            _ if arithmetic(name).is_some() => {
                let sign = arithmetic(name).unwrap_or_default();
                let on = self.or(i, "en", "TRUE", "BOOL", depth);
                let mut all: Option<Option<Value>> = None;
                for pin in self.numbered(i) {
                    let value = self.needed(i, pin, depth);
                    let value = self.typed(value, kind);
                    all = Some(match all {
                        None => value,
                        Some(before) => before.zip(value).map(|(a, b)| {
                            self.alike(&a, &b);
                            let text = format!("({} {sign} {})", a.text, b.text);
                            let kind = kind.or(a.kind).or(b.kind);
                            Value { kind, ..a.with(b, text, Bind::Atom) }
                        }),
                    });
                }
                let value = all.flatten().filter(|_| self.numbered(i).len() > 1);
                self.boxed(i, on, value, &["out"]);
            }
            _ if comparison(name).is_some() => {
                let sign = comparison(name).unwrap_or_default();
                let before = self.or(i, "pre", "TRUE", "BOOL", depth);
                let (a, b) = (self.needed(i, "in1", depth), self.needed(i, "in2", depth));
                let (a, b) = (self.typed(a, kind), self.typed(b, kind));
                let value = before.zip(a.zip(b)).map(|(before, (a, b))| {
                    self.alike(&a, &b);
                    let text = format!("({} {sign} {})", a.text, b.text);
                    let compared = Value { kind: Some("BOOL"), ..a.with(b, text, Bind::Atom) };
                    before.and(compared)
                });
                self.give(i, "out", value, None);
            }
            _ => {
                self.missing(if name.is_empty() { tr("a call of a block").into() } else { name.to_owned() });
                self.dropped += self.operands.iter().filter(|(pin, _)| pin.0 == i).map(|(_, to)| to.len()).sum::<usize>();
            }
        }
    }

    /// What enables a box holds until the box is done: it goes into a variable where the box writes one that is in it.
    fn held(&mut self, part: usize, on: Value, targets: &[usize]) -> Value {
        if !on.reads.iter().any(|r| targets.contains(r)) {
            return on;
        }
        self.keep((part, "en"), Some("BOOL"));
        let i = self.kept[&(part, "en")];
        self.state_all(format!("{} := {};", self.vars.all[i].name, on.text), &[i]);
        self.read(i)
    }

    /// A box that hands on a value while it is enabled.
    fn boxed(&mut self, i: usize, on: Option<Value>, value: Option<Value>, outs: &[&'a str]) {
        let targets: Vec<&Element> = outs.iter().filter_map(|pin| self.operands.get(&(i, *pin))).flatten().copied().collect();
        let targets: Vec<usize> = targets.into_iter().filter_map(|o| self.variable(o)).collect();
        let on = on.map(|v| self.held(i, v, &targets));
        for pin in outs {
            let both = on.as_ref().and(value.clone());
            self.give(i, pin, both, on.as_ref());
        }
        self.give(i, "eno", on, None);
    }

    fn call(&mut self, i: usize, name: &str, depth: usize) {
        let kind = BLOCKS.iter().copied().find(|b| *b == name).unwrap_or_default();
        let on = self.or(i, "en", "TRUE", "BOOL", depth);
        let inputs: &[(&'static str, &str, &'static str)] = match name {
            "CTU" => &[("CU", "FALSE", "BOOL"), ("R", "FALSE", "BOOL"), ("PV", "0", "INT")],
            "CTD" => &[("CD", "FALSE", "BOOL"), ("LD", "FALSE", "BOOL"), ("PV", "0", "INT")],
            "R_TRIG" | "F_TRIG" => &[("CLK", "FALSE", "BOOL")],
            _ => &[("IN", "FALSE", "BOOL"), ("PT", "T#0s", "TIME")],
        };
        let mut given = Some(Vec::new());
        for (pin, open, kind) in inputs {
            let value = self.or(i, pin, open, kind, depth);
            let value = self.typed(value, Some(*kind));
            given = given.zip(value).map(|(mut all, v)| {
                all.push(format!("{pin} := {}", v.text));
                all
            });
        }
        let at = self.block(i, kind);
        let outs = [("Q", "BOOL"), ("ET", "TIME"), ("CV", "INT"), ("eno", "BOOL")];
        let Some(((on, given), at)) = on.zip(given).zip(at) else {
            self.dropped += 1;
            for (pin, _) in outs {
                self.give(i, pin, None, None);
            }
            return;
        };
        let v = self.vars.all[at].name.clone();
        let line = format!("{v}({});", given.join(", "));
        self.state_all(on.enables(line), &[at]);
        for (pin, kind) in &outs[..3] {
            let value = self.output(at, &v, pin, kind);
            self.give(i, pin, Some(value), None);
        }
        self.give(i, "eno", Some(on), None);
    }
}
