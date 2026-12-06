//! File tools: the files of a project folder or split project read as files (plan 3.25,
//! PR 7), for people and agents who edit them by hand. `fmt` writes them in the canonical
//! form, `show_file` names the ids of a file, `find_device` finds the records of a tag.

use super::{optional, param, Args, Kind, Tool};
use crate::session::Session;
use openecraft_core::model::names::{Kind as NameKind, Texts};
use openecraft_core::model::Project;
use openecraft_core::storage::merge;
use openecraft_core::store::{is_split_index, layout, FolderStore, ProjectFolderStore, ProjectStore};
use openecraft_i18n::{tr, tr_const, tr_fmt};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

const PROJECT: &str = tr_const!("Project folder, its .oecproj file or the index of a split project (.oecp)");

pub static TOOLS: &[Tool] = &[
    Tool {
        name: "fmt",
        help: tr_const!("Writes the files of a project folder or split project in the form the editor writes them, without changing what they hold (keys in order, one property per line, values at their default left out): for files edited by hand or by an agent"),
        params: &[
            optional("path", Kind::Str, tr_const!("Project folder, its .oecproj file or the index of a split project (.oecp): all its files")),
            optional("files", Kind::Str, tr_const!("Files of a project folder or split project, separated by ';'")),
            optional("check", Kind::Bool, tr_const!("Writes nothing: lists the files that are not in the canonical form and fails if there are any")),
        ],
        needs_project: false,
        run: fmt,
    },
    Tool {
        name: "show_file",
        help: tr_const!("Shows a file of a project folder or split project with the name of every object ID after it (device tag, page name, cable tag)"),
        params: &[param("path", Kind::Str, tr_const!("File of a project folder or split project"))],
        needs_project: false,
        run: show_file,
    },
    Tool {
        name: "find_device",
        help: tr_const!("Finds the files and lines of a device: a full tag such as =PLANT+CAB1-K1, or a tag without structure such as -K1 for every device of that name"),
        params: &[param("tag", Kind::Str, tr_const!("Device tag")), param("path", Kind::Str, PROJECT)],
        needs_project: false,
        run: find_device,
    },
];

/// Keys whose numbers are object ids.
const ID_KEYS: &[&str] = &["id", "ids", "section", "parent", "structure", "page", "pages", "wire", "wires", "object", "device", "cable", "harness", "enclosure", "Mounting", "mounted_on", "item", "items", "segment", "segments", "node", "nodes"];

/// A project on disk: its folder and the file that opens it (the manifest of a project
/// folder or the index of a split project).
#[derive(Clone)]
struct OnDisk {
    dir: PathBuf,
    opener: PathBuf,
    /// Name of the index in the folder.
    index: String,
}

impl OnDisk {
    /// The project of a folder, a manifest or an index.
    fn at(path: &Path) -> Option<OnDisk> {
        if path.is_dir() {
            let entries: Vec<PathBuf> = std::fs::read_dir(path).ok()?.flatten().map(|e| e.path()).filter(|p| p.is_file()).collect();
            let found = entries.iter().find(|p| layout::is_manifest(p)).or_else(|| entries.iter().find(|p| is_split_index(p)))?;
            return OnDisk::at(found);
        }
        let dir = path.parent().map(Path::to_path_buf).unwrap_or_default();
        if layout::is_manifest(path) {
            return Some(OnDisk { dir, opener: path.to_path_buf(), index: "project.json".into() });
        }
        let index = path.file_name()?.to_string_lossy().into_owned();
        is_split_index(path).then(|| OnDisk { dir, opener: path.to_path_buf(), index })
    }

    /// The project a file lies in.
    fn of_file(file: &Path) -> Option<OnDisk> {
        let full = std::path::absolute(file).ok()?;
        full.ancestors().skip(1).find_map(OnDisk::at)
    }

    fn named(path: &Path) -> Result<OnDisk, String> {
        OnDisk::at(path).ok_or_else(|| tr_fmt!("{} is no project folder or split project", path.display()))
    }

    /// Path of a file in the project, `/` separated, as the merge driver names it.
    fn name_of(&self, file: &Path) -> String {
        let rel = file.strip_prefix(&self.dir).unwrap_or(file);
        rel.components().map(|c| c.as_os_str().to_string_lossy().into_owned()).collect::<Vec<_>>().join("/")
    }

