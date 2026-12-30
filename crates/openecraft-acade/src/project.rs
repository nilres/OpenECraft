//! The project file (`.wdp`) and the files beside it.

use crate::drawing::Drawing;
use encoding_rs::Encoding;
use std::collections::{BTreeMap, BTreeSet, HashMap};

/// A drawing the project file names, with the lines of its description.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Entry {
    pub path: String,
    pub description: Vec<String>,
}

/// The drawings of a project file in its order. The lines before a drawing that begin with `=` describe it.
pub fn drawings(text: &str) -> Vec<Entry> {
    let (mut out, mut description) = (Vec::new(), Vec::new());
    for line in text.lines().map(str::trim) {
        if let Some(rest) = line.strip_prefix('=') {
            description.push(rest.trim_start_matches('=').to_owned());
        } else if line.to_lowercase().ends_with(".dwg") && !["*[", "?[", "+["].iter().any(|p| line.starts_with(p)) {
            out.push(Entry { path: line.replace('\\', "/"), description: std::mem::take(&mut description) });
        }
    }
    out
}

fn parts(path: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for part in path.replace('\\', "/").to_lowercase().split('/').filter(|p| !matches!(*p, "" | ".")) {
        if part == ".." && out.last().is_some_and(|l| l != "..") {
            out.pop();
        } else {
            out.push(part.to_owned());
        }
    }
    out
}

/// Which file each drawing of a project file is, or why it is none. First its path from the project file; else, for
/// the path of another computer, the file whose path ends most like it, if that is one only and no other line's.
pub fn assign(project: &str, entries: &[Entry], files: &[String]) -> Vec<Result<String, String>> {
    let places: Vec<Vec<String>> = files.iter().map(|f| parts(f)).collect();
    let folder = project.replace('\\', "/").rsplit_once('/').map_or(String::new(), |(f, _)| f.to_owned());
    let whole: Vec<Option<usize>> = entries.iter().map(|e| {
        let wanted = parts(&format!("{folder}/{}", e.path));
        let mut found = (0..files.len()).filter(|&i| places[i] == wanted);
        found.next().filter(|_| found.next().is_none())
    }).collect();
    let near: Vec<Result<usize, String>> = entries.iter().zip(&whole).map(|(e, known)| {
        if let Some(i) = known {
            return Ok(*i);
        }
        let wanted = parts(&e.path);
        let alike = |i: usize| places[i].iter().rev().zip(wanted.iter().rev()).take_while(|(a, b)| a == b).count();
        let free: Vec<usize> = (0..files.len()).filter(|i| !whole.contains(&Some(*i))).collect();
        let best = free.iter().map(|&i| alike(i)).max().filter(|&n| n > 0).ok_or("drawing of the project file that is not in the archive")?;
        match free.iter().filter(|&&i| alike(i) == best).collect::<Vec<_>>()[..] {
            [one] => Ok(*one),
            _ => Err("drawing of the project file with several files of its name: its description and place are not known".to_owned()),
        }
    }).collect();
    near.iter().enumerate().map(|(i, found)| {
        let file = found.clone()?;
        let other = (0..entries.len()).any(|k| k != i && whole[i].is_none() && near[k] == Ok(file) && parts(&entries[k].path) != parts(&entries[i].path));
        if other { Err("file that fits several drawings of the project file".to_owned()) } else { Ok(files[file].clone()) }
    }).collect()
}

