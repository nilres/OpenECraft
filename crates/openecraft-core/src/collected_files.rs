//! The files the links of a project name by a path (roadmap 3.23): found ([`links`]), looked up on the disk
//! ([`scan`], [`choose`], [`read`]) and taken into the project ([`embed`]), so that an archive, a backup or a copy
//! holds them. A collected file is an embedded document of [`Project::collected_files`], stored like the others
//! (`documents/<hash>.<ext>` in a project folder), and the links to it name it: `document:<name>` ([`resolve`]).
//!
//! A project may come from somebody else, so what its links name is not trusted: a file outside the project folder
//! is only taken when the caller names it, and a network path is not even looked at before.

use crate::document::Document;
use crate::model::prop_value::PropValue;
use crate::model::properties::{DataType, PropId};
use crate::model::released::Refusal;
use crate::model::Project;
use crate::{fsys, properties};
use openecraft_i18n::{io_error, tr, tr_fmt};
use serde::Serialize;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::io::Read as _;
use std::path::{Component, Path, PathBuf};

pub use openecraft_parts::COLLECTED as SCHEME;

/// A larger file is only taken when the caller names it: the project keeps its files in memory.
pub const LARGE: u64 = 20 << 20;

/// Where a link is.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Place {
    /// A text of the page of this name.
    Text { page: String },
    /// A property of the type Link of an object (0: the project).
    Property { object: u64, key: String },
    /// The datasheet or a link of a part of the project.
    Part { number: String },
}

/// The IDs of the properties whose values are links.
fn link_props(prj: &Project) -> Vec<(PropId, &str)> {
    properties::all_defs(prj).filter(|d| d.ty == DataType::Link).map(|d| (d.id, d.key.as_str())).collect()
}

/// Every link of the project, trimmed, with its places, in the order of the text.
fn all(prj: &Project) -> BTreeMap<&str, Vec<Place>> {
    let mut out: BTreeMap<&str, Vec<Place>> = BTreeMap::new();
    for page in &prj.pages {
        for t in page.texts.iter().filter(|t| !t.link.trim().is_empty()) {
            let place = Place::Text { page: page.name.clone() };
            let places = out.entry(t.link.trim()).or_default();
            if !places.contains(&place) {
                places.push(place);
            }
        }
    }
    for (id, key) in link_props(prj) {
        for (object, _, value) in prj.property_rows.of_prop(id) {
            if let PropValue::Text(link) = value {
                out.entry(link.trim()).or_default().push(Place::Property { object, key: key.into() });
            }
        }
    }
    for part in &prj.parts {
        for link in std::iter::once(&part.datasheet).chain(part.links.iter().map(|l| &l.url)) {
            let place = Place::Part { number: part.number.clone() };
            let places = out.entry(link.trim()).or_default();
            if !places.contains(&place) {
                places.push(place);
            }
        }
    }
    out.remove("");
    out
}

/// The links of the project that name a file by a path, as written, with their places.
pub fn links(prj: &Project) -> Vec<(String, Vec<Place>)> {
    all(prj).into_iter().filter(|(link, _)| file_of(link).is_some()).map(|(link, places)| (link.to_string(), places)).collect()
}

/// The path a link names: a `file:` address, an absolute path or one relative to the project's folder. None for a web
/// or other address, a collected file and a text that is no path.
pub fn file_of(link: &str) -> Option<String> {
    let link = link.trim();
    let lower = link.to_ascii_lowercase();
    if link.is_empty() || lower.starts_with("www.") || lower.starts_with(SCHEME) {
        return None;
    }
    let path = if lower.starts_with("file:") {
        let rest = decoded(&link["file:".len()..])?;
        match rest.strip_prefix("//") {
            // file:///C:/a.pdf, file:///srv/a.pdf, file://localhost/srv/a.pdf
            Some(local) if local.starts_with('/') => local.to_string(),
            Some(host) => match host.split_once('/') {
                Some((name, rest)) if name.eq_ignore_ascii_case("localhost") => format!("/{rest}"),
                _ => format!("//{host}"),
            },
            None => rest,
        }
    } else if link.split_once(':').is_some_and(|(scheme, _)| scheme.chars().count() > 1) {
        return None;
    } else {
        link.to_string()
    };
    // The drive of a file address stands behind a slash.
    let path = match path.strip_prefix('/') {
        Some(rest) if rest.as_bytes().get(1) == Some(&b':') && rest.as_bytes()[0].is_ascii_alphabetic() => rest.to_string(),
        _ => path,
    };
    if path.contains(['<', '>', '"', '|', '?', '*', '{']) || path.chars().any(char::is_control) {
        return None;
    }
    let name = path.rsplit(['/', '\\']).next().unwrap_or_default();
    let ext = name.rsplit_once('.').map_or("", |(stem, ext)| if stem.is_empty() { "" } else { ext });
    let named = !ext.is_empty() && ext.len() <= 8 && ext.chars().all(|c| c.is_ascii_alphanumeric()) && ext.chars().any(|c| c.is_ascii_alphabetic());
    named.then_some(path)
}

