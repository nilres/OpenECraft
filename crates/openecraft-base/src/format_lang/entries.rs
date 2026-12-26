//! The definition of a list of values: one text that says what is counted and which parts
//! each entry has.
//!
//! ```text
//! each point in sort(device_functions[plc.address <> ""], plc.address)
//! key:          point.plc.address
//! address:      point.plc.address
//! description:  point.function.function_text
//! ```
//!
//! Every `each` names what it counts; the ones after it and the parts read it by that name.
//! A `key` names the entries of the innermost `each` it reads, which are numbered without
//! one. A statement begins on a line of its own; its expression can take several.

use super::lex::{lex_with, Dialect, FormatError, Span, Tok, Token, KEYWORDS};
use super::parse::{parse_dialect, Expr};
use super::{walk_paths, Seg};
use openecraft_i18n::tr_fmt;

/// The most `each` a list may have inside each other.
pub const MAX_LEVELS: usize = 4;

/// The statement that names the entries instead of being a part of them.
const KEY: &str = "key";

/// An expression of a list. Its text is that of the whole list with everything else blanked,
/// so that the places in it are those of the list.
#[derive(Clone, Debug)]
pub struct Clause {
    pub text: String,
    pub expr: Expr,
    /// Where a path begins with the name of an `each` (the byte), and which one it is.
    pub counted: Vec<(usize, usize)>,
}

/// An `each` of a list.
#[derive(Clone, Debug)]
pub struct Each {
    pub name: String,
    pub set: Clause,
    /// What names its entries.
    pub key: Option<Clause>,
}

/// The parsed definition of a list.
#[derive(Clone, Debug)]
pub struct ListFormat {
    pub levels: Vec<Each>,
    /// The parts of an entry in their order.
    pub parts: Vec<(String, Clause)>,
}

impl ListFormat {
    pub fn part(&self, name: &str) -> Option<&Clause> {
        self.parts.iter().find(|(n, _)| n == name).map(|(_, c)| c)
    }

    /// Every expression with the number of `each` it may read.
    pub fn clauses(&self) -> impl Iterator<Item = (usize, &Clause)> {
        let levels = self.levels.iter().enumerate().flat_map(|(i, l)| std::iter::once((i, &l.set)).chain(l.key.iter().map(move |k| (i + 1, k))));
        levels.chain(self.parts.iter().map(|(_, c)| (self.levels.len(), c)))
    }
}

/// Whether a text is the definition of a list: it begins with `each` and a name, which no
/// other format does.
pub fn is_list(source: &str) -> bool {
    let mut rest = source.trim_start();
    while let Some(comment) = rest.strip_prefix("--") {
        rest = comment.split_once('\n').map_or("", |(_, after)| after).trim_start();
    }
    rest.strip_prefix("each").is_some_and(|after| after.starts_with(char::is_whitespace) && after.trim_start().starts_with(|c: char| c.is_alphabetic() || c == '_'))
}

enum Head {
    Each(String),
    Value(String),
}

/// A statement: its head with the place of its name, and the tokens of its expression.
struct Statement {
    head: Head,
    name: Span,
    body: std::ops::Range<usize>,
}

fn error(span: Span, message: String) -> FormatError {
    FormatError::new(span, message)
}

/// The heads of the statements: a name and `:`, or `each` a name `in`, first on a line and
/// outside brackets.
fn statements(source: &str, tokens: &[Token]) -> Vec<Statement> {
    let mut found: Vec<Statement> = Vec::new();
    let mut open = 0usize;
    let word = |i: usize| match tokens.get(i).map(|t| &t.tok) {
        Some(Tok::Name(n)) => Some(n.as_str()),
        _ => None,
    };
    for (i, t) in tokens.iter().enumerate() {
        match t.tok {
            Tok::Op("(" | "[" | "{") => open += 1,
            Tok::Op(")" | "]" | "}") => open = open.saturating_sub(1),
            _ => {}
        }
        let first = i == 0 || source[tokens[i - 1].span.end..t.span.start].contains('\n');
        if open > 0 || !first {
            continue;
        }
        let (head, name, body) = match (word(i), word(i + 1), word(i + 2)) {
            (Some("each"), Some(name), Some("in")) => (Head::Each(name.into()), tokens[i + 1].span, i + 3),
            (Some(name), None, _) if matches!(tokens.get(i + 1).map(|t| &t.tok), Some(Tok::Op(":"))) => (Head::Value(name.into()), t.span, i + 2),
            _ => continue,
        };
        if let Some(last) = found.last_mut() {
            last.body.end = i;
        }
        found.push(Statement { head, name, body: body..tokens.len() });
    }
    found
}

/// The text with everything outside `keep` blanked, every place as it was.
fn blanked(source: &str, keep: Span) -> String {
    let mut out = String::with_capacity(source.len());
    for (at, c) in source.char_indices() {
        if c == '\n' || (keep.start..keep.end).contains(&at) {
            out.push(c);
        } else {
            out.extend(std::iter::repeat_n(' ', c.len_utf8()));
        }
    }
    out
}