fn lines_with<'a>(text: &'a str, prefix: &str) -> impl Iterator<Item = (u32, &'a str)> + 'a {
    let prefix = prefix.to_uppercase();
    text.lines().filter_map(move |line| {
        let line = line.trim();
        let rest = line.get(..prefix.len()).filter(|p| p.eq_ignore_ascii_case(&prefix)).map(|_| &line[prefix.len()..])?;
        let end = rest.find(|c: char| !c.is_ascii_digit())?;
        let value = rest[end..].trim_start().strip_prefix([']', '='])?.trim();
        Some((rest[..end].parse().ok()?, value)).filter(|(_, v)| !v.is_empty())
    })
}

/// `*[3]Value`: the lines of the project description.
pub fn values(text: &str) -> BTreeMap<u32, String> {
    lines_with(text, "*[").map(|(n, v)| (n, v.to_owned())).collect()
}

/// `LINE3=Name`: what they are called.
pub fn titles(text: &str) -> BTreeMap<u32, String> {
    lines_with(text, "LINE").map(|(n, v)| (n, v.to_owned())).collect()
}

/// Which attribute of which title block shows which line: patterns of block names and attribute = line.
pub fn title_block(text: &str) -> Vec<(Vec<String>, BTreeMap<String, u32>)> {
    let mut out: Vec<(Vec<String>, BTreeMap<String, u32>)> = Vec::new();
    for line in text.lines() {
        let Some((key, value)) = line.split(';').next().and_then(|l| l.split_once('=')) else { continue };
        let (key, value) = (key.trim().to_uppercase(), value.trim().to_uppercase());
        if key == "BLOCK" {
            out.push((value.split(',').map(|v| v.trim().to_owned()).filter(|v| !v.is_empty()).collect(), BTreeMap::new()));
        } else if let (Some(block), Some(line)) = (out.last_mut(), value.strip_prefix("LINE").and_then(|n| n.parse().ok())) {
            block.1.insert(key, line);
        }
    }
    out
}

/// A text without a mark of its encoding, read as `encoding`; `None` where it is none.
fn decode(bytes: &[u8], encoding: &'static Encoding) -> Option<String> {
    let text = encoding.decode_without_bom_handling_and_without_replacement(bytes)?;
    (!text.chars().any(|c| ('\u{80}'..'\u{a0}').contains(&c))).then(|| text.into_owned())
}

/// How the files of a project are encoded.
pub struct Encoded {
    /// Of those without a mark.
    found: Option<&'static Encoding>,
    /// Nothing in the drawings says it.
    pub open: bool,
}

impl Encoded {
    /// The encoding in which texts of the project file are found in its drawings, which hold theirs in Unicode.
    pub fn find(project: &[u8], drawings: &[&Drawing]) -> Encoded {
        if project.is_ascii() || Encoding::for_bom(project).is_some() {
            return Encoded { found: None, open: false };
        }
        let texts: BTreeSet<String> = drawings.iter().flat_map(|d| d.texts()).filter(|t| !t.is_ascii()).collect();
        let lines: Vec<&[u8]> = project.split(|b| matches!(b, b'\r' | b'\n')).filter(|l| !l.is_ascii()).collect();
        let candidates = [encoding_rs::WINDOWS_1252, encoding_rs::SHIFT_JIS, encoding_rs::GBK, encoding_rs::BIG5, encoding_rs::EUC_KR, encoding_rs::WINDOWS_1251, encoding_rs::WINDOWS_1250];
        let mut hits: Vec<(usize, &'static Encoding)> = candidates.iter().filter_map(|&encoding| {
            let read = lines.iter().map(|l| decode(l, encoding)).collect::<Option<Vec<String>>>()?;
            let found = |l: &String| {
                let value = l.rsplit(']').next().unwrap_or(l).trim_start_matches('=').trim();
                value.chars().count() >= 2 && texts.iter().any(|t| t.contains(value))
            };
            Some((read.iter().filter(|l| found(l)).count(), encoding))
        }).collect();
        hits.sort_by_key(|h| std::cmp::Reverse(h.0));
        let found = match hits[..] {
            [(n, e), ..] if n > 0 && hits.get(1).is_none_or(|second| second.0 < n) => Some(e),
            _ => None,
        };
        Encoded { found, open: found.is_none() }
    }

    pub fn text(&self, bytes: &[u8]) -> String {
        match Encoding::for_bom(bytes) {
            Some((encoding, _)) => encoding.decode(bytes).0.into_owned(),
            None => self.found.unwrap_or(encoding_rs::WINDOWS_1252).decode_without_bom_handling(bytes).0.into_owned(),
        }
    }
}

/// The file beside the project file with the first of `names` there is one of.
pub fn beside<'a>(files: &'a HashMap<String, Vec<u8>>, project: &str, names: &[String]) -> Option<(&'a str, &'a [u8])> {
    let folder = project.rfind(['/', '\\']).map_or("", |i| &project[..=i]).replace('\\', "/").to_lowercase();
    names.iter().find_map(|name| {
        let wanted = format!("{folder}{}", name.to_lowercase());
        files.iter().find(|(path, _)| path.replace('\\', "/").to_lowercase() == wanted).map(|(path, data)| (path.as_str(), data.as_slice()))
    })
}

/// A key that orders `2` before `10`.
pub fn natural(path: &str) -> Vec<(u8, u128, String)> {
    let mut out: Vec<(u8, u128, String)> = Vec::new();
    for c in path.to_lowercase().chars() {
        match (c.to_digit(10), out.last_mut()) {
            (Some(d), Some((0, n, _))) => *n = n.saturating_mul(10).saturating_add(u128::from(d)),
            (Some(d), _) => out.push((0, u128::from(d), String::new())),
            (None, Some((1, _, s))) => s.push(c),
            (None, _) => out.push((1, 0, c.to_string())),
        }
    }
    out
}
