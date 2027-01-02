//! What TIA Portal exports, as the content of a project: the program and sheets that list the tags and the blocks.

use openecraft_i18n::{tr, tr_fmt};
use crate::blocks::{self, Block};
use crate::network::{declare_instances, literal, statements, Around};
use crate::tags::{self, Address, Tables, Tag};
use crate::variables::{comment, type_of, Variable, Variables};
use openecraft_base::{xml, zip};
use openecraft_core::simulation::st::Program;
use openecraft_import::model::{Loss, LossKind, Page, Shape, Source, Text};
use std::collections::{HashMap, HashSet};

/// Tags on a sheet.
const ROWS: usize = 52;

/// Lines of a block on a sheet.
const LINES: usize = 55;

#[derive(Default)]
struct Files {
    tables: Tables,
    roots: Vec<xml::Element>,
    losses: Vec<Loss>,
}

fn loss(kind: LossKind, text: impl Into<String>, count: usize) -> Loss {
    Loss { kind, text: text.into(), count, place: String::new() }
}

/// The first of many, and how many there are more.
fn some(all: &[String]) -> String {
    let more = all.len().saturating_sub(8);
    let first = all[..all.len() - more].join(", ");
    if more > 0 { tr_fmt!("{} and {} more", first, more) } else { first }
}

impl Files {
    fn tables(&mut self, t: Tables, file: &str) {
        if !t.left.is_empty() {
            self.losses.push(Loss { place: file.into(), ..loss(LossKind::Missing, format!("sheets without tags or constants: {}", some(&t.left)), t.left.len()) });
        }
        self.tables.tags.extend(t.tags);
        self.tables.constants.extend(t.constants);
    }

    fn xml(&mut self, bytes: &[u8]) -> Result<(), String> {
        let text = std::str::from_utf8(bytes).map_err(|_| tr("it is not a text in UTF-8"))?;
        let root = xml::parse(text)?;
        let tables = tags::from_xml(&root);
        let any = tables.is_some() || !blocks::read(&root).is_empty();
        if let Some(t) = tables {
            self.tables(t, "");
        }
        if !any {
            return Err(tr("it has neither a table of PLC tags nor a block of SimaticML").into());
        }
        self.roots.push(root);
        Ok(())
    }

    fn file(&mut self, name: &str, bytes: &[u8]) -> Result<(), String> {
        if bytes.starts_with(b"PK") {
            let t = tags::from_xlsx(bytes)?;
            self.tables(t, name);
            return Ok(());
        }
        self.xml(bytes)
    }
}

fn read(bytes: &[u8]) -> Result<Files, String> {
    let mut files = Files::default();
    if !bytes.starts_with(b"PK") || zip::read_entry(bytes, "xl/workbook.xml")?.is_some() {
        files.file("", bytes)?;
        return Ok(files);
    }
    let mut unread = Vec::new();
    for (name, data) in zip::read_zip(bytes)? {
        if name.ends_with(['/', '\\']) {
            continue;
        }
        if let Err(why) = files.file(&name, &data) {
            unread.push(Loss { place: name, ..loss(LossKind::Missing, format!("the file is not read: {why}"), 1) });
        }
    }
    if files.roots.is_empty() && files.tables.tags.is_empty() {
        return Err(unread.first().map_or(tr("the archive is empty").into(), |l| tr_fmt!("the archive has no table of PLC tags and no block of SimaticML; {}: {}", l.place, l.text)));
    }
    files.losses.extend(unread);
    Ok(files)
}

fn family(kind: &str) -> &str {
    match kind {
        "BOOL" | "REAL" => kind,
        "LREAL" => "REAL",
        "TIME" | "LTIME" => "TIME",
        _ => "INT",
    }
}

/// The first value of a variable of type `kind`.
fn start(written: &str, kind: &str) -> Option<String> {
    if kind == "BOOL" && matches!(written, "0" | "1") {
        return Some(if written == "1" { "TRUE" } else { "FALSE" }.into());
    }
    let (value, of) = literal(written)?;
    (of == family(kind) || (of == "INT" && family(kind) == "REAL")).then_some(value)
}

