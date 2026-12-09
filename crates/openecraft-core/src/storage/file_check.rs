//! A check of the files of a split project or project folder as files (plan 3.25, PR 7), for
//! files edited by hand, by an agent or merged by git as text: each problem with its file and
//! line. It reads the files themselves, so it also names what keeps a project from opening;
//! only the IDs used twice come from the project read from them (`Project::object_ids`).
//! Matching the files against their schemas is roadmap 3.21, a pre-commit hook 3.29.

use super::{alone_path, file_stem, graphics, group_kind, group_path, id_key, keyed, library, list_path, old_part_file, parse_id_key, part_file, record_path, Files, Rule, INDEX, ORDER, PAGES, PARTS, PART_KEY, RULES};
use crate::model::Project;
use crate::objectid;
use openecraft_i18n::{tr, tr_args, tr_const, tr_fmt};
use std::collections::{BTreeMap, BTreeSet};

/// The kind of a problem of [`check`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Problem {
    /// The file is no JSON, or git left both sides of a merge conflict in it.
    Parse,
    /// An ID that is no whole number of a client and a counter, or a key of a group file that
    /// does not name the ID of its record.
    MalformedId,
    /// Two objects with the same ID.
    DuplicateId,
    /// A reference to an object, a record or a file the project does not have.
    MissingObject,
    /// Objects of a client number without its file in `data/clients/`.
    ClientWithoutFile,
    /// A record in another file than the one its key or ID names.
    WrongFile,
}

impl Problem {
    /// The name of the problem in machine readable output.
    pub fn name(self) -> &'static str {
        match self {
            Problem::Parse => "parse",
            Problem::MalformedId => "malformed_id",
            Problem::DuplicateId => "duplicate_id",
            Problem::MissingObject => "missing_object",
            Problem::ClientWithoutFile => "client_without_file",
            Problem::WrongFile => "wrong_file",
        }
    }
}

/// A problem of a file at a line (counted from 1).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Finding {
    pub file: String,
    pub line: usize,
    pub problem: Problem,
    pub message: String,
}

/// A JSON value with the line it starts on.
#[derive(Debug)]
struct Node {
    line: usize,
    value: Value,
}

#[derive(Debug)]
enum Value {
    /// The members with the line of their key.
    Object(Vec<(String, usize, Node)>),
    Array(Vec<Node>),
    /// The number as written.
    Number(String),
    String(String),
    Other,
}

impl Node {
    fn get(&self, key: &str) -> Option<&Node> {
        match &self.value {
            Value::Object(members) => members.iter().find(|(k, _, _)| k == key).map(|(_, _, node)| node),
            _ => None,
        }
    }

    fn members(&self) -> &[(String, usize, Node)] {
        match &self.value {
            Value::Object(members) => members,
            _ => &[],
        }
    }

    fn text(&self) -> Option<&str> {
        match &self.value {
            Value::String(text) => Some(text),
            _ => None,
        }
    }

    /// Every node of the tree, this one first.
    fn walk<'a>(&'a self, f: &mut impl FnMut(&'a Node)) {
        f(self);
        match &self.value {
            Value::Object(members) => members.iter().for_each(|(_, _, node)| node.walk(f)),
            Value::Array(items) => items.iter().for_each(|node| node.walk(f)),
            _ => {}
        }
    }
}

/// Reads JSON that `serde_json` accepted into [`Node`]s.
struct Reader<'a> {
    text: &'a [u8],
    at: usize,
    line: usize,
}

