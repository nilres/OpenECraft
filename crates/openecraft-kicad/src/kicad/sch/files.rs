//! The files of a schematic: the tree of its sheets, the symbols drawn in them and their references.

use openecraft_i18n::tr;
use super::{given, num, point, property};
use crate::sexpr::{self, Sexpr};
use openecraft_import::model::Point;
use std::collections::{BTreeSet, HashMap};

/// The last format of KiCad 6.
const VERSION_6: u32 = 20211123;

pub(super) struct Files {
    /// By name, in the order they were given.
    trees: Vec<(String, Sexpr)>,
    pub unreadable: Vec<(String, String)>,
    root: usize,
}

/// One use of a sheet.
pub(super) struct Sheet<'a> {
    pub file: &'a str,
    pub tree: &'a Sexpr,
    /// Names of the sheets that lead here: `/`, `/Power/`.
    pub path: String,
    /// Their UUIDs.
    pub uuids: String,
    pub page: String,
}

/// The most sheets a schematic is read with.
const MAX_SHEETS: usize = 5_000;

#[derive(Default)]
pub(super) struct Sheets<'a> {
    /// Each before those it uses.
    pub all: Vec<Sheet<'a>>,
    /// Path and file of those without a file.
    pub missing: Vec<(String, String)>,
    pub recursive: Vec<String>,
    /// Uses of sheets above [`MAX_SHEETS`].
    pub too_many: Vec<String>,
}

pub(super) struct Reference {
    pub name: String,
    pub unit: u32,
    pub value: String,
    /// The file has none for this use of the sheet.
    pub missing: bool,
}

pub(super) fn sheet_name(e: &Sexpr) -> Option<&str> {
    property(e, "Sheetname").or(property(e, "Sheet name")).filter(|n| !n.is_empty())
}

fn sheet_file(e: &Sexpr) -> &str {
    property(e, "Sheetfile").or(property(e, "Sheet file")).unwrap_or_default()
}

impl Sheet<'_> {
    /// The path of the sheet the symbol `e` here stands for.
    pub fn below(&self, e: &Sexpr) -> String {
        format!("{}{}/", self.path, sheet_name(e).or(e.value("uuid")).unwrap_or_default())
    }
}

/// `a/b/../c` as `a/c`.
fn normal(path: &str) -> String {
    let mut out: Vec<&str> = Vec::new();
    for part in path.split('/') {
        match part {
            "" | "." => {}
            ".." if out.last().is_some_and(|p| *p != "..") => drop(out.pop()),
            _ => out.push(part),
        }
    }
    out.join("/")
}

fn file_name(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}

impl Files {
    pub fn read(files: &[(String, String)], root: Option<&str>) -> Result<Files, String> {
        let mut out = Files { trees: Vec::new(), unreadable: Vec::new(), root: 0 };
        for (name, text) in files {
            let name = normal(&name.replace('\\', "/"));
            match sexpr::parse(text) {
                Ok(tree) => out.trees.push((name, tree)),
                Err(e) => out.unreadable.push((name, e)),
            }
        }
        let root = root.and_then(|r| out.resolve(r, None));
        if let Some(e) = out.unreadable.iter().find(|u| out.trees.is_empty() || root.as_ref() == Some(&u.0)) {
            return Err(format!("{}: {}", e.0, e.1));
        }
        if out.trees.is_empty() {
            return Err(tr("no KiCad schematic").into());
        }
        let used: Vec<String> = out.trees.iter().flat_map(|(name, tree)| tree.children("sheet").filter_map(|e| out.resolve(sheet_file(e), Some(name)))).collect();
        let given = root.and_then(|r| out.trees.iter().position(|t| t.0 == r));
        out.root = given.or_else(|| out.trees.iter().position(|t| !used.contains(&t.0))).unwrap_or(0);
        Ok(out)
    }