/// The values of constants by their names in capitals, given as name, data type and value. Empty, and said where it is
/// used: a value that is none of its type, or two of one name, as in the tables of two controllers.
fn values<'a>(all: impl Iterator<Item = (&'a str, &'a str, &'a str)>) -> HashMap<String, String> {
    let mut out: HashMap<String, String> = HashMap::new();
    for (name, data_type, written) in all {
        let value = type_of(data_type).and_then(|kind| {
            let value = start(written, kind)?;
            let whole = family(kind) == "REAL" && !value.contains('.');
            if whole { value.parse::<i64>().ok().map(|_| format!("{value}.0")) } else { Some(value) }
        });
        let value = value.unwrap_or_default();
        out.entry(name.to_uppercase()).and_modify(|v| if *v != value { v.clear() }).or_insert(value);
    }
    out
}

fn add_tags(vars: &mut Variables, all: &[Tag], losses: &mut Vec<Loss>) {
    let (mut untyped, mut unreadable, mut direct, mut twice, mut other) = (Vec::new(), Vec::new(), 0, 0, Vec::new());
    let mut seen: HashMap<String, &Tag> = HashMap::new();
    for t in all {
        match seen.get(&t.name.to_uppercase()) {
            Some(s) if s.address == t.address && s.data_type.eq_ignore_ascii_case(&t.data_type) => {
                twice += 1;
                continue;
            }
            Some(_) => other.push(t.name.clone()),
            None => {
                seen.insert(t.name.to_uppercase(), t);
            }
        }
        let kind = type_of(&t.data_type);
        let address = Address::read(&t.address);
        if address.is_none() && !t.address.trim().is_empty() {
            unreadable.push(format!("{} ({})", t.name, t.address));
        }
        direct += usize::from(address.as_ref().is_some_and(|a| a.direct));
        // Two names for one input or output are one variable.
        if let Some(i) = address.as_ref().and_then(|a| vars.at(a)).filter(|i| kind.is_some() && vars.all[*i].kind == kind) {
            vars.also(None, &t.name, i);
            let more = format!("also {} {}", t.name, t.comment);
            let of = &mut vars.all[i].comment;
            *of = if of.is_empty() { more } else { format!("{of}; {more}") };
            continue;
        }
        if kind.is_none() {
            untyped.push(format!("{} : {}", t.name, t.data_type));
        }
        vars.add(None, &t.table, Variable { written: t.name.clone(), kind, unknown: kind.is_none().then(|| t.data_type.clone()), address, comment: t.comment.clone(), ..Default::default() });
    }
    let mut say = |kind, text: &str, all: &[String]| {
        if !all.is_empty() {
            losses.push(loss(kind, format!("{text}: {}", some(all)), all.len()));
        }
    };
    say(LossKind::Missing, "tags of a type the PLC program does not have, in it as a comment only", &untyped);
    say(LossKind::Missing, "tags whose address is no absolute one, without it in the PLC program", &unreadable);
    say(LossKind::Ambiguous, "tags of one name with different addresses or types; the blocks use the first", &other);
    if direct > 0 {
        losses.push(loss(LossKind::Different, "tags that read or write past the process image (%IW256:P, PEW256) as plain inputs and outputs", direct));
    }
    if twice > 0 {
        losses.push(loss(LossKind::Note, "tags that are in several files, taken once", twice));
    }
}

