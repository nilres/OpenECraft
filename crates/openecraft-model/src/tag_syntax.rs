//! Syntax rules of device tags (roadmap F04.6): which characters the structure identifiers, the
//! letters and the counter of a tag may have, and whether digits stand before its letters
//! (`=A1+CAB1-2K15.1`: digits `2`, letters `K`, counters `15` and `1`). The rules are settings
//! ([`crate::settings`]); without any nothing is checked. A tag against them is only named: a
//! drawing taken over from a customer keeps its tags.

use crate::issue::{Issue, Severity};
use crate::model::{Project, structure::{Aspect, Dt}};
use crate::properties::{self, Object};
use crate::tag_parts::Level;
use openecraft_i18n::{tr, tr_fmt};
use std::collections::BTreeMap;

/// The characters of the structure identifiers, of the letters and of the counter.
pub const IDENTIFIERS: &str = "project.tag_identifier_characters";
pub const LETTERS: &str = "project.tag_letter_characters";
pub const COUNTER: &str = "project.tag_counter_characters";
/// Whether digits stand before the letters.
pub const PREFIX_DIGITS: &str = "project.tag_prefix_digits";
/// Further characters every part may have.
pub const SPECIAL: &str = "project.tag_special_characters";

/// The characters a part may have: the values of the settings.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Charset {
    Digits,
    Capitals,
    Letters,
}

impl Charset {
    pub const KEYS: [&'static str; 3] = ["Digits only", "Capitals and digits", "Letters and digits"];

    fn of(value: &str) -> Option<Charset> {
        let at = Self::KEYS.iter().position(|k| k.eq_ignore_ascii_case(value.trim()))?;
        Some([Charset::Digits, Charset::Capitals, Charset::Letters][at])
    }

    fn has(self, c: char) -> bool {
        match self {
            Charset::Digits => c.is_ascii_digit(),
            Charset::Capitals => c.is_ascii_digit() || c.is_ascii_uppercase(),
            Charset::Letters => c.is_ascii_alphanumeric(),
        }
    }
}

/// Values of [`PREFIX_DIGITS`]; without one they are allowed.
pub const PREFIX_KEYS: [&str; 2] = ["Forbidden", "Required"];

/// The rules of a project; `None` leaves a part unchecked.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct Rules {
    pub identifiers: Option<Charset>,
    pub letters: Option<Charset>,
    pub counter: Option<Charset>,
    /// Digits before the letters: `Some(true)` required, `Some(false)` forbidden.
    pub prefix: Option<bool>,
    pub special: String,
}

/// A part of a tag that is against the rules.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Fault {
    /// The part as the tag writes it, e.g. `k` of `-k1`.
    pub part: String,
    pub reason: String,
}

impl Rules {
    pub fn of(prj: &Project) -> Rules {
        let value = |key: &str| properties::get(prj, &Object::Project, key);
        Rules {
            identifiers: Charset::of(&value(IDENTIFIERS)),
            letters: Charset::of(&value(LETTERS)),
            counter: Charset::of(&value(COUNTER)),
            prefix: PREFIX_KEYS.iter().position(|k| k.eq_ignore_ascii_case(value(PREFIX_DIGITS).trim())).map(|at| at == 1),
            special: value(SPECIAL).split_whitespace().collect(),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.identifiers.is_none() && self.letters.is_none() && self.counter.is_none() && self.prefix.is_none()
    }

    /// What is against the rules in the complete tag `tag`, part by part from the left.
    pub fn faults(&self, tag: &str) -> Vec<Fault> {
        let mut out = Vec::new();
        if self.is_empty() {
            return out;
        }
        let dt = Dt::parse(tag);
        for aspect in Aspect::ALL.into_iter().filter(|a| *a != Aspect::Product) {
            self.identifier(aspect, dt.get(aspect), &mut out);
        }
        // A nested tag (`-U1-K1`) has the parts of a device in every level.
        for device in dt.product.split('-').chain([dt.name.trim_start_matches('-')]).filter(|d| !d.is_empty()) {
            self.device(&Level::parse(device), &mut out);
        }
        out
    }

    /// What is against the rules in the identifier `id` of `aspect`.
    pub fn identifier_faults(&self, aspect: Aspect, id: &str) -> Vec<Fault> {
        let mut out = Vec::new();
        self.identifier(aspect, id, &mut out);
        out
    }

    /// What is against the rules in one device of a tag; nothing in one without any part.
    pub fn level_faults(&self, level: &Level) -> Vec<Fault> {
        let mut out = Vec::new();
        if !self.is_empty() && !level.is_empty() {
            self.device(level, &mut out);
        }
        out
    }

    fn identifier(&self, aspect: Aspect, id: &str, out: &mut Vec<Fault>) {
        for id in id.split('.').filter(|id| !id.is_empty()) {
            self.characters(self.identifiers, aspect.title(), id, out);
        }
    }

    fn device(&self, level: &Level, out: &mut Vec<Fault>) {
        if level.letters.is_empty() {
            out.extend(self.letters.map(|_| Fault { part: level.text(), reason: tr("The tag has no letters").to_string() }));
        } else {
            match self.prefix {
                Some(true) if level.digits.is_empty() => out.push(Fault { part: level.text(), reason: tr("Digits are missing before the letters").to_string() }),
                Some(false) if !level.digits.is_empty() => out.push(Fault { part: level.digits.clone(), reason: tr("No digits may stand before the letters").to_string() }),
                _ => {}
            }
            self.characters(self.letters, tr("Letters of the tag"), &level.letters, out);
        }
        self.count(&level.counter, out);
        self.count(&level.subcounter, out);
    }

    fn count(&self, counter: &str, out: &mut Vec<Fault>) {
        for part in counter.split('.').filter(|part| !part.is_empty()) {
            self.characters(self.counter, tr("Counter of the tag"), part, out);
        }
    }

    fn characters(&self, set: Option<Charset>, title: &str, part: &str, out: &mut Vec<Fault>) {
        let Some(set) = set else { return };
        let mut wrong: Vec<char> = Vec::new();
        for c in part.chars().filter(|c| !set.has(*c) && !self.special.contains(*c)) {
            if !wrong.contains(&c) {
                wrong.push(c);
            }
        }
        if !wrong.is_empty() {
            let signs = wrong.iter().map(char::to_string).collect::<Vec<_>>().join(" ");
            out.push(Fault { part: part.to_string(), reason: tr_fmt!("{} {}: not allowed: {}", title, part, signs) });
        }
    }
}

/// The issues of the check `tag_syntax`: each device tag of the pages against the rules, at its first symbol.
pub fn problems(prj: &Project) -> Vec<Issue> {
    let rules = Rules::of(prj);
    if rules.is_empty() {
        return Vec::new();
    }
    let mut first: BTreeMap<&str, (usize, u64)> = BTreeMap::new();
    for (page, s) in prj.pages.iter().enumerate().flat_map(|(page, pg)| pg.symbols.iter().map(move |s| (page, s))) {
        // The tag of a cable symbol is the cable's.
        if !s.tag.is_empty() && !s.is_cable_symbol() {
            first.entry(&s.tag).or_insert((page, s.id));
        }
    }
    let mut out = Vec::new();
    for (tag, at) in first {
        let faults = rules.faults(tag);
        if !faults.is_empty() {
            let reasons: Vec<&str> = faults.iter().map(|f| f.reason.as_str()).collect();
            out.push(crate::issue!(Severity::Warning, Some(at), "{}: the tag is against the syntax rules of the project: {}", tag, reasons.join("; ")));
        }
    }
    out
}

#[cfg(test)]
mod tests;
