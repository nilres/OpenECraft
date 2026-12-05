//! The lexer of the format language: tokens with their byte spans.

use super::value::number_text;
use crate::units::{Unit, UnitGroup};
use openecraft_i18n::tr_fmt;

/// A range of bytes of the format text.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Span {
    pub start: usize,
    pub end: usize,
}

impl Span {
    pub fn to(self, other: Span) -> Span {
        Span { start: self.start, end: other.end.max(self.end) }
    }
}

/// A syntax error with its place in the text.
#[derive(Clone, Debug, PartialEq)]
pub struct FormatError {
    pub span: Span,
    /// The translated message.
    pub message: String,
}

impl FormatError {
    pub fn new(span: Span, message: String) -> FormatError {
        FormatError { span, message }
    }

    /// Line and column (both from 1, in characters) where the error starts.
    pub fn position(&self, source: &str) -> (usize, usize) {
        let at = self.span.start.min(source.len());
        let before = source.get(..at).unwrap_or("");
        let line = before.matches('\n').count() + 1;
        let column = before.rsplit('\n').next().map_or(0, |l| l.chars().count()) + 1;
        (line, column)
    }
}

impl std::fmt::Display for FormatError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Tok {
    Num(f64),
    /// A number directly followed by a unit (`10 A`).
    Quantity(f64, &'static Unit),
    Text(String),
    Name(String),
    Op(&'static str),
}

impl Tok {
    /// The token as it is shown in an error message.
    pub fn describe(&self) -> String {
        match self {
            Tok::Num(x) => number_text(*x),
            Tok::Quantity(x, u) => format!("{} {}", number_text(*x), u.symbol),
            Tok::Text(t) => format!("\"{t}\""),
            Tok::Name(n) => n.clone(),
            Tok::Op(o) => (*o).to_string(),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Token {
    pub tok: Tok,
    pub span: Span,
}

/// Words with a meaning of their own; they cannot be names of properties.
pub const KEYWORDS: &[&str] = &[
    "let", "if", "else", "match", "in", "between", "and", "or", "xor", "not", "mod", "rem", "div", "true", "false",
    "empty", "_",
];

const OPS: &[&str] = &[
    "<=", ">=", "<>", "!=", "=>", "..", "+", "-", "*", "/", "^", "(", ")", ",", "&", "=", "<", ">", "{", "}", "[", "]",
    ".", ":",
];

/// Which of the two dialects a text is read in.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Dialect {
    /// The format language: comments, escapes in texts, units, keywords, paths and blocks.
    #[default]
    Format,
    /// The formulas of templates, read as they always were: `--` is two minuses, a
    /// backslash in a text is a backslash, every word is a name, a number is no quantity
    /// and there are no paths, lists or blocks.
    Template,
}

const TEMPLATE_OPS: &[&str] = &["<=", ">=", "!=", "+", "-", "*", "/", "^", "(", ")", ",", "&", "=", "<", ">"];

/// The tokens of `source`; comments (`--` to the end of the line) are dropped.
#[cfg(test)]
pub fn lex(source: &str) -> Result<Vec<Token>, FormatError> {
    lex_with(source, Dialect::Format)
}

/// The tokens of `source` in a dialect.
pub fn lex_with(source: &str, dialect: Dialect) -> Result<Vec<Token>, FormatError> {
    let template = dialect == Dialect::Template;
    let chars: Vec<(usize, char)> = source.char_indices().collect();
    let at = |i: usize| chars.get(i).map(|c| c.1);
    let pos = |i: usize| chars.get(i).map_or(source.len(), |c| c.0);
    let mut out = Vec::new();
    let mut i = 0;
    while let Some(c) = at(i) {
        let start = i;
        let tok = if c.is_whitespace() {
            i += 1;
            continue;
        } else if !template && c == '-' && at(i + 1) == Some('-') {
            while at(i).is_some_and(|c| c != '\n') {
                i += 1;
            }
            continue;
        } else if c.is_ascii_digit() || (c == '.' && at(i + 1).is_some_and(|d| d.is_ascii_digit())) {
            i = if template { template_number_end(&at, i) } else { number_end(&at, i) };
            let text = &source[pos(start)..pos(i)];
            let x: f64 = text.parse().map_err(|_| syntax(Span { start: pos(start), end: pos(i) }, text))?;
            // A format has no infinity: it would calculate on and print as a name.
            if !template && !x.is_finite() {
                return Err(syntax(Span { start: pos(start), end: pos(i) }, text));
            }
            match unit_after(&chars, source, i).filter(|_| !template) {
                Some((unit, end)) => {
                    i = end;
                    Tok::Quantity(x, unit)
                }
                None => Tok::Num(x),
            }
        } else if c == '"' {
            let literal = if template { plain_text_literal(&chars, i) } else { text_literal(&chars, i) };
            let (text, end) = literal.ok_or_else(|| syntax(Span { start: pos(i), end: source.len() }, "\""))?;
            i = end;
            Tok::Text(text)
        } else if c.is_alphabetic() || c == '_' {
            while at(i).is_some_and(|c| c.is_alphanumeric() || c == '_') {
                i += 1;
            }
            Tok::Name(source[pos(start)..pos(i)].to_string())
        } else {
            let rest = &source[pos(i)..];
            let ops = if template { TEMPLATE_OPS } else { OPS };
            let Some(op) = ops.iter().find(|o| rest.starts_with(**o)) else {
                return Err(syntax(Span { start: pos(i), end: pos(i + 1) }, &c.to_string()));
            };
            i += op.chars().count();
            Tok::Op(op)
        };
        out.push(Token { tok, span: Span { start: pos(start), end: pos(i) } });
    }
    Ok(out)
}

fn syntax(span: Span, at: &str) -> FormatError {
    FormatError::new(span, tr_fmt!("Syntax error in the formula at {}", at))
}

/// The end of the number that starts at `i`: digits, one decimal part, an exponent.
fn number_end(at: &impl Fn(usize) -> Option<char>, mut i: usize) -> usize {
    let digits = |mut i: usize| {
        while at(i).is_some_and(|c| c.is_ascii_digit()) {
            i += 1;
        }
        i
    };
    i = digits(i);
    if at(i) == Some('.') && at(i + 1).is_some_and(|d| d.is_ascii_digit()) {
        i = digits(i + 1);
    }
    if matches!(at(i), Some('e' | 'E')) {
        let j = if matches!(at(i + 1), Some('-' | '+')) { i + 2 } else { i + 1 };
        if at(j).is_some_and(|d| d.is_ascii_digit()) {
            i = digits(j);
        }
    }
    i
}

/// The end of a number of a template: digits and dots (`1.` is fine, `1.2.3` is not), an exponent.
fn template_number_end(at: &impl Fn(usize) -> Option<char>, mut i: usize) -> usize {
    while at(i).is_some_and(|c| c.is_ascii_digit() || c == '.') {
        i += 1;
    }
    if matches!(at(i), Some('e' | 'E')) {
        let j = if matches!(at(i + 1), Some('-' | '+')) { i + 2 } else { i + 1 };
        if at(j).is_some_and(|d| d.is_ascii_digit()) {
            i = j;
            while at(i).is_some_and(|d| d.is_ascii_digit()) {
                i += 1;
            }
        }
    }
    i
}

/// A text literal of a template: everything up to the next quote, no escapes.
fn plain_text_literal(chars: &[(usize, char)], i: usize) -> Option<(String, usize)> {
    let end = chars[i + 1..].iter().position(|c| c.1 == '"')?;
    Some((chars[i + 1..i + 1 + end].iter().map(|c| c.1).collect(), i + end + 2))
}

/// A text literal from the quote at `i`: `\"`, `\\`, `\n` and `\t` are escapes, any other
/// backslash stays. Returns the text and the index after the closing quote.
fn text_literal(chars: &[(usize, char)], i: usize) -> Option<(String, usize)> {
    let mut text = String::new();
    let mut j = i + 1;
    while let Some(&(_, c)) = chars.get(j) {
        if c == '"' {
            return Some((text, j + 1));
        }
        if c == '\\' {
            let escape = match chars.get(j + 1).map(|c| c.1) {
                Some('"') => Some('"'),
                Some('\\') => Some('\\'),
                Some('n') => Some('\n'),
                Some('t') => Some('\t'),
                _ => None,
            };
            if let Some(e) = escape {
                text.push(e);
                j += 2;
                continue;
            }
        }
        text.push(c);
        j += 1;
    }
    None
}

/// A unit directly after a number (blanks and tabs between are fine): `10 A`, `2.5 mm²`,
/// `5 min`. Not a unit: a word that is a keyword (`3 in` is not 3 inches), or a name
/// followed by `(` (`3 min(a, b)`).
fn unit_after(chars: &[(usize, char)], source: &str, i: usize) -> Option<(&'static Unit, usize)> {
    let mut j = i;
    while matches!(chars.get(j), Some((_, ' ' | '\t'))) {
        j += 1;
    }
    let first = chars.get(j)?.1;
    if !(first.is_alphabetic() || first == '°') {
        return None;
    }
    let mut end = j;
    while chars.get(end).is_some_and(|c| c.1.is_alphanumeric() || c.1 == '°') {
        end += 1;
    }
    let text = |a: usize, b: usize| {
        let from = chars.get(a).map_or(source.len(), |c| c.0);
        let to = chars.get(b).map_or(source.len(), |c| c.0);
        &source[from..to]
    };
    // Units with a slash: l/min, m3/h.
    if chars.get(end).map(|c| c.1) == Some('/') {
        let mut e2 = end + 1;
        while chars.get(e2).is_some_and(|c| c.1.is_alphanumeric()) {
            e2 += 1;
        }
        if let Some(u) = find_unit(text(j, e2)) {
            return follows_ok(chars, e2, text(j, e2)).then_some((u, e2));
        }
    }
    let word = text(j, end);
    let unit = find_unit(word)?;
    follows_ok(chars, end, word).then_some((unit, end))
}

fn follows_ok(chars: &[(usize, char)], end: usize, word: &str) -> bool {
    !KEYWORDS.contains(&word) && chars.get(end).map(|c| c.1) != Some('(')
}

/// The unit with this symbol or alias in any group (the first group in `UnitGroup::ALL`).
pub fn find_unit(symbol: &str) -> Option<&'static Unit> {
    UnitGroup::ALL.iter().find_map(|g| g.unit(symbol))
}

#[cfg(test)]
mod tests;
