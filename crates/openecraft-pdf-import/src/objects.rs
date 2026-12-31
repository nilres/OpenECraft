//! Finds the objects of a PDF file by its cross-reference tables, so that objects replaced or deleted
//! by later changes do not come back; files without a usable table are searched for objects.

use openecraft_i18n::tr;
use openecraft_scan::pdf::{object_after, packed, Dict, File, Lexer, Obj};
use std::collections::{HashMap, HashSet};

#[derive(Clone, Copy)]
enum Place {
    Free,
    At(usize),
    /// In the object stream of this number.
    Packed(u32),
}

/// A reader from a place on; one behind the end of the file reads nothing.
fn reader(s: &[u8], at: usize) -> Lexer<'_> {
    Lexer::new(s, at.min(s.len()))
}

/// `n g obj` at a place: the object's number and where its definition goes on.
fn head(s: &[u8], at: usize) -> Option<(u32, usize)> {
    let mut lx = reader(s, at);
    lx.skip();
    let n = std::str::from_utf8(lx.word()).ok()?.parse().ok()?;
    lx.skip();
    lx.word();
    lx.skip();
    s.get(lx.at..lx.at + 3).filter(|w| w == b"obj").map(|_| (n, lx.at + 3))
}

fn number(d: &Dict, k: &str) -> Option<usize> {
    d.get(k).and_then(Obj::num).filter(|v| *v >= 0.0).map(|v| v as usize)
}

/// One table, or stream of the same meaning, and the dictionary with it.
fn section(s: &[u8], at: usize, places: &mut HashMap<u32, Place>) -> Option<Dict> {
    let mut lx = reader(s, at);
    lx.skip();
    if !s.get(lx.at..).is_some_and(|r| r.starts_with(b"xref")) {
        let (n, start) = head(s, at)?;
        let (o, _) = object_after(s, start, &|_| None)?;
        let d = o.dict()?.clone();
        let mut one = File::default();
        one.objects.insert(n, o);
        let data = one.decoded(&one.objects[&n]).ok()?;
        let Some(Obj::Array(w)) = d.get("W") else { return None };
        let w: Vec<usize> = w.iter().filter_map(Obj::num).map(|v| v as usize).collect();
        let [a, b, c] = w[..] else { return None };
        let index: Vec<usize> = match d.get("Index") {
            Some(Obj::Array(v)) => v.iter().filter_map(Obj::num).map(|v| v as usize).collect(),
            _ => vec![0, number(&d, "Size")?],
        };
        let value = |b: &[u8]| b.iter().fold(0usize, |v, b| v << 8 | usize::from(*b));
        let mut rows = data.chunks_exact(a.saturating_add(b).saturating_add(c).max(1));
        for part in index.chunks_exact(2) {
            for n in part[0]..part[0].saturating_add(part[1]) {
                let Some(row) = rows.next() else { break };
                let place = match if a == 0 { 1 } else { value(&row[..a]) } {
                    0 => Place::Free,
                    1 => Place::At(value(&row[a..a + b])),
                    2 => Place::Packed(value(&row[a..a + b]) as u32),
                    _ => continue,
                };
                places.entry(n as u32).or_insert(place);
            }
        }
        return Some(d);
    }
    lx.at += 4;
    loop {
        lx.skip();
        let w = lx.word();
        if w == b"trailer" {
            return lx.obj(0)?.dict().cloned();
        }
        let first: u32 = std::str::from_utf8(w).ok()?.parse().ok()?;
        lx.skip();
        let count: u32 = std::str::from_utf8(lx.word()).ok()?.parse().ok()?;
        for n in first..first.checked_add(count)? {
            lx.skip();
            let at = std::str::from_utf8(lx.word()).ok()?.parse().ok()?;
            lx.skip();
            lx.word();
            lx.skip();
            let place = match lx.word() {
                b"n" => Place::At(at),
                b"f" => Place::Free,
                _ => return None,
            };
            places.entry(n).or_insert(place);
        }
    }
}

