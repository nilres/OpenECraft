//! Joins the conductors that go on on another sheet.
//!
//! An end is joined with one on another sheet only when both refer to each other: the same name, a
//! reference to the sheet of the other one and to the column it stands in, and arrows of opposite
//! directions. Links of the file must not say otherwise. All other ends stay without a name.

use crate::kinds::Kind;
use crate::labels::{before_row, is_voltage};
use crate::page::{holds, Document, Link, Page, Point, Text};
use crate::symbols::{Drawing, Interruption};
use openecraft_import::union::Groups;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

/// The part of a sheet its title block is in, and the head with the numbers of the columns.
const TITLE: f64 = 40.0;
const HEAD: f64 = 15.0;
const DEEP_HEAD: f64 = 25.0;
const NUMBER_RIGHT: f64 = 25.0;
const NUMBER_ROW: f64 = 1.5;
const COLUMNS: usize = 4;
/// How far the value of a cell with a sign of the structure stands from it.
const CELL_VALUE: f64 = 5.0;
/// How much nearer to another mark a place on the line between two fields may be.
const FIELD_EDGE: f64 = 1.0;
/// Numbers of sheets at one place of the title blocks: how close they are, their longest, and how many pairs of
/// references prove them.
const SPOT: f64 = 1.0;
const SHEET_DIGITS: usize = 4;
const PROOF: usize = 3;
/// The middle of the target of a link from the other end.
const LINK_TARGET: f64 = 3.0;

/// The folder of the bookmarks a sheet is in, its structure and its number.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct Sheet {
    folder: Option<Vec<String>>,
    structure: String,
    number: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Doubt {
    /// The sheet of a reference is not there, or there are several.
    Target,
    /// Several ends fit.
    Several,
    /// A link of the file leads elsewhere.
    Link,
    /// No reference, but one other end of the same name.
    SameName,
}

/// The names of the joined ends by their page and index, and what is not clear.
#[derive(Debug, Default)]
pub struct Joined {
    pub names: BTreeMap<(usize, usize), String>,
    pub doubts: Vec<(Doubt, usize)>,
}

fn number(s: &str) -> String {
    let s = s.trim().trim_start_matches('0');
    if s.is_empty() { "0" } else { s }.to_string()
}

fn digits(s: &str) -> (&str, &str) {
    s.split_at(s.len() - s.trim_start_matches(|c: char| c.is_ascii_digit()).len())
}

fn all_digits(s: &str) -> bool {
    !s.is_empty() && digits(s).1.is_empty()
}

/// `12`, and with sheets put in later: `1.2`, `3.a`, `3a`.
fn sheet_number(s: &str) -> bool {
    let mut parts = s.split('.');
    let first = parts.next().unwrap_or_default();
    let (n, letter) = digits(first);
    let one = |s: &str| s.len() == 1 && s.as_bytes()[0].is_ascii_lowercase();
    !n.is_empty() && (letter.is_empty() || one(letter)) && parts.all(|p| all_digits(p) || one(p))
}

/// `=S1.1&EFS/1 Drive` → `=S1.1`, `1`
fn structured(title: &str) -> Option<(String, String)> {
    if !title.starts_with(['=', '+']) {
        return None;
    }
    let k = title.find(|c: char| matches!(c, '&' | '/') || c.is_whitespace())?;
    let (structure, rest) = title.split_at(k);
    let rest = if rest.starts_with('&') { &rest[..rest.find(char::is_whitespace).unwrap_or(rest.len())] } else { rest };
    let sheet = rest.match_indices('/').take(if rest.starts_with('/') { 1 } else { usize::MAX }).find_map(|(i, _)| {
        let (n, after) = digits(&rest[i + 1..]);
        (!n.is_empty() && !after.starts_with(|c: char| c.is_alphanumeric() || c == '_')).then(|| number(n))
    });
    if rest.starts_with(char::is_whitespace) { None } else { sheet }.map(|n| (structure.to_string(), n))
}

fn in_title_block(page: &Page) -> Option<String> {
    let low: Vec<_> = page.texts.iter().filter(|t| t.at[1] >= page.height - TITLE).collect();
    low.iter().filter(|t| matches!(t.text.trim().to_lowercase().as_str(), "blatt" | "seite" | "sheet" | "page" | "bl.")).find_map(|t| {
        let right = low.iter().filter(|u| {
            let d = u.at[0] - t.at[0];
            d > 0.0 && d <= NUMBER_RIGHT && (u.at[1] - t.at[1]).abs() <= NUMBER_ROW && all_digits(u.text.trim())
        });
        right.min_by(|a, b| a.at[0].total_cmp(&b.at[0])).map(|u| number(&u.text))
    })
}

