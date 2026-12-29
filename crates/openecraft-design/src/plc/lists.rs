//! Assignment lists of a PLC changed in another program (roadmap F10.7): the rows of a list against the points of the
//! project, found by their address or by their name, and what taking the list over changes. Nothing is ever removed: a
//! point the list lacks is only named.

use super::{address_key, edit_point, identifier, standard, tag_comment, tags_in, tia_charset, Point};
use crate::model::Project;
use crate::netlist::Netlist;
use crate::plc_hw::{self, parse_address, parse_word_address, Scheme};
use openecraft_i18n::{tr, tr_fmt};
use std::collections::{BTreeMap, BTreeSet, HashMap};

/// A row of a list; a column the file lacks is empty.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Row {
    pub name: String,
    pub address: String,
    pub comment: String,
}

/// A list as read, with the columns nothing is taken from.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct List {
    pub rows: Vec<Row>,
    pub unread: Vec<String>,
}

/// What finds the point of a row.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum MatchBy {
    /// The address; the name and the comment are taken over.
    #[default]
    Address,
    /// The name; the address and the comment are taken over.
    Name,
}

/// What a list means for one of its rows or for a point it lacks.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// Old and new address, name and text.
    Change { before: [String; 3], after: [String; 3] },
    Unchanged,
    /// Why nothing is taken over.
    Refused(String),
    /// The list does not name the point.
    Missing,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    /// Names the entry in a preview: card and address of the point, or what the row says.
    pub key: String,
    /// The symbol of the point; none for a row without one.
    pub symbol: Option<u64>,
    /// A drawn point of its own, no channel of a complete module symbol: it can be marked for deletion.
    pub markable: bool,
    pub outcome: Outcome,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Plan {
    pub entries: Vec<Entry>,
    /// What to know beside the entries, one sentence each.
    pub notes: Vec<String>,
}

/// Reads a list: CSV with a header (`;`, `,` or tab), or the symbol table of STEP 7 (SDF: name, address, type, comment
/// in quotes, without a header).
pub fn read(text: &str) -> Result<List, String> {
    let text = text.trim_start_matches('\u{feff}');
    let head = text.lines().find(|l| !l.trim().is_empty()).ok_or_else(|| tr("The list is empty").to_string())?;
    let sep = [';', '\t', ','].into_iter().max_by_key(|c| head.matches(*c).count()).unwrap_or(';');
    let mut rows = cells(text, sep).into_iter();
    let first = rows.next().unwrap_or_default();
    let titles: Vec<String> = first.iter().map(|c| c.to_lowercase()).collect();
    let find = |names: &[&str]| titles.iter().position(|t| names.contains(&t.as_str()));
    let columns = match find(&["logical address", "address", "adresse", "operand", "dirección"]) {
        Some(address) => [find(&["name", "symbol", "symbolic address"]), Some(address), find(&["comment", "kommentar", "commentaire", "comentario"])],
        // STEP 7 writes no header: the second of its four fields is the address.
        None if first.len() == 4 && key(&first[1]).is_some() => {
            let row = |c: Vec<String>| Row { name: c[0].clone(), address: c[1].clone(), comment: c[3].clone() };
            return Ok(List { rows: std::iter::once(first).chain(rows).filter(|c| c.len() == 4).map(row).collect(), unread: Vec::new() });
        }
        None => return Err(tr("The list has no column for the address").to_string()),
    };
    let cell = |row: &[String], i: Option<usize>| i.and_then(|i| row.get(i)).cloned().unwrap_or_default();
    let unread = first.iter().enumerate().filter(|(i, t)| !t.is_empty() && !columns.contains(&Some(*i))).map(|(_, t)| t.clone()).collect();
    let rows = rows.map(|r| Row { name: cell(&r, columns[0]), address: cell(&r, columns[1]), comment: cell(&r, columns[2]) });
    Ok(List { rows: rows.filter(|r| *r != Row::default()).collect(), unread })
}

/// The trimmed cells of the rows of a CSV text that are not blank; a cell in quotes may hold the separator, a line
/// break and doubled quotes.
fn cells(text: &str, sep: char) -> Vec<Vec<String>> {
    let (mut rows, mut row, mut cell, mut quoted) = (Vec::new(), Vec::new(), String::new(), false);
    let mut chars = text.chars().chain(['\n']).peekable();
    while let Some(c) = chars.next() {
        match c {
            '"' if quoted && chars.peek() == Some(&'"') => cell.extend(chars.next()),
            '"' if quoted || cell.trim().is_empty() => quoted = !quoted,
            '\n' if !quoted => {
                row.push(std::mem::take(&mut cell).trim().to_string());
                let done = std::mem::take(&mut row);
                if done.iter().any(|c| !c.is_empty()) {
                    rows.push(done);
                }
            }
            c if c == sep && !quoted => row.push(std::mem::take(&mut cell).trim().to_string()),
            c => cell.push(c),
        }
    }
    rows
}