    /// The file a sheet names: from the folder of the sheet `from`, then as it is, then the only one of that name in
    /// any folder.
    fn resolve(&self, name: &str, from: Option<&str>) -> Option<String> {
        let name = normal(&name.replace('\\', "/"));
        let known: Vec<&String> = self.trees.iter().map(|t| &t.0).chain(self.unreadable.iter().map(|u| &u.0)).collect();
        let beside = from.map(|f| normal(&format!("{}/{name}", f.rsplit_once('/').map_or("", |f| f.0))));
        if let Some(hit) = beside.iter().chain([&name]).find(|n| known.contains(n)) {
            return Some(hit.clone());
        }
        let mut same = known.into_iter().filter(|k| file_name(k) == file_name(&name));
        same.next().filter(|_| same.next().is_none()).cloned()
    }

    fn tree(&self) -> &Sexpr {
        &self.trees[self.root].1
    }

    fn root_uuids(&self) -> String {
        self.tree().value("uuid").map(|u| format!("/{u}")).unwrap_or_default()
    }

    pub fn trees(&self) -> impl Iterator<Item = &Sexpr> {
        self.trees.iter().map(|t| &t.1)
    }

    pub fn sheets(&self) -> Sheets<'_> {
        let mut out = Sheets::default();
        let root = Sheet { file: &self.trees[self.root].0, tree: self.tree(), path: "/".into(), uuids: self.root_uuids(), page: "1".into() };
        self.below(root, &mut Vec::new(), &mut out);
        out
    }

    fn below<'a>(&'a self, sheet: Sheet<'a>, above: &mut Vec<&'a str>, out: &mut Sheets<'a>) {
        above.push(sheet.file);
        let mut next = Vec::new();
        for e in sheet.tree.children("sheet") {
            let (path, name) = (sheet.below(e), sheet_file(e));
            let file = self.resolve(name, Some(sheet.file));
            match file.as_ref().and_then(|f| self.trees.iter().find(|t| t.0 == *f)) {
                None => out.missing.push((path, file.unwrap_or_else(|| name.into()))),
                Some((file, _)) if above.contains(&file.as_str()) => out.recursive.push(path),
                Some((file, tree)) => next.push(Sheet { file, tree, path, uuids: format!("{}/{}", sheet.uuids, e.value("uuid").unwrap_or_default()), page: self.page(e, &sheet) }),
            }
        }
        out.all.push(sheet);
        for sheet in next {
            // Sheets used several times by sheets used several times grow beyond all bounds.
            if out.all.len() >= MAX_SHEETS {
                out.too_many.push(sheet.path);
                break;
            }
            self.below(sheet, above, out);
        }
        above.pop();
    }

    /// The page number of the sheet symbol `e` on `sheet`: KiCad 7 has it in the symbol, KiCad 6 in the first sheet.
    fn page(&self, e: &Sexpr, sheet: &Sheet) -> String {
        let pages: Vec<(&str, &str)> = e.children("instances").flat_map(|i| i.children("project")).flat_map(|p| p.children("path")).filter_map(|p| Some((p.arg(0)?.trim_end_matches('/'), p.value("page")?))).collect();
        if let Some(p) = pages.iter().find(|p| p.0 == sheet.uuids).or(pages.first()) {
            return p.1.into();
        }
        let path = format!("{}/{}", self.without_root(&sheet.uuids), e.value("uuid").unwrap_or_default());
        self.tree().child("sheet_instances").and_then(|s| s.children("path").find(|p| p.arg(0).is_some_and(|a| a.trim_end_matches('/') == path))).and_then(|p| p.value("page")).unwrap_or_default().into()
    }

    fn without_root<'a>(&self, uuids: &'a str) -> &'a str {
        uuids.strip_prefix(self.root_uuids().as_str()).filter(|r| r.is_empty() || r.starts_with('/')).unwrap_or(uuids)
    }

    /// The reference and the unit of a symbol on `sheet`: a sheet used twice has other ones for each use.
    pub fn reference(&self, e: &Sexpr, sheet: &Sheet) -> Reference {
        let uuid = e.value("uuid").unwrap_or_default();
        let number = |e: &Sexpr| e.value("unit").and_then(|u| u.parse().ok());
        let own = number(e).unwrap_or(1);
        let value = property(e, "Value").unwrap_or_default().to_owned();
        // Symbols without a number are not one device: each gets a name of its own.
        let unique = |name: &str| if name.ends_with('?') { format!("{name}{:08x}", openecraft_core::zip::crc32(format!("{}|{uuid}", if sheet.uuids.is_empty() { "/" } else { &sheet.uuids }).as_bytes())) } else { name.to_owned() };
        let here = e.children("instances").flat_map(|i| i.children("project")).flat_map(|p| p.children("path")).find(|p| p.arg(0).is_some_and(|a| a.trim_end_matches('/') == sheet.uuids));
        if let Some((name, use_)) = here.and_then(|p| Some((p.value("reference")?, p))) {
            return Reference { name: unique(name), unit: number(use_).unwrap_or(own), value, missing: false };
        }
        let name = property(e, "Reference").unwrap_or_default();
        let Some(all) = self.tree().child("symbol_instances") else { return Reference { name: unique(name), unit: own, value, missing: false } };
        let path = format!("{}/{uuid}", self.without_root(&sheet.uuids));
        match all.children("path").find(|p| p.arg(0).is_some_and(|a| a.trim_end_matches('/') == path)).and_then(|p| Some((p.value("reference").filter(|r| !r.is_empty())?, p))) {
            Some((name, p)) => {
                // Some files have the value only here.
                let value = if value.is_empty() { p.value("value").unwrap_or_default().to_owned() } else { value };
                Reference { name: unique(name), unit: number(p).unwrap_or(own), value, missing: false }
            }
            None => Reference { name: unique(&if name.ends_with('?') { name.to_owned() } else { format!("{name}?") }), unit: own, value, missing: true },
        }
    }

    pub fn library<'a>(&self, sheet: &Sheet<'a>) -> Library<'a> {
        Library(sheet.tree.child("lib_symbols").into_iter().flat_map(|l| l.children("symbol")).filter_map(|s| Some((s.arg(0)?, Symbol { tree: s, power: s.child("power").is_some() }))).collect())
    }
}

