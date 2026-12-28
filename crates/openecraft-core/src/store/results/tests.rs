use super::*;
use crate::fsys::MemoryFs;
use crate::sample::demo_project;
use crate::store::layout::with_open_cache;
use crate::store::{ProjectFolderStore, ProjectStore};
use std::sync::Arc;

const MANIFEST: &str = "/mem/results/plant/Plant.oecproj";

fn ctx(secret: &str, build: &str) -> Context {
    Context::new(secret.as_bytes(), build)
}

/// The place of the user `secret` and the build `build` in the folder of [`MANIFEST`], opened to edit.
fn place(fs: &Fs, secret: &str, build: &str) -> Place {
    with_open_cache(ctx(secret, build), || {
        let store = ProjectFolderStore::open_in(fs, Path::new(MANIFEST)).unwrap();
        store.load().unwrap();
        store.results().unwrap()
    })
}

fn folder() -> Fs {
    let fs: Fs = Arc::new(MemoryFs::default());
    ProjectFolderStore::create_in(&fs, Path::new(MANIFEST), &demo_project()).unwrap();
    fs
}

fn results() -> Results {
    Results::from([("a".to_string(), b"one".to_vec()), ("b".to_string(), Vec::new())])
}

fn path(place: &Place) -> PathBuf {
    Path::new(MANIFEST).parent().unwrap().join(place.file())
}

#[test]
fn results_are_read_back_by_the_user_and_the_build_that_wrote_them_only() {
    let fs = folder();
    let mine = place(&fs, "me", "build 1");
    assert_eq!(mine.read(), Results::new(), "no cache yet");
    assert_eq!(mine.write(|| Some(results())).run(&|| false), Ok(true));
    assert_eq!(mine.read(), results());
    assert_eq!(place(&fs, "me", "build 1").read(), results());
    assert_eq!(place(&fs, "me", "build 2").read(), Results::new(), "another build");
    let other = place(&fs, "other", "build 1");
    assert_ne!(other.file(), mine.file());
    assert_eq!(other.read(), Results::new());
    // The file of another user under the own name: its hash has another key.
    assert_eq!(other.write(|| Some(Results::new())).run(&|| false), Ok(true));
    fs.write(&path(&mine), &fs.read(&path(&other)).unwrap()).unwrap();
    assert_eq!(mine.read(), Results::new());
}

#[test]
fn a_damaged_or_foreign_cache_is_a_miss() {
    let fs = folder();
    let place = place(&fs, "me", "build");
    place.write(|| Some(results())).run(&|| false).unwrap();
    let good = fs.read(&path(&place)).unwrap();
    let mut flipped = good.clone();
    *flipped.last_mut().unwrap() ^= 1;
    let open = fs.read(&Path::new(MANIFEST).parent().unwrap().join(ctx("me", "build").file())).unwrap();
    // One bit changed, cut short, longer, empty, and the open cache of the same user.
    for bytes in [flipped, good[..good.len() - 1].to_vec(), [good.as_slice(), b"x"].concat(), Vec::new(), open] {
        fs.write(&path(&place), &bytes).unwrap();
        assert_eq!(place.read(), Results::new());
    }
    place.write(|| Some(results())).run(&|| false).unwrap();
    assert_eq!(place.read(), results(), "written anew");
}

/// A cache longer than the limit is not read, whoever wrote it, and none is written.
#[test]
fn a_cache_over_the_limit_is_neither_read_nor_written() {
    let fs = folder();
    let mut place = place(&fs, "me", "build");
    assert_eq!(place.write(|| Some(results())).run(&|| false), Ok(true));
    let written = fs.read(&path(&place)).unwrap();
    place.limit = written.len() as u64;
    assert_eq!(place.read(), results());
    place.limit -= 1;
    assert_eq!(place.read(), Results::new());
    let longer = Results::from([("a".to_string(), vec![0; written.len()])]);
    assert_eq!(place.write(|| Some(longer)).run(&|| false), Ok(false));
    assert_eq!(fs.read(&path(&place)).unwrap(), written, "the one before stays");
}

