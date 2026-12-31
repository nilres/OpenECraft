//! What stays with a person (D-H1): releases, approvals and safety sign-offs, and what programs may change of the
//! check settings ([`AgentPolicy`]). One gate for every way in: it reads the recorded ops of a step, so that the command,
//! plugin, script or tool that made the step does not matter (`docs/architecture/automation.md`, "Sign-offs and check
//! settings"). A step whose ops touch nothing it guards ([`Touched`]) costs a look at them; else only the guarded parts
//! are compared, never the pages.

use crate::engine::{FieldValue, Object, Op, Origin, PropRef, TypedOp};
use crate::error_kind::{coded, ErrorKind};
use crate::history::History;
use crate::inspection::{Field, HeaderField, SourceField};
use crate::issue::{Issue, Severity};
use crate::model::checks::{Accepted, AgentChange, AgentPolicy, CheckEntry, CheckScheme, CheckSettings, Level};
use crate::model::inspection::{Header, Inspection, TestResult};
use crate::model::panel::{AssemblyRatings, Enclosure};
use crate::model::revision::{Revision, State};
use crate::model::safety::SafetyFunction;
use crate::model::wiring::{WireCheck, WiringMark};
use crate::model::{Page, Project};
use openecraft_i18n::{tr, tr_const, tr_fmt};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

/// The checks whose findings only a person accepts: functional safety, and short circuit with what has to withstand it.
/// The check of the short-circuit current rating (SCCR) goes here when there is one.
pub const SAFETY_CHECKS: &[&str] = &["safety", "short_circuit", "busbar_ratings", "assembly_ratings", NUMBERS];

/// The check of numbers that are not finite or were lost: what is calculated from them is not verified.
pub const NUMBERS: &str = "numbers_not_finite";

/// The trade of the [`SAFETY_CHECKS`]: a scheme limited to others does not run them.
pub const SAFETY_TRADE: &str = "electrical";

/// The check of a message code (`check.hash`) or finding key (`check.hash:…`).
fn check_of(code: &str) -> &str {
    code.split(['.', ':', ' ']).next().unwrap_or_default()
}

pub fn is_safety(code: &str) -> bool {
    SAFETY_CHECKS.contains(&check_of(code))
}

/// The name of an agent that gave none.
const MCP: &str = "MCP";

/// The question to a person at the terminal (the command line only).
#[derive(Clone, Copy)]
pub struct Ask<'a> {
    /// Shows the text and takes the answer.
    pub confirm: fn(&str) -> bool,
    /// The finding with this key in the project as it is, found by running its check now: what is signed is what the
    /// project says, not what the caller wrote.
    pub finding: &'a dyn Fn(&Project, &str) -> Option<Issue>,
}

/// Who makes a step.
#[derive(Clone, Copy, Default)]
pub struct Maker<'a> {
    pub origin: Origin,
    /// The external plugin or stored script whose command it is.
    pub code: Option<&'a str>,
    /// The front end's name of the program ([`crate::history::Program`]); empty: by its origin.
    pub name: &'a str,
    pub date: &'a str,
    /// The person of this computer by its settings: who signs what is confirmed at the terminal.
    pub person: &'a str,
    /// Asks the person at the terminal whether to complete what the text names (the command line only).
    pub ask: Option<Ask<'a>>,
    /// The check schemes changed outside the program ([`crate::history::Program::outside`]).
    pub outside: &'a [String],
}

impl Maker<'_> {
    /// An edit in the editor that no plugin or script made.
    pub fn is_person(&self) -> bool {
        self.origin == Origin::Editor && self.code.is_none()
    }

    fn label(&self) -> String {
        let front = match (self.name.trim(), self.origin) {
            ("", Origin::Mcp) => MCP,
            ("", Origin::Cli) => "command line",
            ("", _) => "",
            (name, _) => name,
        };
        match self.code {
            // Started in the editor by hand or by an event: no agent has to do with it.
            Some(code) if front.is_empty() || matches!(self.origin, Origin::Editor | Origin::Plugin) => code.to_string(),
            Some(code) => format!("{code} ({front})"),
            None if front.is_empty() => "program".into(),
            None => front.to_string(),
        }
    }
}

/// The project fields that hold what the gate guards.
const GUARDED: &[&str] = &["revisions", "workflow", "protection", "review", "check_settings", "electrical", "inspection", "info", "property_rows", "standards", "revision_marking", "wiring_marks"];

/// The properties printed as an approval in title blocks.
pub const APPROVAL_TEXTS: &[&str] = &["project.approved_by", "page.approved_by", "page.approval_date"];

fn approval_texts(values: &crate::model::properties::PageValues) -> Vec<Option<&String>> {
    APPROVAL_TEXTS.iter().copied().map(|k| values.get(k)).collect()
}

/// What of the guarded parts the ops of a step touch.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Touched {
    fields: BTreeSet<&'static str>,
    /// Pages the step unlocks.
    unlocked: Vec<u64>,
    /// Pages whose revision data the step writes, or that it adds with some.
    completed: Vec<u64>,
    /// The page list is set whole (files that repeat ids): only the locks of the pages are compared.
    pages_replaced: bool,
    /// The declared ratings of assemblies the step changes: name of the enclosure, before and after.
    ratings: Vec<(String, AssemblyRatings, AssemblyRatings)>,
    /// Texts of approval set on pages ([`APPROVAL_TEXTS`]), by the name of the page.
    approval_texts: Vec<String>,
}

impl Touched {
    pub fn of(ops: &[Op]) -> Touched {
        let mut t = Touched::default();
        for op in ops {
            match op {
                Op::Typed(TypedOp::SetField { before, after }) => {
                    if let (FieldValue::layout(was), FieldValue::layout(is)) = (&**before, &**after) {
                        t.ratings.extend(ratings(was.enclosures.iter(), is.enclosures.iter()));
                    }
                    let name = after.name();
                    t.pages_replaced |= name == "pages";
                    t.fields.extend(GUARDED.iter().find(|g| **g == name));
                }
                Op::Typed(TypedOp::SetProp { object, prop: PropRef::PageLocked, after: crate::engine::Value::Flag(false), .. }) => t.unlocked.push(*object),
                Op::Typed(TypedOp::Update { object, before: Object::Page(was), after: Object::Page(is), .. }) => {
                    if was.locked && !is.locked {
                        t.unlocked.push(*object);
                    }
                    if approval_texts(&was.values) != approval_texts(&is.values) {
                        t.approval_texts.push(is.name.clone());
                    }
                    if was.revision_data != is.revision_data {
                        t.completed.push(*object);
                    }
                }
                Op::Typed(TypedOp::Create { object: Object::Page(is), .. }) => {
                    if approval_texts(&is.values).iter().any(|v| v.is_some_and(|v| !v.is_empty())) {
                        t.approval_texts.push(is.name.clone());
                    }
                    if !is.revision_data.is_empty() {
                        t.completed.push(is.id);
                    }
                }
                Op::Typed(_) => {}
                // No step of a program: the project as a whole.
                Op::Rebase(_) | Op::ReplaceProject => {
                    t.fields.extend(GUARDED);
                    t.pages_replaced = true;
                }
            }
        }
        t
    }

    /// The step has nothing the gate guards.
    pub fn is_empty(&self) -> bool {
        *self == Touched::default()
    }

    fn has(&self, field: &str) -> bool {
        self.fields.contains(field)
    }
}

/// What a step completes or changes that is left to a person.
#[derive(Clone, Debug, PartialEq)]
pub struct Sign {
    /// Why a program may not make the step and what a person has to do.
    pub reason: String,
    /// What exactly is signed, by name.
    pub what: Vec<String>,
    /// It accepts findings: their text comes from the caller and is not what is shown to who signs.
    findings: bool,
    /// It releases a revision: the state of the safety checks is shown with it.
    releases: bool,
}

fn sign(reason: &str, what: Vec<String>) -> Option<Sign> {
    Some(Sign { reason: reason.to_string(), what, findings: false, releases: false })
}

/// How a change reaches the project.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Way {
    /// A step made here.
    Step,
    /// A branch, or values of the journal, taken over: who signed there stays named, and its records stay.
    TakeOver,
    /// Library files another program changed: they are read as they are, so nothing is refused, but recorded.
    Files,
}

/// All that the gate says of one change, together: every way of changing a project gets the same answer.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Judged {
    /// What is left to a person, all of it.
    pub signs: Vec<Sign>,
    /// What the setting of the project before does not let a program change.
    pub refused: Vec<Sign>,
    /// What a program changed of the check settings and of the data the safety checks work with.
    pub records: Vec<AgentChange>,
    /// The acceptances that no longer hold: those of a safety function asked less of.
    pub lapsed: BTreeSet<String>,
}

