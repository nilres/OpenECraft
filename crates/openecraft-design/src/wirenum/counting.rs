//! The numbers of a run of the wire numbering: each group counts on its own, and no number is given twice by accident.

use super::format::{basics, Reading};
use super::{potential_of, Plan, Start};
use crate::model::{NumberScheme, Project};
use crate::netlist::{Net, Netlist};
use openecraft_base::tag_format::wire::{WireFormat, WireText, NAMES};
use std::borrow::Cow;
use std::collections::{HashMap, HashSet};

pub(super) struct Counting<'a> {
    prj: &'a Project,
    bridged: &'a Netlist,
    units: &'a [Cow<'a, Net>],
    plan: &'a Plan,
    /// The numbers taken, and the designations that have a subcounter behind them.
    pub used: HashSet<String>,
    /// The next count by group, text of its format and range ([`Plan::range`]).
    counters: HashMap<(usize, String, usize), u64>,
    /// The formats of the groups by [`NumberScheme::Expression`].
    formats: Vec<Option<WireFormat>>,
    /// What those read, when there is one.
    reading: Option<Reading<'a>>,
    /// The numbers given by a group whose counter starts again, by it, with the ranges they are in: it may give them again
    /// in another range.
    again: HashMap<String, (usize, HashSet<usize>)>,
    /// The ranges of the connections with one number ([`together`]), when a counter starts again.
    ranges: HashMap<usize, Vec<usize>>,
    /// By group, page and column: the last count.
    per_column: HashMap<(usize, usize, usize), u32>,
    hoses: u32,
    /// The designation before the subcounter, by [`Plan::designation`].
    designations: HashMap<usize, String>,
    /// By group, designation and [`Plan::scope`]: the last count of the subcounter.
    subs: HashMap<(usize, String, usize), u64>,
    /// The numbers with a subcounter by the group that gave them: it may give them again in another scope.
    given: HashMap<String, usize>,
}

/// The first of the units that share what the counter gives the unit `u`: its number or the designation before its
/// subcounter.
pub(super) fn together(plan: &Plan, u: usize) -> usize {
    if plan.group(u).sub.is_some() { plan.designation(u) } else { plan.number(u) }
}

impl<'a> Counting<'a> {
    pub fn new(prj: &'a Project, bridged: &'a Netlist, units: &'a [Cow<'a, Net>], plan: &'a Plan, used: HashSet<String>) -> Counting<'a> {
        // One that cannot be read any more gives its counter.
        let format = |f: &str| WireFormat::parse(f).or_else(|_| WireFormat::parse("")).ok();
        let formats: Vec<Option<WireFormat>> = plan.groups().iter().map(|g| (g.scheme == NumberScheme::Expression).then(|| format(&g.format)).flatten()).collect();
        let reading = formats.iter().any(Option::is_some).then(|| Reading::new(prj, bridged));
        let mut ranges: HashMap<usize, Vec<usize>> = HashMap::new();
        for u in (0..units.len()).filter(|&u| plan.starts_again(plan.group_index(u))) {
            let of = ranges.entry(together(plan, u)).or_default();
            let range = plan.range(u, &units[u]);
            if !of.contains(&range) {
                of.push(range);
            }
        }
        Counting {
            prj, bridged, units, plan, used, formats, reading, ranges,
            counters: HashMap::new(), again: HashMap::new(), per_column: HashMap::new(), hoses: 0, designations: HashMap::new(), subs: HashMap::new(), given: HashMap::new(),
        }
    }

    /// The unit `u` stays out of the run with its automatic number `number`, which is taken: those that share its
    /// designation go on with it.
    pub fn stays(&mut self, u: usize, number: String) {
        if self.plan.group(u).sub.is_some() {
            self.goes_on(u, &number);
            self.used.insert(number);
        } else {
            self.take(u, &number);
        }
    }

    fn goes_on(&mut self, u: usize, number: &str) {
        let Some(sub) = &self.plan.group(u).sub else { return };
        let designation = number.trim_end_matches(|c: char| c.is_ascii_digit());
        let Some(designation) = designation.strip_suffix(sub.separator()).filter(|d| !d.is_empty() && designation.len() < number.len()) else { return };
        self.take(u, designation);
        self.designations.entry(self.plan.designation(u)).or_insert_with(|| designation.to_string());
    }

    /// Whether the unit `u` can have the number, which its group may have given in another range.
    fn free(&self, u: usize, number: &str) -> bool {
        if self.used.contains(number) {
            return false;
        }
        let Some((group, taken)) = self.again.get(number) else { return true };
        let ranges = self.ranges.get(&together(self.plan, u));
        !self.units[u].fluid && *group == self.plan.group_index(u) && ranges.is_some_and(|r| r.iter().all(|r| !taken.contains(r)))
    }

    /// The unit `u` has the number.
    fn take(&mut self, u: usize, number: &str) {
        let group = self.plan.group_index(u);
        let ranges = self.ranges.get(&together(self.plan, u)).filter(|_| !self.units[u].fluid && self.plan.starts_again(group));
        if let Some(ranges) = ranges {
            let (by, taken) = self.again.entry(number.to_string()).or_insert_with(|| (group, HashSet::new()));
            if *by == group {
                taken.extend(ranges);
                return;
            }
        }
        self.used.insert(number.to_string());
    }

