//! Device tag formats (roadmap F25.7, #1062): the tag dialect of the format language (`format_lang`). A format is
//! an expression that reads the names `letter` (the identifying letters), `page` (the name of the page), `column`
//! and `row` (where the device is placed), all texts, and holds the counter `n` at most once, as a part of its top
//! level `&` chain, alone, as `pad(n, width)`, as `pad(n, width, "_")` with another filler than `0` or in letters as
//! `alpha(n)` (A to Z, then AA; `alpha(n, "AKS")` with letters of one's own): `letter & pad_digits(page, 2) & "." & column & row` gives `Q09.2B`
//! to a breaker on page 9, column 2, row B.
//!
//! The formats of #952 were written in their own syntax (`{letter}{page:2}.{column}{row}`); [`TagFormat::parse`]
//! still reads it and [`upgrade`] converts it into the expression that gives the same tags.
//!
//! The formats of wire numbers ([`wire`], roadmap F25.6) read other names and write the same counter.

use crate::format_lang::{self, Bin, Expr, Kind, Options, Program, Resolve, ResolveError, Step, Value};
use openecraft_i18n::{tr, tr_fmt};
use std::rc::Rc;

pub mod wire;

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

/// How a format writes its counter.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Count {
    /// The least width of a number, filled with `fill` on the left.
    pub digits: usize,
    pub fill: char,
    /// In letters, never filled: A is 1, Z 26, AA 27.
    pub alpha: bool,
    /// The letters of such a counter.
    pub letters: Letters,
}

/// The letters a counter counts in, each once: after the last one it goes on with two (A, K, S, AA, AK …).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Letters {
    chars: [u8; 26],
    len: u8,
}

impl Default for Letters {
    fn default() -> Letters {
        Letters { chars: *b"ABCDEFGHIJKLMNOPQRSTUVWXYZ", len: 26 }
    }
}

impl Letters {
    /// Two or more letters from A to Z, upper or lower case: one alone would only grow longer, a repeated one would
    /// give a number twice, and digits or blanks could not be told from the text around them.
    fn new(text: &str) -> Result<Letters, String> {
        let mut letters = Letters { chars: [0; 26], len: 0 };
        for c in text.bytes() {
            if !c.is_ascii_alphabetic() || letters.all().iter().any(|l| l.eq_ignore_ascii_case(&c)) {
                return Err(tr_fmt!("The characters of a counter are two or more different letters from A to Z, not '{}'", text));
            }
            letters.chars[usize::from(letters.len)] = c;
            letters.len += 1;
        }
        if letters.len < 2 {
            return Err(tr_fmt!("The characters of a counter are two or more different letters from A to Z, not '{}'", text));
        }
        Ok(letters)
    }

    fn all(&self) -> &[u8] {
        &self.chars[..usize::from(self.len)]
    }
}

impl Default for Count {
    fn default() -> Count {
        Count { digits: 0, fill: '0', alpha: false, letters: Letters::default() }
    }
}

impl Count {
    /// At least `digits` digits, filled with zeros.
    pub fn wide(digits: usize) -> Count {
        Count { digits, ..Count::default() }
    }

    /// The first value of a counter that starts at `start`: no letters stand for 0.
    pub fn first(self, start: u64) -> u64 {
        if self.alpha { start.max(1) } else { start }
    }

    pub fn text(self, n: u64) -> String {
        if self.alpha {
            let (of, mut n, mut letters) = (self.letters.all(), n.max(1), Vec::new());
            while n > 0 {
                n -= 1;
                letters.push(char::from(of[(n % of.len() as u64) as usize]));
                n /= of.len() as u64;
            }
            return letters.into_iter().rev().collect();
        }
        let n = n.to_string();
        std::iter::repeat_n(self.fill, self.digits.saturating_sub(n.len())).chain(n.chars()).collect()
    }