/// Markers that share bytes are one memory in the PLC and several variables here.
fn overlapping(vars: &Variables) -> Vec<String> {
    let mut all: Vec<(u32, u32, &str)> = vars.all.iter().filter_map(|v| {
        let a = v.address.as_ref().filter(|a| a.is_marker())?;
        let rest = a.text.strip_prefix("%M")?;
        let (bytes, at) = match rest.split_at(1) {
            ("B", n) => (1, n),
            ("W", n) => (2, n),
            ("D", n) => (4, n),
            _ => (0, rest),
        };
        // In bits.
        let (byte, bit) = at.split_once('.').unwrap_or((at, "0"));
        let from = byte.parse::<u32>().ok()? * 8 + bit.parse::<u32>().ok()?;
        Some((from, from + (bytes * 8).max(1), a.text.as_str()))
    }).collect();
    all.sort_unstable();
    let mut out: Vec<String> = Vec::new();
    let mut widest: Option<(u32, &str)> = None;
    for (from, to, text) in all {
        if let Some((end, other)) = widest.filter(|w| w.0 > from && w.1 != text) {
            out.push(tr_fmt!("{} and {}", other, text));
            widest = Some(if to > end { (to, text) } else { (end, other) });
        } else {
            widest = Some((to, text));
        }
    }
    out.dedup();
    out
}

struct Line {
    text: String,
    block: usize,
    /// The block and the network of a statement.
    of: Option<(usize, usize)>,
}