/// Judges the change `ops` from `before` to `after`, made by a program that calls itself `by`. `own`: it takes back or
/// brings again a step of its own.
pub fn judge(before: &Project, after: &Project, ops: &[Op], by: &str, way: Way, own: bool) -> Judged {
    let touched = Touched::of(ops);
    if touched.is_empty() {
        return Judged::default();
    }
    let lapsed = lapsed(before, &weakened(before, after));
    let mut records = check_changes(before, after);
    records.extend(data_changes(before, after, &touched));
    let gone = before.check_settings.accepted.iter().filter(|a| lapsed.contains(&a.id));
    records.extend(gone.map(|a| AgentChange { setting: "accepted".into(), name: a.id.clone(), safety: true, before: accepted_text(a), ..AgentChange::default() }));
    Judged { signs: signs(before, after, &touched, own, way), refused: not_allowed(before, after, by, way), records, lapsed }
}

/// [`settle`] for the change `ops` on top of `history`, made by `origin` through the plugin or script `code`.
pub fn settle_step(history: &History, after: &mut Project, ops: &mut Vec<Op>, origin: Origin, code: Option<&str>, ask: Option<Ask>, way: Way) -> Result<(), String> {
    let code = code.or_else(|| history.cause.as_ref().map(|c| c.plugin.as_str()));
    let program = &history.program;
    let maker = Maker { origin, code, name: &program.name, date: "", person: &program.person, ask, outside: &program.outside };
    if maker.is_person() || Touched::of(ops).is_empty() {
        return Ok(());
    }
    let date = program.today.map(|today| today()).unwrap_or_default();
    settle(history.committed(), after, ops, &Maker { date: &date, ..maker }, way)
}

/// The one way a change of a program into a project: refused when it completes what stays with a person or changes check
/// settings its maker may not, else recorded in `after` as further ops of the change. The answer of a person at the
/// terminal lets it pass, under their name; it is recorded all the same. A change of a person passes as it is.
pub fn settle(before: &Project, after: &mut Project, ops: &mut Vec<Op>, maker: &Maker, way: Way) -> Result<(), String> {
    if maker.is_person() {
        return Ok(());
    }
    let by = if way == Way::Files { "library files".to_string() } else { maker.label() };
    let mut judged = judge(before, after, ops, &by, way, false);
    let stop = judged.signs.iter().chain(&judged.refused).next().filter(|_| way != Way::Files).map(|s| s.reason.clone());
    let asked = stop.is_some();
    if let Some(reason) = stop {
        let refuse = || Err(coded(ErrorKind::Refused, reason.clone()));
        let Some(ask) = maker.ask.filter(|_| maker.origin == Origin::Cli) else { return refuse() };
        if maker.person.trim().is_empty() {
            return Err(coded(ErrorKind::Refused, tr("A sign-off needs your name: set project.identity in the settings of this computer, then run the command again").to_string()));
        }
        // What the project says, not what the caller wrote.
        let found = if way == Way::Step { found(before, after, &ask)? } else { Vec::new() };
        if !(ask.confirm)(&question(before, after, &judged, &found, maker, way)) {
            return refuse();
        }
        if way == Way::Step {
            sign_as(before, after, ops, maker, &found);
            // The record tells what was signed, not the text of the caller.
            judged.records = judge(before, after, ops, &by, way, false).records;
        }
    }
    // The verdicts a program gave on wires carry its name, whatever it wrote there.
    if way == Way::Step && !asked {
        name_checks(before, after, ops, &by, maker.date);
    }
    let old = after.check_settings.clone();
    let s = &mut after.check_settings;
    s.accepted.retain(|a| !judged.lapsed.contains(&a.id));
    if way == Way::Step && !asked {
        for a in s.accepted.iter_mut().filter(|a| is_new(a, &before.check_settings.accepted)) {
            a.user.clone_from(&by);
            if a.date.is_empty() {
                a.date = maker.date.to_string();
            }
        }
    }
    for x in s.suggestions.iter_mut().filter(|x| way == Way::Step && !before.check_settings.suggestions.contains(x)) {
        (x.by, x.date) = (by.clone(), maker.date.to_string());
    }
    // From the record before, whatever the program wrote there; a branch brings its own.
    let theirs = std::mem::replace(&mut s.agent_changes, before.check_settings.agent_changes.clone());
    if way == Way::TakeOver {
        let known: BTreeSet<u64> = s.agent_changes.iter().map(|c| c.id).collect();
        s.agent_changes.extend(theirs.into_iter().filter(|c| !known.contains(&c.id)));
    }
    let known = |c: &AgentChange| way == Way::TakeOver && s.agent_changes.iter().any(|k| (&k.setting, &k.name, &k.after) == (&c.setting, &c.name, &c.after) && !before.check_settings.agent_changes.contains(k));
    let new: Vec<_> = judged.records.into_iter().filter(|c| !known(c)).map(|c| AgentChange { id: fresh_id(), by: by.clone(), date: maker.date.to_string(), ..c }).collect();
    s.agent_changes.extend(new);
    fold(&mut s.agent_changes);
    push_settings(old, after, ops);
    Ok(())
}

/// The text a person at the terminal answers: every reason once, all that is signed, the state of the safety checks where
/// a release is among it, and the name signed with.
fn question(before: &Project, after: &Project, judged: &Judged, found: &[(String, Issue)], maker: &Maker, way: Way) -> String {
    let stops: Vec<&Sign> = judged.signs.iter().chain(&judged.refused).collect();
    let mut lines: Vec<String> = Vec::new();
    for s in &stops {
        if !lines.contains(&s.reason) {
            lines.push(s.reason.clone());
        }
    }
    let mut what: Vec<String> = found.iter().map(|(_, i)| finding_text(after, i)).collect();
    what.extend(stops.iter().filter(|s| !s.findings || way != Way::Step).flat_map(|s| s.what.iter().cloned()));
    if before.inspection != after.inspection {
        what.push(report_text(after));
    }
    if stops.iter().any(|s| s.releases) {
        what.extend(weak_checks(after).iter().map(Weak::text));
        // Of the project before: with the release in it, all of them would count as seen.
        what.extend(changes_shown(before));
        let made = judged.records.iter().map(|c| AgentChange { by: maker.label(), date: maker.date.to_string(), ..c.clone() });
        what.extend(made.take(SHOWN).map(|c| change_text(&c)));
        what.extend(maker.outside.iter().map(|name| changed_outside(name)));
    }
    lines.extend(what.iter().map(|w| format!("  {w}")));
    lines.push(tr_fmt!("Signed as: {}", maker.person));
    lines.join("\n")
}

/// Most records kept one by one: beyond them those between the first and the last of a setting go ([`fold`]).
const RECORDS: usize = 500;

/// Keeps the record small when a program changes much: of each setting its first and its last change stay, which tell what
/// it was and what it is.
fn fold(records: &mut Vec<AgentChange>) {
    if records.len() <= RECORDS {
        return;
    }
    let key = |c: &AgentChange| (c.setting.clone(), c.name.clone());
    let mut last: BTreeMap<(String, String), u64> = BTreeMap::new();
    for c in records.iter() {
        last.insert(key(c), c.id);
    }
    let mut seen = BTreeSet::new();
    records.retain(|c| seen.insert(key(c)) || last.get(&key(c)) == Some(&c.id));
}

fn push_settings(old: CheckSettings, after: &Project, ops: &mut Vec<Op>) {
    if old != after.check_settings {
        ops.push(Op::Typed(TypedOp::set_field(FieldValue::check_settings(old), FieldValue::check_settings(after.check_settings.clone()))));
    }
}

/// The findings the step accepts, by their keys, as the project has them; refused for one it does not have.
fn found(before: &Project, after: &Project, ask: &Ask) -> Result<Vec<(String, Issue)>, String> {
    let new = after.check_settings.accepted.iter().filter(|a| is_new(a, &before.check_settings.accepted));
    new.map(|a| match (ask.finding)(after, &a.id) {
        Some(issue) => Ok((a.id.clone(), issue)),
        None => Err(coded(ErrorKind::NotFound, tr_fmt!("The project has no finding {} now: check it again", a.id))),
    })
    .collect()
}

