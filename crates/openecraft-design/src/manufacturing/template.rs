//! The program format of a machine described as data ([`Machine::template`]): settings, then a section of lines for
//! every step of a program, with placeholders. What a template has no section for is named in the plan and left to
//! the hand.

use super::machines::{Machine, MachineKind, ToolExt};
use super::strategy::{OpKind, Operation, Plan};
use super::{num, post};
use crate::geom::P;
use crate::model::manufacturing::Dialect;
use openecraft_i18n::{tr, tr_fmt};

/// The ISO format of the drilling and milling centres as a template, to start from.
pub const EXAMPLE: &str = "\
# Settings, then a section for every step of a program.
extension = nc
decimals = 3

[header]
%
O0001 (OPENECRAFT {enclosure} {SHEET})
(SHEET {width} X {height} X {thickness})
G21 G90 G17 G40 G49 G80
G0 Z50

[rework]
M0 (REWORK CUTS THE TABS: BREAK OUT OR HOLD THE PIECES FIRST)

[tool]
T{tool} M6 ({tool_name})
S{speed} M3

[drill]
G81 X{x} Y{y} Z-{depth} R2 F150

[drill_next]
X{x} Y{y}

[drill_end]
G80

[tap]
G84 X{x} Y{y} Z-{depth} R4 F{tap_feed}

[tap_next]
X{x} Y{y}

[tap_end]
G80

[mill_start]
G0 X{x} Y{y}
G0 Z2
G1 Z-{depth} F{plunge}

[line]
G1 X{x} Y{y} F{feed}

[arc_cw]
G2 X{x} Y{y} I{i} J{j} F{feed}

[arc_ccw]
G3 X{x} Y{y} I{i} J{j} F{feed}

[mill_lift]
G0 Z2
G0 X{x} Y{y}
G1 Z-{depth} F{plunge}

[mill_end]
G0 Z50

[manual]
({text})

[footer]
G0 Z50
M30
%
";

/// The placeholders of every section.
pub const SHEET: &[&str] = &["enclosure", "sheet", "program", "width", "height", "thickness", "depth"];
const TOOL: &[&str] = &["tool", "tool_name", "diameter", "speed", "feed", "plunge"];
const PLACE: &[&str] = &["x", "y", "item", "seq"];

/// The sections with the placeholders each has beside those of the sheet.
pub const SECTIONS: &[(&str, &[&[&str]])] = &[
    ("header", &[]),
    ("rework", &[]),
    ("tool", &[TOOL]),
    ("drill", &[TOOL, PLACE]),
    ("drill_next", &[TOOL, PLACE]),
    ("drill_end", &[TOOL]),
    ("tap", &[TOOL, PLACE, &["thread", "pitch", "tap_feed"]]),
    ("tap_next", &[TOOL, PLACE, &["thread", "pitch", "tap_feed"]]),
    ("tap_end", &[TOOL]),
    ("mill_start", &[TOOL, PLACE]),
    ("line", &[TOOL, PLACE]),
    ("arc_cw", &[TOOL, PLACE, &["i", "j", "cx", "cy"]]),
    ("arc_ccw", &[TOOL, PLACE, &["i", "j", "cx", "cy"]]),
    ("mill_lift", &[TOOL, PLACE]),
    ("mill_end", &[TOOL]),
    ("punch", &[TOOL, PLACE]),
    ("punch_turned", &[TOOL, PLACE]),
    ("manual", &[PLACE, &["text"]]),
    ("footer", &[]),
];

/// A part of a line.
#[derive(Clone, Debug, PartialEq)]
enum Part {
    Text(String),
    /// A placeholder; written in capitals its value is too.
    Value(String, bool),
}

