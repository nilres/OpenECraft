//! Device tag formats (roadmap F25.7, #1062): the tag dialect of the format language (`format_lang`). A format is
//! an expression that reads the names `letter` (the identifying letters), `page` (the name of the page), `column`
//! and `row` (where the device is placed), all texts, and holds the counter `n` at most once, as a part of its top
//! level `&` chain, alone or as `pad(n, width)`: `letter & pad_digits(page, 2) & "." & column & row` gives `Q09.2B`
//! to a breaker on page 9, column 2, row B.
//!
//! The formats of #952 were written in their own syntax (`{letter}{page:2}.{column}{row}`); [`TagFormat::parse`]
//! still reads it and [`upgrade`] converts it into the expression that gives the same tags.

use crate::format_lang::{self, Bin, Expr, Kind, Options, Program, Resolve, ResolveError, Step, Value};
use openecraft_i18n::{tr, tr_fmt};
use std::rc::Rc;

/// A name a format reads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Field {
    /// The identifying letters.
    Letter,
    /// The counter.
    N,
    /// The name of the page.
    Page,
    /// The column and row of the frame where the device is placed.
    Column,
    Row,
}

impl Field {
    const ALL: [Field; 5] = [Field::Letter, Field::N, Field::Page, Field::Column, Field::Row];

    /// The name of the field in a format.
    pub fn name(self) -> &'static str {
        match self {
            Field::Letter => "letter",
            Field::N => "n",
            Field::Page => "page",
            Field::Column => "column",
            Field::Row => "row",
        }
    }
}

/// A part of the top level of a format: an expression without the counter, or the counter with its least width.
#[derive(Clone, Debug, PartialEq)]
enum Part {
    Expr(Rc<Program>),
    Counter(usize),
}

/// A device tag format, read ([`TagFormat::parse`]).
#[derive(Clone, Debug, PartialEq)]
pub struct TagFormat {
    parts: Vec<Part>,
    names: Vec<String>,
}

/// What a format makes of a place: the tag before the counter, and when it has one, the digits of the counter and the
/// text after it.
#[derive(Clone, Debug, PartialEq)]
pub struct Filled {
    pub head: String,
    pub counter: Option<(usize, String)>,
}

/// The characters that separate the structure identifiers of a tag: a format must not write them.
const SEPARATORS: [char; 5] = ['=', '+', '-', '&', '#'];

/// The values of the place a tag is made for.
struct Place<'a>([&'a str; 4]);

impl Resolve for Place<'_> {
    fn path(&mut self, steps: &[Step]) -> Result<Value, ResolveError> {
        let [Step { name, index: None, .. }] = steps else { return Err(ResolveError::Unknown) };
        let at = [Field::Letter, Field::Page, Field::Column, Field::Row].iter().position(|f| f.name() == name).ok_or(ResolveError::Unknown)?;
        Ok(Value::Text(self.0[at].to_string()))
    }
}

/// The terms of the `&` chain at the top of `e`, in order.
fn terms(e: &Expr) -> Vec<&Expr> {
    match &e.kind {
        Kind::Binary(Bin::Join, a, b) => {
            let mut out = terms(a);
            out.extend(terms(b));
            out
        }
        _ => vec![e],
    }
}

/// Whether `e` is the name `n` alone.
fn is_n(e: &Expr) -> bool {
    matches!(&e.kind, Kind::Path(segs) if segs.len() == 1 && segs[0].name == "n" && segs[0].index.is_none())
}

/// The least width of a term that writes the counter: `n` (none) or `pad(n, width)`.
fn counter_width(e: &Expr) -> Option<usize> {
    if is_n(e) {
        return Some(0);
    }
    let Kind::Call(name, args) = &e.kind else { return None };
    match args.as_slice() {
        [v, w] if (name == "pad" || name == "pad_digits") && v.name.is_none() && w.name.is_none() && is_n(&v.value) => match w.value.kind {
            Kind::Num(x) if x.fract() == 0.0 && (1.0..=9.0).contains(&x) => Some(x as usize),
            _ => None,
        },
        _ => None,
    }
}

fn compile(e: &Expr) -> Rc<Program> {
    Rc::new(format_lang::compile(e, &Options::default()))
}

impl TagFormat {
    /// Reads a format, an expression or one in the syntax of #952 ([`upgrade`]); the reason when it is not one.
    pub fn parse(s: &str) -> Result<TagFormat, String> {
        match upgrade(s) {
            Some(expr) => TagFormat::read(&expr),
            None => TagFormat::read(s),
        }
    }