/// The write of the results and that of the open cache of one folder do not stop each other; a
/// newer write of the results stops the one before.
#[test]
fn the_newest_write_of_the_results_wins_beside_the_open_cache() {
    let fs = folder();
    let place = place(&fs, "me", "build");
    let open = Write::new(&*fs, Path::new(MANIFEST).parent().unwrap(), |stop| Ok(!stop()));
    let old = place.write(|| Some(Results::new()));
    let new = place.write(|| Some(results()));
    assert_eq!(open.run(&|| false), Ok(true));
    assert_eq!(new.run(&|| false), Ok(true));
    assert_eq!(old.run(&|| false), Err(cache::STOPPED.into()));
    assert_eq!(place.read(), results());
}

/// A reader never writes a cache, and one without a build ID has none.
#[test]
fn a_folder_not_opened_to_edit_has_no_results() {
    let fs = folder();
    let open = || ProjectFolderStore::open_in(&fs, Path::new(MANIFEST)).unwrap();
    let copy: Fs = Arc::new(MemoryFs::default());
    ProjectFolderStore::create_in(&copy, Path::new(MANIFEST), &demo_project()).unwrap();
    assert!(open().results().is_none(), "no context");
    assert!(with_open_cache(ctx("me", "build"), || open().without_copies().results()).is_none());
}

#[test]
fn the_keys_name_everything_the_project_holds() {
    let prj = demo_project();
    let keys = Keys::of(&prj, "en").unwrap();
    assert_eq!(Keys::of(&prj.clone(), "en").unwrap(), keys);
    let changed = |edit: fn(&mut Project)| {
        let mut other = prj.clone();
        edit(&mut other);
        let other = Keys::of(&other, "en").unwrap();
        assert_ne!(other.project, keys.project);
        (0..keys.pages.len()).filter(|i| other.pages[*i] != keys.pages[*i]).collect::<Vec<_>>()
    };
    let all: Vec<usize> = (0..prj.pages.len()).collect();
    assert_eq!(changed(|p| p.pages[1].name.push('x')), [1]);
    assert_eq!(changed(|p| p.pages[1].graphics_mut().shapes_mut().push(Default::default())), [1], "its drawing");
    assert!(changed(|p| p.parts[0].description.push('x')).is_empty(), "a part is not of a page");
    assert!(changed(|p| p.revisions.push(crate::model::revision::Revision { pages: crate::model::revision::Snapshot(Arc::new(vec![p.pages[0].clone()].into())), ..Default::default() })).is_empty());
    let other = Keys::of(&prj, "de").unwrap();
    assert!(other.project != keys.project && all.iter().all(|i| other.pages[*i] != keys.pages[*i]));
}

/// [`folder`] with a drawing, which has a graphics file.
fn drawn_folder() -> Fs {
    let (fs, mut prj): (Fs, _) = (Arc::new(MemoryFs::default()), demo_project());
    let id = prj.new_id();
    prj.pages[0].graphics_mut().shapes_mut().push(crate::model::Shape { id, ..Default::default() });
    ProjectFolderStore::create_in(&fs, Path::new(MANIFEST), &prj).unwrap();
    fs
}

/// The name of a content is the same for a drawing in memory and in its file, and leaves out what is not read.
#[test]
fn a_content_has_one_name_in_memory_and_in_its_files() {
    let fs = drawn_folder();
    let load = || ProjectFolderStore::open_in(&fs, Path::new(MANIFEST)).unwrap().load().unwrap().project;
    let key = |prj: &Project, graphics: bool| content_key(prj, graphics, &"module").unwrap();
    let mut held = load();
    assert!(held.pages.iter().any(|p| p.graphics_on_disk().is_some()));
    let (before, plain) = (key(&held, true), key(&held, false));
    assert_eq!(key(&load(), true), before);
    assert_ne!(before, plain);
    assert_ne!(content_key(&held, true, &"another module").unwrap(), before);
    let id = held.new_id();
    let page = held.pages.iter().position(|p| p.graphics_on_disk().is_some()).unwrap();
    held.pages[page].graphics_mut().shapes_mut().push(crate::model::Shape { id, ..Default::default() });
    assert!(held.pages[page].graphics_on_disk().is_none(), "the edited drawing is in memory");
    let edited = key(&held, true);
    assert_ne!(edited, before);
    ProjectFolderStore::open_in(&fs, Path::new(MANIFEST)).unwrap().save(&held).unwrap();
    let again = load();
    assert!(again.pages[page].graphics_on_disk().is_some());
    assert_eq!((key(&again, true), key(&again, false)), (edited, key(&held, false)), "its file has the name it had in memory");
    // An order of the pages is a content too.
    let mut turned = again.clone();
    turned.pages.swap(0, 1);
    assert_ne!(key(&turned, false), key(&again, false));
}