/// The body style of a placed symbol.
pub(super) fn style(e: &Sexpr) -> u32 {
    e.value("body_style").or(e.value("convert")).and_then(|v| v.parse().ok()).unwrap_or(1)
}

/// The symbols a sheet draws, by their name.
pub(super) struct Library<'a>(HashMap<&'a str, Symbol<'a>>);

impl<'a> Library<'a> {
    pub fn of(&self, e: &Sexpr) -> Option<&Symbol<'a>> {
        e.value("lib_name").and_then(|n| self.0.get(n)).or_else(|| self.0.get(e.value("lib_id")?))
    }
}

pub(super) struct Symbol<'a> {
    pub tree: &'a Sexpr,
    pub power: bool,
}

impl<'a> Symbol<'a> {
    /// The parts drawn for a unit and a style, with the unit each belongs to (0: all).
    pub fn parts(&self, unit: u32, style: u32) -> impl Iterator<Item = (u32, &'a Sexpr)> {
        self.tree.children("symbol").filter_map(move |s| {
            let (of, drawn) = number(s.arg(0)?);
            ([0, unit].contains(&of) && [0, style].contains(&drawn)).then_some((of, s))
        })
    }

    /// The net a pin of a power symbol puts it at. Up to version 6 it is the name of its hidden pin, whatever value the
    /// symbol shows.
    pub fn power_net<'b>(&self, pin: &Pin<'b>, value: &'b str, sheet: &Sheet) -> Option<&'b str> {
        if !self.power || pin.kind != "power_in" {
            return None;
        }
        let old = sheet.tree.value("version").and_then(|v| v.parse::<u32>().ok()).is_some_and(|v| v <= VERSION_6);
        given(Some(pin.name)).filter(|_| pin.hidden && old).or(given(Some(value))).or(given(Some(pin.name)))
    }

