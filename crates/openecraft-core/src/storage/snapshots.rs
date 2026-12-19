//! Snapshots of the revisions and baselines of a project folder (plan 3.19, PR 1). A snapshot
//! is a list of file hashes, `revisions/<snapshot>.json`: the path of each file of the project
//! it keeps (as [`super::split`] names them, `models/` beside them) and the BLAKE3 hash of the
//! file. The files are in `revisions/files/<h2>/<hash>.<ext>`, each written once: the first
//! snapshot stores every file, each later one only those that changed. The snapshot is named
//! by the hash of its list, so taking the same state twice costs nothing.
//!
//! In a folder the record of a revision (`data/revisions.json`) names its snapshot instead of
//! holding its pages, and the record of a baseline (`data/baselines/`) names its snapshot
//! instead of holding the project ([`fold`]); reading fills them again ([`fill`]). In memory
//! nothing changes. A split project, an archive and the project server keep the pages and
//! projects in the records.
//!
//! A released revision and the baseline its release stored ([`Baseline::revision`]) keep one
//! snapshot, of the whole project (plan 3.19, PR 2): the record of the revision names it, the
//! record of the baseline holds neither project nor snapshot, and reading gives the revision the
//! pages of that project ([`pages_with_rows`]). They part when the pages differ (a page added by
//! `revision::start_next`, the baseline deleted): each keeps a snapshot of its own then.

use super::canonical::{written, Node};
use super::{file_stem, list_path as record_list_path, stamps, Files};
use crate::model::compare::{Baseline, Stored};
use crate::properties::pages_with_rows;
use crate::model::revision::Snapshot;
use crate::model::{Page, Project};
use openecraft_i18n::tr_fmt;
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, Weak};

/// The folder of the snapshots.
pub const DIR: &str = "revisions";
/// The folder of the files of the snapshots, by their hash.
const STORE: &str = "revisions/files";
const REVISIONS: &str = "data/revisions.json";
const BASELINES: &str = "data/baselines";
const SNAPSHOT: &str = "snapshot";

/// Path → BLAKE3 hash of the file.
type List = BTreeMap<String, String>;

/// The list of the snapshot `id`.
pub fn list_path(id: &str) -> String {
    format!("{DIR}/{id}.json")
}

/// Whether `name` (in a project folder) is the list of a snapshot, `revisions/<id>.json`.
pub fn is_list(name: &str) -> bool {
    name.strip_prefix(&format!("{DIR}/")).is_some_and(|rest| !rest.contains('/') && rest.ends_with(".json"))
}