/// The objects by the tables, newest first, and the dictionary at the end of the file.
fn by_table(s: &[u8]) -> Option<(File, Dict)> {
    let last = s.windows(9).rposition(|w| w == b"startxref")?;
    let mut lx = Lexer::new(s, last + 9);
    // Some files begin with something else, which the places do not count.
    let shift = s.windows(5).take(1024).position(|w| w == b"%PDF-").unwrap_or(0);
    let mut open = vec![lx.obj(0)?.num()? as usize];
    let (mut places, mut seen, mut trailer) = (HashMap::new(), HashSet::new(), None);
    while let Some(at) = open.pop() {
        if at >= s.len() || !seen.insert(at) {
            continue;
        }
        let d = section(s, at, &mut places).or_else(|| section(s, at.saturating_add(shift), &mut places))?;
        open.extend(number(&d, "Prev"));
        open.extend(number(&d, "XRefStm"));
        trailer.get_or_insert(d);
    }
    let trailer = trailer?;
    if trailer.contains_key("Encrypt") {
        return Some((File::default(), trailer));
    }
    let start = |n: u32, at: usize| [at, at.saturating_add(shift)].into_iter().find_map(|at| head(s, at).filter(|h| h.0 == n)).map(|h| h.1);
    let length = |n: u32| match places.get(&n) {
        Some(Place::At(at)) => start(n, *at).and_then(|k| Lexer::new(s, k).obj(0)).and_then(|o| o.num()),
        _ => None,
    };
    let mut file = File::default();
    let mut streams: Vec<u32> = Vec::new();
    for (&n, place) in &places {
        match place {
            Place::Free => {}
            Place::At(at) => {
                if let Some((o, _)) = start(n, *at).and_then(|k| object_after(s, k, &length)) {
                    file.objects.insert(n, o);
                }
            }
            Place::Packed(stream) => streams.push(*stream),
        }
    }
    streams.sort_unstable();
    streams.dedup();
    for stream in streams {
        let Some(o) = file.objects.get(&stream) else { continue };
        let Some(objects) = o.dict().and_then(|d| Some(packed(d, &file.decoded(o).ok()?))) else { continue };
        for (n, o) in objects {
            if matches!(places.get(&n), Some(Place::Packed(s)) if *s == stream) {
                file.objects.insert(n, o);
            }
        }
    }
    Some((file, trailer))
}

/// The pages can be reached from the dictionary at the end of the file.
fn usable(file: &File, trailer: &Dict) -> bool {
    file.key(trailer, "Root").dict().and_then(|r| file.key(r, "Pages").dict()).is_some_and(|p| p.contains_key("Kids"))
}

/// The objects of a file and the dictionary at its end.
pub fn read(s: &[u8]) -> Result<(File, Dict), String> {
    if let Some((file, trailer)) = by_table(s) {
        if trailer.contains_key("Encrypt") {
            return Err(tr("Encrypted PDF files cannot be read").to_string());
        }
        if usable(&file, &trailer) {
            return Ok((file, trailer));
        }
    }
    let file = File::parse(s)?;
    let mut at = s.len();
    while let Some(k) = s[..at].windows(7).rposition(|w| w == b"trailer") {
        if let Some(Obj::Dict(d)) = Lexer::new(s, k + 7).obj(0) {
            if usable(&file, &d) {
                return Ok((file, d));
            }
        }
        at = k;
    }
    // Without a usable one, the newest object that names the pages.
    let mut numbers: Vec<u32> = file.objects.keys().copied().collect();
    numbers.sort_unstable();
    for n in numbers.into_iter().rev() {
        let d = match file.objects[&n].dict() {
            Some(d) if d.contains_key("Root") => d.clone(),
            Some(d) if file.key(d, "Type").name() == Some("Catalog") => Dict::from([("Root".to_string(), Obj::Ref(n))]),
            _ => continue,
        };
        if usable(&file, &d) {
            return Ok((file, d));
        }
    }
    Err(tr("The PDF file has no pages").to_string())
}

#[cfg(test)]
mod tests;