    /// The numbers of pins that are one inside the symbol: the groups it names, or all of the same number.
    pub fn joined_pins(&self) -> Vec<Vec<&'a str>> {
        let mut out: Vec<Vec<&str>> = self.tree.children("jumper_pin_groups").flat_map(|g| g.args()).map(|g| g.items().iter().filter_map(Sexpr::text).collect()).collect();
        if self.tree.value("duplicate_pin_numbers_are_jumpers") == Some("yes") {
            let numbers: BTreeSet<&str> = self.tree.children("symbol").flat_map(|s| s.children("pin")).filter_map(|p| p.value("number")).collect();
            out.extend(numbers.into_iter().map(|n| vec![n]));
        }
        out
    }

    pub fn pins(&self, unit: u32, style: u32) -> impl Iterator<Item = Pin<'a>> {
        self.parts(unit, style).flat_map(|(of, s)| s.children("pin").filter_map(Pin::of).map(move |p| Pin { unit: of, ..p }))
    }
}

/// Unit and style of a part from its name (`LM358_2_1`: unit 2, style 1).
fn number(name: &str) -> (u32, u32) {
    let mut parts = name.rsplit('_').map(|p| p.parse().ok());
    match (parts.next().flatten(), parts.next().flatten()) {
        (Some(style), Some(unit)) => (unit, style),
        _ => (0, 0),
    }
}

/// A pin in the coordinates of the library, y upwards.
#[derive(Clone)]
pub(super) struct Pin<'a> {
    pub unit: u32,
    pub kind: &'a str,
    pub at: Point,
    /// Degrees from the connection point to the body.
    pub angle: f64,
    pub length: f64,
    pub number: &'a str,
    pub name: &'a str,
    pub hidden: bool,
}

impl<'a> Pin<'a> {
    pub fn of(e: &'a Sexpr) -> Option<Pin<'a>> {
        if e.name() != "pin" {
            return None;
        }
        let at = e.child("at")?;
        Some(Pin {
            unit: 0,
            kind: e.arg(0).unwrap_or_default(),
            at: point(Some(at))?,
            angle: num(at, 2).unwrap_or(0.0),
            length: e.child("length").and_then(|l| num(l, 0)).unwrap_or(2.54),
            number: e.value("number").unwrap_or_default(),
            name: e.value("name").unwrap_or_default(),
            hidden: e.flag("hide"),
        })
    }

    pub fn along(&self, distance: f64) -> Point {
        let (s, c) = self.angle.to_radians().sin_cos();
        (self.at.0 + distance * c, self.at.1 + distance * s)
    }

    pub fn end(&self) -> Point {
        self.along(self.length)
    }

    /// It has no connection inside.
    pub fn open(&self) -> bool {
        matches!(self.kind, "no_connect" | "unconnected")
    }

    /// It is at the net of its name.
    pub fn supply(&self) -> bool {
        self.hidden && self.kind == "power_in"
    }
}

/// Characters KiCad writes by name.
const ESCAPES: [(&str, &str); 12] = [
    ("{slash}", "/"), ("{backslash}", "\\"), ("{lt}", "<"), ("{gt}", ">"), ("{colon}", ":"), ("{dblquote}", "\""), ("{quote}", "'"), ("{tab}", "\t"), ("{return}", "\n"), ("{space}", " "), ("{comma}", ","), ("{brace}", "{"),
];

pub(super) fn unescape(name: &str) -> String {
    ESCAPES.iter().fold(name.to_owned(), |t, (of, to)| if t.contains(of) { t.replace(of, to) } else { t })
}