/// `text` with its `%20` read; none when that is no text.
fn decoded(text: &str) -> Option<String> {
    let bytes = text.as_bytes();
    let (mut out, mut i) = (Vec::with_capacity(bytes.len()), 0);
    while i < bytes.len() {
        let hex = (bytes[i] == b'%').then(|| text.get(i + 1..i + 3)).flatten().filter(|h| h.bytes().all(|b| b.is_ascii_hexdigit()));
        match hex.and_then(|h| u8::from_str_radix(h, 16).ok()) {
            Some(b) => {
                out.push(b);
                i += 3;
            }
            None => {
                out.push(bytes[i]);
                i += 1;
            }
        }
    }
    String::from_utf8(out).ok()
}

/// What is known of the file a link names.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum State {
    /// In the project folder.
    Inside,
    /// Elsewhere on this computer, or a hidden file: taken only when named.
    Outside,
    /// On another computer: not looked at, taken only when named.
    Network,
    /// No file is there.
    Missing,
    /// Outside the folder the caller may use: not looked at, never taken.
    Refused,
}

/// A link of the project and the file it names.
#[derive(Clone, Debug, PartialEq)]
pub struct Found {
    pub link: String,
    pub places: Vec<Place>,
    /// The path as people write it.
    pub path: String,
    pub state: State,
    /// Of a file that was looked at.
    pub size: Option<u64>,
    /// The file itself, links on the way followed.
    real: PathBuf,
}

impl Found {
    /// Taken without being named.
    pub fn taken(&self) -> bool {
        self.state == State::Inside && self.size.is_some_and(|s| s <= LARGE)
    }

    /// The file itself: the same for every link that leads to it.
    pub fn file(&self) -> &Path {
        &self.real
    }

    /// `name` is the link or the path of the file.
    fn is(&self, name: &str) -> bool {
        let plain = |p: &str| {
            let p = p.trim().replace('\\', "/");
            if cfg!(windows) { p.to_lowercase() } else { p }
        };
        self.link == name.trim() || plain(&self.path) == plain(name)
    }
}

/// Whether a path names another computer or a device (`\\server\share`, `//server/share`).
fn network(path: &str) -> bool {
    let mut start = path.chars();
    matches!((start.next(), start.next()), (Some('/' | '\\'), Some('/' | '\\')))
}

/// `path` without `.` and `..`, by its text alone.
fn lexical(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for c in path.components() {
        match c {
            Component::ParentDir => {
                out.pop();
            }
            Component::CurDir => {}
            c => out.push(c),
        }
    }
    out
}

/// The files the links of `prj` name, looked up on the disk but not read. `project`: its file, whose folder the
/// relative ones start from; only the folder of a project folder or split project (`own_folder`) is the project's own.
/// `allowed`: the files the caller may use, none: any; it is asked first and what it refuses is not looked at.
pub fn scan(prj: &Project, project: Option<&Path>, own_folder: bool, allowed: Option<&dyn Fn(&Path) -> bool>) -> Vec<Found> {
    let folder = project.and_then(Path::parent).map(|f| std::path::absolute(f).unwrap_or_else(|_| f.to_path_buf()));
    let own = folder.as_deref().filter(|_| own_folder).and_then(|f| std::fs::canonicalize(f).ok());
    let look = |link: String, places: Vec<Place>| {
        let text = file_of(&link).unwrap_or_default();
        let given = Path::new(&text);
        let full = if given.is_absolute() || network(&text) { Some(given.to_path_buf()) } else { folder.as_ref().map(|f| f.join(given)) };
        let full = full.map(|p| lexical(&p));
        let path = full.as_deref().map_or(text.clone(), fsys::display_path);
        let mut found = Found { link, places, path, state: State::Missing, size: None, real: full.clone().unwrap_or_default() };
        let Some(full) = full else { return found };
        if allowed.is_some_and(|may| !may(&full)) {
            found.state = State::Refused;
            return found;
        }
        let beside = folder.as_ref().is_some_and(|f| full.starts_with(f));
        if network(&text) && !beside {
            found.state = State::Network;
            return found;
        }
        let Ok(real) = std::fs::canonicalize(&full) else { return found };
        if allowed.is_some_and(|may| !may(&real)) {
            found.state = State::Refused;
            return found;
        }
        let Some(size) = std::fs::metadata(&real).ok().filter(|m| m.is_file()).map(|m| m.len()) else { return found };
        // A hidden file (`.git/config`) is none a person linked to on purpose.
        let shown = |rest: &Path| rest.components().all(|c| !c.as_os_str().to_string_lossy().starts_with('.'));
        let inside = own.as_ref().and_then(|f| real.strip_prefix(f).ok()).is_some_and(shown);
        found.state = if inside { State::Inside } else { State::Outside };
        found.size = Some(size);
        found.real = real;
        found
    };
    links(prj).into_iter().map(|(link, places)| look(link, places)).collect()
}

