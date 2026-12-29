//! A copy of a project without the numbers no file can hold: of the open project, whose save is refused, or of a file that
//! cannot be opened. What stands in their place is decided by the field ([`Rule`]); nothing a check could pass with is made up.

use super::{holds_odd, place, set_unknown, steps, NotRead, Project, Step};
use crate::finite::all_not_finite;
use crate::model::checks::UnknownValue;
use openecraft_i18n::{tr, tr_fmt};
use serde_json::Value;
use std::collections::BTreeMap;

/// Project property that lists what was replaced in a copy, a line each.
pub const NOTE: &str = "Replaced values";

/// What takes the place of a number that is missing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Rule {
    /// The default of its field: where something is drawn and how it looks.
    Default,
    /// 0, which this field reads as "not set", and no check reads it.
    NotSet,
    /// Asked for; "unknown" is an answer. The field has a "not set" then, without which a check is silent: the copy says so
    /// until the value is entered (`super::unknown`).
    Unknown,
    /// Asked for; "no value" is an answer: a limit that does not hold.
    Limit,
    /// Asked for: there is no "not set", or 0 means something a check can pass with.
    Ask,
}

impl Rule {
    /// Whether the field may be left without a value by who is asked for it.
    pub fn may_lack(self) -> bool {
        matches!(self, Rule::Unknown | Rule::Limit)
    }
}

/// The fields no check or calculation of the design reads, whose 0 is "not set", by their names from the project on, without
/// the places of lists.
const NOT_SET: [&str; 3] = ["parts.price", "parts.prices.price", "layout.manufacturing.feedback.time"];

/// The fields whose 0 is "not set" too, but whose absence silences a check or falsifies a sum.
const UNKNOWN: [&str; 10] = [
    "electrical.supply.ik_min",
    "electrical.supply.transformer.losses",
    "electrical.coordination.selectivity",
    "electrical.coordination.backup",
    "cables.diameter",
    "cables.length",
    "pages.wires.length",
    "parts.mounting_data.power_loss",
    "parts.connection_points.min_cross_section",
    "parts.connection_points.max_cross_section",
];

/// What a page draws and the pictures of a part: only the look depends on it.
const DRAWN: [&str; 12] = [
    "pages.symbols",
    "pages.texts",
    "pages.shapes",
    "pages.dimensions",
    "pages.images",
    "pages.ref_drawings",
    "pages.conn_defs",
    "pages.cable_defs",
    "pages.junctions",
    "pages.macro_boxes",
    "parts.model_2d",
    "parts.model_3d",
];

/// Of [`DRAWN`] what the connections and cables of a page follow from: with a default they come out wrong without a word.
const CONNECTS: [&str; 4] = ["pages.symbols", "pages.conn_defs", "pages.cable_defs", "pages.junctions"];

/// A number that is missing in a project.
#[derive(Clone, Debug, PartialEq)]
pub struct Missing {
    /// Its path in the project (`electrical.supply.voltage`), by which a value is given.
    pub path: String,
    /// The path with the names of the objects on the way, for the user.
    pub place: String,
    pub rule: Rule,
}

/// A project that lacks numbers.
pub struct Damaged {
    project: Value,
    pub missing: Vec<Missing>,
}

/// A path without the places of its lists and without the revision it is a copy in.
fn field(path: &str) -> String {
    let names: Vec<String> = steps(own(path)).into_iter().filter_map(|step| if let Step::Field(name) = step { Some(name) } else { None }).collect();
    names.join(".")
}

/// The path of what a revision copied (`revisions[0].pages[1].scale`: `pages[1].scale`); any other as it is.
fn own(path: &str) -> &str {
    let Some((_, rest)) = path.strip_prefix("revisions[").and_then(|rest| rest.split_once("].")) else { return path };
    rest.strip_prefix("project.").unwrap_or(rest)
}

fn rule(path: &str) -> Rule {
    let field = field(path);
    // The prices of further currencies stand under a key of a map.
    let field = if field.starts_with("parts.prices.") { "parts.prices.price".to_string() } else { field };
    if super::is_limit(path) {
        Rule::Limit
    } else if UNKNOWN.contains(&field.as_str()) {
        Rule::Unknown
    } else if NOT_SET.contains(&field.as_str()) {
        Rule::NotSet
    } else if DRAWN.iter().any(|of| is_within(&field, of)) {
        Rule::Default
    } else {
        Rule::Ask
    }
}

fn is_within(field: &str, of: &str) -> bool {
    field.strip_prefix(of).is_some_and(|rest| rest.starts_with('.'))
}

fn at<'a>(project: &'a mut Value, path: &str) -> Option<&'a mut Value> {
    steps(path).iter().try_fold(project, |v, step| match step {
        Step::Index(i) => v.get_mut(*i),
        Step::Field(name) => v.get_mut(name.as_str()),
    })
}

