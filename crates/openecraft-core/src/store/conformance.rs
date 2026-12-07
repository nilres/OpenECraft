//! The checks every [`ProjectStore`] must pass. A backend runs [`suite`] with a way
//! to make a store that holds a project and a way to reopen a store from where it
//! keeps its data (for a store without storage: the store itself).

use super::*;
/// Runs all checks on `demo`, a project with at least three pages. `make` returns an empty location's store holding the project;
/// `reopen` returns a store read anew from the data of the one given.
pub fn suite<S: ProjectStore>(demo: &Project, make: impl Fn(&Project) -> S, reopen: impl Fn(S) -> S) {
    round_trip(demo, &make);
    commit_then_reload(demo, &make, &reopen);
    removals(demo, &make, &reopen);
    save_whole(demo, &make, &reopen);
    unknown_files_are_kept(demo, &make, &reopen);
    files_by_hash(demo, &make, &reopen);
    empty_project(&make, &reopen);
    large_project(demo, &make, &reopen);
    graphics_files(demo, &make, &reopen);
    group_files(demo, &make, &reopen);
    part_files(demo, &make, &reopen);
}

/// For stores that count changes made behind their back: `interfere` changes the
/// page file `name` to `theirs` outside the store, after the store was read. A commit
/// that touches that page fails, the page stays as the other program wrote it, and
/// the other changes of the commit are stored.
pub fn foreign_change<S: ProjectStore>(demo: &Project, make: impl Fn(&Project) -> S, interfere: impl Fn(&mut S, &str, &[u8])) {
    let mut store = make(demo);
    store.load().unwrap();
    let page = format!("pages/{}.json", demo.pages[0].id);
    let mut other = demo.clone();
    other.pages[0].name.push_str(" (other)");
    let theirs = storage::split(&other).unwrap()[&page].clone();
    interfere(&mut store, &page, &theirs);
    let mut mine = demo.clone();
    mine.pages[0].name.push_str(" (mine)");
    mine.pages[1].name.push_str(" (mine)");
    let set = Changeset::between(Some(demo), &mine).unwrap();
    assert!(store.commit(&set).is_err(), "a commit over a foreign change is not reported as stored");
    assert_eq!(store.meta().revision, 0);
    assert!(store.saved().foreign > 0, "the foreign change is counted, for the warning of the front ends");
    assert_eq!(store.read_file(&page).unwrap().as_deref(), Some(&theirs[..]), "the foreign change is kept");
    let second = store.read_file(&format!("pages/{}.json", demo.pages[1].id)).unwrap().unwrap();
    assert!(String::from_utf8_lossy(&second).contains("(mine)"), "the other changes are stored");
}

fn empty_project<S: ProjectStore>(make: &impl Fn(&Project) -> S, reopen: &impl Fn(S) -> S) {
    let prj = Project::default();
    let store = reopen(make(&prj));
    assert!(holds(store.load().unwrap().project, &prj), "a new empty project");
}

/// A project read from a store is `prj`. The id counter is not in the files of a
/// folder: what is read counts on after the ids in use (`crate::working_copy`).
fn holds(read: Project, prj: &Project) -> bool {
    Project { next_id: prj.next_id, ..read } == *prj
}

/// Some thousand pages: stored whole, then edited and shortened by one commit.
fn large_project<S: ProjectStore>(demo: &Project, make: &impl Fn(&Project) -> S, reopen: &impl Fn(S) -> S) {
    let mut old = demo.clone();
    for n in 0..3000 {
        let id = old.new_id();
        old.pages.push(Page::new(id, &n.to_string(), "Bulk", crate::model::PageKind::Schematic));
    }
    let mut store = make(&old);
    assert!(holds(store.load().unwrap().project, &old));
    let mut new = old.clone();
    new.pages.truncate(old.pages.len() - 1000);
    new.pages[10].name.push_str(" (edited)");
    let set = Changeset::between(Some(&old), &new).unwrap();
    assert_eq!(set.removed.iter().filter(|name| !name.ends_with(storage::graphics::EXT)).count(), 1000);
    store.commit(&set).unwrap();
    let store = reopen(store);
    assert!(holds(store.load().unwrap().project, &new), "the large project survives a commit and a reopen");
    assert_eq!(store.read_page(new.pages[10].id).unwrap().as_ref(), Some(&new.pages[10]));
}

/// The demo with a page less, a page changed and a page more.
fn edited(old: &Project) -> Project {
    let mut prj = old.clone();
    let gone = prj.pages.remove(1).id;
    prj.pages[0].name.push_str(" (edited)");
    let id = prj.new_id();
    assert_ne!(id, gone);
    prj.pages.push(Page::new(id, "9", "Added", crate::model::PageKind::Schematic));
    prj
}