/// A template that was read.
#[derive(Clone, Debug, PartialEq)]
pub struct Template {
    pub extension: String,
    decimals: usize,
    trailing_zeros: bool,
    /// Whole numbers end with a point: `10.`.
    whole_point: bool,
    /// Coordinates carry their sign: `+10`.
    plus_sign: bool,
    crlf: bool,
    /// Step of the line numbers; 0: none.
    line_numbers: u32,
    line_prefix: String,
    sections: Vec<(&'static str, Vec<Vec<Part>>)>,
}

/// The parts of a line of the section `name`; `{{` and `}}` are braces.
fn parts(line: &str, name: &str, known: &[&[&str]]) -> Result<Vec<Part>, String> {
    let mut v = Vec::new();
    let mut text = String::new();
    let mut rest = line.chars().peekable();
    while let Some(c) = rest.next() {
        if (c == '{' || c == '}') && rest.peek() == Some(&c) {
            rest.next();
            text.push(c);
        } else if c == '{' {
            let mut word = String::new();
            loop {
                match rest.next() {
                    Some('}') => break,
                    Some(c) => word.push(c),
                    None => return Err(tr("a brace is not closed").into()),
                }
            }
            let lower = word.to_ascii_lowercase();
            if !SHEET.contains(&lower.as_str()) && !known.iter().any(|k| k.contains(&lower.as_str())) {
                return Err(tr_fmt!("the section [{}] has no placeholder \"{}\"", name, word));
            }
            if !text.is_empty() {
                v.push(Part::Text(std::mem::take(&mut text)));
            }
            let capitals = word != lower;
            v.push(Part::Value(lower, capitals));
        } else {
            text.push(c);
        }
    }
    if !text.is_empty() {
        v.push(Part::Text(text));
    }
    Ok(v)
}

impl Template {
    /// Reads a template; the error names the line.
    pub fn parse(text: &str) -> Result<Template, String> {
        let mut t = Template {
            extension: Dialect::Template.extension().into(),
            decimals: 3,
            trailing_zeros: false,
            whole_point: false,
            plus_sign: false,
            crlf: false,
            line_numbers: 0,
            line_prefix: "N".into(),
            sections: Vec::new(),
        };
        for (i, line) in text.lines().enumerate() {
            t.read(line.trim_end()).map_err(|e| tr_fmt!("Template, line {}: {}", i + 1, e))?;
        }
        for (_, lines) in &mut t.sections {
            while lines.last().is_some_and(Vec::is_empty) {
                lines.pop();
            }
        }
        if t.sections.is_empty() {
            return Err(tr("The template has no section").into());
        }
        Ok(t)
    }

    fn read(&mut self, line: &str) -> Result<(), String> {
        if let Some(name) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
            let (name, _) = SECTIONS.iter().find(|(n, _)| *n == name).ok_or_else(|| tr_fmt!("there is no section [{}]", name))?;
            if self.section(name).is_some() {
                return Err(tr_fmt!("the section [{}] is there twice", name));
            }
            self.sections.push((name, Vec::new()));
            return Ok(());
        }
        if let Some((name, lines)) = self.sections.last_mut() {
            let known = SECTIONS.iter().find(|(n, _)| n == name).map_or(&[][..], |(_, k)| *k);
            lines.push(parts(line, name, known)?);
            return Ok(());
        }
        if line.is_empty() || line.starts_with('#') {
            return Ok(());
        }
        let (key, value) = line.split_once('=').map(|(k, v)| (k.trim(), v.trim())).ok_or_else(|| tr_fmt!("\"{}\" is no setting", line))?;
        let wrong = || tr_fmt!("\"{}\" is no value of {}", value, key);
        let flag = || match value {
            "yes" => Ok(true),
            "no" => Ok(false),
            _ => Err(wrong()),
        };
        match key {
            "extension" => {
                let fits = (1..=8).contains(&value.len()) && value.chars().all(|c| c.is_ascii_alphanumeric());
                self.extension = fits.then(|| value.to_string()).ok_or_else(wrong)?;
            }
            "decimals" => self.decimals = value.parse().ok().filter(|v| *v <= 6).ok_or_else(wrong)?,
            "trailing_zeros" => self.trailing_zeros = flag()?,
            "whole_point" => self.whole_point = flag()?,
            "plus_sign" => self.plus_sign = flag()?,
            "line_end" => {
                self.crlf = match value {
                    "crlf" => true,
                    "lf" => false,
                    _ => return Err(wrong()),
                }
            }
            "line_numbers" => self.line_numbers = value.parse().ok().filter(|v| *v <= 1000).ok_or_else(wrong)?,
            "line_prefix" => self.line_prefix = value.into(),
            _ => return Err(tr_fmt!("\"{}\" is no setting", key)),
        }
        Ok(())
    }