/// The structure and the number of a title block with a cell for each part of the structure, `=` above `+`. The number of
/// the sheet stands alone in a row below them, that of all sheets beside another one.
fn structure_block(page: &Page) -> Option<(String, String)> {
    let low: Vec<&Text> = page.texts.iter().filter(|t| t.at[1] >= page.height - TITLE).collect();
    let row = |t: &Text, u: &Text| (t.at[1] - u.at[1]).abs() <= NUMBER_ROW / 2.0;
    let part = |sign: char| -> Option<(&Text, String)> {
        let mut found = low.iter().filter(|t| t.text.trim().starts_with(sign) && !t.text.contains(['/', '&']) && !t.text.trim()[1..].contains(['=', '+', ' ']));
        let (t, None) = (found.next()?, found.next()) else { return None };
        if t.text.trim().len() > 1 {
            return Some((t, t.text.trim().to_string()));
        }
        let beside = low.iter().filter(|u| row(t, u) && (0.1..=CELL_VALUE).contains(&(u.at[0] - t.at[0]))).min_by(|a, b| a.at[0].total_cmp(&b.at[0]));
        Some((t, beside.map_or(String::new(), |u| format!("{sign}{}", u.text.trim()))))
    };
    let ((above, function), (below, place)) = (part('=')?, part('+')?);
    if below.at[1] <= above.at[1] || (below.at[0] - above.at[0]).abs() > NUMBER_ROW {
        return None;
    }
    let numbers: Vec<&&Text> = low.iter().filter(|t| t.at[0] > above.at[0] && t.at[1] > above.at[1] + NUMBER_ROW / 2.0 && t.text.trim().split([' ', '/']).any(sheet_number)).collect();
    let mut alone = numbers.iter().filter(|t| sheet_number(t.text.trim()) && numbers.iter().filter(|u| row(t, u)).count() == 1);
    let (t, None) = (alone.next()?, alone.next()) else { return None };
    Some((function + &place, number(&t.text)))
}

/// The sheets by their bookmarks, else by the title block.
fn sheets(doc: &Document) -> HashMap<usize, Sheet> {
    let mut out: HashMap<usize, Sheet> = HashMap::new();
    let mut path: Vec<(usize, String)> = Vec::new();
    for b in &doc.bookmarks {
        let title = b.title.trim();
        while path.last().is_some_and(|p| p.0 >= b.level) {
            path.pop();
        }
        let folder: Vec<String> = path.iter().map(|p| p.1.clone()).collect();
        path.push((b.level, title.to_string()));
        let Some(page) = b.page.filter(|p| !out.contains_key(p)) else { continue };
        if let Some((structure, number)) = structured(title) {
            out.insert(page, Sheet { folder: Some(Vec::new()), structure, number });
            continue;
        }
        // `0002 : Drive`
        let (n, rest) = digits(title);
        if !n.is_empty() && rest.trim_start().starts_with(':') {
            out.insert(page, Sheet { folder: Some(folder), structure: String::new(), number: number(n) });
        }
    }
    for (p, page) in doc.pages.iter().enumerate() {
        if out.contains_key(&p) {
            continue;
        }
        if let Some((structure, number)) = structure_block(page) {
            out.insert(p, Sheet { folder: None, structure, number });
        } else if let Some(number) = in_title_block(page) {
            out.insert(p, Sheet { folder: None, structure: String::new(), number });
        }
    }
    out
}

/// The place a reference names; the row is often missing.
#[derive(Debug, PartialEq)]
struct Place {
    structure: String,
    sheet: String,
    column: String,
    row: String,
}

/// What a reference on a sheet leads to: `/2.2`, `=.7/6.0` (below the structure of the sheet), `+P1/1.6`, `3.0`.
fn target(reference: &str, own: &str) -> Option<Place> {
    let (s, row) = before_row(reference).unwrap_or((reference.trim(), ""));
    let (structure, rest) = if s.starts_with(['=', '+']) { s.split_at(s.find(|c: char| c == '/' || c.is_whitespace())?) } else { ("", s) };
    let rest = rest.trim_start();
    let (sheet, column) = rest.strip_prefix('/').unwrap_or(rest).trim_start().rsplit_once('.')?;
    if !sheet_number(sheet) || !all_digits(column) {
        return None;
    }
    let structure = match structure {
        "" => own.to_string(),
        s if (s.starts_with("=.") || s.starts_with("+.")) && !own.is_empty() => format!("{}{}", own.split('.').next().unwrap_or(own), &s[1..]),
        s => s.to_string(),
    };
    Some(Place { structure, sheet: number(sheet), column: column.to_string(), row: row.to_string() })
}

