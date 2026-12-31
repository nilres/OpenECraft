//! How the terminals of a strip and the pins of a plug are numbered: the rule (roadmap F08.13) and the rules the
//! project keeps by a name, a library kind. `openecraft-design` `member_numbers` numbers by them.

use super::Project;
use openecraft_base::enum_keys;
use openecraft_i18n::{tr, tr_const, tr_fmt};
use serde::{Deserialize, Serialize};

/// The library kind.
pub const KIND: &str = "member_numbering";

/// A numbering rule kept by its name.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct MemberNumbering {
    /// Its key as a library item ([`KIND`]).
    pub name: String,
    pub rule: Numbering,
}

/// Adds the rule to the project's own or replaces the one of its name.
pub fn set(prj: &mut Project, scheme: MemberNumbering) -> Result<(), String> {
    if scheme.name.trim().is_empty() {
        return Err(tr("The numbering scheme needs a name").into());
    }
    if let Some(problem) = scheme.rule.problem() {
        return Err(problem);
    }
    prj.refuse_shadowed(KIND, &scheme.name)?;
    match prj.member_numberings.iter_mut().find(|s| s.name == scheme.name) {
        Some(own) => *own = scheme,
        None => prj.member_numberings.push(scheme),
    }
    Ok(())
}

/// Removes the project's own rule `name`.
pub fn remove(prj: &mut Project, name: &str) -> Result<(), String> {
    prj.refuse_shadowed(KIND, name)?;
    let at = prj.member_numberings.iter().position(|s| s.name == name).ok_or_else(|| tr_fmt!("The project has no numbering scheme {}", name))?;
    prj.member_numberings.remove(at);
    prj.drop_general_pin(KIND, name);
    Ok(())
}

/// The rule for what a paste brings, by the scheme the project names for it (`DeviceTags::member_scheme`): none without
/// one, or with one that is gone or cannot serve.
pub fn for_paste(prj: &Project) -> Option<Numbering> {
    let name = &prj.device_tags.member_scheme;
    let rule = &prj.library_member_numbering(name).filter(|_| !name.is_empty())?.rule;
    serves_paste(rule).then(|| Numbering { open_only: false, keep_plc: false, sort: false, ..rule.clone() })
}

/// Whether a paste can be numbered by the rule: a list of designations is used up by the first one, and what is pasted
/// fills no template yet.
pub fn serves_paste(rule: &Numbering) -> bool {
    rule.designations.is_empty() && !rule.by_part && rule.problem().is_none()
}

/// The sequence the numbers are given in.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Sequence {
    /// That of the strip or plug.
    #[default]
    Order,
    /// Page by page, from left to right and top to bottom; what is on no page yet comes last.
    Page,
    /// The lowest level of all blocks first, then the next one.
    Level,
    /// By the external cables and the order of their cores; what has no cable comes last.
    Cable,
}

impl Sequence {
    pub const ALL: [Sequence; 4] = [Sequence::Order, Sequence::Page, Sequence::Level, Sequence::Cable];
    pub const KEYS: [&'static str; Self::ALL.len()] = enum_keys!(Self);

    pub const fn key(self) -> &'static str {
        match self {
            Sequence::Order => "order",
            Sequence::Page => "page",
            Sequence::Level => "level",
            Sequence::Cable => "cable",
        }
    }

    pub fn title(self) -> &'static str {
        tr(match self {
            Sequence::Order => tr_const!("In the order shown"),
            Sequence::Page => tr_const!("Page by page"),
            Sequence::Level => tr_const!("Level by level"),
            Sequence::Cable => tr_const!("By external cables"),
        })
    }
}

/// What becomes of a designation that is more than a number (`PE`, `4+`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Letters {
    /// It stays.
    #[default]
    Skip,
    /// Its first number is replaced, the rest stays; one without a number gets one in front.
    /// Terminals one after the other with the same number and different letters keep one number.
    Keep,
    /// The number takes its place.
    Replace,
}

impl Letters {
    pub const ALL: [Letters; 3] = [Letters::Skip, Letters::Keep, Letters::Replace];
    pub const KEYS: [&'static str; Self::ALL.len()] = enum_keys!(Self);

    pub const fn key(self) -> &'static str {
        match self {
            Letters::Skip => "skip",
            Letters::Keep => "keep",
            Letters::Replace => "replace",
        }
    }

    pub fn title(self) -> &'static str {
        tr(match self {
            Letters::Skip => tr_const!("Leave these designations"),
            Letters::Keep => tr_const!("Keep the letters, renew the number"),
            Letters::Replace => tr_const!("Replace by the number"),
        })
    }
}

/// How the levels of a terminal block are counted.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Levels {
    /// Levels that share a designation keep sharing one, the others get their own.
    #[default]
    Designation,
    /// One number for the block.
    Block,
    /// A number for every level.
    Each,
}