    fn section(&self, name: &str) -> Option<&Vec<Vec<Part>>> {
        self.sections.iter().find(|(n, _)| *n == name).map(|(_, l)| l)
    }

    /// A number as the control reads it.
    fn number(&self, v: f32) -> String {
        let s = format!("{v:.*}", self.decimals);
        let mut s = if s.contains('.') && !self.trailing_zeros { s.trim_end_matches('0').trim_end_matches('.').to_string() } else { s };
        if s.trim_start_matches('-').chars().all(|c| c == '0' || c == '.') {
            s = s.trim_start_matches('-').into();
        }
        if self.whole_point && !s.contains('.') {
            s.push('.');
        }
        s
    }

    fn coordinate(&self, v: f32) -> String {
        let s = self.number(v);
        if self.plus_sign && !s.starts_with('-') { format!("+{s}") } else { s }
    }

    /// Whether the template has this section.
    pub fn has(&self, name: &str) -> bool {
        self.section(name).is_some()
    }

    /// The section an operation needs and the template does not have.
    pub fn missing(&self, o: &Operation) -> Option<&'static str> {
        let lacks = |name: &&'static str| self.section(name).is_none();
        let needs: Vec<&'static str> = match &o.kind {
            OpKind::Drill { .. } => vec!["drill"],
            OpKind::Tap { .. } => vec!["tap"],
            OpKind::Punch { turned: true } => vec!["punch_turned"],
            OpKind::Punch { .. } | OpKind::Nibble { .. } => vec!["punch"],
            OpKind::MillCircle { .. } => vec!["mill_start", "arc_cw", "mill_end"],
            OpKind::MillRect { .. } => vec!["mill_start", "line", "mill_end"],
            OpKind::MillContour { path, .. } => {
                let moves = path.iter().skip(1).map(|m| match (m.centre, m.clockwise) {
                    (None, _) => "line",
                    (_, true) => "arc_cw",
                    _ => "arc_ccw",
                });
                ["mill_start", "mill_end"].into_iter().chain(moves).collect()
            }
            OpKind::Stud { .. } | OpKind::Manual { .. } => vec![],
        };
        needs.into_iter().find(lacks)
    }
}

/// Why the template of a machine cannot be used.
pub fn check(m: &Machine) -> Result<(), String> {
    if m.dialect != Dialect::Template {
        return Ok(());
    }
    if m.kind == MachineKind::Busbar {
        return Err(tr("A template writes programs of sheets, not of copper bars").into());
    }
    Template::parse(&m.template).map(|_| ())
}

type Values = Vec<(&'static str, String)>;

struct Writer<'a> {
    t: &'a Template,
    sheet: Values,
    out: Vec<String>,
}

impl Writer<'_> {
    /// Writes a section; false: the template has none.
    fn write(&mut self, name: &str, values: &[&Values]) -> bool {
        let Some(lines) = self.t.section(name) else { return false };
        let value = |key: &str| values.iter().copied().chain([&self.sheet]).flatten().find(|(k, _)| *k == key).map_or("", |(_, v)| v.as_str());
        for line in lines {
            let text = line.iter().map(|p| match p {
                Part::Text(t) => t.clone(),
                Part::Value(key, true) => value(key).to_uppercase(),
                Part::Value(key, false) => value(key).to_string(),
            });
            self.out.push(text.collect());
        }
        true
    }

    fn text(self) -> String {
        let end = if self.t.crlf { "\r\n" } else { "\n" };
        let mut n = 0;
        let mut out = String::new();
        for line in self.out {
            // The start and the end of a file have no number.
            if self.t.line_numbers > 0 && !line.is_empty() && !line.starts_with('%') {
                n += self.t.line_numbers;
                out.push_str(&format!("{}{n} ", self.t.line_prefix));
            }
            out.push_str(&line);
            out.push_str(end);
        }
        out
    }
}