/// The files of `found` to take: those of the project folder up to [`LARGE`], and the ones `named` names by their link
/// or path. An error, before anything is read, for a name no link has and for a file the caller may not use.
pub fn choose<'a>(found: &'a [Found], named: &[&str]) -> Result<Vec<&'a Found>, String> {
    for name in named {
        let mut of_name = found.iter().filter(|f| f.is(name)).peekable();
        if of_name.peek().is_none() {
            return Err(tr_fmt!("No link of the project names the file {}", name));
        }
        if let Some(f) = of_name.find(|f| f.state == State::Refused) {
            return Err(tr_fmt!("The file {} is outside the folder that may be used", f.path));
        }
    }
    Ok(found.iter().filter(|f| f.taken() || named.iter().any(|name| f.is(name))).collect())
}

/// Reads a file that was chosen, refused when it has more than `most` bytes: it may have grown, and the size of one on
/// another computer is not known before.
pub fn read(found: &Found, most: u64) -> Result<Document, String> {
    let mut bytes = Vec::new();
    std::fs::File::open(&found.real).and_then(|f| f.take(most.saturating_add(1)).read_to_end(&mut bytes)).map_err(|e| tr_fmt!("Cannot read {}: {}", found.path, io_error(&e)))?;
    if bytes.len() as u64 > most {
        return Err(tr_fmt!("{} is too large to be taken with the others", found.path));
    }
    let name = found.path.rsplit(['/', '\\']).next().unwrap_or_default();
    Ok(Document::new(name, &bytes))
}

/// The collected file a link names (`document:<name>`).
pub fn resolve<'a>(prj: &'a Project, link: &str) -> Option<&'a Document> {
    let name = openecraft_parts::collected_name(link)?;
    prj.collected_files.iter().find(|d| d.name == name)
}

/// The links of the project to files it does not hold: to a path, or to a collected file there is not.
pub fn missing(prj: &Project) -> Vec<String> {
    let lost = |link: &str| openecraft_parts::collected_name(link).is_some() && resolve(prj, link).is_none();
    all(prj).into_keys().filter(|link| file_of(link).is_some() || lost(link)).map(str::to_string).collect()
}

/// The names of the collected files a link leads to.
pub fn linked(prj: &Project) -> HashSet<&str> {
    all(prj).into_keys().filter_map(|link| resolve(prj, link)).map(|d| d.name.as_str()).collect()
}

/// The places whose link names the collected file `name`.
pub fn uses(prj: &Project, name: &str) -> Vec<Place> {
    all(prj).into_iter().filter(|(link, _)| resolve(prj, link).is_some_and(|d| d.name == name)).flat_map(|(_, places)| places).collect()
}

/// The released pages with one of `links` at a text, at the page or at a symbol of it.
fn released(prj: &Project, links: &HashSet<&str>) -> Refusal {
    let mut objects: HashSet<u64> = HashSet::new();
    for (id, _) in link_props(prj) {
        for (object, _, value) in prj.property_rows.of_prop(id) {
            if matches!(value, PropValue::Text(link) if links.contains(link.trim())) {
                objects.insert(object);
            }
        }
    }
    let changed = |page: &crate::model::Page| page.texts.iter().any(|t| links.contains(t.link.trim())) || objects.contains(&page.id) || page.symbols.iter().any(|s| objects.contains(&s.id));
    Refusal::of(prj, prj.pages.iter().filter(|page| page.locked && changed(page)).map(|page| page.id))
}