/// An address without what programs write differently: `%`, blanks, the case and German letters (`E 0.0`, `%I0.0`).
fn plain(text: &str) -> String {
    text.chars().filter(|c| !c.is_whitespace()).collect::<String>().trim_start_matches('%').to_ascii_uppercase()
}

/// The place in the process image an address names; none for a text that is no address.
fn key(text: &str) -> Option<String> {
    let text = plain(text);
    if let Some(a) = parse_address(&text) {
        let letter = if a.input { 'I' } else { 'Q' };
        return Some(a.slot.map_or_else(|| format!("{letter}{}.{}", a.byte, a.bit), |_| text.clone()));
    }
    let (prefix, byte) = parse_word_address(&text)?;
    let letter = match prefix.chars().next() {
        Some('E') if prefix.len() == 2 => "I",
        Some('A') if prefix.len() == 2 => "Q",
        _ => &prefix[..1],
    };
    Some(format!("{letter}{}{byte}", &prefix[1..]))
}

/// The points a list can name: those of the cards of `station` and its remote stations, or of all, that have a direction, with the names
/// exports give them.
struct Points {
    list: Vec<Point>,
    names: Vec<BTreeSet<String>>,
    keys: Vec<String>,
}

impl Points {
    fn of(prj: &Project, nl: &Netlist, station: Option<u64>) -> Points {
        // The point under the name a list exported for the project, or for TIA Portal, has for it.
        let mut names: HashMap<(u64, Option<usize>), BTreeSet<String>> = HashMap::new();
        for charset in [identifier(), tia_charset()] {
            for (name, p) in tags_in(prj, nl, &charset).0 {
                names.entry((p.id, p.channel_index)).or_default().insert(name.to_lowercase());
            }
        }
        let list: Vec<Point> = super::points(prj, nl).into_iter().filter(|p| p.direction.is_some() && plc_hw::on_station(prj, &p.card, station)).collect();
        let names = list.iter().map(|p| {
            let mut own = names.remove(&(p.id, p.channel_index)).unwrap_or_default();
            own.extend(Some(p.symbolic.trim().to_lowercase()).filter(|n| !n.is_empty()));
            own
        }).collect();
        let mut taken = BTreeSet::new();
        let keys = list.iter().map(|p| {
            let at = if p.address.trim().is_empty() { format!("{}:{}", p.card, p.terminal) } else { format!("{} {}", p.card, p.address.trim()) };
            let free = std::iter::once(at.clone()).chain((2..).map(|n| format!("{at} ({n})"))).find(|k| !taken.contains(k)).unwrap_or_default();
            taken.insert(free.clone());
            free
        }).collect();
        Points { list, names, keys }
    }

    /// The point `row` is about, or why there is none.
    fn find(&self, prj: &Project, row: &Row, by: MatchBy) -> Result<usize, String> {
        let found: Vec<usize> = match by {
            MatchBy::Name => {
                let name = row.name.to_lowercase();
                self.positions(|i| self.names[i].contains(&name))
            }
            MatchBy::Address => {
                // As the station writes it first: `I1.2` may be another point in the built-in format.
                let shown = self.positions(|i| plain(&self.list[i].address) == plain(&row.address));
                let at = key(&row.address);
                if shown.is_empty() { self.positions(|i| at.is_some() && key(&standard(prj, &self.list[i])) == at) } else { shown }
            }
        };
        match found[..] {
            [i] => Ok(i),
            [] => Err(tr("No point of the project has it").to_string()),
            // The comments of an exported list begin with the card.
            _ => {
                let mut of_card = found.iter().copied().filter(|&i| row.comment.strip_prefix(&self.list[i].card).is_some_and(|r| r.is_empty() || r.starts_with(' ')));
                match (of_card.next(), of_card.next()) {
                    (Some(i), None) => Ok(i),
                    _ => Err(tr_fmt!("{} points of the project have it: choose a station", found.len())),
                }
            }
        }
    }

    fn positions(&self, is: impl Fn(usize) -> bool) -> Vec<usize> {
        (0..self.list.len()).filter(|&i| is(i)).collect()
    }
}

