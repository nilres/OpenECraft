//! The variables of the program. Its language knows neither structures nor arrays and only plain names: what is written
//! `"Data".Pump[1].Run` in TIA Portal is a variable `Data_Pump_1_Run` here, and no two of there are one here.

use crate::tags::Address;
use std::collections::{HashMap, HashSet};

/// Where a name holds: in the whole PLC or in the block of this number.
pub type Scope = Option<usize>;

/// Words the language keeps for itself.
const WORDS: [&str; 50] = [
    "IF", "THEN", "ELSIF", "ELSE", "END_IF", "CASE", "OF", "END_CASE", "FOR", "TO", "BY", "DO", "END_FOR", "WHILE", "END_WHILE", "REPEAT", "UNTIL",
    "END_REPEAT", "EXIT", "RETURN", "PROGRAM", "END_PROGRAM", "END_VAR", "AT", "NOT", "AND", "OR", "XOR", "MOD", "TRUE", "FALSE", "CONSTANT", "RETAIN",
    "T", "LT", "TIME", "LTIME", "BOOL", "TON", "TOF", "TP", "CTU", "CTD", "SR", "RS", "R_TRIG", "F_TRIG", "INT", "REAL", "NON_RETAIN",
];

/// The type of the program for one of TIA Portal.
pub fn type_of(data_type: &str) -> Option<&'static str> {
    Some(match data_type.trim().trim_matches('"').to_uppercase().as_str() {
        "BOOL" => "BOOL",
        "BYTE" | "CHAR" => "BYTE",
        "WORD" => "WORD",
        "DWORD" => "DWORD",
        "LWORD" => "LWORD",
        "SINT" => "SINT",
        "INT" => "INT",
        "DINT" => "DINT",
        "LINT" => "LINT",
        "USINT" => "USINT",
        "UINT" => "UINT",
        "UDINT" => "UDINT",
        "ULINT" => "ULINT",
        "REAL" => "REAL",
        "LREAL" => "LREAL",
        "TIME" => "TIME",
        "LTIME" => "LTIME",
        _ => return None,
    })
}

fn identifier(name: &str) -> String {
    let mut out = String::new();
    for c in name.trim().trim_matches('"').chars() {
        match c {
            'ä' => out.push_str("ae"),
            'ö' => out.push_str("oe"),
            'ü' => out.push_str("ue"),
            'Ä' => out.push_str("Ae"),
            'Ö' => out.push_str("Oe"),
            'Ü' => out.push_str("Ue"),
            'ß' => out.push_str("ss"),
            c if c.is_ascii_alphanumeric() || c == '_' => out.push(c),
            // `Pump[1].Run` is Pump_1_Run.
            ']' => {}
            _ => out.push('_'),
        }
    }
    let upper = out.to_uppercase();
    if out.starts_with(|c: char| c.is_ascii_digit()) || out.is_empty() {
        out.insert(0, '_');
    } else if WORDS.contains(&upper.as_str()) || upper.starts_with("VAR") {
        out.push('_');
    }
    out
}

/// A comment of the program; one within it would end it.
pub fn comment(text: &str) -> String {
    format!("(* {} *)", text.replace("*)", "* )").split_whitespace().collect::<Vec<_>>().join(" "))
}

#[derive(Debug, Default)]
pub struct Variable {
    /// In the program.
    pub name: String,
    /// In the source.
    pub written: String,
    /// `None` until its use says it.
    pub kind: Option<&'static str>,
    /// Its type in the source where the program has none for it.
    pub unknown: Option<String>,
    pub address: Option<Address>,
    pub comment: String,
    /// Its first value.
    pub start: Option<String>,
    /// Its type comes from how the networks use it.
    pub from_use: bool,
    /// A timer, counter or edge detection.
    pub block: bool,
}

#[derive(Debug, Default)]
pub struct Variables {
    pub all: Vec<Variable>,
    keys: HashMap<(Scope, String), usize>,
    by_address: HashMap<String, usize>,
    names: HashSet<String>,
    /// Pairs of one type, as a value goes from one to the other.
    same: Vec<(usize, usize)>,
}

