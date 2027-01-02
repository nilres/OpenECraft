//! What the text of a cable type says: `ÖLFLEX CLASSIC 110 3x1,5 300/500 V`, `4x2x0,25`, `7G0,75 CP`. Only what stands
//! there without a doubt: a type number is no number of cores, `M16x1,5` is a thread, and a cable with cores of several
//! cross sections has none of its own.

use crate::file::number;

/// Limits of what may be a cross section in mm² and a number of cores.
const CROSS_SECTIONS: std::ops::RangeInclusive<f64> = 0.01..=1000.0;
const CORES: std::ops::RangeInclusive<usize> = 1..=500;

#[derive(Debug, Default, PartialEq)]
pub struct CableType {
    /// `1.5 mm²`, where all cores have the same.
    pub cross_section: String,
    pub cores: usize,
    pub pairs: usize,
    /// `300/500 V`
    pub voltage: String,
}

/// A number, a letter of it or a sign between.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Token<'a> {
    Number(&'a str),
    Word(&'a str),
    Space,
}

fn tokens(text: &str) -> Vec<Token<'_>> {
    let mut out = Vec::new();
    let mut rest = text;
    while let Some(c) = rest.chars().next() {
        let digit = |c: char| c.is_ascii_digit();
        let len = if digit(c) {
            let whole = rest.find(|c| !digit(c)).unwrap_or(rest.len());
            let fraction = rest[whole..].strip_prefix(['.', ',']).map_or(0, |f| f.find(|c| !digit(c)).unwrap_or(f.len()));
            if fraction > 0 { whole + 1 + fraction } else { whole }
        } else if c.is_alphabetic() {
            rest.find(|c: char| !c.is_alphabetic()).unwrap_or(rest.len())
        } else {
            c.len_utf8()
        };
        let (token, after) = rest.split_at(len);
        out.push(if digit(c) { Token::Number(token) } else if c.is_whitespace() { Token::Space } else { Token::Word(token) });
        rest = after;
    }
    out
}

pub fn read(text: &str) -> CableType {
    let mut out = CableType::default();
    let all = tokens(text);
    // Spaces around `x` and `/` say nothing.
    let sign = |t: Option<&Token>| matches!(t, Some(Token::Word("x" | "X" | "×" | "/")));
    let mut list: Vec<Token> = Vec::new();
    for (i, &t) in all.iter().enumerate() {
        let next = all[i + 1..].iter().find(|t| **t != Token::Space);
        if t != Token::Space || !(sign(list.last()) || sign(next)) {
            list.push(t);
        }
    }
    let times = |i: usize| matches!(list.get(i), Some(Token::Word("x" | "X" | "×")));
    let num = |i: usize| match list.get(i) {
        Some(Token::Number(n)) => Some(*n),
        _ => None,
    };
    let value = |i: usize| num(i).and_then(number);
    let whole = |i: usize| num(i).and_then(|n| n.parse::<usize>().ok());
    // Whether a new word starts at `i`: `M16` and `H07` hold no number of cores.
    let starts = |i: usize| i == 0 || !matches!(list[i - 1], Token::Word(w) if w.chars().all(char::is_alphanumeric) || w == "." || w == ",");
    let thread = |i: usize| {
        let before = list[..i].iter().rev().find(|t| **t != Token::Space);
        matches!(before, Some(Token::Word("M" | "PG")))
    };
    let mut sections: Vec<f64> = Vec::new();
    let mut i = 0;
    while i < list.len() {
        if num(i).is_none() || !starts(i) || thread(i) {
            i += 1;
            continue;
        }
        let slash = |i: usize| list.get(i) == Some(&Token::Word("/"));
        // The voltage: `300/500 V`, `0,6/1 kV`.
        let end = if slash(i + 1) && num(i + 2).is_some() { i + 3 } else { i + 1 };
        let unit = if list.get(end) == Some(&Token::Space) { end + 1 } else { end };
        if let (Some(Token::Word(v @ ("V" | "kV"))), true) = (list.get(unit), out.voltage.is_empty()) {
            let number: String = list[i..end].iter().map(|t| if let Token::Number(n) | Token::Word(n) = t { *n } else { "" }).collect();
            out.voltage = format!("{number} {v}");
            i = unit + 1;
            continue;
        }
        if let (Some(n), true, Some(each), true, Some(section)) = (whole(i), times(i + 1), whole(i + 2), times(i + 3), value(i + 4)) {
            if each < 10 {
                out.cores += n * each;
                out.pairs += if each == 2 { n } else { 0 };
                sections.push(section);
                i += 5;
                continue;
            }
        }
        let earth = list.get(i + 1) == Some(&Token::Word("G"));
        if let (Some(n), true, Some(section)) = (whole(i), times(i + 1) || earth, value(i + 2)) {
            out.cores += n;
            sections.push(section);
            i += 3;
            if let (true, Some(other)) = (slash(i), value(i + 1)) {
                sections.push(other);
                i += 2;
            }
            continue;
        }
        i += 1;
    }
    if out.cores > 0 && !(CORES.contains(&out.cores) && sections.iter().all(|s| CROSS_SECTIONS.contains(s))) {
        return CableType { voltage: out.voltage, ..Default::default() };
    }
    if let Some(&first) = sections.first().filter(|f| sections.iter().all(|s| s == *f)) {
        out.cross_section = format!("{first} mm²");
    }
    out
}