fn round_trip<S: ProjectStore>(demo: &Project, make: &impl Fn(&Project) -> S) {
    let prj = demo.clone();
    let store = make(&prj);
    let loaded = store.load().unwrap();
    assert!(holds(loaded.project.clone(), &prj), "load gives the stored project");
    assert!(!loaded.conversion.converted());
    for pg in &prj.pages {
        assert_eq!(store.read_page(pg.id).unwrap().as_ref(), Some(pg), "page {}", pg.id);
    }
    assert!(store.read_page(u64::MAX).unwrap().is_none());
    assert_eq!(store.meta().revision, 0);
    assert_eq!(store.meta().layout, storage::LAYOUT);
}

fn commit_then_reload<S: ProjectStore>(demo: &Project, make: &impl Fn(&Project) -> S, reopen: &impl Fn(S) -> S) {
    let old = demo.clone();
    let new = edited(&old);
    let mut store = make(&old);
    let set = Changeset::between(Some(&old), &new).unwrap();
    assert!(!set.is_empty());
    assert!(!set.pages.is_empty() && !set.records.is_empty(), "the index and the pages differ");
    assert_eq!(store.commit(&set).unwrap(), 1);
    assert!(holds(store.load().unwrap().project, &new));
    let store = reopen(store);
    assert!(holds(store.load().unwrap().project, &new), "the commit survives a reopen");
    // An unchanged project changes no page and removes nothing (the index is always written).
    let same = Changeset::between(Some(&new), &new).unwrap();
    assert!(same.pages.is_empty() && same.removed.is_empty());
}

fn removals<S: ProjectStore>(demo: &Project, make: &impl Fn(&Project) -> S, reopen: &impl Fn(S) -> S) {
    let old = demo.clone();
    let mut new = old.clone();
    let gone = new.pages.pop().unwrap().id;
    let set = Changeset::between(Some(&old), &new).unwrap();
    assert!(set.removed.contains(&format!("pages/{gone}.json")));
    let mut store = make(&old);
    store.commit(&set).unwrap();
    let store = reopen(store);
    assert!(store.read_page(gone).unwrap().is_none());
    assert!(holds(store.load().unwrap().project, &new));
}

/// A full save stores the project as it is (pages added, changed and dropped) and counts what it wrote.
fn save_whole<S: ProjectStore>(demo: &Project, make: &impl Fn(&Project) -> S, reopen: &impl Fn(S) -> S) {
    let mut store = make(demo);
    let new = edited(demo);
    let saved = store.save_counted(&new).unwrap();
    assert!(saved.changed > 0 && saved.foreign == 0, "a save counts the files it wrote: {saved:?}");
    assert_eq!(store.saved(), saved);
    assert!(store.meta().revision >= 1);
    assert!(holds(store.load().unwrap().project, &new), "the save stores the project");
    let mut store = reopen(store);
    assert!(holds(store.load().unwrap().project, &new), "the save survives a reopen");
    // The same project again writes less than the first save.
    store.save(&new).unwrap();
    assert!(holds(store.load().unwrap().project, &new));
    // At most the one row of the revision / manifest changes.
    assert!(store.saved().changed <= 1, "an unchanged project writes nothing but the revision: {:?}", store.saved());
}