/// The same sheet number in the folder of another place: `+P1` in place of the only `+…` in the path.
fn other_folder(own: &Sheet, structure: &str, number: &str) -> Option<Sheet> {
    let single = |s: &str| s.starts_with(['=', '+']) && !s[1..].contains(['=', '+']);
    let sign = structure.chars().next().filter(|_| single(structure) && structure.len() > 1)?;
    let mut folder = own.folder.clone().filter(|_| own.structure.is_empty())?;
    let mut same = folder.iter_mut().filter(|f| f.starts_with(sign) && single(f));
    let (one, None) = (same.next()?, same.next()) else { return None };
    *one = structure.to_string();
    Some(Sheet { folder: Some(folder), structure: String::new(), number: number.to_string() })
}

/// The middles of the rising numbers in the head of the sheet.
fn columns(page: &Page) -> Vec<(f64, String)> {
    let numbers = |within: &dyn Fn(&Text) -> bool| -> Vec<(f64, u32, String)> {
        page.texts.iter().filter(|t| within(t)).filter_map(|t| {
            let s = t.text.trim();
            let n = s.parse().ok().filter(|_| all_digits(s) && s.len() <= 2)?;
            Some((t.at[0] + t.width / 2.0, n, s.to_string()))
        }).collect()
    };
    let mut head = numbers(&|t| t.at[1] <= HEAD);
    if head.is_empty() {
        // On a sheet with a margin, the first row of numbers.
        let first = page.texts.iter().filter(|t| t.at[1] <= DEEP_HEAD && all_digits(t.text.trim())).map(|t| t.at[1]).fold(f64::MAX, f64::min);
        head = numbers(&|t| (t.at[1] - first).abs() <= NUMBER_ROW);
    }
    head.sort_by(|a, b| a.0.total_cmp(&b.0));
    if head.len() < COLUMNS || head.windows(2).any(|w| w[0].1 >= w[1].1) {
        return Vec::new();
    }
    head.into_iter().map(|h| (h.0, h.2)).collect()
}

/// The middles of the letters at the left edge of the sheet, from `A` on without a gap.
fn rows(page: &Page) -> Vec<(f64, String)> {
    let mut edge: Vec<(f64, String)> = page.texts.iter().filter(|t| t.at[0] <= DEEP_HEAD).filter(|t| matches!(t.text.trim().as_bytes(), [b'A'..=b'Z'])).map(|t| (t.bounds(), t)).map(|(r, t)| ((r[1] + r[3]) / 2.0, t.text.trim().to_string())).collect();
    edge.sort_by(|a, b| a.0.total_cmp(&b.0));
    if edge.len() < COLUMNS || edge.iter().zip(b'A'..).any(|(e, c)| e.1.as_bytes() != [c]) {
        return Vec::new();
    }
    edge
}

/// `=S1.0-L1` → `-L1`
fn short(name: &str) -> &str {
    let s = name.trim();
    if s.starts_with(['=', '+']) { s.find('-').map_or(s, |k| &s[k..]) } else { s }
}

/// The name with what the sheet leaves out because it is its own.
fn full(structure: &str, name: &str) -> String {
    if structure.is_empty() || name.is_empty() {
        name.to_string()
    } else if name.starts_with('-') {
        format!("{structure}{name}")
    } else if name.starts_with('+') && !is_voltage(name) && structure.starts_with('=') {
        format!("{}{name}", structure.split('+').next().unwrap_or(structure))
    } else {
        name.to_string()
    }
}

fn link_at(links: &[Link], p: Point) -> Option<&Link> {
    let off = |l: &&Link| ((l.bounds[0] + l.bounds[2]) / 2.0 - p[0]).abs() + ((l.bounds[1] + l.bounds[3]) / 2.0 - p[1]).abs();
    links.iter().filter(|l| holds(l.bounds, p, 0.0)).min_by(|a, b| off(a).total_cmp(&off(b)))
}

struct End<'a> {
    page: usize,
    index: usize,
    of: &'a Interruption,
    /// The page and the place there it refers to.
    to: Option<(usize, Place)>,
}

impl End<'_> {
    fn name(&self) -> &str {
        self.of.name.as_deref().unwrap_or_default()
    }
}

/// The ends that refer to each other when the sheets have these numbers.
struct Pairs<'a> {
    ends: Vec<End<'a>>,
    pairs: Vec<(usize, usize)>,
    doubts: Vec<(Doubt, usize)>,
}

