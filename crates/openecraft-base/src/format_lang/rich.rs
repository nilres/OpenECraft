//! Texts whose parts have a look, a link or a column of their own: the functions
//! `style`, `link` and `tab`. Everything else in the language, and every reader of a value
//! that is no drawing, sees the plain text ([`Value::text`]).

use super::eval::{weight_of, Eval, Fail, Res};
use super::parse::{Expr, Kind};
use super::value::Value;
use crate::units::UnitGroup;
use openecraft_i18n::tr_fmt;

/// The functions that give a text with parts.
const RICH_FUNCTIONS: &[&str] = &["link", "style", "tab"];

/// How a part differs from the text it stands in; `None` is as the text.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Look {
    pub bold: Option<bool>,
    pub italic: Option<bool>,
    pub underline: Option<bool>,
    pub color: Option<[u8; 3]>,
    /// The size is `scale` times that of the text plus `bigger` millimetres.
    pub scale: f64,
    pub bigger: f64,
}

impl Default for Look {
    fn default() -> Look {
        Look { bold: None, italic: None, underline: None, color: None, scale: 1.0, bigger: 0.0 }
    }
}

impl Look {
    /// The look of a part with this look inside one with the look `outer`: what the inner
    /// one sets wins, and its size is relative to that of the outer one.
    fn within(&self, outer: &Look) -> Look {
        Look {
            bold: self.bold.or(outer.bold),
            italic: self.italic.or(outer.italic),
            underline: self.underline.or(outer.underline),
            color: self.color.or(outer.color),
            scale: self.scale * outer.scale,
            bigger: self.scale * outer.bigger + self.bigger,
        }
    }

    /// The height of the part in a text of the height `size`, in millimetres; within bounds, however deep looks are nested.
    pub fn size(&self, size: f32) -> f32 {
        ((f64::from(size) * self.scale + self.bigger) as f32).clamp(0.1, 1000.0)
    }
}

/// Where a link leads.
#[derive(Clone, Debug, PartialEq)]
pub enum Link {
    /// An element of the model, as the model writes it down ([`super::Resolve::reference`]).
    Element(String),
    Url(String),
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Align {
    #[default]
    Left,
    Center,
    Right,
}

/// The end of a column: what follows starts at one position in every line of the text.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tab {
    /// The blanks after the widest text before it.
    pub gap: f64,
    /// A position in millimetres from the start of the text, as long as the texts before it fit.
    pub at: Option<f64>,
    /// How the texts after it stand in their column.
    pub align: Align,
}

/// A part of a text: a text in one look with one link, or the end of a column (shown as a
/// blank where the text is plain).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Run {
    pub text: String,
    pub look: Look,
    pub link: Option<Link>,
    pub tab: Option<Tab>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Rich {
    pub runs: Vec<Run>,
}

impl Rich {
    pub fn plain(text: impl Into<String>) -> Rich {
        Rich { runs: vec![Run { text: text.into(), ..Run::default() }] }
    }

    /// The parts of a value; the items of a list with `, ` between them, as its text.
    fn of(v: Value) -> Rich {
        match v {
            Value::Rich(r) => r,
            Value::List(items) if items.iter().any(is_rich) => {
                let mut out = Rich::default();
                for (i, item) in items.into_iter().enumerate() {
                    if i > 0 {
                        out.push(Rich::plain(", "));
                    }
                    out.push(Rich::of(item));
                }
                out
            }
            v => Rich::plain(v.text()),
        }
    }

    /// The values with `, ` between them; `None` when none of them has parts.
    pub fn list(values: Vec<Value>) -> Option<Rich> {
        values.iter().any(is_rich).then(|| if values.len() == 1 { values.into_iter().map(Rich::of).next().unwrap_or_default() } else { Rich::of(Value::List(values)) })
    }

    pub fn push(&mut self, other: Rich) {
        for run in other.runs {
            match self.runs.last_mut() {
                Some(last) if last.tab.is_none() && run.tab.is_none() && last.look == run.look && last.link == run.link => last.text.push_str(&run.text),
                _ if run.text.is_empty() => {}
                _ => self.runs.push(run),
            }
        }
    }