impl Levels {
    pub const ALL: [Levels; 3] = [Levels::Designation, Levels::Block, Levels::Each];
    pub const KEYS: [&'static str; Self::ALL.len()] = enum_keys!(Self);

    pub const fn key(self) -> &'static str {
        match self {
            Levels::Designation => "designation",
            Levels::Block => "block",
            Levels::Each => "each",
        }
    }

    pub fn title(self) -> &'static str {
        tr(match self {
            Levels::Designation => tr_const!("One number per designation"),
            Levels::Block => tr_const!("One number per block"),
            Levels::Each => tr_const!("A number for every level"),
        })
    }
}

/// What becomes of the terminals or pins of a conductor (N, PE).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Conductor {
    /// Numbered like the others.
    #[default]
    Number,
    /// They keep their designation, and a number is left out for each.
    Count,
    /// They keep their designation and take no number.
    Skip,
}

impl Conductor {
    pub const ALL: [Conductor; 3] = [Conductor::Number, Conductor::Count, Conductor::Skip];
    pub const KEYS: [&'static str; Self::ALL.len()] = enum_keys!(Self);

    pub const fn key(self) -> &'static str {
        match self {
            Conductor::Number => "number",
            Conductor::Count => "count",
            Conductor::Skip => "skip",
        }
    }

    pub fn title(self) -> &'static str {
        tr(match self {
            Conductor::Number => tr_const!("Number like the others"),
            Conductor::Count => tr_const!("Leave, but count"),
            Conductor::Skip => tr_const!("Leave out"),
        })
    }
}

/// The rule of a numbering. The default is 1, 2, 3 … in the order of the strip or plug.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Numbering {
    pub start: u32,
    pub step: u32,
    pub prefix: String,
    pub suffix: String,
    pub sequence: Sequence,
    pub letters: Letters,
    pub levels: Levels,
    pub n: Conductor,
    pub pe: Conductor,
    /// Only designations with a `?`, the place of a number not given yet.
    pub open_only: bool,
    /// Designations given with PLC data ([`crate::model::plc_hw::numbering`]) stay.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub keep_plc: bool,
    /// Numbers below the highest one in use are taken when they are free; else the numbering
    /// goes on after the highest number of what is not numbered.
    pub fill_gaps: bool,
    /// The strip or plug is sorted by its new designations; else everything keeps its place.
    pub sort: bool,
    /// The designations themselves: the first goes to the first that is numbered, and what comes after the last stays.
    /// Start, step, prefix, suffix, letters and gaps say nothing then. Empty: numbers.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub designations: Vec<String>,
    /// The designations the function templates of the parts name for what fills them, before the list and the numbers.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub by_part: bool,
}

impl Default for Numbering {
    fn default() -> Self {
        Numbering {
            start: 1,
            step: 1,
            prefix: String::new(),
            suffix: String::new(),
            sequence: Sequence::Order,
            letters: Letters::Skip,
            levels: Levels::Designation,
            n: Conductor::Number,
            pe: Conductor::Number,
            open_only: false,
            keep_plc: false,
            fill_gaps: true,
            sort: false,
            designations: Vec::new(),
            by_part: false,
        }
    }
}

/// The highest start and step; what is numbered with them stays far below the largest number.
pub const MAX_NUMBER: u32 = 1_000_000;

impl Numbering {
    /// Why no numbering can be made by this rule.
    pub fn problem(&self) -> Option<String> {
        if self.step == 0 || self.step > MAX_NUMBER || self.start > MAX_NUMBER {
            return Some(tr_fmt!("The start is 0 to {}, the step 1 to {}", MAX_NUMBER, MAX_NUMBER));
        }
        // `@` begins the level of a terminal key, `?` marks a designation without a number.
        if let Some(d) = self.designations.iter().find(|d| d.trim().is_empty() || d.contains(['@', '?', ','])) {
            return Some(tr_fmt!("\"{}\" cannot be a designation of the list: it is empty or has a @, ? or comma", d));
        }
        let mut seen = std::collections::HashSet::new();
        if let Some(d) = self.designations.iter().find(|d| !seen.insert(d.as_str())) {
            return Some(tr_fmt!("The designation {} is in the list twice", d));
        }
        [&self.prefix, &self.suffix].iter().any(|t| t.contains(['@', '?', ','])).then(|| tr("The prefix and the suffix cannot contain @, ? or a comma").to_string())
    }

    /// The designations of a list as text: a line each, or separated by tabs, commas or semicolons.
    pub fn read_designations(text: &str) -> Vec<String> {
        text.split(['\n', '\r', '\t', ',', ';']).map(str::trim).filter(|d| !d.is_empty()).map(String::from).collect()
    }

    pub fn designation(&self, number: u64, before: &str, after: &str) -> String {
        format!("{}{before}{number}{after}{}", self.prefix, self.suffix)
    }
}

#[cfg(test)]
mod tests;