impl Reader<'_> {
    fn read(text: &[u8]) -> Option<Node> {
        let mut r = Reader { text, at: 0, line: 1 };
        r.value()
    }

    fn space(&mut self) {
        while let Some(&b) = self.text.get(self.at) {
            match b {
                b'\n' => self.line += 1,
                b' ' | b'\t' | b'\r' => {}
                _ => break,
            }
            self.at += 1;
        }
    }

    fn value(&mut self) -> Option<Node> {
        self.space();
        let line = self.line;
        let value = match *self.text.get(self.at)? {
            b'{' => {
                self.at += 1;
                let mut members = Vec::new();
                loop {
                    self.space();
                    match *self.text.get(self.at)? {
                        b'}' => break,
                        b',' => self.at += 1,
                        _ => {
                            let key_line = self.line;
                            let key = self.string()?;
                            self.space();
                            self.at += 1; // the colon
                            members.push((key, key_line, self.value()?));
                        }
                    }
                }
                self.at += 1;
                Value::Object(members)
            }
            b'[' => {
                self.at += 1;
                let mut items = Vec::new();
                loop {
                    self.space();
                    match *self.text.get(self.at)? {
                        b']' => break,
                        b',' => self.at += 1,
                        _ => items.push(self.value()?),
                    }
                }
                self.at += 1;
                Value::Array(items)
            }
            b'"' => Value::String(self.string()?),
            b'-' | b'0'..=b'9' => {
                let start = self.at;
                while self.text.get(self.at).is_some_and(|b| b.is_ascii_digit() || b"+-.eE".contains(b)) {
                    self.at += 1;
                }
                Value::Number(String::from_utf8_lossy(&self.text[start..self.at]).into_owned())
            }
            _ => {
                while self.text.get(self.at).is_some_and(u8::is_ascii_alphabetic) {
                    self.at += 1;
                }
                Value::Other
            }
        };
        Some(Node { line, value })
    }

    /// The string at the quote here, unescaped.
    fn string(&mut self) -> Option<String> {
        let start = self.at;
        self.at += 1;
        let mut escaped = false;
        loop {
            let b = *self.text.get(self.at)?;
            self.at += 1;
            match b {
                b'\\' if !escaped => escaped = true,
                b'"' if !escaped => break,
                _ => escaped = false,
            }
        }
        serde_json::from_slice(&self.text[start..self.at]).ok()
    }
}

/// The line of the first mark git leaves where a merge kept both sides of a conflict.
fn conflict_line(content: &[u8]) -> Option<usize> {
    let marker = |line: &[u8]| {
        let line = line.strip_suffix(b"\r").unwrap_or(line);
        line == b"=======" || [b"<<<<<<<", b"|||||||", b">>>>>>>"].iter().any(|m| line.strip_prefix(*m).is_some_and(|rest| rest.is_empty() || rest.starts_with(b" ")))
    };
    content.split(|b| *b == b'\n').position(marker).map(|at| at + 1)
}

/// The ID a number written in a file holds: a whole number of a client and a counter
/// (none: it is no such number).
fn id_of(number: &str) -> Option<u64> {
    number.parse::<u64>().ok().filter(|id| keyed(*id))
}

/// Whether a file is read by the check: the JSON files of the project, not its embedded files.
fn checked(name: &str) -> bool {
    name == INDEX || name.ends_with(".json") && (name.starts_with("pages/") || name.starts_with("data/") || library::is_file(name))
}


/// Copies of the project as it was (baselines, the pages of revisions): they repeat the IDs of
/// the objects and name objects gone since.
fn snapshot(name: &str) -> bool {
    name.starts_with("data/baselines/") || name == "data/revisions.json"
}

/// The findings of the files of a split project or project folder, named as [`Files`] names
/// them (the index is [`INDEX`]), sorted by file and line. `open` reads the project of the
/// files, for the IDs used twice: it is called only when every file parses, and its error is a
/// finding of the index.
pub fn check(files: &Files, open: impl FnOnce() -> Result<Project, String>) -> Vec<Finding> {
    let mut out = Vec::new();
    let mut trees: BTreeMap<&str, Node> = BTreeMap::new();
    for (name, content) in files.iter().filter(|(name, _)| checked(name)) {
        if let Some(line) = conflict_line(content) {
            out.push(Finding { file: name.clone(), line, problem: Problem::Parse, message: tr("Holds both sides of a merge conflict of git").to_string() });
            continue;
        }
        if let Err(e) = serde_json::from_slice::<serde::de::IgnoredAny>(content) {
            out.push(Finding { file: name.clone(), line: e.line().max(1), problem: Problem::Parse, message: tr_fmt!("Does not parse as JSON: {}", e) });
            continue;
        }
        // The library items have IDs of their own (UUIDs): only parsed.
        if !library::is_file(name) {
            trees.extend(Reader::read(content).map(|tree| (name.as_str(), tree)));
        }
    }
    let parsed = out.is_empty();
    let mut check = Check { files, trees: &trees, out };
    check.places();
    check.ids();
    check.references();
    if parsed {
        match open() {
            Ok(prj) => check.duplicates(&prj),
            Err(e) => check.push(INDEX, 1, Problem::Parse, tr_fmt!("The project does not open: {}", e)),
        }
    }
    let mut out = check.out;
    out.sort();
    out.dedup();
    out
}

struct Check<'a> {
    files: &'a Files,
    trees: &'a BTreeMap<&'a str, Node>,
    out: Vec<Finding>,
}

