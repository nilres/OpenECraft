//! The settings of a project (`Settings.xdb/Setting.eod`): texts below names with dots.

use crate::archive::Files;
use crate::eod::stated_length;
use std::collections::BTreeMap;

const PATH: &str = "settings.xdb/setting.eod";
/// Start of the properties of an object.
const START: [u8; 4] = [0xFF, 0xFF, 0x61, 0xEA];
/// The name of a setting and kinds of its value.
const NAME: [u8; 2] = [0xDF, 0xFF];
const VALUE: [u8; 2] = [0xE4, 0xFF];
const TEXT: [u8; 2] = [0xF2, 0xFF];
const TEXT_EMPTY: [u8; 2] = [0xF3, 0xFF];
const DEFAULT: [u8; 2] = [0xE7, 0xFF];
const SET: [u8; 2] = [0xE6, 0xFF];
const NUMBER: [u8; 2] = [0xF0, 0xFF];
const INTEGER: [u8; 2] = [0xEA, 0xFF];
/// Levels of names, at most.
const LEVELS: usize = 32;

/// Whether and how deep assemblies of parts are taken apart in the parts list.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Assemblies {
    /// `None`: the project does not tell.
    pub apart: Option<bool>,
    pub level: Option<u32>,
}

fn find(data: &[u8], what: &[u8], from: usize) -> Option<usize> {
    data.get(from..)?.windows(what.len()).position(|w| w == what).map(|i| from + i)
}

/// The text up to the next zero.
fn text(data: &[u8], from: usize) -> String {
    let rest = data.get(from..).unwrap_or_default();
    rest.iter().position(|&b| b == 0).map(|n| String::from_utf8_lossy(&rest[..n]).into_owned()).unwrap_or_default()
}

/// The settings by their name.
pub fn read(files: &Files, folder: &str) -> BTreeMap<String, String> {
    if let Some(export) = files.export() {
        return export.settings.clone();
    }
    let path = format!("{folder}{PATH}");
    let Some(data) = files.get(&path) else { return BTreeMap::new() };
    let starts: Vec<usize> = data.windows(4).enumerate().filter(|(_, w)| *w == START).map(|(i, _)| i).collect();
    if starts.is_empty() {
        return tree(data);
    }
    let length = stated_length(files, &path).filter(|&l| l > 5 && data.len().is_multiple_of(l));
    let mut out = BTreeMap::new();
    for (i, &start) in starts.iter().enumerate() {
        // A byte behind each record is 0 when it is deleted.
        if length.is_some_and(|l| data[start / l * l + l - 5] == 0) {
            continue;
        }
        let record = &data[start..starts.get(i + 1).copied().unwrap_or(data.len())];
        let Some(at) = find(record, &NAME, 0) else { continue };
        let name = text(record, at + 2);
        if name.is_empty() || !name.bytes().all(|b| (32..127).contains(&b)) {
            continue;
        }
        if let Some(value) = find(record, &TEXT, at + 2 + name.len()) {
            out.insert(name, text(record, value + 2));
        }
    }
    out
}

/// Projects of older versions: each record is a node with the id of the one above it.
fn tree(data: &[u8]) -> BTreeMap<String, String> {
    let id = |at: usize| u32::from_be_bytes([data[at], data[at + 1], data[at + 2], data[at + 3]]);
    let mut nodes: BTreeMap<u32, (u32, String, Option<String>)> = BTreeMap::new();
    let mut at = 0;
    while at + 18 <= data.len() {
        let letters = data[at + 17..].iter().take(16).take_while(|b| (0x20..0x7F).contains(*b)).count();
        if data[at] != 0x0A || data[at + 11] != 0 || data[at + 12] > 0x1F || letters == 0 {
            at += 1;
            continue;
        }
        let end = at + 17 + letters;
        let mut name = String::from_utf8_lossy(&data[at + 17..end]).into_owned();
        let mut value = None;
        if let Some(k) = data[end..data.len().min(end + 24)].windows(2).position(|w| w == [0xFF, 0xFF]) {
            let mut k = end + k + 2;
            if data[k..].starts_with(&NAME) {
                name = text(data, k + 2);
                k = find(data, &[0], k + 2).map_or(data.len(), |e| e + 1);
            }
            if data[k..].starts_with(&VALUE) {
                k += 8;
                let kind = data.get(k - 2..k).unwrap_or_default();
                if [TEXT, TEXT_EMPTY, DEFAULT].iter().any(|t| kind == t) {
                    value = Some(text(data, k));
                } else if let Some(n) = data.get(k..k + 8).filter(|_| kind == NUMBER) {
                    value = Some(format!("{:?}", f64::from_le_bytes([n[0], n[1], n[2], n[3], n[4], n[5], n[6], n[7]])));
                }
            }
        }
        nodes.entry(id(at + 1)).or_insert((id(at + 13), name, value));
        at = end;
    }
    let mut out = BTreeMap::new();
    for (above, name, value) in nodes.values() {
        let Some(value) = value else { continue };
        let (mut names, mut above) = (vec![name.as_str()], *above);
        while let Some((next, name, _)) = nodes.get(&above).filter(|_| names.len() <= LEVELS) {
            names.push(name);
            above = *next;
        }
        names.reverse();
        out.insert(names.join("."), value.clone());
    }
    out
}

/// The first language texts are shown in (`de_DE`).
pub fn language(settings: &BTreeMap<String, String>) -> Option<String> {
    let ok = |t: &str| matches!(t.as_bytes(), [a, b, b'_', c, d] if a.is_ascii_lowercase() && b.is_ascii_lowercase() && c.is_ascii_uppercase() && d.is_ascii_uppercase());
    settings.get("TRANSLATEGUI.DISPLAYED_LANGUAGES")?.split(';').map(str::trim).find(|t| ok(t)).map(String::from)
}

/// The setting of the parts list.
pub fn assemblies(files: &Files, folder: &str, settings: &BTreeMap<String, String>) -> Assemblies {
    let Some(data) = files.get(&format!("{folder}{PATH}")) else { return Assemblies::default() };
    if find(data, &START, 0).is_some() {
        let apart = settings.get("PartsListGui.DissectAssemblies").and_then(|v| match v.as_str() {
            "0" => Some(false),
            "1" => Some(true),
            _ => None,
        });
        let level = settings.get("PartsListGui.DissectAssembliesLevel").and_then(|v| v.parse().ok());
        return Assemblies { apart, level: level.filter(|_| apart.is_some()) };
    }
    // The first setting of this name is that of the parts list, the others belong to its forms.
    let value = |name: &[u8]| {
        let mut from = 0;
        while let Some(at) = find(data, name, from) {
            let k = at + name.len();
            if data[k..].starts_with(&VALUE) {
                return data.get(k + 6..);
            }
            from = at + 1;
        }
        None
    };
    let apart = value(b"DissectAssemblies\0").and_then(|v| match v {
        [a, b, c @ (b'0' | b'1'), ..] if [*a, *b] == SET => Some(*c == b'1'),
        [a, b, ..] if [*a, *b] == DEFAULT => Some(text(v, 2) == "1"),
        _ => None,
    });
    let level = value(b"DissectAssembliesLevel\0").filter(|v| v.starts_with(&INTEGER)).and_then(|v| Some(u32::from_le_bytes(v.get(2..6)?.try_into().ok()?)));
    Assemblies { apart, level }
}
