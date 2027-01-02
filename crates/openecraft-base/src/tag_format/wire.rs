//! Formats of wire numbers (roadmap F25.6): an expression of the format language with the counter `n` at most once, as
//! in a device tag format. It reads the names of [`NAMES`], all texts, and under the names of [`ROOTS`] what the project
//! knows of the place: `page.description`, `source.tag`, `potential.voltage`.

use super::{parts_of, terms, text, Count, Part};
use crate::format_lang::{self, Kind, Resolve, Seg, Value};
use openecraft_i18n::tr_fmt;

/// The names that stand alone: where the connection starts, its potential with the kind, its colour and cross-section.
pub const NAMES: [&str; 7] = ["page", "column", "row", "potential", "kind", "color", "cross_section"];

/// The names with a value of theirs behind them. `object` is the device or PLC connection point a group numbers by, else
/// the source.
pub const ROOTS: [&str; 6] = ["page", "connection", "potential", "source", "target", "object"];

/// A format of wire numbers, read ([`WireFormat::parse`]).
#[derive(Clone, Debug, PartialEq)]
pub struct WireFormat {
    parts: Vec<Part>,
    /// The part right before the counter when it is fixed text.
    separator: Option<usize>,
    paths: Vec<Vec<String>>,
}

/// What a format makes of a connection.
#[derive(Clone, Debug, PartialEq)]
pub struct WireText {
    /// Before the counter.
    pub head: String,
    /// How the counter is written and the text after it.
    pub counter: Option<(Count, String)>,
    /// The number without its counter and the fixed text right before it.
    pub bare: String,
}

impl WireFormat {
    /// Reads a format, the counter alone for an empty one; the reason when it is none.
    pub fn parse(s: &str) -> Result<WireFormat, String> {
        if let Some(name) = calculated_placeholder(s) {
            return Err(tr_fmt!("Unknown field {} in the format", format!("{{{name}}}")));
        }
        let expr = format_lang::parse(if s.trim().is_empty() { "n" } else { s }).map_err(|e| e.message)?;
        let mut paths = Vec::new();
        for segs in format_lang::paths(&expr) {
            let names: Vec<String> = segs.iter().map(|s| s.name.clone()).collect();
            let known = match (names.as_slice(), segs) {
                ([one], [Seg { index: None, .. }]) => one == "n" || NAMES.contains(&one.as_str()),
                ([root, _, ..], [Seg { index: None, .. }, ..]) => ROOTS.contains(&root.as_str()),
                _ => false,
            };
            if !known {
                return Err(tr_fmt!("Unknown field {} in the format", names.join(".")));
            }
            paths.push(names);
        }
        let parts = parts_of(&expr)?;
        let at = parts.iter().position(|p| matches!(p, Part::Counter(_)));
        if let Some(Part::Counter(Count { fill, .. })) = at.map(|at| &parts[at]) {
            if *fill != '0' && (fill.is_alphanumeric() || fill.is_whitespace()) {
                return Err(tr_fmt!("The counter cannot be filled with '{}'", fill));
            }
        }
        // With a counter the parts are the terms, one each.
        let separator = at.and_then(|at| at.checked_sub(1)).filter(|at| matches!(terms(&expr)[*at].kind, Kind::Text(_)));
        Ok(WireFormat { parts, separator, paths })
    }

    pub fn counts(&self) -> bool {
        self.parts.iter().any(|p| matches!(p, Part::Counter(_)))
    }

    /// Whether a number has something besides its counter.
    pub fn has_text(&self) -> bool {
        self.parts.iter().enumerate().any(|(at, p)| matches!(p, Part::Expr(_)) && self.separator != Some(at))
    }

    /// The paths it reads, by their names.
    pub fn paths(&self) -> &[Vec<String>] {
        &self.paths
    }

    /// The number of the connection `place` knows, split at the counter; an expression that fails writes nothing.
    pub fn fill(&self, place: &mut dyn Resolve) -> WireText {
        let mut out = WireText { head: String::new(), counter: None, bare: String::new() };
        for (at, part) in self.parts.iter().enumerate() {
            let piece = match part {
                Part::Counter(count) => {
                    out.counter = Some((*count, String::new()));
                    continue;
                }
                Part::Expr(program) => match program.run(place, format_lang::DEFAULT_BUDGET).value {
                    Value::Error(_) => continue,
                    v => v.text(),
                },
            };
            if self.separator != Some(at) {
                out.bare.push_str(&piece);
            }
            match &mut out.counter {
                Some((_, after)) => after.push_str(&piece),
                None => out.head.push_str(&piece),
            }
        }
        out
    }
}

/// The first name of a format that has nothing but placeholders in braces and signs between them: `{page}/{column}` would
/// be a division of two blocks.
fn calculated_placeholder(s: &str) -> Option<&'static str> {
    let (mut first, mut rest) = (None, s.to_string());
    for name in NAMES.into_iter().chain(["n"]) {
        let braces = format!("{{{name}}}");
        if rest.contains(&braces) {
            first.get_or_insert(name);
            rest = rest.replace(&braces, "");
        }
    }
    let signs = !rest.trim().is_empty() && !rest.contains(|c: char| c.is_alphanumeric() || "\"&(){}[]".contains(c));
    first.filter(|_| signs)
}

/// A format written with placeholders in braces (`{page}.{n}`) as an expression (`page & "." & n`).
pub fn from_placeholders(s: &str) -> String {
    let (mut out, mut fixed, mut rest) = (Vec::new(), String::new(), s);
    while let Some(c) = rest.chars().next() {
        let name = rest.strip_prefix('{').and_then(|r| r.split_once('}')).filter(|(name, _)| *name == "n" || NAMES.contains(name));
        if let Some((name, after)) = name {
            text(&std::mem::take(&mut fixed), &mut out);
            out.push(name.to_string());
            rest = after;
        } else {
            fixed.push(c);
            rest = &rest[c.len_utf8()..];
        }
    }
    text(&fixed, &mut out);
    out.join(" & ")
}

#[cfg(test)]
mod tests;