/// The numbers in the head of a sheet and the letters at its left edge.
struct Grid {
    columns: Vec<(f64, String)>,
    rows: Vec<(f64, String)>,
}

/// The place is in the field of this mark, or on the line between it and the next one. Without marks it may be.
fn in_field(marks: &[(f64, String)], at: f64, mark: &str) -> bool {
    let least = marks.iter().map(|m| (m.0 - at).abs()).fold(f64::MAX, f64::min);
    marks.is_empty() || marks.iter().any(|m| m.1 == mark && (m.0 - at).abs() <= least + FIELD_EDGE)
}

impl Grid {
    /// The place `to` may be that of a point: its column, and its row where the reference names one.
    fn holds(&self, to: &Place, p: Point) -> bool {
        let any = to.column == "0" && !self.columns.iter().any(|c| c.1 == "0");
        (any || in_field(&self.columns, p[0], &to.column)) && (to.row.is_empty() || in_field(&self.rows, p[1], &to.row))
    }
}

fn pairs<'a>(doc: &Document, drawings: &'a [Option<Drawing>], kinds: &[Kind], sheets: &HashMap<usize, Sheet>, grids: &[Grid]) -> Pairs<'a> {
    let mut doubts = Vec::new();
    let mut pages: HashMap<&Sheet, Vec<usize>> = HashMap::new();
    for (p, s) in sheets {
        pages.entry(s).or_default().push(*p);
    }
    let mut ends = Vec::new();
    for (page, d) in drawings.iter().enumerate() {
        for (index, of) in d.iter().flat_map(|d| &d.interruptions).enumerate() {
            let own = sheets.get(&page).filter(|_| kinds[page] == Kind::Circuit);
            let to = own.and_then(|own| {
                let place = target(&of.target, &own.structure)?;
                let there = |s: &Sheet| pages.get(s).cloned().unwrap_or_default();
                let mut found = there(&Sheet { folder: own.folder.clone(), structure: place.structure.clone(), number: place.sheet.clone() });
                if found.is_empty() {
                    found = other_folder(own, &place.structure, &place.sheet).map(|s| there(&s)).unwrap_or_default();
                }
                if let [p] = found[..] {
                    return Some((p, place));
                }
                doubts.push((Doubt::Target, page));
                None
            });
            ends.push(End { page, index, of, to });
        }
    }
    let leads = |a: &End, b: &End| a.to.as_ref().is_none_or(|(_, to)| grids[b.page].holds(to, b.of.at));
    let fits = |a: &End, b: &End| !a.name().is_empty() && short(a.name()) == short(b.name()) && b.to.as_ref().is_some_and(|t| t.0 == a.page) && a.of.leaves != b.of.leaves && leads(a, b) && leads(b, a);
    let mut pairs: Vec<(usize, usize)> = Vec::new();
    for (i, a) in ends.iter().enumerate() {
        let Some((page, _)) = a.to else { continue };
        let found: Vec<usize> = (0..ends.len()).filter(|j| *j != i && ends[*j].page == page && fits(a, &ends[*j])).collect();
        match found[..] {
            [] => {}
            [j] if !pairs.contains(&(i.min(j), i.max(j))) => pairs.push((i.min(j), i.max(j))),
            [_] => {}
            _ => doubts.push((Doubt::Several, a.page)),
        }
    }
    let mut uses = vec![0; ends.len()];
    for &(a, b) in &pairs {
        uses[a] += 1;
        uses[b] += 1;
    }
    let against = |a: &End, b: &End| {
        link_at(&doc.pages[a.page].links, a.of.at).is_some_and(|l| {
            l.page != Some(b.page) || l.frame.is_some_and(|r| ((r[0] + r[2]) / 2.0 - b.of.at[0]).abs() > LINK_TARGET || ((r[1] + r[3]) / 2.0 - b.of.at[1]).abs() > LINK_TARGET)
        })
    };
    pairs.retain(|&(a, b)| {
        let doubt = if uses[a] > 1 || uses[b] > 1 {
            Doubt::Several
        } else if against(&ends[a], &ends[b]) || against(&ends[b], &ends[a]) {
            Doubt::Link
        } else {
            return true;
        };
        doubts.push((doubt, ends[a].page));
        false
    });
    Pairs { ends, pairs, doubts }
}

/// How often the references of sheets with these numbers lead to each other, and which do.
type Way = (usize, BTreeSet<(usize, usize)>, HashMap<usize, Sheet>);