/// A finding as it is signed: its level, its text and its place.
pub fn finding_text(prj: &Project, i: &Issue) -> String {
    let level = match i.severity {
        Severity::Error => tr("Error"),
        Severity::Warning => tr("Warning"),
        Severity::Info => tr("Info"),
    };
    match i.target.and_then(|t| prj.pages.get(t.0)) {
        Some(page) => tr_fmt!("Accept the finding ({}, page {}): {}", level, page.name, i.message()),
        None => tr_fmt!("Accept the finding ({}): {}", level, i.message()),
    }
}

/// What the inspection report of the project comes to with what is entered.
fn report_text(prj: &Project) -> String {
    let an = crate::analysis::Analysis::build(prj);
    let r = crate::inspection::Report::of(prj, &an.netlist, &an.connections);
    let passed = r.circuits.iter().filter(|c| c.verdict == crate::inspection::Verdict::Passed).count();
    tr_fmt!("Result of the inspection report: {}, {} of {} circuits passed", r.verdict.title(), passed, r.circuits.len())
}

/// What the person at the terminal confirmed carries their name by the settings of the computer, not the one a parameter gave.
fn sign_as(before: &Project, after: &mut Project, ops: &mut Vec<Op>, maker: &Maker, found: &[(String, Issue)]) {
    let old = after.check_settings.clone();
    for a in after.check_settings.accepted.iter_mut().filter(|a| is_new(a, &before.check_settings.accepted)) {
        (a.user, a.date) = (maker.person.to_string(), maker.date.to_string());
        if let Some((_, issue)) = found.iter().find(|(id, _)| *id == a.id) {
            (a.message, a.content) = (issue.message(), issue.content_key());
        }
    }
    push_settings(old, after, ops);
    name_checks(before, after, ops, maker.person, maker.date);
    let (was, is) = (&before.inspection.header, &after.inspection.header);
    if is.signed_by != was.signed_by && !is.signed_by.is_empty() && is.signed_by != maker.person {
        let old = after.inspection.clone();
        after.inspection.header.signed_by = maker.person.to_string();
        ops.push(Op::Typed(TypedOp::set_field(FieldValue::inspection(old), FieldValue::inspection(after.inspection.clone()))));
    }
}

/// All that stays with a person of the change from `before` to `after`.
fn signs(before: &Project, after: &Project, touched: &Touched, own: bool, way: Way) -> Vec<Sign> {
    let mut out: Vec<Sign> = Vec::new();
    out.extend(policy(before, after));
    out.extend(forgotten(before, after));
    if ["revisions", "workflow", "review", "info"].iter().any(|f| touched.has(f)) {
        out.extend(revisions(before, after));
    }
    out.extend(unlocked(before, after, touched));
    out.extend(page_revisions(before, after, touched, own));
    if !own {
        out.extend(unprotected(before, after));
    }
    out.extend(accepted(before, after, way));
    out.extend(inspected(&before.inspection, &after.inspection));
    out.extend(approved_texts(before, after, touched));
    out.extend(wiring_checked(before, after));
    out
}

/// The names printed as an approval in title blocks.
fn approved_texts(before: &Project, after: &Project, touched: &Touched) -> Option<Sign> {
    let mut on = touched.approval_texts.clone();
    if touched.has("info") && before.info.properties.get(APPROVAL_TEXTS[0]) != after.info.properties.get(APPROVAL_TEXTS[0]) {
        on.push(after.info.name.clone());
    }
    if touched.has("property_rows") {
        // The rows of these properties alone, looked up per page.
        let props: Vec<_> = APPROVAL_TEXTS.iter().filter_map(|k| crate::properties::def(after, k).map(|d| d.id)).collect();
        let of = |p: &'_ Project, object: u64| props.iter().map(|prop| p.property_rows.get(object, *prop, 0).cloned()).collect::<Vec<_>>();
        let objects = std::iter::once((crate::engine::PROJECT, &after.info.name)).chain(after.pages.iter().map(|p| (p.id, &p.name)));
        on.extend(objects.filter(|(id, _)| of(before, *id) != of(after, *id)).map(|(_, name)| name.clone()));
    }
    if on.is_empty() {
        return None;
    }
    let reason = tr("Who approved a page or the project, and when, is entered by a person: in the properties in the editor");
    sign(reason, on.iter().map(|name| tr_fmt!("Approval in the title block: {}", name)).collect())
}

/// Values of a rescue copy nobody entered yet that the step drops from the record: their finding would be gone.
fn forgotten(before: &Project, after: &Project) -> Option<Sign> {
    let (was, is) = (&before.check_settings.unknown_values, &after.check_settings.unknown_values);
    let what: Vec<String> = was.iter().filter(|v| !is.contains(v) && crate::model::unreadable::unknown::is_unknown(after, v)).map(|v| v.place.clone()).collect();
    if what.is_empty() { None } else { sign(tr("A value lost in a rescue copy stays a finding until it is entered"), what) }
}

fn policy(before: &Project, after: &Project) -> Option<Sign> {
    let (was, is) = (before.check_settings.agents, after.check_settings.agents);
    let reason = tr("What programs may change of the check settings is set by a person: in the check settings of the editor");
    let mut what = Vec::new();
    if was != is {
        what.push(format!("set_agent_check_policy: {} › {}", was.key(), is.key()));
    }
    let (was, is) = (before.check_settings.person_checks_wiring, after.check_settings.person_checks_wiring);
    if was != is {
        what.push(format!("set_wiring_check_policy: agents={} › agents={}", !was, !is));
    }
    if what.is_empty() { None } else { sign(reason, what) }
}

/// The marks of `of` whose verdict is not one of `other`: given, changed or taken back. The mark of a renamed device
/// keeps its verdict.
fn verdicts_only_in<'a>(of: &'a [WiringMark], other: &[WiringMark]) -> Vec<(usize, &'a WiringMark, &'a WireCheck)> {
    let ends = |a: &WiringMark, b: &WiringMark| (a.from == b.from && a.to == b.to) || (a.from == b.to && a.to == b.from);
    let renamed = |m: &WiringMark| {
        let same = |o: &WiringMark| WiringMark { from: m.from.clone(), to: m.to.clone(), ..o.clone() } == *m;
        !other.iter().any(|o| ends(o, m)) && other.iter().any(|o| same(o) && !of.iter().any(|n| ends(n, o)))
    };
    let kept = |m: &WiringMark| other.iter().any(|o| ends(o, m) && o.check == m.check) || renamed(m);
    of.iter().enumerate().filter_map(|(i, m)| Some((i, m, m.check.as_ref()?))).filter(|(_, m, _)| !kept(m)).collect()
}

/// Verdicts on wires, where the project leaves them to a person.
fn wiring_checked(before: &Project, after: &Project) -> Option<Sign> {
    let (was, is) = (&before.wiring_marks, &after.wiring_marks);
    if !before.check_settings.person_checks_wiring || was == is {
        return None;
    }
    let line = |m: &WiringMark| tr_fmt!("Check of the wire {} – {}", m.from, m.to);
    let mut what: Vec<String> = verdicts_only_in(is, was).into_iter().map(|(_, m, _)| line(m)).collect();
    what.extend(verdicts_only_in(was, is).into_iter().map(|(_, m, _)| line(m)).filter(|w| !what.contains(w)).collect::<Vec<_>>());
    if what.is_empty() {
        return None;
    }
    sign(tr("Whether a wired wire is correct is left to a person by the check settings of this project: in the wiring assistant of the editor"), what)
}

/// Puts the name `by` and the date on the verdicts on wires the step gave.
fn name_checks(before: &Project, after: &mut Project, ops: &mut Vec<Op>, by: &str, date: &str) {
    let given: Vec<usize> = verdicts_only_in(&after.wiring_marks, &before.wiring_marks).into_iter().map(|(i, ..)| i).collect();
    let old = after.wiring_marks.clone();
    for i in given {
        if let Some(c) = &mut after.wiring_marks[i].check {
            (c.by, c.date) = (by.to_string(), date.to_string());
        }
    }
    if old != after.wiring_marks {
        ops.push(Op::Typed(TypedOp::set_field(FieldValue::wiring_marks(old), FieldValue::wiring_marks(after.wiring_marks.clone()))));
    }
}

/// The releases and sign-offs the change `ops` brings, with who made them: what a person who takes a branch over is told.
pub fn brought(before: &Project, after: &Project, ops: &[Op]) -> Vec<String> {
    judge(before, after, ops, "", Way::TakeOver, false).signs.into_iter().flat_map(|s| s.what).collect()
}