/// The PLC program and what is not in it.
fn program(name: &str, tables: &Tables, all: &[Block], losses: &mut Vec<Loss>) -> (String, Vec<Vec<String>>) {
    let mut vars = Variables::default();
    add_tags(&mut vars, &tables.tags, losses);
    let constants: HashMap<String, String> = values(tables.constants.iter().map(|c| (c.name.as_str(), c.data_type.as_str(), c.value.as_str())));
    let own: Vec<HashMap<String, String>> = all.iter().map(|b| {
        let local = b.members.iter().filter(|m| m.section == "Constant").map(|m| (m.path.as_str(), m.data_type.as_str(), m.start.as_str()));
        constants.clone().into_iter().chain(values(local)).collect()
    }).collect();
    let around: Vec<Around> = all.iter().zip(&own).enumerate().map(|(i, (b, constants))| Around { scope: Some(i), name: &b.name, members: &b.members, constants }).collect();
    for (b, a) in all.iter().zip(&around) {
        for n in &b.networks {
            if let Some(graph) = n.graph {
                declare_instances(graph, a, &mut vars);
            }
        }
    }
    let mut starts = Vec::new();
    for (i, b) in all.iter().enumerate() {
        for m in b.members.iter().filter(|m| m.top && m.section != "Constant") {
            let Some(kind) = type_of(&m.data_type).filter(|_| vars.find(Some(i), &m.path).is_none()) else { continue };
            let first = start(&m.start, kind);
            if first.is_none() && !m.start.is_empty() {
                starts.push(format!("{} := {}", m.path, m.start));
            }
            vars.add(Some(i), &b.name, Variable { written: m.path.clone(), kind: Some(kind), comment: format!("{}, {}", b.label(), m.section), start: first, ..Default::default() });
        }
    }
    if !starts.is_empty() {
        losses.push(loss(LossKind::Missing, format!("first values that are no constants of the PLC program: {}", some(&starts)), starts.len()));
    }
    let mut body: Vec<Line> = Vec::new();
    let mut open: Vec<Vec<Vec<String>>> = Vec::new();
    for (i, b) in all.iter().enumerate() {
        let plain = |text: String| Line { text, block: i, of: None };
        body.push(plain(comment(&format!("{} {}", b.label(), [&b.title, &b.comment].map(String::as_str).join(" ")))));
        let mut of_block = Vec::new();
        for (k, n) in b.networks.iter().enumerate() {
            let title = [n.title.as_str(), n.comment.as_str()].join(" ");
            body.push(plain(comment(&format!("Network {}, {}{} {title}", k + 1, n.language, if title.trim().is_empty() { "" } else { ":" }))));
            let mut left = Vec::new();
            if let Some(graph) = n.graph.filter(|_| !n.empty) {
                let (lines, rest) = statements(graph, k + 1, &around[i], &mut vars);
                body.extend(lines.into_iter().map(|text| Line { text, block: i, of: Some((i, k)) }));
                left = rest;
            } else if !n.empty {
                left.push(if n.language.is_empty() { tr("its language").to_owned() } else { n.language.clone() });
            }
            of_block.push(left);
        }
        open.push(of_block);
    }
    vars.settle();
    let mut head = vec![comment(&format!("From TIA Portal: {name}"))];
    if !tables.constants.is_empty() {
        head.extend(tables.constants.iter().map(|c| comment(&format!("Constant {} : {} := {}", c.name, c.data_type, c.value))));
    }
    if !vars.all.is_empty() {
        head.push("VAR".into());
        head.extend(vars.declarations());
        head.push("END_VAR".into());
    }
    // What the program does not take is no statement of it; without one of its statements the network says something else.
    let text = |body: &[Line]| head.iter().map(String::as_str).chain(body.iter().map(|l| l.text.as_str())).collect::<Vec<_>>().join("\n") + "\n";
    let mut refused = HashSet::new();
    while let Err(e) = Program::compile(&text(&body), &[]) {
        let Some(of) = e.line.checked_sub(head.len() + 1).and_then(|l| body.get(l)).and_then(|l| l.of) else {
            losses.push(loss(LossKind::Missing, format!("the PLC program has an error: line {}: {}", e.line, e.message), 1));
            break;
        };
        if !refused.insert(of) {
            break;
        }
        open[of.0][of.1].push(tr_fmt!("the whole network: {}", e.message));
        for l in body.iter_mut().filter(|l| l.of == Some(of)) {
            *l = Line { text: comment(&l.text), block: l.block, of: None };
        }
    }
    for (i, b) in all.iter().enumerate() {
        for (k, left) in open[i].iter().enumerate().filter(|(_, l)| !l.is_empty()) {
            losses.push(Loss { place: format!("{}, network {}", b.label(), k + 1), ..loss(LossKind::Missing, format!("not in the PLC program: {}", some(left)), left.len()) });
        }
        let empty = b.networks.iter().filter(|n| n.empty).count();
        if empty > 0 {
            losses.push(Loss { place: b.label(), ..loss(LossKind::Note, "networks without content in the file", empty) });
        }
        let undeclared: Vec<String> = b.members.iter().filter(|m| m.section != "Constant" && !m.path.contains('.') && type_of(&m.data_type).is_none_or(|_| !m.top) && !vars.touches(Some(i), &m.path)).map(|m| format!("{} : {}", m.path, m.data_type)).collect();
        if !undeclared.is_empty() {
            losses.push(Loss { place: b.label(), ..loss(LossKind::Missing, format!("variables of the block of a type the PLC program does not have: {}", some(&undeclared)), undeclared.len()) });
        }
    }
    let names = |f: &dyn Fn(&Variable) -> bool| vars.all.iter().filter(|v| f(v)).map(|v| format!("{} -> {}", v.written, v.name)).collect::<Vec<_>>();
    let flat = names(&|v| v.address.is_none() && v.written.contains(['.', '[']));
    let renamed = names(&|v| !v.written.contains(['.', '[']) && v.written.trim().trim_matches('"') != v.name);
    let guessed: Vec<String> = vars.all.iter().filter(|v| v.from_use).map(|v| v.name.clone()).collect();
    let cards = vars.all.iter().filter(|v| v.address.as_ref().is_some_and(|a| !a.is_marker())).count();
    let shared = overlapping(&vars);
    for (kind, text, all) in [
        (LossKind::Different, "parts of data blocks, structures and arrays as variables of their own", flat),
        (LossKind::Note, "names the PLC program does not take", renamed),
        (LossKind::Different, "variables without a type in the file; it is taken from their use", guessed),
        (LossKind::Different, "markers that share memory in the PLC and do not here", shared),
    ] {
        if !all.is_empty() {
            losses.push(loss(kind, format!("{text}: {}", some(&all)), all.len()));
        }
    }
    if cards > 0 {
        losses.push(loss(LossKind::Different, "inputs and outputs with their address as a comment: AT needs PLC cards with these addresses in the project", cards));
    }
    let mut names = HashSet::new();
    let same: Vec<String> = all.iter().filter(|b| !names.insert(b.label().to_uppercase())).map(Block::label).collect();
    if !same.is_empty() {
        losses.push(loss(LossKind::Ambiguous, format!("blocks of one name, as from two PLCs; all of them run with the same tags: {}", some(&same)), same.len()));
    }
    if all.len() > 1 {
        losses.push(loss(LossKind::Different, "blocks that run one after the other in the PLC program, not when they are called", all.len()));
    }
    let of_blocks = (0..all.len()).map(|i| body.iter().filter(|l| l.block == i).map(|l| l.text.clone()).collect()).collect();
    (text(&body), of_blocks)
}