    /// The value `text` writes: every one it can write is read, so that no number is given twice.
    pub fn number(self, text: &str) -> Option<u64> {
        if self.alpha {
            let of = self.letters.all();
            let n = text.bytes().try_fold(0u64, |n, b| n.checked_mul(of.len() as u64)?.checked_add(of.iter().position(|l| *l == b)? as u64 + 1));
            return n.filter(|n| *n > 0);
        }
        let digits = if self.fill == '0' { text } else { text.trim_start_matches(self.fill) };
        (!digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit())).then(|| digits.parse().ok()).flatten()
    }
}

/// A part of the top level of a format: an expression without the counter, or the counter.
#[derive(Clone, Debug, PartialEq)]
enum Part {
    Expr(Rc<Program>),
    Counter(Count),
}

/// A device tag format, read ([`TagFormat::parse`]).
#[derive(Clone, Debug, PartialEq)]
pub struct TagFormat {
    parts: Vec<Part>,
    names: Vec<String>,
}

/// What a format makes of a place: the tag before the counter, and when it has one, how the counter is written and
/// the text after it.
#[derive(Clone, Debug, PartialEq)]
pub struct Filled {
    pub head: String,
    pub counter: Option<(Count, String)>,
}

/// The characters that separate the structure identifiers of a tag: a format must not write them.
const SEPARATORS: [char; 5] = ['=', '+', '-', '&', '#'];

/// The further characters no tag may hold ([`TagFormat::check`]).
const NOT_IN_A_TAG: [char; 6] = [';', '|', ',', ':', '\\', '?'];

/// Whether every bracket of `text` is closed by its counterpart.
fn brackets_close(text: &str) -> bool {
    let mut open = Vec::new();
    for c in text.chars() {
        match c {
            '(' => open.push(')'),
            '[' => open.push(']'),
            '{' => open.push('}'),
            ')' | ']' | '}' => {
                if open.pop() != Some(c) {
                    return false;
                }
            }
            _ => {}
        }
    }
    open.is_empty()
}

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

/// How a term writes the counter: `n`, `pad(n, width)`, `pad(n, width, "_")`, `alpha(n)` or `alpha(n, "AKS")`; none for
/// another one, the reason for letters no counter can have.
fn count_of(e: &Expr) -> Option<Result<Count, String>> {
    if let Kind::Call(name, args) = &e.kind {
        if let ("alpha", [n, letters]) = (name.as_str(), args.as_slice()) {
            let (true, Kind::Text(letters)) = (is_n(&n.value) && args.iter().all(|a| a.name.is_none()), &letters.value.kind) else { return None };
            return Some(Letters::new(letters).map(|letters| Count { alpha: true, letters, ..Count::default() }));
        }
    }
    plain_count_of(e).map(Ok)
}

fn plain_count_of(e: &Expr) -> Option<Count> {
    if is_n(e) {
        return Some(Count::default());
    }
    let Kind::Call(name, args) = &e.kind else { return None };
    let (first, further) = args.split_first()?;
    if !is_n(&first.value) || args.iter().any(|a| a.name.is_some()) {
        return None;
    }
    let digits = |e: &Expr| match e.kind {
        Kind::Num(x) if x.fract() == 0.0 && (1.0..=9.0).contains(&x) => Some(x as usize),
        _ => None,
    };
    match (name.as_str(), further) {
        ("alpha", []) => Some(Count { alpha: true, ..Count::default() }),
        ("pad" | "pad_digits", [width]) => Some(Count::wide(digits(&width.value)?)),
        ("pad", [width, fill]) => {
            let Kind::Text(fill) = &fill.value.kind else { return None };
            let mut chars = fill.chars();
            let (Some(fill), None) = (chars.next(), chars.next()) else { return None };
            Some(Count { fill, ..Count::wide(digits(&width.value)?) })
        }
        _ => None,
    }
}

fn compile(e: &Expr) -> Rc<Program> {
    Rc::new(format_lang::compile(e, &Options::default()))
}