/// The gate for a program that changes a project in its file, without a session: `after` is what it is about to write over
/// `before`. Judged as a step is, by the values and not by the names the program gave.
pub fn settle_file(before: &Project, after: &mut Project, program: &str, date: &str) -> Result<(), String> {
    let mut ops: Vec<Op> = crate::engine::diff(before, after).into_iter().map(Op::Typed).collect();
    settle(before, after, &mut ops, &Maker { name: program, date, ..Maker::default() }, Way::Step)
}

/// The gate for a step made again on files another program changed ([`crate::store::redo`]), from `before` to `after`: the
/// sections held by branches, the `rights` of the user (why they refuse the change of a command) and, for the step of a
/// program, the sign-off rules, whose record is written to `after`.
pub fn gate(before: &Project, after: &mut Project, line: &crate::engine::journal::Line, rights: &dyn Fn(&Project, &Project, &str) -> Option<String>) -> Option<String> {
    let stop = crate::collab::held::refused(before, after, &line.command).or_else(|| rights(before, after, &line.command));
    if stop.is_some() || line.front_end == Origin::Editor {
        return stop;
    }
    let mut ops: Vec<Op> = crate::engine::diff(before, after).into_iter().map(Op::Typed).collect();
    let date = line.time.get(..10).unwrap_or_default();
    // The line does not tell the program: its own record does, which the rules wrote when the step was made.
    let new = |a: &CheckSettings, b: &CheckSettings| -> Option<String> {
        let change = b.agent_changes.iter().rev().find(|c| !a.agent_changes.iter().any(|k| k.id == c.id)).map(|c| c.by.clone());
        let accepted = || b.accepted.iter().rev().find(|x| is_new(x, &a.accepted)).map(|x| x.user.clone());
        change.or_else(accepted).or_else(|| b.suggestions.iter().rev().find(|x| !a.suggestions.contains(x)).map(|x| x.by.clone()))
    };
    let name = new(&before.check_settings, &after.check_settings).unwrap_or_default();
    settle(before, after, &mut ops, &Maker { origin: line.front_end, name: &name, date, ..Maker::default() }, Way::Step).err()
}

/// Whether the setting `key`, by its full name or its last part, is one a person sets alone: the name they sign with.
pub fn persons_setting(key: &str) -> bool {
    crate::settings::def(key).is_some_and(|d| d.key == crate::settings::IDENTITY)
}

/// Why a program may not undo or do again the step `ops`, on `prj` as it is: it would bring back or remove what a person
/// signed. `own`: the step is of a program.
pub fn moved(prj: &Project, ops: &[Op], own: bool) -> Option<String> {
    let touched = Touched::of(ops);
    if touched.is_empty() {
        return None;
    }
    // The guarded fields alone, without the pages.
    let before = Project {
        revisions: prj.revisions.clone(),
        workflow: prj.workflow.clone(),
        protection: prj.protection.clone(),
        review: prj.review.clone(),
        check_settings: prj.check_settings.clone(),
        electrical: prj.electrical.clone(),
        inspection: prj.inspection.clone(),
        info: prj.info.clone(),
        property_rows: prj.property_rows.clone(),
        property_db: prj.property_db.clone(),
        standards: prj.standards.clone(),
        subprojects: prj.subprojects.clone(),
        wiring_marks: prj.wiring_marks.clone(),
        revision_marking: prj.revision_marking.clone(),
        ..Project::default()
    };
    let mut after = before.clone();
    let guarded = |op: &&Op| matches!(op, Op::Typed(TypedOp::SetField { after, .. }) if GUARDED.contains(&after.name()));
    // An op that does not fit is told by the undo itself.
    if ops.iter().filter(guarded).any(|op| op.apply(&mut after).is_err()) {
        return None;
    }
    signs(&before, &after, &touched, own, Way::Step).into_iter().next().map(|sign| coded(ErrorKind::Refused, sign.reason))
}

/// The step `ops` changed the data of a signed inspection report, which took its signature away: what to tell.
pub fn signature_cleared(before: &Project, after: &Project, ops: &[Op]) -> Option<String> {
    let (was, is) = (&before.inspection, &after.inspection);
    let signed = |i: &Inspection| !i.header.signed_by.is_empty() || !i.header.signed_on.is_empty();
    if !Touched::of(ops).has("inspection") || !signed(was) || signed(is) {
        return None;
    }
    // Taken away by hand, with nothing else changed, it is no surprise.
    let bare = Inspection { header: crate::model::inspection::Header { signed_by: String::new(), signed_on: String::new(), sealed: Default::default(), rev: is.header.rev, ..was.header.clone() }, ..was.clone() };
    (bare != *is).then(|| tr_fmt!("The inspection report was changed: the signature of {} was taken away, sign it again", was.header.signed_by))
}

fn revisions(before: &Project, after: &Project) -> Vec<Sign> {
    fn of(p: &Project, state: State) -> impl Iterator<Item = &Revision> {
        p.revisions.iter().filter(move |r| r.state == state)
    }
    let mut out = Vec::new();
    // Shared as long as nobody wrote them: the pages are compared only where a step wrote those of a revision.
    let same_pages = |a: &Revision, b: &Revision| Arc::ptr_eq(&a.pages.0, &b.pages.0) || a.pages == b.pages;
    let same_data = |a: &Revision, b: &Revision| {
        (&a.name, &a.date, &a.author, &a.description, a.round, &a.repaired) == (&b.name, &b.date, &b.author, &b.description, b.round, &b.repaired) && (Arc::ptr_eq(&a.project.0, &b.project.0) || a.project == b.project)
    };
    // The next revision keeps a locked page the release does not hold yet as it is, in the release (`revision::start_next`).
    let grown = |a: &Revision, b: &Revision| {
        let (was, is) = (&a.pages.0, &b.pages.0);
        is.len() > was.len() && was.iter().zip(is.iter()).all(|(x, y)| x == y) && {
            let now = crate::properties::pages_with_rows(before);
            is.iter().skip(was.len()).all(|p| now.iter().any(|n| n.id == p.id && n.locked && n == p))
        }
    };
    let same = |a: &Revision, b: &Revision| same_data(a, b) && (same_pages(a, b) || grown(a, b));
    let named = |r: &Revision| match (r.author.trim(), r.date.trim()) {
        ("", "") => r.name.clone(),
        (author, date) => format!("{} ({})", r.name, format!("{author} {date}").trim()),
    };
    let (was, is): (Vec<_>, Vec<_>) = (of(before, State::Released).collect(), of(after, State::Released).collect());
    let lost: Vec<_> = was.iter().filter(|r| !is.iter().any(|n| same(r, n))).map(|r| tr_fmt!("Change or delete the released revision {}", named(r))).collect();
    if !lost.is_empty() {
        out.extend(sign(tr("A released revision is changed or deleted by a person only: in the Revisions pane of the editor"), lost));
    }
    let new: Vec<_> = is.iter().filter(|r| !was.iter().any(|n| same(n, r))).map(|r| tr_fmt!("Release revision {}", named(r))).collect();
    if is.len() > was.len() {
        let reason = tr("Releasing a revision is left to a person: release it in the Revisions pane of the editor, then a program can start the next one as a draft");
        out.extend(sign(reason, new).map(|s| Sign { releases: true, ..s }));
    }
    // An approval stands for the pages of a name and a round: neither may come to mean others.
    let approvals = |name: &str| before.review.approvals.iter().filter(|a| !a.deleted && a.revision == name).map(|a| a.round).collect::<Vec<_>>();
    let open = |r: &&Revision| matches!(r.state, State::Draft | State::InReview);
    let kept = |r: &Revision| after.revisions.iter().any(|n| n.state == r.state && same_data(r, n) && same_pages(r, n));
    let mut what: Vec<String> = Vec::new();
    what.extend(before.revisions.iter().filter(open).filter(|r| approvals(&r.name).contains(&r.round) && !kept(r)).map(|r| tr_fmt!("Change revision {}, which has approvals", named(r))));
    let again = |n: &&Revision| approvals(&n.name).iter().max().is_some_and(|top| n.round <= *top) && !before.revisions.iter().any(|r| r.state == n.state && same_data(r, n) && same_pages(r, n));
    what.extend(of(after, State::InReview).filter(again).map(|r| tr_fmt!("Review revision {} under approvals given before", named(r))));
    let moved = |r: &&Revision| of(after, State::InReview).any(|n| n.name == r.name && n.round == r.round && !same_pages(r, n));
    what.extend(of(before, State::InReview).filter(moved).map(|r| tr_fmt!("Change the pages of revision {} under review", named(r))));
    let decided = |a: &&crate::review::Approval| !before.review.approvals.contains(a);
    what.extend(after.review.approvals.iter().filter(decided).map(|a| tr_fmt!("Decide on revision {} as {} {}", a.revision, a.user, a.date)));
    if before.review.approvals.iter().any(|a| !after.review.approvals.iter().any(|b| b.id == a.id)) {
        what.push(tr("Remove an approval").to_string());
    }
    if before.workflow != after.workflow {
        what.push(tr_fmt!("Approvers: {}", after.workflow.approvers.join(", ")));
    }
    what.dedup();
    if !what.is_empty() {
        out.extend(sign(tr("Approvals, the approvers and the pages under review are left to a person: in the Revisions pane of the editor"), what));
    }
    if !was.is_empty() && is.len() == was.len() && before.info.revision != after.info.revision {
        out.extend(sign(set_by_release(), vec![format!("{} › {}", before.info.revision, after.info.revision)]));
    }
    out
}