/// What taking over `list` changes in the points of `station` (none: of all stations).
pub fn plan(prj: &Project, nl: &Netlist, list: &List, by: MatchBy, station: Option<u64>) -> Plan {
    let points = Points::of(prj, nl, station);
    let mut out = Plan::default();
    let mut named = vec![false; points.list.len()];
    // The addresses after the import, by address space.
    let mut after: Vec<String> = points.list.iter().map(|p| p.address.clone()).collect();
    for row in &list.rows {
        let says = if by == MatchBy::Name { &row.name } else { &row.address };
        if says.is_empty() {
            continue;
        }
        let refused = |symbol: Option<u64>, why: String| Entry { key: says.clone(), symbol, markable: false, outcome: Outcome::Refused(why) };
        let i = match points.find(prj, row, by) {
            Ok(i) => i,
            Err(why) => {
                out.entries.push(refused(None, why));
                continue;
            }
        };
        let p = &points.list[i];
        if std::mem::replace(&mut named[i], true) {
            out.entries.push(refused(Some(p.id), tr_fmt!("Another row of the list is about the point {} already", points.keys[i])));
            continue;
        }
        let address = match by {
            MatchBy::Name if !row.address.is_empty() => match new_address(prj, p, &row.address) {
                Ok(a) => a,
                Err(why) => {
                    out.entries.push(refused(Some(p.id), why));
                    continue;
                }
            },
            _ => p.address.clone(),
        };
        after[i].clone_from(&address);
        // A name the export made up from the text or the address is none anybody gave.
        let name = if by == MatchBy::Name || row.name.is_empty() || points.names[i].contains(&row.name.to_lowercase()) { &p.symbolic } else { &row.name };
        let text = if row.comment.is_empty() || row.comment == tag_comment(p) { p.function_text.as_str() } else { row.comment.strip_prefix(&format!("{} ", p.card)).unwrap_or(&row.comment) };
        let was = [p.address.clone(), p.symbolic.clone(), p.function_text.clone()];
        let new = [address, name.clone(), text.to_string()];
        let outcome = if was == new { Outcome::Unchanged } else { Outcome::Change { before: was, after: new } };
        out.entries.push(Entry { key: points.keys[i].clone(), symbol: Some(p.id), markable: p.channel_index.is_none(), outcome });
    }
    for (i, p) in points.list.iter().enumerate().filter(|(i, p)| !named[*i] && key(&standard(prj, p)).is_some()) {
        out.entries.push(Entry { key: points.keys[i].clone(), symbol: Some(p.id), markable: p.channel_index.is_none(), outcome: Outcome::Missing });
    }
    out.notes = twice(prj, &points, &after);
    out
}

/// The address `text` of a list as the station of the point writes it; refused where the point cannot have it.
fn new_address(prj: &Project, p: &Point, text: &str) -> Result<String, String> {
    let read = plc_hw::standard(prj, &p.card, text.trim());
    let Some(at) = key(&read) else { return Err(tr_fmt!("{} is no address", text)) };
    if key(&standard(prj, p)).as_ref() == Some(&at) {
        return Ok(p.address.clone());
    }
    // Rockwell addresses count from the slot: they are no others' and those have no other.
    let by_slot = at.starts_with("LOCAL:");
    let digital = parse_address(&at).is_some();
    let input = if by_slot { at.split(':').nth(2).is_some_and(|r| r.starts_with('I')) } else { at.starts_with('I') };
    if digital == p.analog_type.is_some() || input != p.input || by_slot != (plc_hw::scheme_of(prj, &p.card) == Scheme::Rockwell) {
        return Err(tr_fmt!("The point {} of card {} cannot have the address {}", p.terminal, p.card, text));
    }
    Ok(if by_slot { text.trim().into() } else { plc_hw::schemes::shown(prj, &p.card, &at) })
}

/// The addresses that points moved by the list have together with another point.
fn twice(prj: &Project, points: &Points, after: &[String]) -> Vec<String> {
    let mut by = BTreeMap::<_, Vec<usize>>::new();
    for (i, a) in after.iter().enumerate().filter(|(_, a)| !a.trim().is_empty()) {
        let card = &points.list[i].card;
        by.entry((plc_hw::card_domain(prj, card), address_key(&plc_hw::standard(prj, card, a)))).or_default().push(i);
    }
    by.into_values().filter(|v| v.len() > 1 && v.iter().any(|&i| after[i] != points.list[i].address))
        .map(|v| tr_fmt!("Address {} would be used {} times", after[v[0]], v.len())).collect()
}

/// Takes over the new addresses, names and texts (none: it stays) of the points `chosen` by the keys of their entries.
/// Returns the number of changed points.
pub fn apply(prj: &mut Project, nl: &Netlist, station: Option<u64>, chosen: &[(String, [Option<String>; 3])]) -> Result<usize, String> {
    let points = Points::of(prj, nl, station);
    let mut n = 0;
    for (key, [address, name, text]) in chosen {
        let p = points.keys.iter().position(|k| k == key).map(|i| &points.list[i]).ok_or_else(|| tr_fmt!("No PLC point {}", key))?;
        let s = &prj.pages[p.page].symbols[p.sym];
        // What stays is written as it is stored: a point shows its text on one line.
        let kept = p.channel_index.map_or_else(|| prj.function_of(s).function_text.clone(), |i| super::channels::value(s, "comment", i));
        n += usize::from(edit_point(prj, p, address.as_ref().unwrap_or(&p.address), name.as_ref().unwrap_or(&p.symbolic), text.as_ref().unwrap_or(&kept))?);
    }
    Ok(n)
}

#[cfg(test)]
mod tests;
