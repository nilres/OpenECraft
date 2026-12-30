//! The filter of a view as lines to fill in (F23.5): a property, an operator and a value each, all of
//! them or any of them, with brackets of further lines and lines switched off. They are written as an expression of the format language and read back from it,
//! so that a view has one filter however it was made; one that is no such lines stays an expression.

use openecraft_core::format_lang::{parse, print, Bin, Expr, Kind, Un};
use openecraft_i18n::{tr, tr_const};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Operator {
    /// Has the text anywhere, in any case.
    #[default]
    Contains,
    /// Is one of the patterns, separated by semicolons, in any case; `*` stands for any characters, `?` for one.
    Is,
    Less,
    Greater,
    /// Has no value.
    Empty,
}

impl Operator {
    pub const ALL: [Operator; 5] = [Operator::Contains, Operator::Is, Operator::Less, Operator::Greater, Operator::Empty];

    pub fn title(self) -> &'static str {
        tr(match self {
            Operator::Contains => tr_const!("contains"),
            Operator::Is => tr_const!("is"),
            Operator::Less => tr_const!("less than"),
            Operator::Greater => tr_const!("greater than"),
            Operator::Empty => tr_const!("is empty"),
        })
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Criterion {
    /// The property or field of the object as the format language names it (`device.location`).
    pub property: String,
    /// The language the property is asked for in, a code of the project (`de`); empty: the text as it is entered.
    pub language: String,
    pub operator: Operator,
    pub value: String,
    /// The line holds where the comparison does not.
    pub not: bool,
    /// The pane shows a box to type the value into ([`crate::quick_inputs`]); without a value the line
    /// waits, without a say in the filter.
    pub quick: bool,
    /// Kept in the filter without a say in it.
    pub off: bool,
}

/// A line of a filter, or a bracket of lines in its place.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(try_from = "serde_json::Value")]
pub enum Line {
    One(Criterion),
    Bracket(Criteria),
}

impl TryFrom<serde_json::Value> for Line {
    type Error = serde_json::Error;

    /// What has `criteria` is a bracket.
    fn try_from(v: serde_json::Value) -> Result<Line, serde_json::Error> {
        if v.get("criteria").is_some() {
            serde_json::from_value(v).map(Line::Bracket)
        } else {
            serde_json::from_value(v).map(Line::One)
        }
    }
}

/// The lines of a filter or of a bracket in it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Criteria {
    #[serde(rename = "criteria")]
    pub lines: Vec<Line>,
    /// One line is enough; else all of them have to hold.
    pub any: bool,
    /// A bracket kept in the filter without a say in it.
    pub off: bool,
}

/// A text as the format language writes it.
fn quoted(text: &str) -> String {
    print(&Expr { kind: Kind::Text(text.into()), span: Default::default() })
}

impl Criterion {
    /// What the line asks for as a format: the property, in the language of the line.
    pub fn asked(&self) -> String {
        match (self.property.trim(), self.language.trim()) {
            ("", _) => String::new(),
            (p, "") => p.to_string(),
            (p, language) => format!("translation({p}, {})", quoted(language)),
        }
    }

    /// The alternatives of the operator *is*.
    fn alternatives(&self) -> Vec<&str> {
        self.value.split(';').map(str::trim).filter(|v| !v.is_empty()).collect()
    }

    /// Whether the user types the value; *is empty* takes none.
    pub fn is_quick(&self) -> bool {
        self.quick && self.operator != Operator::Empty
    }

    fn has_value(&self) -> bool {
        if self.operator == Operator::Is { !self.alternatives().is_empty() } else { !self.value.trim().is_empty() }
    }

    fn has_a_say(&self) -> bool {
        !self.off && (!self.is_quick() || self.has_value())
    }

    /// Whether the line asks for `value`, one of the project ([`crate::values`]).
    pub fn asks_for(&self, value: &str) -> bool {
        if self.operator == Operator::Is { self.alternatives().contains(&pattern(value).as_str()) } else { self.value.trim() == value }
    }

    /// Asks for `value`, one of the project; *is* takes it as a further alternative, or gives it up.
    pub fn take(&mut self, value: &str) {
        self.value = if self.operator == Operator::Is {
            let (new, had) = (pattern(value), self.asks_for(value));
            let mut of = self.alternatives();
            if had { of.retain(|v| *v != new) } else { of.push(&new) }
            of.join("; ")
        } else {
            value.to_string()
        };
    }