/// Why a program does not write the revision index of a project with a released revision.
pub fn set_by_release() -> &'static str {
    tr("The revision index of a project with a released revision is set by its release, which is left to a person")
}

/// Released pages without a revision that takes their changes.
fn unlocked(before: &Project, after: &Project, touched: &Touched) -> Option<Sign> {
    let mut pages = touched.unlocked.clone();
    if touched.pages_replaced {
        let locked: BTreeSet<u64> = before.pages.iter().filter(|p| p.locked).map(|p| p.id).collect();
        pages.extend(after.pages.iter().filter(|p| !p.locked && locked.contains(&p.id)).map(|p| p.id));
    }
    pages.retain(|id| before.subproject_holding(*id).is_none());
    if pages.is_empty() || after.revisions.iter().any(|r| matches!(r.state, State::Draft | State::InReview)) {
        return None;
    }
    let names = after.pages.iter().filter(|p| pages.contains(&p.id)).map(|p| tr_fmt!("Unlock page {}", p.name)).collect();
    sign(tr("Released pages are unlocked by a person, or by starting the next revision"), names)
}

/// Pages completed for a revision, or their data changed, and the watermark of the others switched off.
fn page_revisions(before: &Project, after: &Project, touched: &Touched, own: bool) -> Option<Sign> {
    let mut what = Vec::new();
    if before.revision_marking.drafts && !after.revision_marking.drafts {
        what.push(tr("Switch the watermark of draft pages off").to_string());
    }
    let (was, is) = (&before.revision_marking.deleted, &after.revision_marking.deleted);
    if was != is {
        let new: Vec<_> = is.iter().filter(|d| !was.contains(d)).map(|d| tr_fmt!("Reason for the deleted page {}: {}", d.name, d.reason)).collect();
        what.extend(if new.is_empty() { vec![tr("Change the list of deleted pages").to_string()] } else { new });
    }
    if touched.pages_replaced || !touched.completed.is_empty() {
        let was: BTreeMap<u64, &[crate::revision::PageRevision]> = before.pages.iter().map(|p| (p.id, p.revision_data.as_slice())).collect();
        // A page a program adds may bring data, but none that makes it a completed one.
        let differs = |p: &Page| match was.get(&p.id) {
            Some(w) => *w != p.revision_data.as_slice(),
            None => !own && crate::revision::pages::carries_completion(p),
        };
        let changed = after.pages.iter().filter(|p| (touched.pages_replaced || touched.completed.contains(&p.id)) && differs(p));
        what.extend(changed.map(|p| tr_fmt!("Complete page {} for revision {}", p.name, p.revision_data.last().map_or("", |r| r.index.as_str()))));
    }
    if what.is_empty() { None } else { sign(tr("Pages are completed for a revision by a person: in the Revisions pane of the editor"), what) }
}

fn unprotected(before: &Project, after: &Project) -> Option<Sign> {
    let (was, is) = (&before.protection, &after.protection);
    if was == is {
        return None;
    }
    let off: Vec<_> = was.objects.keys().filter(|id| !is.objects.contains_key(id)).chain(was.devices.keys().filter(|id| !is.devices.contains_key(id))).collect();
    let name = |id: u64| before.pages.iter().find(|p| p.id == id).map(|p| p.name.as_str()).or_else(|| before.names.tag_of(id)).map_or_else(|| id.to_string(), str::to_string);
    (!off.is_empty()).then(|| sign(tr("A protection is taken off by a person only: in the editor"), off.iter().map(|id| tr_fmt!("Take the protection off {}", name(**id))).collect())).flatten()
}

/// The acceptance is not among `before` as it is.
fn is_new(a: &Accepted, before: &[Accepted]) -> bool {
    // `keyed` follows from the checks.
    !before.iter().any(|b| Accepted { keyed: a.keyed, ..b.clone() } == *a)
}

fn accepted(before: &Project, after: &Project, way: Way) -> Option<Sign> {
    let (was, is) = (&before.check_settings.accepted, &after.check_settings.accepted);
    if was == is {
        return None;
    }
    let who = |a: &Accepted| if way == Way::TakeOver { format!(" ({})", format!("{} {}", a.user, a.date).trim()) } else { String::new() };
    let new: Vec<_> = is.iter().filter(|a| is_safety(&a.id) && is_new(a, was)).map(|a| format!("{}{}", tr_fmt!("Accept the finding {}: {}", a.id, a.message), who(a))).collect();
    if new.is_empty() {
        return None;
    }
    sign(tr("A finding of a safety check is accepted by a person only: accept it in the Messages pane of the editor, or suggest it with suggest_check_change"), new).map(|s| Sign { findings: true, ..s })
}

/// The answers that are a verdict and the names of who gave them.
fn verdicts(r: &TestResult) -> Vec<&str> {
    Field::ALL.into_iter().filter(|f| f.is_answer() || *f == Field::Tester).map(|f| f.get(r)).collect()
}

fn inspected(before: &Inspection, after: &Inspection) -> Vec<Sign> {
    if before == after {
        return Vec::new();
    }
    let (b, a) = (&before.header, &after.header);
    // A renamed device keeps its results.
    let renamed = |was: &TestResult, now: &TestResult| TestResult { circuit: now.circuit.clone(), ..was.clone() } == *now;
    let mut out = Vec::new();
    if !b.signed_by.is_empty() || !b.signed_on.is_empty() {
        let kept = a == b && before.sources.len() == after.sources.len() && before.results.len() == after.results.len() && before.results.iter().zip(&after.results).all(|(was, now)| renamed(was, now));
        if !kept {
            let what = vec![tr_fmt!("Change the inspection report signed by {}", format!("{} {}", b.signed_by, b.signed_on).trim())];
            out.extend(sign(tr("The inspection report is signed: a change takes the signature away, which is left to a person"), what));
        }
    }
    let named = |h: &Header| (h.inspector.clone(), h.imd.clone(), h.checks.clone(), h.own_checks.clone(), h.limits.clone());
    let same = |now: &TestResult| match before.result(&now.circuit) {
        Some(was) => verdicts(was) == verdicts(now),
        None => verdicts(now).iter().all(|v| v.is_empty()) || before.results.iter().any(|was| after.result(&was.circuit).is_none() && renamed(was, now)),
    };
    let judged = |r: &TestResult| verdicts(r).iter().any(|v| !v.is_empty());
    let lost = |was: &TestResult| judged(was) && after.result(&was.circuit).is_none() && !after.results.iter().any(|now| renamed(was, now));
    let mut what = Vec::new();
    if (&b.signed_by, &b.signed_on, &b.sealed) != (&a.signed_by, &a.signed_on, &a.sealed) {
        what.push(tr_fmt!("Sign the inspection report as {}", format!("{} {}", a.signed_by, a.signed_on).trim()));
    }
    if named(b) != named(a) || !after.results.iter().all(same) || before.results.iter().any(lost) {
        what.push(tr("Enter names, answers or limits of the inspection report").to_string());
    }
    if !what.is_empty() {
        out.extend(sign(tr("The inspector, the tester, the answers OK and Not OK, the limits and the signature of the inspection report are left to a person: enter them in the editor. A program fills in the measured values"), what));
    }
    // A value somebody answers for stays as it was entered; an empty one may be filled in.
    let mut replaced: Vec<String> = Vec::new();
    for was in before.results.iter().filter(|r| judged(r)) {
        let Some(now) = after.result(&was.circuit) else { continue };
        replaced.extend(Field::ALL.into_iter().filter(|f| f.is_measurement() && !f.get(was).is_empty() && f.get(was) != f.get(now)).map(|f| format!("{}, {}: {} › {}", was.circuit, f.title(), f.get(was), f.get(now))));
    }
    if !b.inspector.is_empty() || !b.imd.is_empty() || !b.checks.is_empty() || b.own_checks.iter().any(|c| !c.answer.is_empty()) {
        replaced.extend(HeaderField::ALL.into_iter().filter(|f| f.is_measurement() && !f.get(b).is_empty() && f.get(b) != f.get(a)).map(|f| format!("{}: {} › {}", f.title(), f.get(b), f.get(a))));
        for was in &before.sources {
            let now = after.source(&was.device);
            let get = |f: SourceField| now.map_or("", |n| f.get(n));
            replaced.extend(SourceField::ALL.into_iter().filter(|f| *f != SourceField::Remark && !f.get(was).is_empty() && f.get(was) != get(*f)).map(|f| format!("{}, {}: {} › {}", was.device, f.title(), f.get(was), get(f))));
        }
    }
    if !replaced.is_empty() {
        out.extend(sign(tr("Measured values of an inspector or tester are changed by a person only: a program fills in empty ones"), replaced));
    }
    out
}