    pub fn text(&self) -> String {
        if self.is_empty() { String::new() } else { self.runs.iter().map(|r| r.text.as_str()).collect() }
    }

    /// Whether nothing is shown: columns alone are nothing.
    pub fn is_empty(&self) -> bool {
        self.runs.iter().all(|r| r.tab.is_some() || r.text.is_empty())
    }

    pub(super) fn weight(&self) -> usize {
        self.runs.iter().fold(0, |sum, r| sum + r.text.len() + 1)
    }

    /// The parts of each of `lines`, the lines this text was broken into: each is a piece of
    /// it, with a blank or a line break left out between two, or with the `-` of a broken word or
    /// the `…` of a cut text at its end. `None` when they are something else.
    pub fn split(&self, lines: &[&str]) -> Option<Vec<Vec<Run>>> {
        let whole = self.text();
        let mut at = 0;
        let mut out = Vec::with_capacity(lines.len());
        for (i, line) in lines.iter().enumerate() {
            if i > 0 {
                let rest = whole.get(at..)?;
                at += rest.strip_prefix("\r\n").or_else(|| rest.strip_prefix(['\n', '\r', ' '])).map_or(0, |r| rest.len() - r.len());
            }
            let rest = whole.get(at..)?;
            let own = if rest.starts_with(line) { line } else { line.strip_suffix(['-', '…'])? };
            rest.strip_prefix(own)?;
            let mut piece = self.piece(at, at + own.len());
            let sign = &line[own.len()..];
            match piece.last_mut() {
                Some(last) if last.tab.is_none() => last.text.push_str(sign),
                _ if sign.is_empty() => {}
                _ => piece.push(Run { text: sign.to_string(), ..Run::default() }),
            }
            out.push(piece);
            at += own.len();
        }
        Some(out)
    }

    fn piece(&self, from: usize, to: usize) -> Vec<Run> {
        let mut start = 0;
        let mut out = Vec::new();
        for r in &self.runs {
            let end = start + r.text.len();
            let (a, b) = (from.max(start), to.min(end));
            if a < b {
                out.push(Run { text: r.text[a - start..b - start].to_string(), ..r.clone() });
            }
            start = end;
        }
        out
    }
}

/// Whether the parts of a value matter.
fn is_rich(v: &Value) -> bool {
    match v {
        Value::Rich(_) => true,
        Value::List(items) => items.iter().any(is_rich),
        _ => false,
    }
}

/// The value as a text, with its parts where it has some.
pub(super) fn as_text(v: Value) -> Value {
    if is_rich(&v) { Value::Rich(Rich::of(v)) } else { Value::Text(v.text()) }
}

/// The texts one after the other.
pub(super) fn concat(values: Vec<Value>) -> Value {
    if values.iter().any(is_rich) {
        let mut out = Rich::default();
        values.into_iter().for_each(|v| out.push(Rich::of(v)));
        Value::Rich(out)
    } else {
        Value::Text(values.iter().map(Value::text).collect())
    }
}

/// Whether a format may give a text with parts.
pub(super) fn gives_parts(expr: &Expr) -> bool {
    let mut stack = vec![expr];
    while let Some(e) = stack.pop() {
        if matches!(&e.kind, Kind::Call(name, _) if RICH_FUNCTIONS.contains(&name.as_str())) {
            return true;
        }
        stack.extend(super::children(e));
    }
    false
}

/// Whether a function takes values with names (`sep` has its own way in `join`).
pub(super) fn takes_names(name: &str) -> bool {
    matches!(name, "style" | "tab")
}