    /// The line as an expression; `None` while it says nothing (no property, no value).
    fn expression(&self) -> Option<String> {
        let (p, v) = (self.asked(), self.value.trim());
        if p.is_empty() || (self.operator != Operator::Empty && !self.quick && !self.has_value()) {
            return None;
        }
        let bare = match self.operator {
            Operator::Contains => format!("contains(lower({p}), {})", quoted(&v.to_lowercase())),
            Operator::Is => {
                let of: Vec<String> = self.alternatives().into_iter().map(|v| format!("ilike({p}, {})", quoted(v))).collect();
                match of.as_slice() {
                    [] => format!("ilike({p}, \"\")"),
                    [one] => one.clone(),
                    _ => format!("({})", of.join(" or ")),
                }
            }
            // An object without the value is neither less nor greater.
            Operator::Less | Operator::Greater => format!("(not is_empty({p}) and {p} {} {})", if self.operator == Operator::Less { "<" } else { ">" }, amount(v)),
            Operator::Empty => format!("is_empty({p})"),
        };
        let said = if self.not { format!("not {bare}") } else { bare };
        Some(if self.is_quick() { format!("quick_input({said})") } else { said })
    }

    fn read(e: &Expr) -> Option<Criterion> {
        if let Kind::Unary(Un::Not, inner) = &e.kind {
            return Some(Criterion { not: true, ..Criterion::read(inner)? });
        }
        let line = |property: &Expr, operator, value: String| {
            let (property, language) = asked(property)?;
            Some(Criterion { property, language, operator, value, ..Default::default() })
        };
        match &e.kind {
            Kind::Call(name, args) if name == "quick_input" => Some(Criterion { quick: true, ..Criterion::read(&args.first()?.value)? }),
            Kind::Call(name, args) if name == "contains" => match (&args.first()?.value.kind, &args.get(1)?.value.kind) {
                (Kind::Call(lower, of), Kind::Text(v)) if lower == "lower" => line(&of.first()?.value, Operator::Contains, v.clone()),
                _ => None,
            },
            Kind::Call(name, args) if name == "ilike" => match &args.get(1)?.value.kind {
                Kind::Text(v) => line(&args.first()?.value, Operator::Is, v.clone()),
                _ => None,
            },
            Kind::Call(name, args) if name == "is_empty" => line(&args.first()?.value, Operator::Empty, String::new()),
            Kind::Binary(Bin::Or, a, b) => {
                let (a, b) = (Criterion::read(a)?, Criterion::read(b)?);
                let alike = a.operator == Operator::Is && b.operator == Operator::Is && a.property == b.property && a.language == b.language && !a.not && !b.not && !a.quick && !b.quick;
                alike.then(|| Criterion { value: format!("{}; {}", a.value, b.value), ..a })
            }
            Kind::Binary(Bin::And, _, compared) => match &compared.kind {
                Kind::Binary(op @ (Bin::Lt | Bin::Gt), p, v) => {
                    let value = match &v.kind {
                        Kind::Text(t) => t.clone(),
                        _ => print(v),
                    };
                    line(p, if *op == Bin::Lt { Operator::Less } else { Operator::Greater }, value)
                }
                _ => None,
            },
            _ => None,
        }
    }
}

/// A value as a pattern of *is*: a semicolon separates patterns, `?` stands for it.
fn pattern(value: &str) -> String {
    value.trim().replace(';', "?")
}

/// A value to compare with: a number or a quantity as written (`2 kW`), else a text.
fn amount(v: &str) -> String {
    match parse(v).map(|e| e.kind) {
        Ok(Kind::Num(_) | Kind::Quantity(..)) => v.to_string(),
        _ => quoted(v),
    }
}

fn path(e: &Expr) -> Option<String> {
    matches!(e.kind, Kind::Path(_)).then(|| print(e))
}

/// The property and the language a line asks for ([`Criterion::asked`]).
fn asked(e: &Expr) -> Option<(String, String)> {
    match &e.kind {
        Kind::Call(name, args) if name == "translation" => match &args.get(1)?.value.kind {
            Kind::Text(language) => Some((path(&args.first()?.value)?, language.clone())),
            _ => None,
        },
        _ => Some((path(e)?, String::new())),
    }
}

/// The line a `true or …` or `false and …` switches off.
fn switched_off(e: &Expr) -> Option<&Expr> {
    match &e.kind {
        Kind::Binary(Bin::Or, x, line) if matches!(x.kind, Kind::Bool(true)) => Some(line),
        Kind::Binary(Bin::And, x, line) if matches!(x.kind, Kind::Bool(false)) => Some(line),
        _ => None,
    }
}