    fn read(s: &str) -> Result<TagFormat, String> {
        let expr = format_lang::parse(s).map_err(|e| e.message)?;
        let names = format_lang::names(&expr);
        if let Some(unknown) = names.iter().find(|n| !Field::ALL.iter().any(|f| f.name() == n.as_str())) {
            return Err(tr_fmt!("Unknown field {} in the format", unknown));
        }
        if !names.iter().any(|n| n == "letter") {
            return Err(tr_fmt!("The format needs {}", "letter"));
        }
        let mut parts = Vec::new();
        if names.iter().any(|n| n == "n") {
            for term in terms(&expr) {
                let reads_n = format_lang::names(term).iter().any(|n| n == "n");
                match counter_width(term) {
                    Some(_) if parts.iter().any(|p| matches!(p, Part::Counter(_))) => return Err(tr_fmt!("The format may hold {} once only", "n")),
                    Some(width) => parts.push(Part::Counter(width)),
                    None if reads_n => return Err(tr("The counter n stands alone in the format or as pad(n, width)").into()),
                    None => parts.push(Part::Expr(compile(term))),
                }
            }
        } else {
            parts.push(Part::Expr(compile(&expr)));
        }
        let format = TagFormat { parts, names };
        // The names give texts without separators: a separator in a tag comes from the format itself.
        let sample = format.fill_checked("K", "1", "1", "A")?;
        let text = sample.head + &sample.counter.map(|(_, after)| "1".to_string() + &after).unwrap_or_default();
        if let Some(c) = text.chars().find(|c| SEPARATORS.contains(c) || c.is_whitespace()) {
            return Err(tr_fmt!("The format must not contain '{}'", c));
        }
        Ok(format)
    }

    /// Whether the format reads `field`.
    pub fn has(&self, field: Field) -> bool {
        self.names.iter().any(|n| n == field.name())
    }

    /// Whether the tag depends on where the device is placed.
    pub fn by_place(&self) -> bool {
        self.has(Field::Page) || self.has(Field::Column) || self.has(Field::Row)
    }

    /// The tag of a device of `letter` on the page `page` in `column` and `row`, split at the counter; an expression
    /// that fails writes nothing.
    pub fn fill(&self, letter: &str, page: &str, column: &str, row: &str) -> Filled {
        self.fill_with(letter, page, column, row, |_| String::new())
    }

    /// [`TagFormat::fill`], the first error when an expression fails.
    fn fill_checked(&self, letter: &str, page: &str, column: &str, row: &str) -> Result<Filled, String> {
        let mut failed = None;
        let filled = self.fill_with(letter, page, column, row, |e| {
            failed.get_or_insert(e);
            String::new()
        });
        failed.map_or(Ok(filled), Err)
    }

    fn fill_with(&self, letter: &str, page: &str, column: &str, row: &str, mut error: impl FnMut(String) -> String) -> Filled {
        let mut out = Filled { head: String::new(), counter: None };
        for part in &self.parts {
            let piece = match part {
                Part::Counter(width) => {
                    out.counter = Some((*width, String::new()));
                    continue;
                }
                Part::Expr(program) => match program.run(&mut Place([letter, page, column, row]), format_lang::DEFAULT_BUDGET).value {
                    Value::Error(e) => error(e),
                    v => v.text(),
                },
            };
            match &mut out.counter {
                Some((_, after)) => after.push_str(&piece),
                None => out.head.push_str(&piece),
            }
        }
        out
    }
}

/// The expression of a format written in the syntax of #952 (`{letter}{page:2}.{column}{row}`: fixed text and the
/// fields `{letter}`, `{n}`, `{page}`, `{column}` and `{row}`, each with an optional least width) that gives the same
/// tags (`letter & pad_digits(page, 2) & "." & column & row`); none for a text that is not in that syntax.
pub fn upgrade(s: &str) -> Option<String> {
    let mut terms: Vec<String> = Vec::new();
    let mut rest = s;
    let text = |t: &str, terms: &mut Vec<String>| {
        if !t.is_empty() {
            terms.push(format!("\"{}\"", t.replace('\\', "\\\\").replace('"', "\\\"")));
        }
    };
    while let Some(open) = rest.find('{') {
        let before = &rest[..open];
        if before.contains('}') {
            return None;
        }
        text(before, &mut terms);
        let len = rest[open..].find('}')?;
        let inner = &rest[open + 1..open + len];
        let (name, width) = inner.split_once(':').map_or((inner, None), |(n, w)| (n, Some(w)));
        let field = Field::ALL.into_iter().find(|f| f.name() == name)?;
        let width = match width {
            None => 0,
            Some(w) => w.parse::<usize>().ok().filter(|w| (1..=9).contains(w))?,
        };
        terms.push(match (field, width) {
            (_, 0) => field.name().to_string(),
            (Field::N, w) => format!("pad(n, {w})"),
            (f, w) => format!("pad_digits({}, {w})", f.name()),
        });
        rest = &rest[open + len + 1..];
    }
    if terms.is_empty() || rest.contains('}') {
        return None;
    }
    text(rest, &mut terms);
    let expr = terms.join(" & ");
    // `{name}` is a block of the format language too: an expression that can be read as it is stays so.
    if TagFormat::read(&expr).is_err() && TagFormat::read(s).is_ok() {
        return None;
    }
    Some(expr)
}

#[cfg(test)]
mod tests;