/// Whether `id` can name a snapshot: a BLAKE3 hash in lowercase hex (a merge may bring in any text).
fn is_id(id: &str) -> bool {
    id.len() == 64 && id.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// The files of snapshots in the order to write them: each list after the files, so that a list
/// on disk names files that are there.
pub fn in_write_order(files: &Files) -> Vec<(&String, &Vec<u8>)> {
    let mut out: Vec<(&String, &Vec<u8>)> = files.iter().collect();
    out.sort_by_key(|(name, _)| is_list(name));
    out
}

/// Where the file `path` with the hash `hash` is kept: by its hash, with the extension of its name.
fn file_path(path: &str, hash: &str) -> String {
    let name = path.rsplit('/').next().unwrap_or(path);
    let ext = name.rsplit_once('.').map(|(_, ext)| ext).filter(|ext| !ext.is_empty() && ext.bytes().all(|b| b.is_ascii_alphanumeric())).map(|ext| format!(".{}", ext.to_ascii_lowercase())).unwrap_or_default();
    format!("{STORE}/{}/{hash}{ext}", &hash[..2.min(hash.len())])
}

/// The snapshot of `files`: its ID and the files that keep it (its list and each file).
pub fn take(files: &Files) -> Result<(String, Files), String> {
    let list: List = files.iter().map(|(path, content)| (path.clone(), stamps::hash(content))).collect();
    let bytes = super::canonical(&list)?;
    let id = stamps::hash(&bytes);
    let mut out: Files = files.iter().map(|(path, content)| (file_path(path, &list[path]), content.clone())).collect();
    out.insert(list_path(&id), bytes);
    Ok((id, out))
}

/// The files of the snapshot `id` by their paths, each read by `read` (a path in the folder).
pub fn files(id: &str, read: &dyn Fn(&str) -> Option<Vec<u8>>) -> Result<Files, String> {
    let at = list_path(id);
    let bytes = read(&at).ok_or_else(|| super::missing_file(&at))?;
    let list: List = serde_json::from_slice(&bytes).map_err(|e| tr_fmt!("Not a valid project file: {}", format!("{at}: {e}")))?;
    let mut out = Files::new();
    for (path, hash) in list {
        if !is_id(&hash) || path.split('/').any(|part| part.is_empty() || part == "..") {
            return Err(tr_fmt!("Not a valid project file: {}", at));
        }
        let kept = file_path(&path, &hash);
        let content = read(&kept).filter(|content| stamps::hash(content) == hash).ok_or_else(|| super::missing_file(&kept))?;
        out.insert(path, content);
    }
    Ok(out)
}

/// The snapshots this process took or read, by the pages or project they keep: a save takes a
/// snapshot of a revision or baseline again only when its pages or project are others.
static PAGES: Mutex<Vec<(Weak<Vec<Page>>, String)>> = Mutex::new(Vec::new());
static PROJECTS: Mutex<Vec<(Weak<Project>, String)>> = Mutex::new(Vec::new());

fn known<T>(cache: &Mutex<Vec<(Weak<T>, String)>>, of: &Arc<T>) -> Option<String> {
    let mut cache = cache.lock().ok()?;
    cache.retain(|(weak, _)| weak.strong_count() > 0);
    cache.iter().find(|(weak, _)| weak.upgrade().is_some_and(|held| Arc::ptr_eq(&held, of))).map(|(_, id)| id.clone())
}

fn remember<T>(cache: &Mutex<Vec<(Weak<T>, String)>>, of: &Arc<T>, id: &str) {
    if let Ok(mut cache) = cache.lock() {
        cache.retain(|(weak, _)| weak.strong_count() > 0 && !weak.upgrade().is_some_and(|held| Arc::ptr_eq(&held, of)));
        cache.push((Arc::downgrade(of), id.to_string()));
    }
}

/// Pages of revisions and projects of baselines found to agree ([`paired`]), while both live.
static PAIRED: Mutex<Vec<(Weak<Vec<Page>>, Weak<Project>)>> = Mutex::new(Vec::new());

/// Whether the revision `r` and its release baseline `b` keep the same pages.
fn agree(r: &Snapshot, b: &Stored) -> bool {
    let held = |pairs: &Vec<(Weak<Vec<Page>>, Weak<Project>)>| pairs.iter().any(|(p, q)| p.upgrade().is_some_and(|p| Arc::ptr_eq(&p, &r.0)) && q.upgrade().is_some_and(|q| Arc::ptr_eq(&q, &b.0)));
    if PAIRED.lock().is_ok_and(|pairs| held(&pairs)) {
        return true;
    }
    let same = *pages_with_rows(&b.0) == **r.0;
    if same {
        if let Ok(mut pairs) = PAIRED.lock() {
            pairs.retain(|(p, q)| p.strong_count() > 0 && q.strong_count() > 0);
            pairs.push((Arc::downgrade(&r.0), Arc::downgrade(&b.0)));
        }
    }
    same
}

/// The released revisions of `prj` kept as one snapshot with the baseline their release stored:
/// revision index → baseline index. Names are matched once each; a record whose snapshot could
/// not be read stays paired.
fn paired(prj: &Project) -> BTreeMap<usize, usize> {
    let once = |n: usize| n == 1;
    prj.revisions
        .iter()
        .enumerate()
        .filter(|(_, r)| r.state == crate::model::revision::State::Released && once(prj.revisions.iter().filter(|o| o.name == r.name).count()))
        .filter_map(|(i, r)| {
            let mut found = prj.baselines.iter().enumerate().filter(|(_, b)| !r.name.is_empty() && b.revision == r.name);
            let (bi, b) = found.next().filter(|_| found.next().is_none())?;
            let unread = r.pages.is_empty() && b.project.is_default() && b.snapshot.is_empty() && is_id(&r.snapshot);
            (unread || agree(&r.pages, &b.project)).then_some((i, bi))
        })
        .collect()
}

/// The project a revision's snapshot keeps: its pages.
fn pages_project(pages: &[Page]) -> Project {
    Project { pages: pages.to_vec(), ..Default::default() }
}

/// The ID of the snapshot of `project` (made by `make` when it is no known one, or its list is not
/// `present`), its files added to `out` when not `present`.
fn snapshot_of<T>(cache: &Mutex<Vec<(Weak<T>, String)>>, of: &Arc<T>, make: impl FnOnce() -> Project, beside: &dyn Fn() -> Files, present: &dyn Fn(&str) -> bool, out: &mut Files) -> Result<String, String> {
    // A list is written after its files: one that is there names files that are there.
    if let Some(id) = known(cache, of).filter(|id| present(&list_path(id)) || out.contains_key(&list_path(id))) {
        return Ok(id);
    }
    let mut files = super::split(&make())?;
    files.extend(beside());
    let (id, kept) = take(&files)?;
    out.extend(kept.into_iter().filter(|(path, _)| !present(path)));
    remember(cache, of, &id);
    Ok(id)
}

/// Puts the record `node` (a map) in the form of a folder: without the field `field`, naming the snapshot `id`.
fn name_snapshot(node: &mut Node, field: &str, id: &str) {
    if let Node::Map(fields) = node {
        fields.retain(|(key, _)| key != field && key != SNAPSHOT);
        fields.push((SNAPSHOT.into(), Node::Value(id.into())));
    }
}

/// The files of a save of a project folder: `files` (the split of `prj`) with the records of the
/// revisions and baselines among them in the form of a folder, naming their snapshots; returns the
/// files of the snapshots that are not `present` yet. The files `beside` gives (`models/`) go into
/// every snapshot taken: a snapshot holds what the project needs.
pub fn fold(prj: &Project, files: &mut Files, beside: &dyn Fn() -> Files, present: &dyn Fn(&str) -> bool) -> Result<Files, String> {
    let mut out = Files::new();
    let pairs = paired(prj);
    let released: std::collections::BTreeSet<usize> = pairs.values().copied().collect();
    // Read once, and only for a snapshot that is taken.
    let read = std::cell::OnceCell::new();
    let beside = || read.get_or_init(beside).clone();
    let beside: &dyn Fn() -> Files = &beside;
    if let Some(content) = files.get(REVISIONS) {
        let mut node: Node = serde_json::from_slice(content).map_err(|e| e.to_string())?;
        if let Node::List(records) = &mut node {
            if records.len() == prj.revisions.len() {
                for (i, (record, r)) in records.iter_mut().zip(&prj.revisions).enumerate() {
                    // A record whose snapshot could not be read keeps naming it.
                    let id = if r.pages.is_empty() && is_id(&r.snapshot) {
                        r.snapshot.clone()
                    } else if let Some(b) = pairs.get(&i).map(|bi| &prj.baselines[*bi]) {
                        snapshot_of(&PROJECTS, &b.project.0, || (*b.project.0).clone(), beside, present, &mut out)?
                    } else {
                        snapshot_of(&PAGES, &r.pages.0, || pages_project(&r.pages.0), beside, present, &mut out)?
                    };
                    name_snapshot(record, "pages", &id);
                }
                files.insert(REVISIONS.into(), written(&node));
            }
        }
    }
    let whole = format!("{BASELINES}.json");
    let baseline = |bi: usize, b: &Baseline, node: &mut Node, out: &mut Files| -> Result<(), String> {
        if released.contains(&bi) {
            // Its project is the snapshot of its revision.
            if let Node::Map(fields) = node {
                fields.retain(|(key, _)| key != "project" && key != SNAPSHOT);
            }
            return Ok(());
        }
        let id = if b.project.is_default() && is_id(&b.snapshot) { b.snapshot.clone() } else { snapshot_of(&PROJECTS, &b.project.0, || (*b.project.0).clone(), beside, present, out)? };
        name_snapshot(node, "project", &id);
        Ok(())
    };
    if let Some(content) = files.get(&whole) {
        let mut node: Node = serde_json::from_slice(content).map_err(|e| e.to_string())?;
        if let Node::List(records) = &mut node {
            if records.len() == prj.baselines.len() {
                for (bi, (record, b)) in records.iter_mut().zip(&prj.baselines).enumerate() {
                    baseline(bi, b, record, &mut out)?;
                }
                files.insert(whole, written(&node));
            }
        }
    } else {
        for (bi, b) in prj.baselines.iter().enumerate() {
            let path = record_list_path(BASELINES, &file_stem(&b.name), true);
            let Some(content) = files.get(&path) else { continue };
            let mut node: Node = serde_json::from_slice(content).map_err(|e| e.to_string())?;
            baseline(bi, b, &mut node, &mut out)?;
            files.insert(path, written(&node));
        }
    }
    Ok(out)
}

/// Fills the revisions and baselines of `prj` read from a project folder whose records name
/// their snapshots: each snapshot is read from the files `read` gives (paths in the folder) by
/// `open` (`store::layout::read_files`). A revision keeps the pages of its snapshot, a baseline
/// its project; a release baseline whose record holds neither takes the project of the snapshot
/// of its revision, and the revision the pages of that project. A record whose snapshot is missing or damaged keeps what it holds and names the
/// snapshot still, so that a save keeps the name (the file check names a missing list).
pub fn fill(prj: &mut Project, read: &dyn Fn(&str) -> Option<Vec<u8>>, open: &dyn Fn(&Files) -> Result<Project, String>) {
    let mut read_ids: BTreeMap<String, Arc<Project>> = BTreeMap::new();
    let mut project = |id: &str| -> Option<Arc<Project>> {
        if let Some(found) = read_ids.get(id) {
            return Some(found.clone());
        }
        let kept = Some(id).filter(|id| is_id(id)).and_then(|id| files(id, read).ok())?;
        let opened = Arc::new(open(&kept).ok()?);
        read_ids.insert(id.to_string(), opened.clone());
        Some(opened)
    };
    let unread = |b: &Baseline| !b.revision.is_empty() && b.snapshot.is_empty() && b.project.is_default();
    let stubs: Vec<usize> = (0..prj.baselines.len()).filter(|bi| unread(&prj.baselines[*bi])).collect();
    for bi in stubs {
        let name = prj.baselines[bi].revision.clone();
        let mut of = prj.revisions.iter().enumerate().filter(|(_, r)| r.name == name);
        let Some((i, _)) = of.next().filter(|_| of.next().is_none()) else { continue };
        let r = &prj.revisions[i];
        if r.snapshot.is_empty() || !r.pages.is_empty() {
            continue;
        }
        if let Some(kept) = project(&r.snapshot) {
            let pages = Snapshot(Arc::new(pages_with_rows(&kept).into_owned()));
            remember(&PROJECTS, &kept, &r.snapshot);
            if let Ok(mut pairs) = PAIRED.lock() {
                pairs.push((Arc::downgrade(&pages.0), Arc::downgrade(&kept)));
            }
            prj.baselines[bi].project = Stored(kept);
            prj.revisions[i].pages = pages;
        }
    }
    for r in prj.revisions.iter_mut().filter(|r| !r.snapshot.is_empty() && r.pages.0.is_empty()) {
        if let Some(kept) = project(&r.snapshot) {
            // Taken of pages with their rows as values (`properties::pages_with_rows`), so read back alike.
            r.pages = Snapshot(Arc::new(kept.pages.clone()));
            remember(&PAGES, &r.pages.0, &r.snapshot);
        }
    }
    // A record that names its snapshot holds no project: it reads as the default one.
    for b in prj.baselines.iter_mut().filter(|b| !b.snapshot.is_empty() && b.project.is_default()) {
        if let Some(kept) = project(&b.snapshot) {
            b.project = Stored(kept);
            remember(&PROJECTS, &b.project.0, &b.snapshot);
        }
    }
}

#[cfg(test)]
mod tests;