/// The numbers of the sheets where no bookmark and no word tells them: numbers that stand at one place of the title
/// blocks, or the order of the pages. Only those are right with which the references of the sheets lead to each other,
/// more often than with all others.
fn proved(doc: &Document, drawings: &[Option<Drawing>], kinds: &[Kind], grids: &[Grid]) -> HashMap<usize, Sheet> {
    let circuits: Vec<usize> = (0..doc.pages.len()).filter(|p| kinds[*p] == Kind::Circuit).collect();
    let mut found: BTreeMap<(i64, i64), BTreeMap<usize, String>> = BTreeMap::new();
    for &p in &circuits {
        let page = &doc.pages[p];
        for t in page.texts.iter().filter(|t| t.at[1] >= page.height - TITLE && all_digits(t.text.trim()) && t.text.trim().len() <= SHEET_DIGITS) {
            // Numbers of different length begin, end or have their middle at one place.
            for (k, x) in [t.at[0], t.at[0] + t.width / 2.0, t.at[0] + t.width].into_iter().enumerate() {
                found.entry(((x / SPOT).round() as i64 * 3 + k as i64, (t.at[1] / SPOT).round() as i64)).or_default().insert(p, number(&t.text));
            }
        }
    }
    let order = circuits.iter().map(|p| (*p, (p + 1).to_string())).collect();
    let ways: BTreeSet<BTreeMap<usize, String>> = found.into_values().chain([order]).filter(|w| w.len() >= 2 && w.values().collect::<BTreeSet<_>>().len() == w.len()).collect();
    let mut best: Vec<Way> = ways.into_iter().map(|w| {
        let sheets: HashMap<usize, Sheet> = w.into_iter().map(|(p, number)| (p, Sheet { folder: None, structure: String::new(), number })).collect();
        let pairs = pairs(doc, drawings, kinds, &sheets, grids).pairs;
        (pairs.len(), pairs.into_iter().collect(), sheets)
    }).collect();
    best.sort_by_key(|b| std::cmp::Reverse(b.0));
    let Some(first) = best.first().filter(|b| b.0 >= PROOF) else { return HashMap::new() };
    // Another way may prove a part of the same pairs, but none that differ.
    if best.iter().any(|b| !b.1.is_subset(&first.1)) {
        return HashMap::new();
    }
    best.swap_remove(0).2
}

pub fn join(doc: &Document, drawings: &[Option<Drawing>], kinds: &[Kind]) -> Joined {
    let grids: Vec<Grid> = doc.pages.iter().map(|p| Grid { columns: columns(p), rows: rows(p) }).collect();
    let mut sheets = sheets(doc);
    if sheets.is_empty() {
        sheets = proved(doc, drawings, kinds, &grids);
    }
    let Pairs { ends, pairs, doubts } = pairs(doc, drawings, kinds, &sheets, &grids);
    let mut out = Joined { doubts, ..Joined::default() };
    let structure = |e: &End| sheets.get(&e.page).map_or("", |s| s.structure.as_str());
    let joined: HashSet<usize> = pairs.iter().flat_map(|p| [p.0, p.1]).collect();
    // Ends in one net of a sheet are one group; separate groups of one name must not be joined by it.
    let mut groups = Groups::new(ends.len());
    let mut nets = HashMap::new();
    for &(a, b) in &pairs {
        groups.join(a, b);
    }
    for k in (0..ends.len()).filter(|k| joined.contains(k)) {
        groups.join(k, *nets.entry((ends[k].page, ends[k].of.net)).or_insert(k));
    }
    let mut named: HashMap<String, Vec<usize>> = HashMap::new();
    for (k, e) in ends.iter().enumerate().filter(|e| joined.contains(&e.0)) {
        let name = full(structure(e), e.name());
        let same = named.entry(name.clone()).or_default();
        let group = groups.find(k);
        let i = same.iter().position(|g| *g == group).unwrap_or_else(|| {
            same.push(group);
            same.len() - 1
        });
        out.names.insert((e.page, e.index), if i == 0 { name } else { format!("{name}#{}", i + 1) });
    }
    let mut by_name: BTreeMap<String, Vec<usize>> = BTreeMap::new();
    for (k, e) in ends.iter().enumerate().filter(|e| !e.1.name().is_empty()) {
        by_name.entry(full(structure(e), e.name())).or_default().push(k);
    }
    for two in by_name.values() {
        let [a, b] = two[..] else { continue };
        let open = |k: usize| ends[k].of.target.trim_matches([' ', '/']).is_empty() && !joined.contains(&k);
        if ends[a].page != ends[b].page && open(a) && open(b) {
            out.doubts.extend([(Doubt::SameName, ends[a].page), (Doubt::SameName, ends[b].page)]);
        }
    }
    out
}

#[cfg(test)]
mod tests;