/// Why the setting of the project ([`AgentPolicy`]) does not let a program make the change.
fn not_allowed(before: &Project, after: &Project, by: &str, way: Way) -> Vec<Sign> {
    let (was, is) = (&before.check_settings, &after.check_settings);
    let mut out = Vec::new();
    // A program that ran on a copy has the name of its copy in it.
    let own = |user: &str| user.is_empty() || user == by || user == MCP;
    let named: Vec<_> = is.accepted.iter().filter(|a| way == Way::Step && !is_safety(&a.id) && !own(&a.user) && is_new(a, &was.accepted)).map(|a| tr_fmt!("Accept the finding {}: {}", a.id, a.message)).collect();
    if !named.is_empty() {
        out.extend(sign(tr("A program accepts a finding under its own name: leave out user"), named).map(|s| Sign { findings: true, ..s }));
    }
    let changes = check_changes(before, after);
    let weaker = !weakened(before, after).is_empty();
    let what = || changes.iter().filter(|c| c.setting != "accepted" || was.agents == AgentPolicy::None).map(|c| format!("{} {}: {} › {}", setting_title(&c.setting), c.name, shown(&c.before), shown(&c.after))).collect::<Vec<_>>();
    match was.agents {
        AgentPolicy::SuggestSafety if weaker || rules_of(before) != rules_of(after) || safety(before) != safety(after) => {
            out.extend(sign(tr("This project lets programs only suggest changes of the safety checks and the rule sets, and lower performance levels of the safety functions: use suggest_check_change, a person confirms it in the check settings of the editor"), what()));
        }
        // A safety function added or asked more of is a design edit, no check setting.
        AgentPolicy::None if weaker || changes.iter().any(|c| c.setting != SAFETY_FUNCTION) => {
            out.extend(sign(tr("This project lets programs change no check settings: use suggest_check_change, a person confirms it in the check settings of the editor"), what()));
        }
        _ => {}
    }
    out
}

/// The kind of a recorded change of the required level of a safety function.
const SAFETY_FUNCTION: &str = "safety_function";

/// The kind of a recorded change of the data the safety checks work with.
const SAFETY_DATA: &str = "safety_data";

/// The safety functions whose required performance level differs, with the level before and after; empty: none.
fn level_changes(before: &Project, after: &Project) -> Vec<(String, String, String)> {
    let (was, is) = (&before.electrical.safety, &after.electrical.safety);
    let names: BTreeSet<&str> = was.iter().chain(is).map(|f| f.name.as_str()).collect();
    let levels = |list: &[SafetyFunction], name: &str| {
        let mut all: Vec<_> = list.iter().filter(|f| f.name == name).map(|f| f.required).collect();
        all.sort();
        all.iter().map(|l| format!("PL {}", l.title())).collect::<Vec<_>>().join(", ")
    };
    names.into_iter().map(|n| (n.to_string(), levels(was, n), levels(is, n))).filter(|(_, was, is)| was != is).collect()
}

/// The safety functions the step removes or asks a lower performance level of (one renamed is removed under its name).
fn weakened<'a>(before: &'a Project, after: &Project) -> Vec<&'a SafetyFunction> {
    let mut left: Vec<&SafetyFunction> = after.electrical.safety.iter().collect();
    left.sort_by_key(|f| f.required);
    let mut was: Vec<&SafetyFunction> = before.electrical.safety.iter().collect();
    was.sort_by_key(|f| f.required);
    // Each stands for one before: files may repeat a name.
    was.retain(|f| match left.iter().position(|n| n.name == f.name && n.required >= f.required) {
        Some(at) => {
            left.remove(at);
            false
        }
        None => true,
    });
    was
}

/// The keys of the accepted findings about `functions`, as `prj` has them. A key holds the hash of texts of the finding,
/// in the language it was accepted in: every language is asked.
fn lapsed(prj: &Project, functions: &[&SafetyFunction]) -> BTreeSet<String> {
    let accepted: BTreeSet<&str> = prj.check_settings.accepted.iter().map(|a| a.id.as_str()).filter(|id| check_of(id) == "safety").collect();
    if functions.is_empty() || accepted.is_empty() {
        return BTreeSet::new();
    }
    let keys = |f: &SafetyFunction| crate::safety::problems_of(prj, f).into_iter().flat_map(|i| {
        let i = Issue { check: "safety".into(), ..i };
        std::iter::once(i.finding_key()).chain(i.former_key())
    }).collect::<Vec<_>>();
    let mut out: BTreeSet<String> = BTreeSet::new();
    for lang in openecraft_i18n::Lang::ALL {
        out.extend(openecraft_i18n::with_lang(lang, || functions.iter().flat_map(|f| keys(f)).collect::<Vec<_>>()));
    }
    out.retain(|k| accepted.contains(k.as_str()));
    out
}

/// The declared ratings that differ between two lists of enclosures, by the name of the enclosure.
fn ratings<'a>(before: impl Iterator<Item = &'a Enclosure>, after: impl Iterator<Item = &'a Enclosure>) -> Vec<(String, AssemblyRatings, AssemblyRatings)> {
    let (before, after): (Vec<_>, Vec<_>) = (before.collect(), after.collect());
    let of = |list: &[&Enclosure], id: u64| list.iter().find(|e| e.id == id).map(|e| e.ratings.clone()).unwrap_or_default();
    let all: BTreeMap<u64, &str> = before.iter().chain(&after).map(|e| (e.id, e.name.as_str())).collect();
    all.into_iter().map(|(id, name)| (name.to_string(), of(&before, id), of(&after, id))).filter(|(_, was, is)| was != is).collect()
}

/// What a program changed of the data the safety checks work with: never refused, as entering it is its work, but told.
fn data_changes(before: &Project, after: &Project, touched: &Touched) -> Vec<AgentChange> {
    let entry = |name: String, before: String, after: String| AgentChange { setting: SAFETY_DATA.into(), name, before, after, safety: true, ..AgentChange::default() };
    let mut out = Vec::new();
    if touched.has("electrical") {
        let bare = |p: &Project| {
            let mut e = p.electrical.clone();
            e.rule_sets.clear();
            e.standards.clear();
            serde_json::to_value(&e).unwrap_or_default()
        };
        // The required level has a record of its own.
        out.extend(leaves(&bare(before), &bare(after)).into_iter().filter(|(at, ..)| !(at.starts_with("safety.") && at.ends_with(".required"))).map(|(at, b, a)| entry(at, b, a)));
    }
    for (name, was, is) in &touched.ratings {
        let json = |r: &AssemblyRatings| serde_json::to_value(r).unwrap_or_default();
        out.extend(leaves(&json(was), &json(is)).into_iter().map(|(at, b, a)| entry(format!("{name}.{at}"), b, a)));
    }
    out
}