fn text(x: f64, y: f64, text: &str, size: f64) -> Text {
    Text { at: (x, y), text: text.into(), size, ..Default::default() }
}

fn tag_pages(name: &str, tags: &[Tag], pages: &mut Vec<Page>) {
    const COLUMNS: [(f64, &str); 5] = [(15.0, "Name"), (95.0, "Address"), (125.0, "Data type"), (160.0, "Comment"), (330.0, "Table")];
    for (k, rows) in tags.chunks(ROWS).enumerate() {
        let mut y = 20.0;
        let mut texts: Vec<Text> = COLUMNS.iter().map(|(x, t)| text(*x, y, t, 2.5)).collect();
        let line = Shape { kind: "Line".into(), points: vec![(15.0, y + 1.2), (395.0, y + 1.2)], ..Default::default() };
        // Clear of the line under the head.
        y += 1.0;
        for t in rows {
            y += 4.2;
            let cells = [&t.name, &t.address, &t.data_type, &t.comment, &t.table];
            texts.extend(COLUMNS.iter().zip(cells).filter(|(_, c)| !c.is_empty()).map(|((x, _), c)| text(*x, y, &c.chars().take(70).collect::<String>(), 2.2)));
        }
        pages.push(Page { name: format!("PLC{}", k + 1), title: format!("PLC tags {name}"), kind: "Graphic".into(), texts, shapes: vec![line], ..Default::default() });
    }
}

fn block_page(label: &str, lines: &[String], pages: &mut Vec<Page>) {
    let mut texts: Vec<Text> = lines.iter().take(LINES).enumerate().map(|(i, l)| text(15.0, 20.0 + 4.0 * i as f64, &l.chars().take(160).collect::<String>(), 2.2)).collect();
    if lines.len() > LINES {
        texts.push(text(15.0, 20.0 + 4.0 * LINES as f64, "… (all of it is in the PLC program of the project)", 2.2));
    }
    let taken = pages.iter().filter(|p| p.name == label || p.name.strip_prefix(label).is_some_and(|r| r.starts_with(" ("))).count();
    let name = if taken == 0 { label.to_owned() } else { format!("{label} ({})", taken + 1) };
    pages.push(Page { name, title: format!("Block {label}"), kind: "Graphic".into(), texts, ..Default::default() });
}

/// Whether the file has PLC tags or blocks: a workbook can hold anything.
pub fn is_export(bytes: &[u8]) -> bool {
    read(bytes).is_ok()
}

/// The content of an export: a workbook, a SimaticML file or a ZIP file of them.
pub fn source(bytes: &[u8], name: &str) -> Result<Source, String> {
    let files = read(bytes)?;
    let all: Vec<Block> = files.roots.iter().flat_map(blocks::read).collect();
    let mut losses = files.losses;
    let tables = files.tables;
    let (program, of_blocks) = program(name, &tables, &all, &mut losses);
    let mut pages = Vec::new();
    tag_pages(name, &tables.tags, &mut pages);
    for (b, lines) in all.iter().zip(&of_blocks) {
        block_page(&b.label(), lines, &mut pages);
    }
    if !tables.tags.is_empty() {
        losses.push(loss(LossKind::GraphicOnly, "the table of PLC tags as texts on sheets; the tags are variables of the PLC program", tables.tags.len()));
    }
    losses.push(loss(LossKind::Note, "a TIA Portal export has neither devices nor connections", 1));
    Ok(Source { name: name.into(), format: "tia".into(), pages, program, losses, ..Default::default() })
}

#[cfg(test)]
mod tests;