/// Files the store does not know are neither dropped nor changed.
fn unknown_files_are_kept<S: ProjectStore>(demo: &Project, make: &impl Fn(&Project) -> S, reopen: &impl Fn(S) -> S) {
    let prj = demo.clone();
    let mut store = make(&prj);
    let mut set = Changeset::default();
    set.records.insert("data/from_the_future/a.json".into(), b"{\"a\":1}\n".to_vec());
    store.commit(&set).unwrap();
    const UNKNOWN: &str = "data/from_the_future/a.json";
    let kept = |store: &S| assert_eq!(store.read_file(UNKNOWN).unwrap().as_deref(), Some(&b"{\"a\":1}
"[..]));
    kept(&store);
    let mut store = reopen(store);
    kept(&store);
    assert!(holds(store.load().unwrap().project, &prj));
    // A later commit of the project leaves it alone.
    let new = edited(&prj);
    store.commit(&Changeset::between(Some(&prj), &new).unwrap()).unwrap();
    kept(&store);
    kept(&reopen(store));
}

fn files_by_hash<S: ProjectStore>(demo: &Project, make: &impl Fn(&Project) -> S, reopen: &impl Fn(S) -> S) {
    let mut store = make(demo);
    let hash = store.put_file("PDF", b"%PDF-1.4 test").unwrap();
    assert_eq!(hash.len(), 64);
    let files = store.meta().files;
    assert_eq!(store.put_file("pdf", b"%PDF-1.4 test").unwrap(), hash, "same content, same hash");
    assert_eq!(store.meta().files, files, "nothing stored twice");
    assert!(store.read_file(&format!("files/{hash}.pdf")).unwrap().is_some(), "named as the split format names it");
    let bare = store.put_file("", b"no extension").unwrap();
    assert_eq!(store.get_file(&hash).unwrap().as_deref(), Some(&b"%PDF-1.4 test"[..]));
    assert!(store.get_file(&"0".repeat(64)).unwrap().is_none());
    let store = reopen(store);
    assert_eq!(store.get_file(&hash).unwrap().as_deref(), Some(&b"%PDF-1.4 test"[..]));
    assert_eq!(store.get_file(&bare).unwrap().as_deref(), Some(&b"no extension"[..]), "kept after a reopen");
}

/// The graphics of a page in its own file (`pages/<id>.graphics.json`): stored, kept empty when
/// the drawing goes, removed with the page.
fn graphics_files<S: ProjectStore>(demo: &Project, make: &impl Fn(&Project) -> S, reopen: &impl Fn(S) -> S) {
    let old = demo.clone();
    let p = old.pages.iter().position(|pg| storage::graphics::Graphics::of(pg).is_empty()).expect("a page without drawn content");
    let mut drawn = old.clone();
    let id = drawn.new_id();
    drawn.pages[p].shapes.push(crate::model::Shape { id, ..Default::default() });
    let (page, path) = (drawn.pages[p].id, storage::graphics::path(drawn.pages[p].id));
    let mut store = make(&old);
    let set = Changeset::between(Some(&old), &drawn).unwrap();
    assert!(set.pages.contains_key(&path), "{:?}", set.pages.keys());
    store.commit(&set).unwrap();
    let mut store = reopen(store);
    assert!(store.read_file(&path).unwrap().is_some());
    assert_eq!(store.read_page(page).unwrap().as_ref(), Some(&drawn.pages[p]));
    store.commit(&Changeset::between(Some(&drawn), &old).unwrap()).unwrap();
    assert_eq!(store.read_file(&path).unwrap(), Some(storage::graphics::empty_file()), "the file of a page stays");
    let mut gone = old.clone();
    gone.pages.remove(p);
    store.commit(&Changeset::between(Some(&old), &gone).unwrap()).unwrap();
    let store = reopen(store);
    assert!(store.read_file(&path).unwrap().is_none(), "the page took its graphics file along");
    assert!(holds(store.load().unwrap().project, &gone));
}

/// Parts in files by their number (`data/parts/SIE/3RT2015-1BB41.json`, the library files of a
/// project folder): numbers that need escaping and two that differ only in case, each changed
/// and removed on its own.
fn part_files<S: ProjectStore>(demo: &Project, make: &impl Fn(&Project) -> S, reopen: &impl Fn(S) -> S) {
    let mut old = demo.clone();
    for number in ["SIE.3RT2015-1BB41", "SIE.3rt2015-1bb41", "PXC.A/B:C|D", "CON", "NUL.AUX.1", "X.end.", "NODOT", "SIE..A1", "A.123", "MUE.A\u{308}B-1", "X.\u{212a}", "SIE.3RT2015\u{ad}1BB41", "SIE.\u{a0}A\u{a0}", "X.\u{90e8}\u{4ef6}\u{756a}\u{53f7}"] {
        old.parts.push(openecraft_parts::Part { number: number.into(), ..Default::default() });
    }
    let mut store = reopen(make(&old));
    assert!(holds(store.load().unwrap().project, &old));
    let mut last = old.clone();
    for step in 0..3 {
        let mut next = last.clone();
        match step {
            0 => next.parts.iter_mut().filter(|p| p.number.starts_with("SIE.")).for_each(|p| p.description = p.number.clone()),
            1 => next.parts.retain(|p| p.number != "SIE.3RT2015-1BB41"),
            _ => next.parts.retain(|p| !p.number.contains(['/', '|'])),
        }
        let set = store.changes(Some(&last), &next, false).unwrap();
        store.commit(&set).unwrap();
        store = reopen(store);
        assert!(holds(store.load().unwrap().project, &next), "step {step}");
        last = next;
    }
}

/// Cables in group files by id (`data/cables/0.0-15.json`); one above 64 KB in a file of its own
/// that it keeps down to 48 KB ([`ProjectStore::changes`]), then back in its group.
fn group_files<S: ProjectStore>(demo: &Project, make: &impl Fn(&Project) -> S, reopen: &impl Fn(S) -> S) {
    let mut old = demo.clone();
    let id = old.new_id();
    old.cables.push(crate::model::Cable { id, tag: "-W900".into(), ..Default::default() });
    let sized = |kb: usize| {
        let mut prj = old.clone();
        prj.cables.last_mut().unwrap().description = "x".repeat(kb * 1024);
        prj
    };
    let (group, alone) = (storage::group_path("data/cables", id), storage::alone_path("data/cables", id));
    let mut store = make(&old);
    assert!(store.read_file(&group).unwrap().is_some());
    let mut last = old.clone();
    for (kb, own) in [(70, true), (56, true), (40, false), (56, false)] {
        let next = sized(kb);
        let set = store.changes(Some(&last), &next, false).unwrap();
        store.commit(&set).unwrap();
        store = reopen(store);
        assert_eq!(store.read_file(&alone).unwrap().is_some(), own, "{kb} KB");
        assert!(holds(store.load().unwrap().project, &next), "{kb} KB");
        last = next;
    }
}