impl Line {
    /// The line as an expression, and whether it has a say; `None` while it says nothing.
    fn write(&self) -> Option<(String, bool)> {
        match self {
            Line::One(c) => Some((c.expression()?, c.has_a_say())),
            Line::Bracket(c) => c.write().map(|(e, on)| (format!("({e})"), on && !c.off)),
        }
    }

    fn read(e: &Expr) -> Option<Line> {
        if let Some(line) = switched_off(e) {
            return match Line::read(line)? {
                // A quick input that waits for a value is so without being switched off itself.
                Line::One(c) if !c.off => Some(Line::One(Criterion { off: c.has_a_say(), ..c })),
                // A bracket whose lines are all off is so without being switched off itself.
                Line::Bracket(c) if !c.off => Some(Line::Bracket(Criteria { off: c.has_a_say(), ..c })),
                _ => None,
            };
        }
        if let Some(c) = Criterion::read(e) {
            return Some(Line::One(c));
        }
        let Kind::Binary(op @ (Bin::And | Bin::Or), ..) = e.kind else { return None };
        let mut parts = Vec::new();
        split(e, op, &mut parts);
        if parts.len() < 2 {
            return None;
        }
        let lines: Option<Vec<Line>> = parts.into_iter().map(Line::read).collect();
        Some(Line::Bracket(Criteria { lines: lines?, any: op == Bin::Or, off: false }))
    }

    fn has_a_say(&self) -> bool {
        match self {
            Line::One(c) => c.has_a_say(),
            Line::Bracket(c) => !c.off && c.has_a_say(),
        }
    }
}

impl Criteria {
    /// The filter of a view; empty without a line that says something.
    pub fn expression(&self) -> String {
        self.write().map(|(e, _)| e).unwrap_or_default()
    }

    /// The languages the lines ask in, those of brackets included.
    pub fn languages(&self) -> Vec<&str> {
        let mut out = Vec::new();
        for l in &self.lines {
            match l {
                Line::One(c) if c.language.trim().is_empty() => {}
                Line::One(c) => out.push(c.language.trim()),
                Line::Bracket(c) => out.extend(c.languages()),
            }
        }
        out
    }

    fn has_a_say(&self) -> bool {
        self.lines.iter().any(Line::has_a_say)
    }

    fn write(&self) -> Option<(String, bool)> {
        let lines: Vec<(String, bool)> = self.lines.iter().filter_map(Line::write).collect();
        let on = lines.iter().any(|(_, on)| *on);
        // A line switched off leaves the others as they are; with all of them off everything is listed.
        let off = if self.any && on { "false and" } else { "true or" };
        let lines: Vec<String> = lines.into_iter().map(|(e, on)| if on { e } else { format!("({off} {e})") }).collect();
        (!lines.is_empty()).then(|| (lines.join(if self.any { " or " } else { " and " }), on))
    }

    /// The lines of a filter; `None` when it is an expression they cannot say.
    pub fn read(filter: &str) -> Option<Criteria> {
        if filter.trim().is_empty() {
            return Some(Criteria::default());
        }
        let whole = parse(filter).ok()?;
        let read = match Line::read(&whole)? {
            Line::Bracket(c) if !c.off => c,
            line => Criteria { lines: vec![line], ..Default::default() },
        };
        parse(&read.expression()).is_ok_and(|e| print(&e) == print(&whole)).then_some(read)
    }
}

/// The operands of a chain of `op`, but for the pair of a comparison and its guard, the alternatives of
/// one property and a line switched off, which are one line. A chain in brackets behind another stays one.
fn split<'a>(e: &'a Expr, op: Bin, out: &mut Vec<&'a Expr>) {
    match &e.kind {
        Kind::Binary(b, x, y) if *b == op && !guarded(x, y) && switched_off(e).is_none() && !(op == Bin::Or && Criterion::read(e).is_some()) => {
            split(x, op, out);
            out.push(y);
        }
        _ => out.push(e),
    }
}

/// `not is_empty(p)` before a comparison of `p`: one line, not two.
fn guarded(x: &Expr, y: &Expr) -> bool {
    let of = match &x.kind {
        Kind::Unary(Un::Not, inner) => match &inner.kind {
            Kind::Call(name, args) if name == "is_empty" => args.first().and_then(|a| asked(&a.value)),
            _ => None,
        },
        _ => None,
    };
    matches!(&y.kind, Kind::Binary(Bin::Lt | Bin::Gt, p, _) if of.is_some() && asked(p) == of)
}

#[cfg(test)]
mod tests;