    /// The JSON files of the project: the index, the pages and the data.
    fn files(&self) -> Vec<PathBuf> {
        let mut files: Vec<PathBuf> = [self.dir.join(&self.index)].into_iter().filter(|p| p.is_file()).collect();
        let mut dirs = vec![self.dir.join("pages"), self.dir.join("data")];
        while let Some(dir) = dirs.pop() {
            for path in std::fs::read_dir(&dir).into_iter().flatten().flatten().map(|e| e.path()) {
                let hidden = path.file_name().is_some_and(|n| n.to_string_lossy().starts_with('.'));
                if path.is_dir() && !hidden {
                    dirs.push(path);
                } else if !hidden && path.extension().is_some_and(|e| e == "json") {
                    files.push(path);
                }
            }
        }
        files.sort();
        files
    }

    fn open(&self) -> Result<Project, String> {
        if layout::is_manifest(&self.opener) {
            Ok(ProjectFolderStore::open(&self.opener)?.load()?.project)
        } else {
            Ok(FolderStore::open(&self.opener)?.load()?.project)
        }
    }
}

fn read(path: &Path) -> Result<Vec<u8>, String> {
    std::fs::read(path).map_err(|e| tr_fmt!("Cannot read {}: {}", path.display(), openecraft_i18n::io_error(&e)))
}

/// Name of a file in its project, or its path outside one.
fn name(on: Option<&OnDisk>, file: &Path) -> String {
    on.map_or_else(|| file.to_string_lossy().replace('\\', "/"), |on| on.name_of(file))
}

fn fmt(_: &mut Session, a: &Args) -> Result<Value, String> {
    let mut files: Vec<(Option<OnDisk>, PathBuf)> = Vec::new();
    if let Some(path) = a.str("path") {
        let on = OnDisk::named(Path::new(path))?;
        files.extend(on.files().into_iter().map(|file| (Some(on.clone()), file)));
    }
    for file in a.str("files").unwrap_or_default().split(';').map(str::trim).filter(|f| !f.is_empty()) {
        files.push((OnDisk::of_file(Path::new(file)), PathBuf::from(file)));
    }
    if a.str("path").is_none() && files.is_empty() {
        return Err(tr("Give the project (path) or its files (files)").to_string());
    }
    // Every file is read before one is written: a file that cannot be read writes none.
    let mut changed = Vec::new();
    for (on, file) in &files {
        let bytes = read(file)?;
        let name = name(on.as_ref(), file);
        let canonical = merge::canonical_file(&name, &bytes)?;
        if canonical != bytes {
            changed.push((name, file, canonical));
        }
    }
    let names: Vec<&str> = changed.iter().map(|(name, _, _)| name.as_str()).collect();
    if a.flag("check") {
        if !names.is_empty() {
            return Err(tr_fmt!("Not in the canonical form ({}): {}", names.len(), names.join(", ")));
        }
        return Ok(json!({ "files": files.len(), "not_canonical": [] }));
    }
    for (_, file, content) in &changed {
        std::fs::write(file, content).map_err(|e| tr_fmt!("Cannot write {}: {}", file.display(), openecraft_i18n::io_error(&e)))?;
    }
    Ok(json!({ "files": files.len(), "changed": names }))
}

/// The name of every object of the project by its id.
fn names(prj: &Project) -> HashMap<u64, String> {
    let mut names = HashMap::new();
    for pg in &prj.pages {
        let page = tr_fmt!("page {}", pg.name);
        for id in openecraft_core::options::item_ids(pg) {
            names.insert(id, tr_fmt!("on page {}", pg.name));
        }
        for s in &pg.symbols {
            let name = if s.tag.is_empty() { &s.sym } else { &s.tag };
            names.insert(s.id, tr_fmt!("{} on page {}", name, pg.name));
        }
        for w in pg.wires.iter().filter(|w| !w.number.is_empty()) {
            names.insert(w.id, tr_fmt!("wire {} on page {}", w.number, pg.name));
        }
        names.insert(pg.id, page);
    }
    for s in &prj.sections {
        names.insert(s.id, tr_fmt!("section {}", s.number));
    }
    for s in prj.structures.segments.iter().filter(|s| s.id != 0) {
        names.insert(s.id, s.aspect.format(&s.identifier));
    }
    let texts = Texts::of(&prj.structures);
    for row in prj.names() {
        names.insert(row.id, row.tag(&texts));
    }
    names
}