/// The parts of a format: its terms with the counter, or the whole expression when it has none.
fn parts_of(expr: &Expr) -> Result<Vec<Part>, String> {
    let reads_n = |e: &Expr| format_lang::names(e).iter().any(|n| n == "n");
    if !reads_n(expr) {
        return Ok(vec![Part::Expr(compile(expr))]);
    }
    let mut parts = Vec::new();
    for term in terms(expr) {
        match count_of(term) {
            Some(_) if parts.iter().any(|p| matches!(p, Part::Counter(_))) => return Err(tr_fmt!("The format may hold {} once only", "n")),
            Some(count) => parts.push(Part::Counter(count?)),
            None if reads_n(term) => return Err(tr("The counter n stands alone in the format or as pad(n, width)").into()),
            None => parts.push(Part::Expr(compile(term))),
        }
    }
    Ok(parts)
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
        let parts = parts_of(&expr)?;
        for part in &parts {
            if let Part::Counter(Count { fill, .. }) = *part {
                if fill != '0' && (fill.is_alphanumeric() || fill.is_whitespace() || "()[]{}".contains(fill) || SEPARATORS.contains(&fill) || NOT_IN_A_TAG.contains(&fill)) {
                    return Err(tr_fmt!("The counter cannot be filled with '{}'", fill));
                }
            }
        }
        let format = TagFormat { parts, names };
        // The names give texts without separators: a separator in a tag comes from the format itself.
        let sample = format.fill_checked("K", "1", "1", "A")?;
        // The first letters of a tag identify the device: `-KA` and `-A.K` would be read as devices of `KA` and `A`.
        let apart = |after: &str| sample.head.contains(char::is_alphabetic) && !sample.head.ends_with(char::is_alphabetic) && !after.starts_with(char::is_alphabetic);
        if sample.counter.as_ref().is_some_and(|(count, after)| count.alpha && !apart(after)) {
            return Err(tr("A counter in letters comes after the identifying letters, with a separator between it and other letters").into());
        }
        let text = sample.head + &sample.counter.map(|(_, after)| "1".to_string() + &after).unwrap_or_default();
        if let Some(c) = text.chars().find(|c| SEPARATORS.contains(c) || c.is_whitespace()) {
            return Err(tr_fmt!("The format must not contain '{}'", c));
        }
        Ok(format)
    }

    /// Why new settings cannot have the format. One that older settings hold still numbers as it did.
    pub fn check(&self) -> Result<(), String> {
        let sample = self.fill("K", "1", "1", "A");
        let after = sample.counter.as_ref().map_or("", |(_, after)| after.as_str());
        let text = format!("{}{after}", sample.head);
        if let Some(c) = text.chars().find(|c| NOT_IN_A_TAG.contains(c)) {
            return Err(tr_fmt!("The format must not contain '{}'", c));
        }
        if !brackets_close(&text) {
            return Err(tr("The format has a bracket without its counterpart").into());
        }
        // Number 1 before column 12 and number 11 before column 2 would be one tag.
        if sample.counter.as_ref().is_some_and(|(count, _)| !count.alpha) && after.starts_with(|c: char| c.is_ascii_digit()) {
            return Err(tr("The counter n comes last, or a separator follows it: digits right after it would read as part of the number").into());
        }
        Ok(())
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
                Part::Counter(count) => {
                    out.counter = Some((*count, String::new()));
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

/// Fixed text of a format written in braces as a term of an expression.
fn text(t: &str, terms: &mut Vec<String>) {
    if !t.is_empty() {
        terms.push(format!("\"{}\"", t.replace('\\', "\\\\").replace('"', "\\\"")));
    }
}

/// The expression of a format written in the syntax of #952 (`{letter}{page:2}.{column}{row}`: fixed text and the
/// fields `{letter}`, `{n}`, `{page}`, `{column}` and `{row}`, each with an optional least width) that gives the same
/// tags (`letter & pad_digits(page, 2) & "." & column & row`); none for a text that is not in that syntax.
pub fn upgrade(s: &str) -> Option<String> {
    let mut terms: Vec<String> = Vec::new();
    let mut rest = s;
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
