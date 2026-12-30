//! Reads the title block of files without bookmarks: number, title, function and place of the sheets.
//!
//! QElectroTech prints each cell of its title block as one text `name: value`, the name in the
//! language of the program. In other title blocks a value is taken only when it is the only one that
//! may be meant.

use crate::page::{Document, Page, Text};
use crate::tags;
use std::collections::{BTreeMap, BTreeSet, HashMap};

/// A cell beside or below its name, and how exact titles begin at one place.
const BESIDE: f64 = 10.0;
const CELL: f64 = 1.5;
const QET_CELLS: usize = 3;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Title {
    pub number: String,
    pub title: String,
    pub function: String,
    pub place: String,
    pub author: String,
    pub date: String,
    pub file: String,
    /// Where the title stands.
    at: Option<[i64; 2]>,
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Cell {
    Author,
    File,
    Date,
    Sheet,
}

fn cell(name: &str) -> Option<Cell> {
    Some(match name.trim().to_lowercase().as_str() {
        "autor" | "author" | "auteur" | "autore" => Cell::Author,
        "fisier" | "fişier" | "fișier" | "file" | "fichier" | "datei" | "archivo" | "bestand" | "plik" | "arquivo" => Cell::File,
        "data" | "date" | "datum" | "fecha" => Cell::Date,
        "pagina" | "página" | "folio" | "page" | "seite" | "blatt" | "strona" | "feuille" | "foglio" | "hoja" => Cell::Sheet,
        _ => return None,
    })
}

fn is_sheet_word(s: &str) -> bool {
    matches!(s.trim().to_lowercase().trim_end_matches(['.', ':']), "blatt" | "seite" | "page" | "sheet" | "folio" | "bl" | "pagina" | "feuille" | "foglio" | "hoja")
}

fn low(page: &Page) -> Vec<&Text> {
    page.texts.iter().filter(|t| !t.text.trim().is_empty() && t.angle.abs() < 0.5 && t.at[1] >= page.height - tags::TITLE_BLOCK).collect()
}

fn digits(s: &str) -> usize {
    s.len() - s.trim_start_matches(|c: char| c.is_ascii_digit()).len()
}

/// `12`, `1.2`, `12a`
fn is_number(s: &str) -> bool {
    let n = digits(s);
    let mut rest = &s[n..];
    if let Some(r) = rest.strip_prefix('.').filter(|r| digits(r) > 0) {
        rest = &r[digits(r)..];
    }
    n > 0 && (rest.is_empty() || rest.len() == 1 && rest.as_bytes()[0].is_ascii_lowercase())
}

/// `S1 Control` is the place `S1` and the title `Control`.
fn split_place(s: &str) -> Option<(&str, &str)> {
    let (place, title) = s.split_once(char::is_whitespace)?;
    let rest = place.trim_start_matches(|c: char| c.is_ascii_uppercase());
    let numbers = !rest.is_empty() && rest.split('.').all(|p| !p.is_empty() && digits(p) == p.len());
    (rest.len() < place.len() && numbers && !title.trim().is_empty()).then(|| (place, title.trim()))
}

impl Title {
    fn set(&mut self, s: &str) {
        match split_place(s) {
            Some((place, title)) => (self.place, self.title) = (place.to_string(), title.to_string()),
            None => self.title = s.to_string(),
        }
    }
}

fn qet(page: &Page) -> Option<Title> {
    let mut cells: BTreeMap<Cell, (String, &Text)> = BTreeMap::new();
    let mut free = Vec::new();
    for t in low(page) {
        match t.text.split_once(':').and_then(|(n, v)| Some((cell(n)?, v.trim()))) {
            Some((c, v)) => {
                if cells.insert(c, (v.to_string(), t)).is_some() {
                    return None;
                }
            }
            None => free.push(t),
        }
    }
    if cells.len() < QET_CELLS {
        return None;
    }
    let value = |c| cells.get(&c).map(|v| v.0.clone()).filter(|v| v.to_lowercase() != "null").unwrap_or_default();
    let mut out = Title { author: value(Cell::Author), date: value(Cell::Date), file: value(Cell::File), ..Title::default() };
    if let Some((a, b)) = cells.get(&Cell::Sheet).and_then(|v| v.0.split_once('/')) {
        let (a, b) = (a.trim(), b.trim());
        if is_number(a) && !a.contains('.') && !b.is_empty() && digits(b) == b.len() {
            out.number = a.to_string();
        }
    }
    let all: Vec<&Text> = cells.values().map(|v| v.1).collect();
    let span = |f: fn(&Text) -> f64| all.iter().map(|t| f(t)).fold((f64::MAX, f64::MIN), |s, v| (s.0.min(v), s.1.max(v)));
    let ((x0, x1), (y0, _), (_, y1)) = (span(|t| t.at[0]), span(|t| t.at[1] - t.size), span(|t| t.at[1]));
    let mut middle = free.iter().filter(|t| x0 < t.at[0] && t.at[0] < x1 && y0 <= t.at[1] && t.at[1] <= y1 + 0.5 && t.text.trim().chars().count() > 1);
    if let (Some(t), None) = (middle.next(), middle.next()) {
        out.set(t.text.trim());
    }
    Some(out)
}

/// `common`: texts on many sheets. `place`: where the titles of the file begin.
fn other(page: &Page, common: &BTreeSet<String>, place: Option<[i64; 2]>) -> Title {
    let mut out = Title::default();
    let low = low(page);
    let numbers: Vec<&&Text> = low.iter().filter(|t| is_number(t.text.trim())).collect();
    let names: Vec<&&Text> = low.iter().filter(|t| is_sheet_word(&t.text)).collect();
    let of = |f: &dyn Fn(&Text, &Text) -> bool| numbers.iter().filter(|t| names.iter().any(|n| f(n, t))).map(|t| t.text.trim()).collect::<BTreeSet<_>>();
    let mut found = of(&|n, t| (0.0..=BESIDE + n.text.chars().count() as f64 * n.size).contains(&(t.at[0] - n.at[0])) && (t.at[1] - n.at[1]).abs() <= n.size);
    if names.is_empty() {
        found = numbers.iter().map(|t| t.text.trim()).filter(|s| !common.contains(*s)).collect();
    } else if found.is_empty() {
        found = of(&|n, t| t.at[1] > n.at[1] && t.at[1] - n.at[1] <= BESIDE + t.size && (t.at[0] - n.at[0]).abs() <= BESIDE);
    }
    if found.len() == 1 {
        out.number = found.pop_first().unwrap_or_default().to_string();
    }
    if let Some(p) = place {
        let mut there: Vec<&&Text> = low.iter().filter(|t| (0..2).all(|k| (t.at[k] - p[k] as f64).abs() <= CELL) && !common.contains(t.text.trim())).collect();
        there.sort_by(|a, b| a.at[1].total_cmp(&b.at[1]));
        if !there.is_empty() {
            out.set(&there.iter().map(|t| t.text.trim()).collect::<Vec<_>>().join(" "));
        }
        return out;
    }
    let words = low.iter().filter(|t| {
        let s = t.text.trim();
        s.chars().count() > 3 && !s.chars().all(|c| c.is_ascii_digit() || "./:-".contains(c)) && !common.contains(s) && !s.starts_with(['=', '+', '-', '&', '<'])
    });
    let mut words: Vec<((i64, usize), &&Text)> = words.map(|t| (((t.size * 100.0).round() as i64, t.text.trim().chars().count()), t)).collect();
    words.sort_by_key(|w| std::cmp::Reverse(w.0));
    if let Some((_, t)) = words.first().filter(|w| words.get(1).is_none_or(|v| v.0 != w.0)) {
        out.set(t.text.trim());
        out.at = Some(t.at.map(|v| v.round_ties_even() as i64));
    }
    out
}

/// The title blocks of the pages; none for a file with bookmarks, which say it better.
pub fn read(doc: &Document) -> Vec<Title> {
    if !doc.bookmarks.is_empty() {
        return vec![Title::default(); doc.pages.len()];
    }
    let drawn = |p: &&Page| !p.scan;
    let mut count: HashMap<String, usize> = HashMap::new();
    for page in doc.pages.iter().filter(drawn) {
        for s in low(page).iter().map(|t| t.text.trim().to_string()).collect::<BTreeSet<_>>() {
            *count.entry(s).or_default() += 1;
        }
    }
    let many = (doc.pages.iter().filter(drawn).count() / 3).max(2);
    let common: BTreeSet<String> = count.into_iter().filter(|c| c.1 > many).map(|c| c.0).collect();
    let mut from_qet = Vec::new();
    let mut out: Vec<Title> = doc.pages.iter().map(|p| {
        let q = qet(p).filter(|_| !p.scan);
        from_qet.push(q.is_some());
        q.unwrap_or_else(|| if p.scan { Title::default() } else { other(p, &common, None) })
    }).collect();
    // Where most titles begin is the cell of the title: only what stands there is one.
    let mut places: Vec<([i64; 2], usize)> = Vec::new();
    for at in out.iter().filter_map(|t| t.at) {
        match places.iter_mut().find(|p| p.0 == at) {
            Some(p) => p.1 += 1,
            None => places.push((at, 1)),
        }
    }
    let best = places.iter().map(|p| p.1).max().unwrap_or(0);
    if let Some(&(place, _)) = places.iter().find(|p| p.1 == best && best >= (places.len() / 2).max(2)) {
        for (k, p) in doc.pages.iter().enumerate().filter(|(k, p)| !p.scan && !from_qet[*k]) {
            out[k] = other(p, &common, Some(place));
        }
    }
    for (t, p) in out.iter_mut().zip(&doc.pages).filter(|(_, p)| !p.scan) {
        t.function = tags::sheet_function(p).trim_start_matches('=').to_string();
        let places: BTreeSet<&str> = low(p).iter().map(|t| t.text.trim()).filter(|s| tags::is_place(s)).collect();
        if let (true, 1, Some(place)) = (t.place.is_empty(), places.len(), places.first()) {
            t.place = place[1..].to_string();
        }
    }
    out
}

#[cfg(test)]
mod tests;