    /// The number of the connection that starts at `st`.
    pub fn next(&mut self, st: &Start) -> String {
        let (plan, u) = (self.plan, st.net);
        let sub = plan.group(u).sub.as_ref().filter(|_| !self.units[u].fluid);
        let Some(sub) = sub else {
            let number = self.designation(st);
            self.take(u, &number);
            return number;
        };
        let designation = match self.designations.get(&plan.designation(u)) {
            Some(d) => d.clone(),
            None => {
                let d = self.designation(st);
                self.take(u, &d);
                self.designations.insert(plan.designation(u), d.clone());
                d
            }
        };
        let group = plan.group_index(u);
        let count = self.subs.entry((group, designation.clone(), plan.scope(u, &self.units[u]))).or_insert(0);
        loop {
            *count += 1;
            let number = format!("{designation}{}{count}", sub.separator());
            if !self.used.contains(&number) && !self.again.contains_key(&number) || self.given.get(&number) == Some(&group) {
                self.used.insert(number.clone());
                self.given.insert(number.clone(), group);
                return number;
            }
        }
    }

    /// What the scheme of its group gives the connection, without a subcounter.
    fn designation(&mut self, st: &Start) -> String {
        let (plan, at) = (self.plan, self.plan.group_index(st.net));
        let (group, net) = (plan.group(st.net), &self.units[st.net]);
        match group.scheme {
            _ if net.fluid => loop {
                self.hoses += 1;
                let n = format!("{}{}", self.prj.fluid.prefix, self.hoses);
                if self.free(st.net, &n) {
                    return n;
                }
            },
            NumberScheme::Sequential => self.counted(at, st),
            NumberScheme::PageColumn => loop {
                let k = self.per_column.entry((at, st.page, st.col)).or_insert(0);
                *k += 1;
                let n = format!("{}{}.{}.{k}", group.prefix, self.prj.pages[st.page].name, st.shown_col);
                if self.free(st.net, &n) {
                    return n;
                }
            },
            NumberScheme::Potential => match potential_of(self.prj, net, self.bridged) {
                // Shared on purpose by all connections of the potential.
                Some(pot) if pot.named => pot.name.clone(),
                _ => self.counted(at, st),
            },
            NumberScheme::Format => self.formatted(at, st),
            NumberScheme::Expression => self.expressed(at, st),
        }
    }

    /// The next free number of the unit that starts at `st` among those with the same `text` in its range, counted from
    /// `start` (in u64: one near the largest u32 cannot overflow); `bare`: the first of them, when it has no counter.
    fn count(&mut self, at: usize, st: &Start, text: String, start: u64, bare: Option<String>, write: impl Fn(u64) -> String) -> String {
        let (plan, u) = (self.plan, st.net);
        let step = u64::from(plan.groups()[at].step.max(1));
        let start = start + plan.reserved(at, st.page).saturating_mul(step).min(u64::MAX / 2);
        let key = (at, text, plan.range(u, &self.units[u]));
        let before = self.counters.get(&key).copied();
        if let Some(bare) = bare.filter(|b| before.is_none() && self.free(u, b)) {
            self.counters.insert(key, start + step);
            return bare;
        }
        let mut count = before.map_or(start, |c| c.max(start));
        loop {
            let n = write(count);
            count += step;
            if self.free(u, &n) {
                self.counters.insert(key, count);
                return n;
            }
        }
    }

    fn counted(&mut self, at: usize, st: &Start) -> String {
        let group = &self.plan.groups()[at];
        let digits = usize::from(group.digits);
        self.count(at, st, String::new(), group.start.into(), None, |n| format!("{}{n:0digits$}", group.prefix))
    }

    /// By the format with placeholders in braces.
    fn formatted(&mut self, at: usize, st: &Start) -> String {
        let group = &self.plan.groups()[at];
        let mut text = if group.format.trim().is_empty() { "{n}".to_string() } else { group.format.clone() };
        for (name, value) in NAMES.iter().zip(basics(self.prj, self.bridged, &self.units[st.net], st)) {
            text = text.replace(&format!("{{{name}}}"), &value);
        }
        let text = format!("{}{text}", group.prefix);
        if !text.contains("{n}") {
            // Shared by all connections with the same text.
            return text;
        }
        let digits = usize::from(group.digits);
        self.count(at, st, text.clone(), group.start.into(), None, |n| text.replace("{n}", &format!("{n:0digits$}")))
    }

    /// By the format in the format language.
    fn expressed(&mut self, at: usize, st: &Start) -> String {
        let group = &self.plan.groups()[at];
        let (Some(format), Some(reading)) = (&self.formats[at], &mut self.reading) else { return self.counted(at, st) };
        let WireText { head, counter, bare } = format.fill(&mut reading.place(&self.units[st.net], st, group));
        let prefix = &group.prefix;
        let Some((mut count, after)) = counter else {
            // Shared by all connections with the same text; one without any is counted.
            return if head.is_empty() { self.counted(at, st) } else { format!("{prefix}{head}") };
        };
        count.digits = if count.digits == 0 { usize::from(group.digits) } else { count.digits };
        let bare = (group.counter.skip_first && !bare.is_empty()).then(|| format!("{prefix}{bare}"));
        self.count(at, st, format!("{head}\0{after}"), count.first(group.start.into()), bare, |n| format!("{prefix}{head}{}{after}", count.text(n)))
    }
}