/// A link and the name of the collected file it leads to now.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Embedded {
    pub link: String,
    pub name: String,
}

/// A file name a link can hold.
fn plain_name(name: &str) -> String {
    let name: String = name.rsplit(['/', '\\']).next().unwrap_or_default().chars().filter(|c| !c.is_control()).collect();
    let name = name.trim();
    if name.is_empty() { "file".into() } else { name.into() }
}

/// Takes the files `files` (the link that names each, and its content) into the project and changes these links to
/// name them there. A file the project holds already is not taken twice; another file of a name in use gets a number
/// (`plan (2).pdf`). A link on a released page is refused. An error changes nothing. Whether the content of a file that was
/// not read here is base64 is for the caller to check: for large files that takes seconds.
pub fn embed(prj: &mut Project, files: Vec<(String, Document)>) -> Result<Vec<Embedded>, String> {
    let known: HashSet<String> = links(prj).into_iter().map(|(link, _)| link).collect();
    if let Some((link, _)) = files.iter().find(|(link, _)| !known.contains(link.trim())) {
        return Err(tr_fmt!("No link of the project names the file {}", link));
    }
    let released = released(prj, &files.iter().map(|(link, _)| link.trim()).collect());
    if !released.is_empty() {
        return Err(released.refuse());
    }
    let mut out = Vec::new();
    for (link, file) in files {
        let held = prj.collected_files.iter().find(|d| d.data == file.data).map(|d| d.name.clone());
        let name = held.unwrap_or_else(|| {
            let name = plain_name(&file.name);
            let (stem, ext) = name.rsplit_once('.').map_or((name.as_str(), String::new()), |(s, e)| (s, format!(".{e}")));
            let free = |n: &String| !prj.collected_files.iter().any(|d| d.name.eq_ignore_ascii_case(n));
            let name = std::iter::once(name.clone()).chain((2..).map(|k| format!("{stem} ({k}){ext}"))).find(free).unwrap_or_default();
            prj.collected_files.push(Document { name: name.clone(), data: file.data.clone() });
            name
        });
        out.push(Embedded { link: link.trim().into(), name });
    }
    let to: HashMap<&str, String> = out.iter().map(|e| (e.link.as_str(), format!("{SCHEME}{}", e.name))).collect();
    relink(prj, &to);
    Ok(out)
}

/// Changes the links that are a key of `to`.
fn relink(prj: &mut Project, to: &HashMap<&str, String>) {
    let new = |link: &str| to.get(link.trim());
    // Only the pages that change are touched: the others stay shared.
    for i in 0..prj.pages.len() {
        if prj.pages[i].texts.iter().any(|t| new(&t.link).is_some()) {
            for t in &mut prj.pages[i].texts {
                if let Some(link) = new(&t.link) {
                    t.link = link.clone();
                }
            }
        }
    }
    let props: Vec<PropId> = link_props(prj).into_iter().map(|(id, _)| id).collect();
    for id in props {
        for text in prj.property_rows.texts_mut(id) {
            if let Some(link) = new(text) {
                *text = link.clone();
            }
        }
    }
    for part in &mut prj.parts {
        for text in std::iter::once(&mut part.datasheet).chain(part.links.iter_mut().map(|l| &mut l.url)) {
            if let Some(link) = new(text) {
                *text = link.clone();
            }
        }
    }
}

/// Drops the collected file `name`; refused while a link names it.
pub fn remove(prj: &mut Project, name: &str) -> Result<(), String> {
    let at = prj.collected_files.iter().position(|d| d.name == name).ok_or_else(|| tr_fmt!("The project has no collected file {}", name))?;
    if !uses(prj, name).is_empty() {
        return Err(tr_fmt!("A link of the project names the collected file {}", name));
    }
    prj.collected_files.remove(at);
    Ok(())
}

/// Why a file of this state is not taken unless it is named, in a sentence for a list.
pub fn reason(found: &Found) -> &'static str {
    match found.state {
        State::Inside if found.taken() => "",
        State::Inside => tr("Larger than 20 MB"),
        State::Outside => tr("Outside the project folder"),
        State::Network => tr("On another computer, not looked at"),
        State::Missing => tr("Not found"),
        State::Refused => tr("Outside the folder that may be used"),
    }
}

#[cfg(test)]
mod tests;