impl Check<'_> {
    fn push(&mut self, file: &str, line: usize, problem: Problem, message: String) {
        self.out.push(Finding { file: file.to_string(), line, problem, message });
    }

    /// Records in the file their key or ID names.
    fn places(&mut self) {
        for (&name, tree) in self.trees {
            if let Some(stem) = page_stem(name) {
                self.page(name, stem, tree);
                continue;
            }
            let Some(rest) = name.strip_prefix("data/") else { continue };
            let Some((field, rule)) = RULES.iter().find(|(field, _)| rest.strip_prefix(field).is_some_and(|end| end.starts_with('/'))) else { continue };
            let folder = format!("data/{field}");
            if name == format!("{folder}/{ORDER}.json") {
                continue;
            }
            match rule {
                Rule::Group => self.group(name, &folder, tree),
                Rule::Map => {
                    for (key, line, _) in tree.members() {
                        let expected = record_path(&folder, &file_stem(key), true);
                        if expected != name {
                            self.push(name, *line, Problem::WrongFile, tr_fmt!("The record {} belongs in {}", key, expected));
                        }
                    }
                }
                Rule::List(key) => {
                    let Some(node) = tree.get(key) else { continue };
                    let (shown, stem) = match &node.value {
                        Value::String(text) => (text.clone(), file_stem(text)),
                        Value::Number(number) if number.bytes().all(|b| b.is_ascii_digit()) => (number.clone(), number.clone()),
                        _ => continue,
                    };
                    let expected = list_path(&folder, &stem, true);
                    if expected != name {
                        self.push(name, node.line, Problem::WrongFile, tr_fmt!("The record {} belongs in {}", shown, expected));
                    }
                }
                Rule::Numbered(key) => {
                    let Some(node) = tree.get(key) else { continue };
                    let Some(number) = number(node) else { continue };
                    let expected = record_path(&folder, number, false);
                    if expected != name {
                        self.push(name, node.line, Problem::WrongFile, tr_fmt!("The record {} belongs in {}", number, expected));
                    }
                }
                // The part files of a layout before 6 are named by a hash of their number.
                Rule::Part if !old_part_file(name) => {
                    let Some(node) = tree.get(PART_KEY) else { continue };
                    let Some(number) = node.text() else { continue };
                    let expected = list_path(PARTS, &part_file::stem(number), true);
                    if expected != name {
                        self.push(name, node.line, Problem::WrongFile, tr_fmt!("The part {} belongs in {}", number, expected));
                    }
                }
                _ => {}
            }
        }
    }

    /// A page file holds the page its name names.
    fn page(&mut self, name: &str, stem: &str, tree: &Node) {
        let Some(node) = tree.get("id") else {
            self.push(name, tree.line, Problem::MalformedId, tr("The page has no ID").to_string());
            return;
        };
        let Some(id) = number(node).and_then(id_of) else { return };
        if stem != id.to_string() {
            self.push(name, node.line, Problem::WrongFile, tr_fmt!("The page {} belongs in {}", id, format!("{PAGES}/{id}.json")));
        }
    }

    /// The records of a group file are keyed by their IDs, in the file of their range.
    fn group(&mut self, name: &str, folder: &str, tree: &Node) {
        // A record file of a layout before 5 (`data/cables/<x>/<id>.json`).
        if name.matches('/').count() > 2 {
            return;
        }
        for (key, line, record) in tree.members() {
            let Some(id) = parse_id_key(key) else {
                self.push(name, *line, Problem::MalformedId, tr_fmt!("The key {} is no ID of the form client.counter", key));
                continue;
            };
            if let Some(own) = record.get("id").and_then(number).and_then(id_of).filter(|own| *own != id) {
                self.push(name, node_line(record, "id"), Problem::MalformedId, tr_fmt!("The record of the key {} has the ID {}", key, id_key(own)));
                continue;
            }
            let range = group_path(folder, id);
            if name != range && name != alone_path(folder, id) {
                self.push(name, *line, Problem::WrongFile, tr_fmt!("The record {} belongs in {}", key, range));
            }
        }
    }

    /// The IDs of the objects of the files (members `id` of objects with more): whole numbers
    /// of a client and a counter, the clients other than 0 with a file of their own.
    fn ids(&mut self) {
        let mut clients: BTreeMap<u16, (String, usize, usize)> = BTreeMap::new();
        let mut malformed = Vec::new();
        for (&name, tree) in self.trees {
            tree.walk(&mut |node| {
                // An object with nothing but an ID names another one (a structure row of a page).
                let Some(id) = node.get("id").filter(|_| node.members().len() > 1) else { return };
                let Some(written) = number(id) else { return };
                match id_of(written) {
                    Some(id) => clients.entry(objectid::client_of(id)).or_insert_with(|| (name.to_string(), node_line(node, "id"), 0)).2 += 1,
                    None => malformed.push((name, id.line, written)),
                }
            });
        }
        for (name, line, written) in malformed {
            self.push(name, line, Problem::MalformedId, tr_fmt!("{} is no ID: an ID is a whole number of a client and a counter", written));
        }
        // The client a group file is named after.
        for &name in self.trees.keys().filter(|name| group_kind(name).is_some()) {
            let client = name.rsplit('/').next().and_then(|file| file.split_once('.')).and_then(|(client, _)| client.parse::<u16>().ok());
            if let Some(client) = client {
                clients.entry(client).or_insert_with(|| (name.to_string(), 1, 0));
            }
        }
        for (client, (name, line, count)) in clients.into_iter().filter(|(client, _)| *client != 0) {
            let file = record_path("data/clients", &client.to_string(), false);
            if !self.files.contains_key(&file) {
                self.push(&name, line, Problem::ClientWithoutFile, tr_fmt!("{} objects have IDs of client {}, which has no file {}", count, client, file));
            }
        }
    }

    /// The IDs of the objects at `path` in a file.
    fn targets(&self, file: &str, path: &[&str]) -> BTreeSet<u64> {
        let mut ids = BTreeSet::new();
        if let Some(tree) = self.trees.get(file) {
            at_path(tree, path, &mut |node| ids.extend(node.get("id").and_then(number).and_then(id_of)));
        }
        ids
    }

    /// References to objects the files do not have.
    fn references(&mut self) {
        let sections = self.targets(INDEX, &["project", "sections"]);
        let rows = self.targets(STRUCTURES, &["segments"]);
        let enclosures = self.targets(LAYOUT_FILE, &["enclosures"]);
        let items = self.targets(LAYOUT_FILE, &["enclosures", "items"]);
        let levels = self.targets(LAYOUT_FILE, &["buildings", "levels"]);
        let mut missing: Vec<(&str, usize, u64, &str)> = Vec::new();
        for (&name, tree) in self.trees.iter().filter(|(name, _)| !snapshot(name)) {
            let mut refer = |path: &[&str], key: &str, known: &BTreeSet<u64>, what: &'static str| {
                at_path(tree, path, &mut |node| {
                    for (line, id) in node.get(key).map(numbers).unwrap_or_default() {
                        if id != 0 && !known.contains(&id) {
                            missing.push((name, line, id, what));
                        }
                    }
                });
            };
            if page_stem(name).is_some() {
                refer(&[], "section", &sections, SECTION);
                refer(&["kind"], "Mounting", &enclosures, ENCLOSURE);
            } else if name == INDEX {
                refer(&["project", "sections"], "parent", &sections, SECTION);
                refer(&["project", "names"], "structure", &rows, ROW);
            } else if name == LAYOUT_FILE {
                refer(&["enclosures", "items"], "mounted_on", &items, ITEM);
                refer(&["enclosures"], "bayed_to", &enclosures, ENCLOSURE);
                refer(&["enclosures"], "room", &enclosures, ENCLOSURE);
                refer(&["enclosures"], "level", &levels, LEVEL);
            }
            // The structure identifiers of pages, report blocks and pre-planning name their rows.
            if page_stem(name).is_some() || name == "data/report_blocks.json" || name == "data/preplanning.json" {
                tree.walk(&mut |node| {
                    if let (Some(id), 1) = (node.get("id").and_then(number).and_then(id_of), node.members().len()) {
                        if id != 0 && !rows.contains(&id) {
                            missing.push((name, node_line(node, "id"), id, ROW));
                        }
                    }
                });
            }
        }
        for (name, line, id, what) in missing {
            self.push(name, line, Problem::MissingObject, tr_args(what, &[&id]));
        }
        self.files_named();
    }

    /// Files named by the index and the orders of the records, and the page of a graphics file.
    fn files_named(&mut self) {
        let mut missing: Vec<(String, usize, String)> = Vec::new();
        if let Some(order) = self.trees.get(INDEX).and_then(|tree| tree.get(PAGES)) {
            for item in items(order) {
                let file = item.text().map(|stem| format!("{PAGES}/{stem}.json"));
                if let Some(file) = file.filter(|file| !self.files.contains_key(file)) {
                    missing.push((INDEX.to_string(), item.line, file));
                }
            }
        }
        for (field, rule) in RULES {
            let folder = format!("data/{field}/");
            let file = format!("{folder}{ORDER}.json");
            let Some(order) = self.trees.get(file.as_str()) else { continue };
            let held: BTreeSet<&str> = self.trees.iter().filter(|(name, _)| name.starts_with(&folder) && **name != file).flat_map(|(_, tree)| tree.members().iter().map(|(key, _, _)| key.as_str())).collect();
            for item in items(order) {
                let Some(stem) = item.text() else { continue };
                let wanted = match rule {
                    Rule::Group => (!held.contains(stem)).then(|| stem.to_string()),
                    Rule::List(_) | Rule::Part => Some(list_path(&folder[..folder.len() - 1], stem, true)).filter(|path| !self.files.contains_key(path)),
                    _ => None,
                };
                if let Some(wanted) = wanted {
                    missing.push((file.clone(), item.line, wanted));
                }
            }
        }
        for name in self.files.keys().filter(|name| name.ends_with(graphics::EXT)) {
            if let Some(page) = graphics::page_file(name).filter(|page| !self.files.contains_key(page)) {
                missing.push((name.clone(), 1, page));
            }
        }
        for (name, line, wanted) in missing {
            self.push(&name, line, Problem::MissingObject, tr_fmt!("Names {}, which the files do not have", wanted));
        }
    }

    /// The IDs the project holds more than once, at the lines of the files that give them.
    fn duplicates(&mut self, prj: &Project) {
        let mut count: BTreeMap<u64, usize> = BTreeMap::new();
        for id in prj.object_ids() {
            *count.entry(id).or_default() += 1;
        }
        let twice: BTreeSet<u64> = count.into_iter().filter(|(_, n)| *n > 1).map(|(id, _)| id).collect();
        if twice.is_empty() {
            return;
        }
        let mut places: BTreeMap<u64, Vec<(&str, usize)>> = BTreeMap::new();
        for (&name, tree) in self.trees.iter().filter(|(name, _)| !snapshot(name)) {
            tree.walk(&mut |node| {
                let Some(id) = node.get("id").filter(|_| node.members().len() > 1).and_then(number).and_then(id_of) else { return };
                if twice.contains(&id) {
                    places.entry(id).or_default().push((name, node_line(node, "id")));
                }
            });
        }
        for id in twice {
            let message = tr_fmt!("The ID {} ({}) is used more than once", id, id_key(id));
            match places.remove(&id) {
                Some(found) => found.into_iter().for_each(|(name, line)| self.push(name, line, Problem::DuplicateId, message.clone())),
                None => self.push(INDEX, 1, Problem::DuplicateId, message),
            }
        }
    }
}