/// The object ids a line names: the whole numbers after one of [`ID_KEYS`], alone or in a
/// list.
fn ids_of(line: &str) -> Vec<u64> {
    let mut ids = Vec::new();
    let mut rest = line;
    while let Some(start) = rest.find('"') {
        let after = &rest[start + 1..];
        let Some(end) = string_end(after) else { break };
        let key = &after[..end];
        rest = &after[end + 1..];
        let Some(value) = rest.trim_start().strip_prefix(':') else { continue };
        if !ID_KEYS.contains(&key) {
            continue;
        }
        let value = value.trim_start();
        let (list, numbers) = match value.strip_prefix('[') {
            Some(inner) => (true, &inner[..inner.find(']').unwrap_or(inner.len())]),
            None => (false, &value[..value.find([',', '}', ' ']).unwrap_or(value.len())]),
        };
        let parsed: Option<Vec<u64>> = numbers.split(',').map(str::trim).filter(|n| !(list && n.is_empty())).map(|n| n.parse().ok()).collect();
        ids.extend(parsed.unwrap_or_default());
    }
    ids
}

/// Where the JSON string that `text` starts in ends (at its closing quote).
fn string_end(text: &str) -> Option<usize> {
    let mut escaped = false;
    for (i, c) in text.char_indices() {
        match c {
            '\\' if !escaped => escaped = true,
            '"' if !escaped => return Some(i),
            _ => escaped = false,
        }
    }
    None
}

/// The line with the names of the ids it holds after it.
fn named_line(line: &str, names: &HashMap<u64, String>) -> String {
    let found: Vec<&str> = ids_of(line).iter().filter_map(|id| names.get(id)).map(String::as_str).collect();
    if found.is_empty() {
        line.to_string()
    } else {
        format!("{line}  // {}", found.join(", "))
    }
}

fn show_file(_: &mut Session, a: &Args) -> Result<Value, String> {
    let file = Path::new(a.req("path"));
    let text = String::from_utf8_lossy(&read(file)?).into_owned();
    let on = OnDisk::of_file(file).ok_or_else(|| tr_fmt!("{} is no file of a project folder or split project", file.display()))?;
    let names = names(&on.open()?);
    let lines: Vec<String> = text.lines().map(|line| named_line(line, &names)).collect();
    Ok(Value::String(lines.join("\n")))
}

/// The record that starts or holds line `at`: the lines from the object it is in to its end
/// (the files hold one property per line, two spaces deeper per level).
fn record(lines: &[&str], at: usize) -> std::ops::Range<usize> {
    let depth = |line: &str| line.len() - line.trim_start().len();
    let opens = |line: &str| line.trim_end().ends_with('{');
    let start = if opens(lines[at]) { Some(at) } else { (0..at).rev().find(|&i| depth(lines[i]) < depth(lines[at]) && opens(lines[i])) };
    let Some(start) = start else { return at..at + 1 };
    let end = (start + 1..lines.len()).find(|&i| depth(lines[i]) == depth(lines[start])).unwrap_or(lines.len() - 1);
    start..end + 1
}

fn find_device(_: &mut Session, a: &Args) -> Result<Value, String> {
    let tag = a.req("tag").trim();
    let on = OnDisk::named(Path::new(a.req("path")))?;
    let prj = on.open()?;
    let texts = Texts::of(&prj.structures);
    let rows = prj.names();
    let devices: Vec<(String, u64)> = rows.iter().filter(|r| r.kind == NameKind::Device && (r.name == tag || r.tag(&texts) == tag)).map(|r| (r.tag(&texts), r.id)).collect();
    let names = names(&prj);
    let files: Vec<(PathBuf, String)> = on.files().into_iter().map(|f| read(&f).map(|b| (f, String::from_utf8_lossy(&b).into_owned()))).collect::<Result<_, _>>()?;
    let mut found = Vec::new();
    for (full, id) in &devices {
        let quoted = serde_json::to_string(full).unwrap_or_default();
        let mut places = Vec::new();
        for (file, text) in &files {
            let lines: Vec<&str> = text.lines().collect();
            for (i, line) in lines.iter().enumerate() {
                let trimmed = line.trim_start();
                let names_tag = trimmed.starts_with(&format!("{quoted}:")) || trimmed.trim_end_matches(',').ends_with(&format!("\"tag\": {quoted}"));
                if names_tag || ids_of(line).first() == Some(id) && trimmed.starts_with("\"id\":") {
                    let range = record(&lines, i);
                    let shown_lines: Vec<String> = lines[range].iter().map(|l| named_line(l, &names)).collect();
                    places.push(json!({ "file": on.name_of(file), "line": i + 1, "record": shown_lines.join("\n") }));
                }
            }
        }
        found.push(json!({ "tag": full, "places": places }));
    }
    if found.is_empty() {
        return Err(tr_fmt!("No device {}", tag));
    }
    Ok(json!({ "devices": found }))
}

#[cfg(test)]
mod tests;