/// The single values that differ between two JSON values, by their path; the entries of a list by their name, else by
/// their place.
fn leaves(before: &Value, after: &Value) -> Vec<(String, String, String)> {
    fn flat(v: &Value, at: &str, out: &mut BTreeMap<String, String>) {
        let join = |key: &str| if at.is_empty() { key.to_string() } else { format!("{at}.{key}") };
        match v {
            Value::Object(map) => map.iter().for_each(|(k, v)| flat(v, &join(k), out)),
            Value::Array(list) if list.iter().any(Value::is_object) => {
                for (i, v) in list.iter().enumerate() {
                    let name = v.get("name").or_else(|| v.get("id")).and_then(Value::as_str).filter(|n| !n.is_empty()).map_or_else(|| (i + 1).to_string(), str::to_string);
                    let mut at = join(&name);
                    // Two of one name.
                    while out.keys().any(|k| k.starts_with(&format!("{at}."))) {
                        at.push('+');
                    }
                    flat(v, &at, out);
                }
            }
            Value::Null => {}
            // Empty is the same as not there.
            Value::String(s) if s.is_empty() => {}
            Value::Array(list) if list.is_empty() => {}
            Value::String(s) => _ = out.insert(at.to_string(), s.clone()),
            other => _ = out.insert(at.to_string(), other.to_string()),
        }
    }
    let (mut b, mut a) = (BTreeMap::new(), BTreeMap::new());
    flat(before, "", &mut b);
    flat(after, "", &mut a);
    let keys: BTreeSet<&String> = b.keys().chain(a.keys()).collect();
    let get = |m: &BTreeMap<String, String>, k: &String| m.get(k).cloned().unwrap_or_default();
    keys.into_iter().filter(|k| b.get(*k) != a.get(*k)).map(|k| (k.clone(), get(&b, k), get(&a, k))).collect()
}

/// The settings in effect for the safety checks, with the scheme in use from whichever standard it comes.
fn safety(p: &Project) -> impl PartialEq + use<> {
    let s = p.checks();
    let checks: Vec<_> = SAFETY_CHECKS.iter().map(|c| (s.is_enabled(c), s.level(c))).collect();
    let of = |key: &String| is_safety(key);
    let active = s.scheme;
    let levels: BTreeMap<_, _> = s.message_levels().into_iter().filter(|(k, _)| of(k)).collect();
    let types: BTreeMap<_, _> = active.map(|a| a.types.iter().filter(|(k, _)| of(k)).map(|(k, t)| (k.clone(), *t)).collect()).unwrap_or_default();
    (checks, levels, types, s.keeps_trade(SAFETY_TRADE), s.settings.reopen_changed)
}

fn rules_of(p: &Project) -> (&[String], &[crate::model::rules::RuleSet]) {
    (&p.electrical.standards, &p.electrical.rule_sets)
}

/// With the fields of earlier versions in the scheme, as a command leaves them.
fn upgraded(s: &CheckSettings) -> CheckSettings {
    let mut s = s.clone();
    s.upgrade();
    s
}

const NO_SCHEME: &CheckScheme = &CheckScheme { id: String::new(), name: String::new(), origin: String::new(), description: String::new(), checks: BTreeMap::new(), levels: BTreeMap::new(), types: BTreeMap::new(), trades: Vec::new() };

/// The check schemes of General by their ID and those of the other standards by their name, each with its standard.
fn schemes<'a>(p: &'a Project, general: &'a CheckSettings) -> BTreeMap<(String, String), &'a CheckScheme> {
    let own = general.schemes.iter().map(|s| ((String::new(), s.id.clone()), s));
    let others = p.standards.libraries.iter().filter(|(name, _)| *name != crate::model::standards::GENERAL);
    own.chain(others.flat_map(|(name, l)| l.check_scheme.iter().map(move |s| ((name.clone(), s.name.clone()), s)))).collect()
}

/// What differs in the check settings and the rule sets, without who and when.
pub fn check_changes(before: &Project, after: &Project) -> Vec<AgentChange> {
    let (was, is) = (upgraded(&before.check_settings), upgraded(&after.check_settings));
    let mut out = Vec::new();
    let weaker: BTreeSet<&str> = weakened(before, after).iter().map(|f| f.name.as_str()).collect();
    let reach = safety(before) != safety(after);
    let mut note = |setting: &str, name: String, before: String, after: String| {
        if before != after {
            let safety = match setting {
                "check" | "level" | "type" => is_safety(&name),
                "rule_set" => true,
                SAFETY_FUNCTION => weaker.contains(name.as_str()),
                _ => reach,
            };
            out.push(AgentChange { setting: setting.into(), name, safety, before, after, ..AgentChange::default() });
        }
    };
    // The scheme of a standard other than General is told with it: the same name may stand for another one.
    let in_use = |p: &Project, s: &CheckSettings| match p.checks().scheme {
        Some(a) => p.resolve(crate::model::checks::KIND, &a.name).filter(|r| r.standard != crate::model::standards::GENERAL).map_or_else(|| a.name.clone(), |r| format!("{}, {}", a.name, r.standard)),
        // One made of the settings of an earlier version.
        None => s.schemes.iter().find(|x| x.id == s.scheme_id && !x.id.is_empty()).map(|a| a.name.clone()).unwrap_or_default(),
    };
    note("scheme_in_use", String::new(), in_use(before, &was), in_use(after, &is));
    note("reopen_changed", String::new(), on(was.reopen_changed), on(is.reopen_changed));
    let (schemes_was, schemes_is) = (schemes(before, &was), schemes(after, &is));
    let keys: BTreeSet<&(String, String)> = schemes_was.keys().chain(schemes_is.keys()).collect();
    for key in keys {
        let (b, a) = (schemes_was.get(key).copied(), schemes_is.get(key).copied());
        // Named with its standard: another one may have a scheme of the same name.
        let title = |s: &CheckScheme| if key.0.is_empty() { s.name.clone() } else { format!("{}, {}", s.name, key.0) };
        let named = |s: Option<&CheckScheme>| s.map(title).unwrap_or_default();
        note("scheme", named(b.or(a)), named(b), named(a));
        // A deleted scheme says nothing about single checks any more.
        let Some(a) = a else { continue };
        let b = b.unwrap_or(NO_SCHEME);
        let of = |name: &str| format!("{name} ({})", title(a));
        let checks: BTreeSet<&String> = b.checks.keys().chain(a.checks.keys()).collect();
        for c in checks {
            note("check", of(c), entry_text(c, b.checks.get(c)), entry_text(c, a.checks.get(c)));
        }
        let levels: BTreeSet<&String> = b.levels.keys().chain(a.levels.keys()).collect();
        for code in levels {
            let text = |s: &CheckScheme| s.levels.get(code).map(|l| l.key().to_string()).unwrap_or_default();
            note("level", of(code), text(b), text(a));
        }
        let types: BTreeSet<&String> = b.types.keys().chain(a.types.keys()).collect();
        for code in types {
            let text = |s: &CheckScheme| s.types.get(code).map(|t| t.key().to_string()).unwrap_or_default();
            note("type", of(code), text(b), text(a));
        }
        note("trades", title(a), b.trades.join(", "), a.trades.join(", "));
    }
    let (rb, ra) = (&before.electrical, &after.electrical);
    let standards: BTreeSet<&String> = rb.standards.iter().chain(&ra.standards).collect();
    for id in standards {
        note("rule_set", id.clone(), on(rb.standards.contains(id)), on(ra.standards.contains(id)));
    }
    let names: BTreeSet<&str> = rb.rule_sets.iter().chain(&ra.rule_sets).map(|r| r.name.as_str()).collect();
    for name in names {
        let find = |e: &'_ crate::model::electrical::Electrical| e.rule_sets.iter().position(|r| r.name == name);
        let (b, a) = (find(rb).map(|i| &rb.rule_sets[i]), find(ra).map(|i| &ra.rule_sets[i]));
        let state = |r: Option<&crate::model::rules::RuleSet>| r.map(|r| on(r.active)).unwrap_or_default();
        note("rule_set", name.to_string(), state(b), state(a));
        // Each limit and rule by itself, so that no change hides in a long text.
        let json = |r: Option<&crate::model::rules::RuleSet>| r.map(|r| serde_json::json!({ "limits": r.limits, "checks": r.checks })).unwrap_or_default();
        for (at, b, a) in leaves(&json(b), &json(a)) {
            note("rule_set", format!("{name}, {at}"), b, a);
        }
    }
    for (name, was, is) in level_changes(before, after) {
        note(SAFETY_FUNCTION, name, was, is);
    }
    for a in is.accepted.iter().filter(|a| is_new(a, &was.accepted)) {
        let old = was.accepted.iter().find(|b| b.id == a.id);
        out.push(AgentChange { setting: "accepted".into(), name: a.id.clone(), before: old.map(accepted_text).unwrap_or_default(), after: accepted_text(a), ..AgentChange::default() });
    }
    out
}

fn accepted_text(a: &Accepted) -> String {
    if a.note.is_empty() { a.message.clone() } else { format!("{}: {}", a.message, a.note) }
}

fn on(b: bool) -> String {
    if b { "on" } else { "off" }.into()
}