/// The program of a plan as the template of its machine writes it; empty for a template that cannot be read.
pub fn program(plan: &Plan, m: &Machine) -> String {
    let Ok(t) = Template::parse(&m.template) else { return String::new() };
    let sheet = vec![
        ("enclosure", plan.enclosure.clone()),
        ("sheet", plan.sheet.clone()),
        ("program", plan.program.clone()),
        ("width", t.number(plan.width)),
        ("height", t.number(plan.height)),
        ("thickness", t.number(plan.thickness)),
        ("depth", t.number(plan.thickness + 1.0)),
    ];
    let place = |o: &Operation, q: P| vec![("x", t.coordinate(q.x)), ("y", t.coordinate(plan.height - q.y)), ("item", o.item.to_string()), ("seq", o.seq.to_string())];
    let mut w = Writer { t: &t, sheet, out: Vec::new() };
    w.write("header", &[]);
    if plan.is_rework() {
        w.write("rework", &[]);
    }
    let mut tool = None;
    let mut values: Values = Vec::new();
    // The section that ends the cycle under way.
    let mut cycle = "";
    for o in &plan.ops {
        let Some(n) = o.tool else { continue };
        let ends = match o.kind {
            OpKind::Drill { .. } => "drill_end",
            OpKind::Tap { .. } => "tap_end",
            _ => "",
        };
        if tool != Some(n) || cycle != ends {
            w.write(cycle, &[&values]);
            cycle = "";
        }
        let diameter = m.tool_by_number(n).map_or(0.0, |t| t.diameter);
        if tool != Some(n) {
            values = vec![
                ("tool", n.to_string()),
                ("tool_name", m.tool_by_number(n).map(|t| t.name()).unwrap_or_default()),
                ("diameter", t.number(diameter)),
                ("speed", post::speed(m, n).to_string()),
                ("feed", t.number(m.feed)),
                ("plunge", t.number(m.feed / 2.0)),
            ];
            w.write("tool", &[&values]);
            tool = Some(n);
        }
        let first = cycle.is_empty();
        cycle = ends;
        match &o.kind {
            OpKind::Drill { .. } => {
                let at = place(o, o.pos);
                if first || !w.write("drill_next", &[&at, &values]) {
                    w.write("drill", &[&at, &values]);
                }
            }
            OpKind::Tap { thread } => {
                let pitch = post::thread_pitch(thread);
                let mut at = place(o, o.pos);
                at.extend([("thread", thread.clone()), ("pitch", t.number(pitch)), ("tap_feed", t.number(pitch * post::speed(m, n) as f32))]);
                if first || !w.write("tap_next", &[&at, &values]) {
                    w.write("tap", &[&at, &values]);
                }
            }
            OpKind::Punch { turned } => {
                w.write(if *turned { "punch_turned" } else { "punch" }, &[&place(o, o.pos), &values]);
            }
            OpKind::Nibble { hits } => {
                for q in hits {
                    w.write("punch", &[&place(o, *q), &values]);
                }
            }
            OpKind::MillCircle { .. } | OpKind::MillRect { .. } | OpKind::MillContour { .. } => {
                let pieces = post::pieces(o, m, n);
                for (i, path) in pieces.iter().enumerate() {
                    let start = place(o, path[0].to);
                    if i == 0 || !w.write("mill_lift", &[&start, &values]) {
                        if i > 0 {
                            w.write("mill_end", &[&values]);
                        }
                        w.write("mill_start", &[&start, &values]);
                    }
                    for s in path.windows(2) {
                        let (from, to) = (s[0].to, &s[1]);
                        let mut at = place(o, to.to);
                        let name = match to.centre {
                            None => "line",
                            Some(c) => {
                                at.extend([("i", t.coordinate(c.x - from.x)), ("j", t.coordinate(from.y - c.y)), ("cx", t.coordinate(c.x)), ("cy", t.coordinate(plan.height - c.y))]);
                                if to.clockwise { "arc_cw" } else { "arc_ccw" }
                            }
                        };
                        w.write(name, &[&at, &values]);
                    }
                }
                if !pieces.is_empty() {
                    w.write("mill_end", &[&values]);
                }
            }
            OpKind::Stud { .. } | OpKind::Manual { .. } => {}
        }
    }
    w.write(cycle, &[&values]);
    for o in plan.ops.iter().filter(|o| o.tool.is_none()) {
        let (x, y) = (num(o.pos.x), num(plan.height - o.pos.y));
        if let Some(text) = post::manual_text(o, &x, &y) {
            let mut at = place(o, o.pos);
            at.push(("text", text));
            w.write("manual", &[&at]);
        }
    }
    w.write("footer", &[]);
    w.text()
}

#[cfg(test)]
mod tests;
