//! Joins the conductors that go on on another sheet.
//!
//! An end is joined with one on another sheet only when both refer to each other: the same name, a
//! reference to the sheet of the other one and to the column it stands in, and arrows of opposite
//! directions. Links of the file must not say otherwise. All other ends stay without a name.

use crate::kinds::Kind;
use crate::page::{holds, Document, Link, Page, Point};
use crate::symbols::{Drawing, Interruption};
use crate::wires::Union;
use std::collections::{BTreeMap, HashMap, HashSet};

/// The part of a sheet its title block is in, and the head with the numbers of the columns.
const TITLE: f64 = 40.0;
const HEAD: f64 = 15.0;
const NUMBER_RIGHT: f64 = 25.0;
const NUMBER_ROW: f64 = 1.5;
const COLUMNS: usize = 4;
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
        if let (false, Some(number)) = (out.contains_key(&p), in_title_block(page)) {
            out.insert(p, Sheet { folder: None, structure: String::new(), number });
        }
    }
    out
}

/// What a reference on a sheet leads to: `/2.2`, `=.7/6.0` (below the structure of the sheet), `+P1/1.6`, `3.0`.
/// The structure, the sheet and the column.
fn target(reference: &str, own: &str) -> Option<(String, String, String)> {
    let s = reference.trim();
    let (structure, rest) = if s.starts_with(['=', '+']) { s.split_at(s.find(|c: char| c == '/' || c.is_whitespace())?) } else { ("", s) };
    let rest = rest.trim_start();
    let (sheet, column) = rest.strip_prefix('/').unwrap_or(rest).trim_start().split_once('.')?;
    if !all_digits(sheet) || !all_digits(column) {
        return None;
    }
    let structure = match structure {
        "" => own.to_string(),
        s if (s.starts_with("=.") || s.starts_with("+.")) && !own.is_empty() => format!("{}{}", own.split('.').next().unwrap_or(own), &s[1..]),
        s => s.to_string(),
    };
    Some((structure, number(sheet), column.to_string()))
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
    let mut head: Vec<(f64, u32, String)> = page.texts.iter().filter(|t| t.at[1] <= HEAD).filter_map(|t| {
        let s = t.text.trim();
        let n = s.parse().ok().filter(|_| all_digits(s) && s.len() <= 2)?;
        Some((t.at[0] + t.width / 2.0, n, s.to_string()))
    }).collect();
    head.sort_by(|a, b| a.0.total_cmp(&b.0));
    if head.len() < COLUMNS || head.windows(2).any(|w| w[0].1 >= w[1].1) {
        return Vec::new();
    }
    head.into_iter().map(|h| (h.0, h.2)).collect()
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
    } else if name.starts_with('+') && structure.starts_with('=') {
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
    /// The page and the column it refers to.
    to: Option<(usize, String)>,
}

impl End<'_> {
    fn name(&self) -> &str {
        self.of.name.as_deref().unwrap_or_default()
    }
}

pub fn join(doc: &Document, drawings: &[Option<Drawing>], kinds: &[Kind]) -> Joined {
    let mut out = Joined::default();
    let sheets = sheets(doc);
    let mut pages: HashMap<&Sheet, Vec<usize>> = HashMap::new();
    for (p, s) in &sheets {
        pages.entry(s).or_default().push(*p);
    }
    let mut ends = Vec::new();
    for (page, d) in drawings.iter().enumerate() {
        for (index, of) in d.iter().flat_map(|d| &d.interruptions).enumerate() {
            let own = sheets.get(&page).filter(|_| kinds[page] == Kind::Circuit);
            let to = own.and_then(|own| {
                let (structure, number, column) = target(&of.target, &own.structure)?;
                let there = |s: &Sheet| pages.get(s).cloned().unwrap_or_default();
                let mut found = there(&Sheet { folder: own.folder.clone(), structure: structure.clone(), number: number.clone() });
                if found.is_empty() {
                    found = other_folder(own, &structure, &number).map(|s| there(&s)).unwrap_or_default();
                }
                if let [p] = found[..] {
                    return Some((p, column));
                }
                out.doubts.push((Doubt::Target, page));
                None
            });
            ends.push(End { page, index, of, to });
        }
    }
    let heads: Vec<Vec<(f64, String)>> = doc.pages.iter().map(columns).collect();
    let column = |e: &End| heads[e.page].iter().min_by(|a, b| (a.0 - e.of.at[0]).abs().total_cmp(&(b.0 - e.of.at[0]).abs())).map(|h| h.1.as_str());
    let leads = |a: &End, b: &End| match (&a.to, column(b)) {
        (Some((_, to)), Some(at)) => to == "0" || to == at,
        _ => true,
    };
    let fits = |a: &End, b: &End| !a.name().is_empty() && short(a.name()) == short(b.name()) && b.to.as_ref().is_some_and(|t| t.0 == a.page) && a.of.leaves != b.of.leaves && leads(a, b) && leads(b, a);
    let mut pairs: Vec<(usize, usize)> = Vec::new();
    for (i, a) in ends.iter().enumerate() {
        let Some((page, _)) = a.to else { continue };
        let found: Vec<usize> = (0..ends.len()).filter(|j| *j != i && ends[*j].page == page && fits(a, &ends[*j])).collect();
        match found[..] {
            [] => {}
            [j] if !pairs.contains(&(i.min(j), i.max(j))) => pairs.push((i.min(j), i.max(j))),
            [_] => {}
            _ => out.doubts.push((Doubt::Several, a.page)),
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
        out.doubts.push((doubt, ends[a].page));
        false
    });
    let structure = |e: &End| sheets.get(&e.page).map_or("", |s| s.structure.as_str());
    let joined: HashSet<usize> = pairs.iter().flat_map(|p| [p.0, p.1]).collect();
    // Ends in one net of a sheet are one group; separate groups of one name must not be joined by it.
    let mut groups = Union::new(ends.len());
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