/// Parses the definition of a list ([`is_list`]).
pub fn parse_list(source: &str) -> Result<ListFormat, FormatError> {
    let tokens = lex_with(source, Dialect::Format)?;
    let found = statements(source, &tokens);
    let whole = Span { start: 0, end: source.len() };
    // The first statement is an `each` at the very beginning: everything below counts on one.
    let begins = matches!(found.first(), Some(Statement { head: Head::Each(_), body, .. }) if body.start == 3);
    if let Some(t) = tokens.first().filter(|_| !begins) {
        return Err(error(t.span, tr_fmt!("Syntax error in the formula at {}", t.tok.describe())));
    }
    let mut list = ListFormat { levels: Vec::new(), parts: Vec::new() };
    let mut keys = Vec::new();
    for s in found {
        let (Head::Each(name) | Head::Value(name)) = &s.head;
        if KEYWORDS.contains(&name.as_str()) || (matches!(s.head, Head::Each(_)) && matches!(name.as_str(), "pi" | "e" | "each" | KEY)) {
            return Err(error(s.name, tr_fmt!("{} is a word of the language and cannot be a name here", name)));
        }
        let place = match (tokens.get(s.body.start), s.body.clone().next_back()) {
            (Some(a), Some(b)) => Span { start: a.span.start, end: tokens[b].span.end },
            _ => return Err(error(s.name, tr_fmt!("{} has no expression", name))),
        };
        let text = blanked(source, place);
        let expr = parse_dialect(&text, Dialect::Format)?;
        let counted = walk_paths(&expr).into_iter().filter_map(|(_, segs)| Some((segs[0].span.start, level_of(&list.levels, segs)?))).collect();
        let clause = Clause { text, expr, counted };
        match s.head {
            Head::Each(name) => {
                if !list.parts.is_empty() {
                    return Err(error(s.name, tr_fmt!("each {} stands after a part: what is counted comes first", name)));
                }
                if list.levels.iter().any(|l| l.name == name) {
                    return Err(error(s.name, tr_fmt!("{} is there twice", name)));
                }
                if list.levels.len() == MAX_LEVELS {
                    return Err(error(s.name, tr_fmt!("A list counts at most {} steps", MAX_LEVELS)));
                }
                list.levels.push(Each { name, set: clause, key: None });
            }
            Head::Value(name) if name == KEY => keys.push((s.name, clause)),
            Head::Value(name) => {
                if list.part(&name).is_some() {
                    return Err(error(s.name, tr_fmt!("{} is there twice", name)));
                }
                list.parts.push((name, clause));
            }
        }
    }
    for (span, clause) in keys {
        let Some(level) = clause.counted.iter().map(|(_, l)| *l).max() else {
            return Err(error(span, tr_fmt!("The key reads nothing that is counted, such as {}.name", list.levels[0].name)));
        };
        if list.levels[level].key.is_some() {
            return Err(error(span, tr_fmt!("{} is there twice", KEY)));
        }
        list.levels[level].key = Some(clause);
    }
    if list.parts.is_empty() {
        return Err(error(whole, tr_fmt!("The list has no part, such as text: {}", list.levels[0].name)));
    }
    Ok(list)
}

fn level_of(levels: &[Each], segs: &[Seg]) -> Option<usize> {
    levels.iter().position(|l| l.name == segs[0].name)
}

/// The place of an entry in one level of a list, as a key of a value names it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum At {
    /// The position, from 1.
    Number(usize),
    /// The name its `key` gives.
    Name(String),
}

/// The parts of the key of a value of a list after the key of the property:
/// `[4, 2].device` as the places and `device`.
pub fn split_entry(rest: &str) -> Option<(Vec<At>, &str)> {
    let tokens = lex_with(rest, Dialect::Format).ok()?;
    let op = |i: usize, o: &str| matches!(&tokens.get(i)?.tok, Tok::Op(x) if *x == o).then_some(());
    op(0, "[")?;
    let (mut at, mut i) = (Vec::new(), 1);
    loop {
        at.push(match &tokens.get(i)?.tok {
            Tok::Num(n) if n.fract() == 0.0 && (1.0..=f64::from(u32::MAX)).contains(n) => At::Number(*n as usize),
            Tok::Text(t) => At::Name(t.clone()),
            _ => return None,
        });
        i += 1;
        if op(i, "]").is_some() {
            break;
        }
        op(i, ",")?;
        i += 1;
    }
    op(i + 1, ".")?;
    match &tokens.get(i + 2)?.tok {
        Tok::Name(_) if tokens.len() == i + 3 => Some((at, &rest[tokens[i + 2].span.start..tokens[i + 2].span.end])),
        _ => None,
    }
}

/// The key of a value of a list after the key of the property, as [`split_entry`] reads it.
pub fn entry_text(at: &[At], part: &str) -> String {
    let places: Vec<String> = at
        .iter()
        .map(|a| match a {
            At::Number(n) => n.to_string(),
            At::Name(t) => format!("\"{}\"", t.replace('\\', "\\\\").replace('"', "\\\"").replace('\n', "\\n").replace('\t', "\\t")),
        })
        .collect();
    format!("[{}].{part}", places.join(", "))
}

#[cfg(test)]
mod tests;
