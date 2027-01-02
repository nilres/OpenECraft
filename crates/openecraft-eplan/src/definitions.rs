//! The definitions of functions a project uses (`FctDefLib.fdb`): what their connection points do.

use crate::archive::Files;
use crate::eod::{Prop, Reader, Value};
use crate::project::{Definition, Function, Props};
use std::collections::HashMap;

/// A connection point of a definition.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Pin {
    pub name: String,
    /// Connection points it passes its potential to, from 0.
    pub passes: Vec<usize>,
    /// 1 a sensor, 2 an actuator, from 6 on the channels of controllers.
    pub signal: Option<i64>,
    /// The connection point a channel of a controller is followed to.
    pub target: Option<i64>,
}

#[derive(Clone, Debug, Default)]
pub struct Definitions {
    pub all: HashMap<Definition, Vec<Pin>>,
    pub unknown: usize,
}

impl Definitions {
    pub fn read(files: &Files, folder: &str) -> Definitions {
        let table = Reader::new(files).definitions(&format!("{folder}FctDefLib.fdb/FctDef.eod"));
        let mut out = Definitions { unknown: table.unknown, ..Default::default() };
        for p in table.records.iter().filter_map(|r| r.props.as_deref()) {
            out.all.insert((p.int(0xEFC5), p.int(0xEFC6), p.int(0xEFC7)), pins(p));
        }
        out
    }

    /// Connection points of a terminal or plug contact that its definition joins. `None` without a definition that fits;
    /// other functions pass a potential only while they are closed.
    pub fn joined(&self, f: &Function) -> Option<Vec<Vec<usize>>> {
        let pins = self.all.get(&f.definition).filter(|p| !p.is_empty() && passes_through(f))?;
        let groups = joined(pins);
        if pins.len() == f.pins.len() {
            return Some(groups);
        }
        // Another number of them: by their names.
        let place = |i: usize| {
            let last_with_name = pins.iter().rposition(|p| p.name == pins[i].name)?;
            f.pins.iter().rposition(|n| *n == pins[i].name).filter(|_| last_with_name == i)
        };
        let known = (0..pins.len()).any(|i| place(i).is_some());
        let groups = groups.into_iter().map(|g| g.into_iter().filter_map(place).collect::<Vec<_>>()).filter(|g| g.len() > 1);
        known.then(|| groups.collect())
    }

    /// Like [`Definitions::joined`]; without a definition all connection points of a terminal with a number are one.
    pub fn through(&self, f: &Function) -> Vec<Vec<usize>> {
        if !f.readable || f.pins.len() < 2 {
            return Vec::new();
        }
        let all = || if passes_through(f) && !f.terminal.name.is_empty() { vec![(0..f.pins.len()).collect()] } else { Vec::new() };
        self.joined(f).unwrap_or_else(all)
    }
}

/// Whether a function is a terminal or a plug contact.
pub fn passes_through(f: &Function) -> bool {
    matches!(f.definition.0, Some(100 | 101))
}

/// The connection points a function, symbol or definition describes: its own properties, or in the object it has for them.
pub(crate) fn pins(p: &[Prop]) -> Vec<Pin> {
    let mut out = Vec::new();
    for q in p {
        match (q.id, &q.value) {
            (0xEE86, Value::Object(_, o)) => out.push(pin(o)),
            (0xEB17 | 0xEB58 | 0xEE78, Value::Object(_, o)) => out.extend(pins(o)),
            _ => {}
        }
    }
    out
}

pub(crate) fn pin(p: &[Prop]) -> Pin {
    let numbers = text(p, 0xEB03);
    let passes = numbers.split(|c: char| !c.is_ascii_digit()).filter_map(|n| n.parse::<usize>().ok()?.checked_sub(1));
    Pin {
        name: text(p, 0xEB01),
        passes: passes.collect(),
        signal: p.int(0xEB06),
        target: p.int(0xEB07),
    }
}

/// A text; one letter has the same bytes as a number.
fn text(p: &[Prop], id: u16) -> String {
    match p.value(id) {
        Some(Value::Text(t)) => t.clone(),
        Some(Value::Int(n)) => u8::try_from(*n).ok().filter(|b| (32..127).contains(b)).map_or(n.to_string(), |b| char::from(b).to_string()),
        _ => String::new(),
    }
}

/// Connection points that are one potential inside the device: groups of more than one.
pub fn joined(pins: &[Pin]) -> Vec<Vec<usize>> {
    let mut group: Vec<usize> = (0..pins.len()).collect();
    for (i, p) in pins.iter().enumerate() {
        for &j in p.passes.iter().filter(|&&j| j < pins.len()) {
            let (from, to) = (group[i], group[j]);
            group.iter_mut().filter(|g| **g == from).for_each(|g| *g = to);
        }
    }
    let mut out: Vec<Vec<usize>> = Vec::new();
    for i in 0..pins.len() {
        match out.iter_mut().find(|g| group[g[0]] == group[i]) {
            Some(g) => g.push(i),
            None => out.push(vec![i]),
        }
    }
    out.retain(|g| g.len() > 1);
    out
}

#[cfg(test)]
mod tests;