#[test]
fn the_findings_of_plugins_give_way_when_all_is_over_the_limit() {
    let mut place = place(&folder(), "me", "build");
    place.limit = size(&results()) + 1000;
    let with = |bytes: usize| results().into_iter().chain([(format!("{CONTENT}x"), vec![0; bytes])]).collect::<Results>();
    let write = |place: &Place, results: Results| place.write(move || Some(results)).run(&|| false);
    assert_eq!(write(&place, with(10)), Ok(true));
    assert_eq!(place.read(), with(10));
    assert_eq!(write(&place, with(5000)), Ok(true));
    assert_eq!(place.read(), results(), "those of the program are kept");
}

/// Another check reads a drawing from a file replaced since the open, or fails to, while this one is named (here in the
/// function that names it): what this one finds then is not kept, whether the other keeps the drawing or not.
#[test]
fn a_file_found_changed_while_a_check_is_named_keeps_nothing() {
    use crate::analysis::Analysis;
    use crate::ext::{Check, CheckQueries, Findings, Reads};
    use crate::model::Page;
    use crate::report_queries::Area;
    let found = |content: Option<&[u8]>, option: bool, other: fn(&Page)| {
        let fs = drawn_folder();
        let mut prj = ProjectFolderStore::open_in(&fs, Path::new(MANIFEST)).unwrap().load().unwrap().project;
        let page = prj.pages.iter().position(|p| p.graphics_on_disk().is_some_and(|cell| !cell.is_loaded())).unwrap();
        let read = prj.pages[page].clone();
        let file = Path::new(MANIFEST).parent().unwrap().join(storage::graphics::path(read.id));
        if option {
            prj.model_options.options.push(crate::options::ModelOption { name: "A".into(), active: true, members: [read.id].into(), ..Default::default() });
            crate::options::set_active(&mut prj, "A", false).unwrap();
            assert!(prj.pages.iter().all(|p| p.id != read.id) && prj.whole_pages().any(|p| p.id == read.id));
        }
        if let Some(content) = content {
            fs.write(&file, content).unwrap();
        }
        let mut check = Check::reading("module", "Module", &[Area::Pages, Area::Rest], |_| Ok(Vec::new()));
        let Reads::Declared(declared) = &mut check.reads else { unreachable!() };
        declared.content = Some(Arc::new(move |rd| {
            let name = content_key(&rd.view(&[Area::Pages, Area::Rest]), false, &"module");
            other(&read);
            name
        }));
        let mut cache = CheckQueries::default();
        cache.adopt(Findings::default());
        cache.issues(&check, &prj, &Analysis::default()).unwrap();
        cache.take_found().content.len()
    };
    let empty = storage::graphics_file(Page::default().graphics()).unwrap();
    let peek: fn(&Page) = |p| p.with_graphics(|_| ());
    let load: fn(&Page) = |p| {
        let _ = p.graphics();
    };
    for other in [peek, load] {
        assert_eq!(found(None, false, other), 1, "the file of the open");
        assert_eq!(found(Some(&empty), false, other), 0, "another file");
        assert_eq!(found(Some(&empty), true, other), 0, "the page of an inactive option");
        assert_eq!(found(Some(b"{"), false, other), 0, "a damaged file");
    }
}