/// `style(…)` and `tab(…)` with their values and the names given with them.
pub(super) fn call(ev: &mut Eval, name: &str, names: &[Option<String>], values: Vec<Value>) -> Res {
    let weight = values.iter().fold(0usize, |sum, v| sum.saturating_add(weight_of(v)));
    ev.charge(weight)?;
    let mut plain = Vec::new();
    let mut named = Vec::new();
    for (n, v) in names.iter().zip(values) {
        match n {
            None => plain.push(v),
            Some(n) if named.iter().any(|(m, _)| *m == n) => return Err(no_name(name, n)),
            Some(n) => named.push((n, v)),
        }
    }
    let count = || Fail::Error(tr_fmt!("Wrong number of values for {}", name));
    if name == "tab" {
        let mut tab = Tab { gap: 1.0, at: None, align: Align::Left };
        for (n, v) in named {
            match n.as_str() {
                "at" => tab.at = Some(millimetres(&v)?.clamp(-10_000.0, 10_000.0)),
                "align" => {
                    tab.align = match v.text().trim().to_lowercase().as_str() {
                        "left" => Align::Left,
                        "center" => Align::Center,
                        "right" => Align::Right,
                        _ => return Err(Fail::Error(tr_fmt!("{} is no alignment: left, center or right", v.text()))),
                    }
                }
                _ => return Err(no_name(name, n)),
            }
        }
        match plain.as_slice() {
            [] => {}
            [gap] => tab.gap = gap.num()?.clamp(0.0, 1000.0),
            _ => return Err(count()),
        }
        return Ok(Value::Rich(Rich { runs: vec![Run { text: " ".into(), tab: Some(tab), ..Run::default() }] }));
    }
    let mut look = Look::default();
    for (n, v) in named {
        match n.as_str() {
            "bold" => look.bold = Some(v.truth()),
            "italic" => look.italic = Some(v.truth()),
            "underline" => look.underline = Some(v.truth()),
            // No colour: that of the text.
            "color" if v.is_empty() => {}
            "color" => look.color = Some(color(&v.text()).ok_or_else(|| Fail::Error(tr_fmt!("{} is no color, like #c00000", v.text())))?),
            "bigger" => look.bigger = millimetres(&v)?.clamp(-1000.0, 1000.0),
            "scale" => look.scale = v.num()?.clamp(0.01, 100.0),
            _ => return Err(no_name(name, n)),
        }
    }
    if plain.len() != 1 {
        return Err(count());
    }
    let text = plain.remove(0);
    Ok(dressed(text, |run| run.look = run.look.within(&look)))
}

/// `link(text, target)`: the text leads to the first element of the target (none: nowhere)
/// or to the web address the target is.
pub(super) fn linked(text: Value, target: Option<Link>) -> Value {
    match target {
        None => as_text(text),
        // A link inside keeps its own target.
        Some(target) => dressed(text, |run| {
            run.link.get_or_insert_with(|| target.clone());
        }),
    }
}

/// The web address a text is, if it is one a page may lead to.
pub(super) fn url(text: &str) -> Option<Link> {
    let text = text.trim();
    let lower = text.to_lowercase();
    if text.contains(char::is_whitespace) {
        None
    } else if ["http://", "https://", "mailto:"].iter().any(|p| lower.strip_prefix(p).is_some_and(|rest| !rest.is_empty())) {
        Some(Link::Url(text.to_string()))
    } else if lower.starts_with("www.") {
        Some(Link::Url(format!("https://{text}")))
    } else {
        None
    }
}

fn dressed(text: Value, change: impl Fn(&mut Run)) -> Value {
    if text.is_empty() {
        return Value::Empty;
    }
    let mut rich = Rich::of(text);
    rich.runs.iter_mut().for_each(change);
    Value::Rich(rich)
}

fn no_name(function: &str, name: &str) -> Fail {
    Fail::Error(tr_fmt!("{} takes no value named {}", function, name))
}

/// A length: a number is in millimetres.
fn millimetres(v: &Value) -> Result<f64, Fail> {
    match v {
        Value::Quantity { si, group: UnitGroup::Length, .. } => Ok(si * 1000.0),
        v => Ok(v.num()?),
    }
}

/// `#rrggbb` or `#rgb`.
fn color(text: &str) -> Option<[u8; 3]> {
    let hex = text.trim().strip_prefix('#')?;
    if !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let n = u32::from_str_radix(hex, 16).ok()?;
    match hex.len() {
        6 => Some([(n >> 16) as u8, (n >> 8) as u8, n as u8]),
        3 => Some([(n >> 8) as u8, (n >> 4 & 15) as u8, (n & 15) as u8].map(|c| c * 17)),
        _ => None,
    }
}

#[cfg(test)]
mod tests;