/// TIA Portal does not tell names apart by case.
fn key(scope: Scope, written: &str) -> (Scope, String) {
    (scope, written.trim().trim_matches('"').to_uppercase())
}

impl Variables {
    pub fn find(&self, scope: Scope, written: &str) -> Option<usize> {
        self.keys.get(&key(scope, written)).copied()
    }

    /// A variable for `written` or for a part of it.
    pub fn touches(&self, scope: Scope, written: &str) -> bool {
        let (_, whole) = key(scope, written);
        self.keys.keys().any(|(s, k)| *s == scope && k.strip_prefix(&whole).is_some_and(|r| r.is_empty() || r.starts_with(['.', '['])))
    }

    pub fn at(&self, address: &Address) -> Option<usize> {
        self.by_address.get(&address.text).copied()
    }

    /// A new variable with a name of its own; `owner`: its block, in front of the name where another has it already.
    pub fn add(&mut self, scope: Scope, owner: &str, mut v: Variable) -> usize {
        let plain = identifier(&v.written);
        let name = if self.names.contains(&plain.to_uppercase()) && !owner.is_empty() { identifier(&format!("{owner}_{plain}")) } else { plain };
        let numbered = (2..).map(|n| format!("{name}_{n}"));
        v.name = std::iter::once(name.clone()).chain(numbered).find(|n| !self.names.contains(&n.to_uppercase())).unwrap_or(name);
        self.names.insert(v.name.to_uppercase());
        let i = self.all.len();
        self.keys.entry(key(scope, &v.written)).or_insert(i);
        if let Some(a) = &v.address {
            self.by_address.entry(a.text.clone()).or_insert(i);
        }
        self.all.push(v);
        i
    }

    /// Another name for the variable `i`.
    pub fn also(&mut self, scope: Scope, written: &str, i: usize) {
        self.keys.entry(key(scope, written)).or_insert(i);
    }

    /// A network uses the variable as one of type `kind`.
    pub fn used_as(&mut self, i: usize, kind: &'static str) {
        let v = &mut self.all[i];
        if v.kind.is_none() && v.unknown.is_none() {
            (v.kind, v.from_use) = (Some(kind), true);
        }
    }

    pub fn alike(&mut self, a: usize, b: usize) {
        self.same.push((a, b));
    }

    /// Types that follow from others; what stays open is a number.
    pub fn settle(&mut self) {
        loop {
            let before = self.all.iter().filter(|v| v.kind.is_some()).count();
            for (a, b) in self.same.clone() {
                for (a, b) in [(a, b), (b, a)] {
                    if let Some(kind) = self.all[a].kind.filter(|_| !self.all[a].block) {
                        self.used_as(b, kind);
                    }
                }
            }
            if self.all.iter().filter(|v| v.kind.is_some()).count() == before {
                break;
            }
        }
        for i in 0..self.all.len() {
            self.used_as(i, "INT");
        }
    }

    /// The declarations of the program.
    pub fn declarations(&self) -> Vec<String> {
        self.all.iter().map(|v| {
            let mut line = match (v.kind, &v.address) {
                (Some(kind), Some(a)) if a.is_marker() => format!("    {} AT {} : {kind};", v.name, a.text),
                (Some(kind), Some(a)) => format!("    {} : {kind}; {}", v.name, comment(&format!("AT {}", a.text))),
                (Some(kind), None) => format!("    {} : {kind}{};", v.name, v.start.as_ref().map(|s| format!(" := {s}")).unwrap_or_default()),
                (None, _) => format!("    {}", comment(&format!("{} : {} has no type here", v.written, v.unknown.as_deref().unwrap_or("?")))),
            };
            if !v.comment.trim().is_empty() {
                line += " ";
                line += &comment(&v.comment);
            }
            line
        }).collect()
    }
}