/// The paths of the numbers that are missing in `v`, which stands at `path`.
fn odd_in(v: &Value, path: &str, found: &mut Vec<String>) {
    match v {
        Value::Array(list) => list.iter().enumerate().for_each(|(i, v)| odd_in(v, &format!("{path}[{i}]"), found)),
        Value::Object(map) => map.iter().for_each(|(key, v)| odd_in(v, &format!("{path}.{key}"), found)),
        _ if super::odd(v) => found.push(path.to_string()),
        _ => {}
    }
}

/// `part` of a step with what `now` has where a number of it is not finite: the part as it stands in a copy, so that the step
/// fits there.
pub fn as_in(part: &crate::model::Part, now: &crate::model::Part) -> Option<crate::model::Part> {
    let odd = all_not_finite(part);
    if odd.is_empty() {
        return None;
    }
    let (mut value, mut own) = (serde_json::to_value(part).ok()?, serde_json::to_value(now).ok()?);
    for path in &odd {
        match (at(&mut own, path).cloned(), path.rsplit_once('.').filter(|(_, key)| !key.contains('['))) {
            (None, Some((parent, key))) => _ = at(&mut value, parent)?.as_object_mut()?.remove(key),
            (None, None) if !path.contains('[') => _ = value.as_object_mut()?.remove(path),
            (now, _) => *at(&mut value, path)? = now.unwrap_or(Value::from(0)),
        }
    }
    serde_json::from_value(value).ok()
}

impl Damaged {
    /// The numbers missing in the open project; none when it can be saved.
    pub fn of_project(prj: &Project) -> Result<Option<Damaged>, String> {
        let written = super::written(prj);
        let paths = all_not_finite(&*written);
        if paths.is_empty() {
            return Ok(None);
        }
        let project = serde_json::from_str(&written.json()?).map_err(|e| e.to_string())?;
        Ok(Some(Damaged::new(project, paths)))
    }

    /// The numbers missing in the project file `text`; none when it opens and can be saved, an error when it is damaged
    /// in another way.
    pub fn of_file(text: &str) -> Result<Option<Damaged>, String> {
        let mut project: Value = serde_json::from_str(text).map_err(|e| tr_fmt!("Not a valid project file: {}", e))?;
        set_unknown(&mut project);
        let (mut probe, mut paths) = (project.clone(), Vec::new());
        // The reader stops at the first place: it gets a number there and reads on.
        let read = loop {
            match Project::parse(&probe.to_string()) {
                Ok(prj) => break prj,
                Err(NotRead { path, error }) => {
                    let mut found = Vec::new();
                    if let Some(path) = &path {
                        if let Some(v) = at(&mut probe, path).filter(|v| holds_odd(v)) {
                            odd_in(v, path, &mut found);
                        }
                    }
                    if found.is_empty() {
                        return Err(NotRead { path, error }.message(Some(&project)));
                    }
                    for path in &found {
                        if let Some(v) = at(&mut probe, path) {
                            *v = Value::from(0);
                        }
                    }
                    paths.extend(found);
                }
            }
        };
        paths.extend(all_not_finite(&read));
        paths.extend(super::unset(&probe, &read).into_iter().filter(|path| super::is_limit(path)));
        Ok((!paths.is_empty()).then(|| Damaged::new(project, paths)))
    }

    /// The project with infinite numbers where they are missing, which only the program itself reads: what a copy differs from.
    pub fn original(&self) -> Result<Project, String> {
        let mut project = self.project.clone();
        for m in &self.missing {
            if let Some(v) = at(&mut project, &m.path) {
                *v = Value::from(crate::finite::TOO_LARGE);
            }
        }
        Project::from_json_with_odd(&project.to_string())
    }

    /// A revision with something else in place of a number is no longer what was released or submitted: it says so, and one
    /// under review is a draft again.
    fn mark_revisions(&self, prj: &mut Project, lines: &[String]) {
        for (m, line) in self.missing.iter().zip(lines) {
            let Some((at, rest)) = m.path.strip_prefix("revisions[").and_then(|rest| rest.split_once("].")) else { continue };
            let Some(r) = at.parse().ok().and_then(|at: usize| prj.revisions.get_mut(at)) else { continue };
            r.repaired.lines.push(line.clone());
            // Of the pages as the revision shows them, or of the project it keeps.
            let pages = rest.strip_prefix("project.").unwrap_or(rest).strip_prefix("pages[");
            if let Some(at) = pages.and_then(|rest| rest.split_once(']')).and_then(|(at, _)| at.parse::<usize>().ok()) {
                let page = r.pages.0.get(at).or_else(|| r.project.0.pages.get(at)).map(|pg| pg.id);
                r.repaired.pages.extend(page.filter(|id| !r.repaired.pages.contains(id)));
            }
            if r.state == crate::model::revision::State::InReview {
                r.state = crate::model::revision::State::Draft;
            }
        }
    }