/// What a scheme says about `check`: on or off, its level and its category.
fn entry_text(check: &str, e: Option<&CheckEntry>) -> String {
    let default = CheckEntry { enabled: crate::model::checks::on_by_default(check), ..CheckEntry::default() };
    let e = e.unwrap_or(&default);
    let mut out = on(e.enabled);
    if let Some(l) = e.severity {
        out = format!("{out}, {}", l.key());
    }
    if !e.category.is_empty() {
        out = format!("{out}, {}", e.category);
    }
    out
}

/// The title of the kind of setting of a change ([`AgentChange::setting`]) in the current language.
pub fn setting_title(setting: &str) -> &str {
    match setting {
        "check" => tr(tr_const!("Check")),
        "level" => tr(tr_const!("Message level")),
        "type" => tr(tr_const!("Type of check")),
        "trades" => tr(tr_const!("Trades")),
        "scheme" => tr(tr_const!("Check scheme")),
        "scheme_in_use" => tr(tr_const!("Check scheme in use")),
        "reopen_changed" => tr(tr_const!("Show accepted messages again when their text changes")),
        SAFETY_FUNCTION => tr(tr_const!("Safety function")),
        SAFETY_DATA => tr(tr_const!("Data of the safety checks")),
        "rule_set" => tr(tr_const!("Rule set")),
        "accepted" => tr(tr_const!("Accepted message")),
        other => other,
    }
}

/// A value as shown: a long one cut, and marked as cut.
fn shown(v: &str) -> String {
    const LONG: usize = 120;
    match v {
        "" => "–".to_string(),
        v if v.chars().count() > LONG => format!("{}…", v.chars().take(LONG).collect::<String>()),
        v => v.to_string(),
    }
}

/// A change as one line: what, the values, by whom and when.
pub fn change_text(c: &AgentChange) -> String {
    let what = if c.name.is_empty() { setting_title(&c.setting).to_string() } else { format!("{} {}", setting_title(&c.setting), c.name) };
    tr_fmt!("{}: {} › {}, by {} {}", what, shown(&c.before), shown(&c.after), c.by, c.date)
}

/// A number for a new record or suggestion: random, within what every reader of JSON keeps exact.
pub fn fresh_id() -> u64 {
    1 + (crate::uuid::random() >> 12)
}

/// What programs changed of one setting since the last release: its value then and now, and each change behind it.
#[derive(Clone, Debug, PartialEq)]
pub struct NetChange<'a> {
    /// The change as one: the value before the first and after the last.
    pub net: AgentChange,
    /// The single ones, the newest first.
    pub steps: Vec<&'a AgentChange>,
}

/// What programs changed of the check settings and the safety data since the last release: what a person looks at before
/// the next one. The settings of the safety checks first, then their data, then the rest, the newest first of each. A
/// record is told from those of the release by its ID, so it stays after a change back and after a merge. All of them when
/// nothing is released, or by a build that kept no project with the release.
pub fn changes_since_release(prj: &Project) -> Vec<NetChange<'_>> {
    let kept = crate::revision::last_released_index(prj).and_then(|i| crate::compare::kept_project(prj, i));
    let seen: BTreeSet<u64> = kept.iter().flat_map(|p| &p.check_settings.agent_changes).map(|c| c.id).collect();
    let mut out: Vec<NetChange> = Vec::new();
    for c in prj.check_settings.agent_changes.iter().rev().filter(|c| !seen.contains(&c.id)) {
        match out.iter_mut().find(|n| (&n.net.setting, &n.net.name) == (&c.setting, &c.name)) {
            Some(n) => {
                n.net.before.clone_from(&c.before);
                n.net.safety |= c.safety;
                n.steps.push(c);
            }
            None => out.push(NetChange { net: c.clone(), steps: vec![c] }),
        }
    }
    out.sort_by_key(|n| match (n.net.safety, n.net.setting.as_str()) {
        (true, SAFETY_DATA) => 1,
        (true, _) => 0,
        _ => 2,
    });
    out
}

/// A safety check that is off or shows its findings at a lower level now.
#[derive(Clone, Debug, PartialEq)]
pub struct Weak {
    pub check: &'static str,
    pub off: bool,
    /// How many of its findings are hidden or lowered; none: not counted yet ([`weakened_checks`]).
    pub findings: Option<usize>,
    /// The count failed: there will be no number.
    pub uncounted: bool,
}

impl Weak {
    pub fn text(&self) -> String {
        match (self.off, self.findings) {
            (true, None) if self.uncounted => tr_fmt!("The safety check {} is switched off, its findings could not be counted", self.check),
            (false, None) if self.uncounted => tr_fmt!("The settings hide or lower findings of the safety check {}, they could not be counted", self.check),
            (true, Some(n)) => tr_fmt!("The safety check {} is switched off: {} findings are not shown", self.check, n),
            (true, None) => tr_fmt!("The safety check {} is switched off, its findings are being counted", self.check),
            (false, Some(n)) => tr_fmt!("The settings hide or lower {} findings of the safety check {}", n, self.check),
            (false, None) => tr_fmt!("The settings hide or lower findings of the safety check {}, they are being counted", self.check),
        }
    }
}

/// The safety checks the settings of `prj` switch off or lower, without their findings: known at once.
pub fn weakened_checks(prj: &Project) -> Vec<Weak> {
    let s = prj.checks();
    // The numbers are of no trade, which every scheme runs.
    let runs = |check: &str| s.is_enabled(check) && (check == NUMBERS || s.keeps_trade(SAFETY_TRADE));
    let lowers = |check: &str| s.scheme.is_some_and(|a| a.checks.get(check).is_some_and(|e| e.severity.is_some())) || s.message_levels().keys().any(|k| check_of(k) == check);
    SAFETY_CHECKS.iter().map(|check| Weak { check, off: !runs(check), findings: None, uncounted: false }).filter(|w| w.off || lowers(w.check)).collect()
}

/// The safety checks that are off or lowered in `prj`, whoever set it and whenever, with their findings. It runs the checks
/// concerned, none where nothing is off or lowered: seconds on thousands of pages, so a view counts in a job.
pub fn weak_checks(prj: &Project) -> Vec<Weak> {
    let weakened = weakened_checks(prj);
    if weakened.is_empty() {
        return Vec::new();
    }
    let s = prj.checks();
    let nl = crate::netlist::Netlist::build(prj, true);
    let conns = crate::netlist::connections(prj, &nl, &crate::netlist::Netlist::build(prj, false));
    let count = |Weak { check, off, uncounted, .. }: Weak| {
        let weaker = |i: Issue| {
            let i = Issue { check: check.into(), ..i };
            off || match s.level(&i.code()) {
                Some(Level::Off) => true,
                Some(Level::Info) => i.severity != Severity::Info,
                Some(Level::Warning) => i.severity == Severity::Error,
                Some(Level::Error) | None => false,
            }
        };
        Weak { check, off, uncounted, findings: Some(findings(check, prj, &nl, &conns).into_iter().filter(|i| weaker(i.clone())).count()) }
    };
    weakened.into_iter().map(count).filter(|w| w.off || w.findings != Some(0)).collect()
}

/// The most changes shown one by one before a release; those of the safety checks come first.
pub const SHOWN: usize = 100;

/// What programs changed since the last release, as shown before the next one.
pub fn changes_shown(prj: &Project) -> Vec<String> {
    let changes = changes_since_release(prj);
    let mut out: Vec<String> = changes.iter().take(SHOWN).map(|n| change_text(&n.net)).collect();
    if changes.len() > SHOWN {
        out.push(tr_fmt!("{} more in the check settings", changes.len() - SHOWN));
    }
    out
}

/// What is told of a check scheme whose file another program changed while the project was closed: nobody knows who.
pub fn changed_outside(scheme: &str) -> String {
    tr_fmt!("The check scheme {} was changed outside the program", scheme)
}

/// What the safety check `check` finds, whatever the check settings say.
fn findings(check: &str, prj: &Project, nl: &crate::netlist::Netlist, conns: &[crate::netlist::Connection]) -> Vec<crate::issue::Issue> {
    match check {
        NUMBERS => crate::numbers::problems(prj),
        "safety" => crate::safety::problems(prj),
        "short_circuit" => crate::shortcircuit::problems(prj, nl, conns),
        "busbar_ratings" => crate::shortcircuit::busbar_problems(prj, nl, conns, &crate::shortcircuit::busbar_systems(prj, nl)),
        "assembly_ratings" => crate::assembly::problems(prj, nl, conns),
        other => unreachable!("the safety check {other} has no function here"),
    }
}

#[cfg(test)]
mod tests;
