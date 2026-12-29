//! The names of the CNC programs of an enclosure, as the machine of each wants them
//! ([`Machine::program_name`]): a control may take short names or numbers only.

use super::machines::{self, Machine};
use crate::model::Project;
use crate::panel::Sheet;
use crate::production::{sheets, SheetExt};
use openecraft_i18n::{tr, tr_fmt};

/// The format of a machine without one of its own: `CAB1_plate`.
pub const DEFAULT: &str = "{enclosure}_{sheet}";
/// What a format may hold. A number takes a width: `{number:4}` is `0001`.
pub const PLACEHOLDERS: [&str; 6] = ["project", "revision", "enclosure", "sheet", "enclosure_number", "number"];
const WIDEST: usize = 8;

enum Piece<'a> {
    Text(&'a str),
    Value(&'a str, usize),
}

/// The pieces of a format.
fn parse(format: &str) -> Result<Vec<Piece<'_>>, String> {
    let list = || PLACEHOLDERS.map(|k| format!("{{{k}}}")).join(", ");
    let unknown = || tr_fmt!("{} has an unknown placeholder. Known are: {}", format, list());
    let mut v = Vec::new();
    let mut rest = format.trim();
    while let Some(i) = rest.find(['{', '}']) {
        let end = rest[i..].find('}').map(|n| i + n).filter(|n| *n > i).ok_or_else(unknown)?;
        let (key, width) = rest[i + 1..end].split_once(':').unwrap_or((&rest[i + 1..end], "0"));
        let width = width.parse::<usize>().ok().filter(|w| *w <= WIDEST && (*w == 0 || key.ends_with("number"))).ok_or_else(unknown)?;
        if !PLACEHOLDERS.contains(&key) {
            return Err(unknown());
        }
        v.extend([Piece::Text(&rest[..i]), Piece::Value(key, width)]);
        rest = &rest[end + 1..];
    }
    v.push(Piece::Text(rest));
    Ok(v)
}

/// Why the format of a machine cannot be used; none: [`DEFAULT`].
pub fn check(m: &Machine) -> Result<(), String> {
    if m.program_name.trim().is_empty() {
        return Ok(());
    }
    let pieces = parse(&m.program_name)?;
    let has = |keys: [&str; 2]| pieces.iter().any(|p| matches!(p, Piece::Value(k, _) if keys.contains(k)));
    if pieces.iter().any(|p| matches!(p, Piece::Text(t) if t.chars().any(|c| c.is_control() || "\\/:*?\"<>|".contains(c)))) {
        return Err(tr_fmt!("\"{}\" is not a file name", m.program_name.trim()));
    }
    if !has(["sheet", "number"]) || !has(["enclosure", "enclosure_number"]) {
        return Err(tr("Two programs would get the same name: it needs {enclosure} or {enclosure_number}, and {sheet} or {number}").to_string());
    }
    Ok(())
}

/// The name of a sheet in the names of the files; none: the copper bars.
fn key(prj: &Project, enc: usize, sheet: Option<Sheet>) -> String {
    sheet.map_or_else(|| "bars".into(), |s| s.key(&prj.layout.enclosures[enc]))
}

/// The name as the format of `m` gives it.
fn plain(prj: &Project, enc: usize, sheet: Option<Sheet>, m: &Machine) -> String {
    let e = &prj.layout.enclosures[enc];
    let own = Some(m.program_name.trim()).filter(|f| !f.is_empty() && check(m).is_ok());
    // By their places, so that a hole more or less gives no other program another number.
    let value = |key: &str| match key {
        "project" => super::file_stem(&prj.info.name),
        "revision" => super::file_stem(&prj.info.revision),
        "enclosure" => super::file_stem(&e.name),
        "enclosure_number" => (prj.layout.enclosures[..enc].iter().filter(|x| !x.is_room()).count() + 1).to_string(),
        "number" => {
            let all = sheets(e);
            (sheet.and_then(|s| all.iter().position(|x| *x == s)).unwrap_or(all.len()) + 1).to_string()
        }
        _ => self::key(prj, enc, sheet),
    };
    let pieces = parse(own.unwrap_or(DEFAULT)).unwrap_or_default();
    pieces
        .into_iter()
        .map(|p| match p {
            Piece::Text(t) => t.to_string(),
            Piece::Value(k, width) => format!("{:0>width$}", value(k)),
        })
        .collect()
}

/// The name, without an extension, of the program that makes a sheet of an enclosure on `m`, or its copper bars (no
/// sheet). Where the formats of two machines give one name, the later sheet adds its own to it.
pub fn name(prj: &Project, enc: usize, sheet: Option<Sheet>, m: &Machine) -> String {
    let name = plain(prj, enc, sheet, m);
    let mf = &prj.layout.manufacturing;
    if m.program_name.trim().is_empty() && mf.machines.iter().all(|m| m.program_name.trim().is_empty()) {
        return name;
    }
    let before = sheets(&prj.layout.enclosures[enc]).into_iter().take_while(|s| Some(*s) != sheet);
    let taken = before.filter_map(|s| machines::find(prj, mf.machine_of(s.face)).map(|m| plain(prj, enc, Some(s), &m))).any(|n| n.eq_ignore_ascii_case(&name));
    if taken { format!("{name}_{}", key(prj, enc, sheet)) } else { name }
}

#[cfg(test)]
mod tests;