    fn new(project: Value, paths: Vec<String>) -> Damaged {
        let missing = paths.into_iter().map(|path| Missing { place: place(&project, &path), rule: rule(&path), path }).collect();
        Damaged { project, missing }
    }

    /// The fields a value has to be given for, those of a revision's copy with the field it is a copy of.
    pub fn asked(&self) -> Vec<&Missing> {
        self.missing.iter().filter(|m| !matches!(m.rule, Rule::Default | Rule::NotSet) && (own(&m.path) == m.path || self.missing.iter().all(|other| other.path != own(&m.path)))).collect()
    }

    /// The copy with `values` in the fields asked for (by path), and what stands in it for the missing numbers, a line each. The
    /// lines stay in the copy ([`NOTE`]) with who entered the values (`by`) and the `date`. A value of `None` is the answer
    /// that nobody knows it, or that there is no limit, where the field allows it ([`Rule::may_lack`]).
    pub fn copy(&self, values: &BTreeMap<String, Option<f64>>, by: &str, date: &str) -> Result<(Project, Vec<String>), String> {
        if let Some(path) = values.keys().find(|path| self.missing.iter().all(|m| m.path != **path)) {
            return Err(tr_fmt!("No number is missing at {}", path));
        }
        if let Some((path, _)) = values.iter().find(|(_, v)| v.is_some_and(|v| !(v as f32).is_finite())) {
            return Err(tr_fmt!("{}: {} is too large", path, values[path].unwrap_or_default()));
        }
        let value = |m: &Missing| values.get(&m.path).or_else(|| values.get(own(&m.path))).copied();
        let lacking: Vec<&str> = self.asked().into_iter().filter(|m| value(m).is_none_or(|v| v.is_none() && !m.rule.may_lack())).map(|m| m.place.as_str()).collect();
        if !lacking.is_empty() {
            return Err(tr_fmt!("The copy needs a value for: {}", lacking.join("; ")));
        }
        let who = if by.trim().is_empty() { tr("unknown") } else { by.trim() };
        let lines: Vec<String> = self
            .missing
            .iter()
            .map(|m| match (value(m), m.rule) {
                (Some(Some(v)), _) => tr_fmt!("{}: {}, entered by {}", m.place, v, who),
                (Some(None), Rule::Limit) => tr_fmt!("{}: no value, said by {}", m.place, who),
                (Some(None), _) => tr_fmt!("{}: unknown, said by {}", m.place, who),
                (None, Rule::Default) => tr_fmt!("{}: the default of the field", m.place),
                (None, _) => tr_fmt!("{}: not set", m.place),
            })
            .collect();
        // The default of a field is what it has when the file does not name it; a field without one gets 0.
        let read = |left_out: bool| {
            let mut project = self.project.clone();
            for m in &self.missing {
                let gone = m.rule == Rule::Default && value(m).is_none() && left_out || m.rule == Rule::Limit && value(m) == Some(None);
                let parent = m.path.rsplit_once('.').filter(|(_, key)| gone && !key.contains('['));
                match parent {
                    Some((parent, key)) => _ = at(&mut project, parent).and_then(Value::as_object_mut).and_then(|map| map.remove(key)),
                    None => {
                        if let Some(v) = at(&mut project, &m.path) {
                            let put = value(m).flatten().unwrap_or_default();
                            // An id or a count is read from no number with a fraction.
                            *v = if put.fract() == 0.0 && put.abs() < 1e15 { Value::from(put as i64) } else { Value::from(put) };
                        }
                    }
                }
            }
            Project::from_json(&project.to_string())
        };
        let mut prj = read(true).or_else(|_| read(false))?;
        let note = prj.info.properties.entry(NOTE.into()).or_default();
        *note = note.lines().map(str::to_string).chain([date.trim().to_string()]).chain(lines.iter().cloned()).filter(|line| !line.is_empty()).collect::<Vec<_>>().join("\n");
        let as_read = serde_json::to_value(&prj).map_err(|e| e.to_string())?;
        for m in self.missing.iter().filter(|m| own(&m.path) == m.path) {
            let silent = m.rule == Rule::Unknown && value(m) == Some(None) || m.rule == Rule::Default && CONNECTS.iter().any(|of| is_within(&field(&m.path), of));
            if silent {
                let now = steps(&m.path).iter().try_fold(&as_read, |v, step| step.of(v)).and_then(Value::as_f64).unwrap_or_default();
                prj.check_settings.unknown_values.push(UnknownValue { at: super::unknown::steps_to(&as_read, &m.path), place: m.place.clone(), value: now, by: who.into(), date: date.trim().into() });
            }
        }
        self.mark_revisions(&mut prj, &lines);
        match super::refused(&prj) {
            Some(why) => Err(why),
            None => Ok((prj, lines)),
        }
    }
}

#[cfg(test)]
mod tests;