const STRUCTURES: &str = "data/structures.json";
const LAYOUT_FILE: &str = "data/layout.json";
// What a reference names that the files lack.
const SECTION: &str = tr_const!("Names section {}, which the files do not have");
const ENCLOSURE: &str = tr_const!("Names enclosure {}, which the files do not have");
const ITEM: &str = tr_const!("Names panel item {}, which the files do not have");
const LEVEL: &str = tr_const!("Names building level {}, which the files do not have");
const ROW: &str = tr_const!("Names structure identifier row {}, which the files do not have");

/// The stem of a page file (`pages/12.json`: `12`); none for another file.
fn page_stem(name: &str) -> Option<&str> {
    let stem = name.strip_prefix("pages/")?.strip_suffix(".json")?;
    (!stem.contains('/') && !name.ends_with(graphics::EXT)).then_some(stem)
}

/// The number a node holds, as written.
fn number(node: &Node) -> Option<&str> {
    match &node.value {
        Value::Number(number) => Some(number),
        _ => None,
    }
}

/// The IDs a node holds, alone or in a list, each with its line.
fn numbers(node: &Node) -> Vec<(usize, u64)> {
    let one = |node: &Node| number(node).and_then(id_of).map(|id| (node.line, id));
    match &node.value {
        Value::Array(list) => list.iter().filter_map(one).collect(),
        _ => one(node).into_iter().collect(),
    }
}

/// The items of a list (none for another value).
fn items(node: &Node) -> &[Node] {
    match &node.value {
        Value::Array(list) => list,
        _ => &[],
    }
}

/// The line of the member `key` of an object.
fn node_line(node: &Node, key: &str) -> usize {
    node.members().iter().find(|(k, _, _)| k == key).map_or(node.line, |(_, line, _)| *line)
}

/// Calls `f` with the objects at `path` (keys; the items of a list on the way are each taken).
fn at_path<'a>(node: &'a Node, path: &[&str], f: &mut impl FnMut(&'a Node)) {
    match (&node.value, path) {
        (Value::Array(list), _) => list.iter().for_each(|item| at_path(item, path, f)),
        (_, []) => f(node),
        (_, [key, rest @ ..]) => {
            if let Some(next) = node.get(key) {
                at_path(next, rest, f);
            }
        }
    }
}

#[cfg(test)]
mod tests;
