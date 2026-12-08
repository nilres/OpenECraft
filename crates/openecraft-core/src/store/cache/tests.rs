use super::*;
use crate::document::Document;
use crate::fsys::{Fs, MemoryFs};
use crate::model::{Page, PageKind};
use crate::sample::{demo_project, EXAMPLES};
use crate::store::layout::{Opened, ProjectFolder, FOLDER_LAYOUT};
use std::path::PathBuf;

/// A change of a cache, by what it changes.
type Change<T> = (&'static str, fn(&mut T));

fn ctx() -> Context {
    Context::new(b"the user's secret", "test build")
}

const MANIFEST: &str = "/mem/cache/plant/Plant.oecproj";

fn dir() -> &'static Path {
    Path::new(MANIFEST).parent().unwrap()
}

fn cache_path() -> PathBuf {
    dir().join(FILE)
}

/// A folder of `prj` on its own file system at `manifest`, read with the cache of [`ctx`].
fn folder_at(fs: &Fs, manifest: &str, prj: &Project) -> ProjectFolder {
    let mut folder = ProjectFolder::create_at_in(fs, Path::new(manifest), prj).unwrap();
    folder.cache = Some(ctx());
    folder
}

/// `folder` read with the cache of `cache`.
fn with_cache(folder: &ProjectFolder, cache: Option<Context>) -> ProjectFolder {
    let mut folder = folder.clone();
    folder.cache = cache;
    folder
}

/// The project of the folder from its files, without a cache.
fn from_files(folder: &ProjectFolder) -> Project {
    with_cache(folder, None).peek().unwrap().project
}

/// The open of `folder` with its cache does what the open from its files does, and does
/// not take the project from the cache.
fn same_as_files(folder: &ProjectFolder) {
    let files = with_cache(folder, None).peek();
    match folder.open_project(true) {
        Ok((loaded, opened)) => {
            assert_ne!(opened, Opened::Cache);
            assert!(loaded.project == files.unwrap().project);
        }
        Err(e) => assert_eq!(Err(e), files.map(|_| ())),
    }
}

fn with_document() -> Project {
    let mut prj = demo_project();
    let id = prj.new_id();
    let mut doc = Page::new(id, "8", "Data sheet", PageKind::Document);
    doc.document = Some(Document::new("sheet.pdf", b"%PDF-1.4 test"));
    prj.pages.push(doc);
    prj
}

#[test]
fn the_project_of_the_cache_is_the_project_of_the_files() {
    let projects = [demo_project(), with_document()].into_iter().chain(EXAMPLES.iter().map(|e| (e.build)()));
    for prj in projects {
        let fs: Fs = MemoryFs::shared();
        let folder = folder_at(&fs, MANIFEST, &prj);
        let files = from_files(&folder);
        let (written, opened) = folder.open_project(true).unwrap();
        assert_eq!(opened, Opened::Written, "{}", prj.info.name);
        assert!(written.project == files, "{}", prj.info.name);
        let (cached, opened) = folder.open_project(true).unwrap();
        assert_eq!(opened, Opened::Cache, "{}", prj.info.name);
        assert!(cached.project == files, "{}: the project of the cache differs from that of the files", prj.info.name);
        assert_eq!((cached.changed, cached.conversion.from, cached.conversion.steps), (written.changed, written.conversion.from, written.conversion.steps));
        // A save after an open from the cache knows the files: it changes none.
        let saved = folder.save(&cached.project).unwrap();
        assert_eq!((saved.changed, saved.foreign), (0, 0), "{}", prj.info.name);
    }
}

#[test]
fn a_saved_project_opens_from_the_cache_as_from_its_files() {
    let fs: Fs = MemoryFs::shared();
    let folder = folder_at(&fs, MANIFEST, &with_document());
    let mut prj = folder.load().unwrap().project;
    // A working copy keeps the counter of its client out of the files.
    prj.use_client(3);
    let id = prj.new_id();
    prj.pages.push(Page::new(id, "9", "Added", PageKind::Schematic));
    prj.pages[0].name.push_str(" (edited)");
    folder.save(&prj).unwrap();
    let (cached, opened) = folder.open_project(true).unwrap();
    assert_eq!(opened, Opened::Cache);
    assert!(cached.project == from_files(&folder));
}

#[test]
fn a_changed_file_reads_the_files_and_writes_the_cache_anew() {
    let fs: Fs = MemoryFs::shared();
    let folder = folder_at(&fs, MANIFEST, &demo_project());
    folder.load().unwrap();
    let page = dir().join(format!("pages/{}.json", demo_project().pages[0].id));
    let text = String::from_utf8(fs.read(&page).unwrap()).unwrap().replacen("\"name\": \"", "\"name\": \"Renamed ", 1);
    fs.write(&page, text.as_bytes()).unwrap();
    let (loaded, opened) = folder.open_project(true).unwrap();
    assert_eq!(opened, Opened::Written);
    assert!(loaded.project.pages[0].name.starts_with("Renamed "));
    let (cached, opened) = folder.open_project(true).unwrap();
    assert_eq!(opened, Opened::Cache);
    assert!(cached.project == from_files(&folder));
    // A page file removed.
    fs.remove_file(&page).unwrap();
    same_as_files(&folder);
}

#[test]
fn a_read_only_open_writes_no_cache_but_reads_one() {
    let fs: Fs = MemoryFs::shared();
    let folder = folder_at(&fs, MANIFEST, &demo_project());
    assert_eq!(folder.open_project(false).unwrap().1, Opened::Files);
    assert!(!fs.exists(&cache_path()) && !fs.exists(&dir().join(DIR)));
    folder.load().unwrap();
    assert_eq!(folder.open_project(false).unwrap().1, Opened::Cache);
}

#[test]
fn a_folder_without_a_context_has_no_cache() {
    let fs: Fs = MemoryFs::shared();
    let folder = with_cache(&folder_at(&fs, MANIFEST, &demo_project()), None);
    assert_eq!(folder.open_project(true).unwrap().1, Opened::Files);
    folder.save(&demo_project()).unwrap();
    assert!(!fs.exists(&cache_path()));
}

/// Writes the cache file with `body`, keyed as [`ctx`] keys it.
fn rewrite(fs: &Fs, body: &[u8]) {
    let mut out = MAGIC.to_vec();
    out.extend_from_slice(blake3::keyed_hash(&ctx().key, body).as_bytes());
    out.extend_from_slice(body);
    fs.write(&cache_path(), &out).unwrap();
}

/// The body of a cache file of `header` and `parts`.
fn body(header: &Header, parts: &[(String, Vec<u8>)]) -> Vec<u8> {
    let header = serde_json::to_vec(header).unwrap();
    let mut body = (header.len() as u32).to_le_bytes().to_vec();
    body.extend_from_slice(&header);
    for (_, bytes) in parts {
        body.extend_from_slice(bytes);
    }
    body
}

/// Rewrites the cache of the folder with `change` applied to its header, keyed as [`ctx`]
/// keys it: only the header tells it apart.
fn rewrite_header(fs: &Fs, change: impl FnOnce(&mut Header)) {
    let bytes = fs.read(&cache_path()).unwrap();
    let start = MAGIC.len() + HASH_LEN;
    let len = u32::from_le_bytes(bytes[start..start + 4].try_into().unwrap()) as usize;
    let mut header: Header = serde_json::from_slice(&bytes[start + 4..start + 4 + len]).unwrap();
    change(&mut header);
    let rest = bytes[start + 4 + len..].to_vec();
    rewrite(fs, &body(&header, &[(String::new(), rest)]));
}

#[test]
fn a_cache_of_another_version_build_layout_or_folder_is_written_anew() {
    let changes: [Change<Header>; 7] = [
        ("cache format", |h| h.format += 1),
        ("program version", |h| h.version = "0.0.1".into()),
        ("build", |h| h.build = "another build".into()),
        ("split layout", |h| h.layout -= 1),
        ("folder layout", |h| h.folder_layout -= 1),
        ("model format", |h| h.model_format -= 1),
        ("folder", |h| h.folder = "/elsewhere/plant".into()),
    ];
    for (what, change) in changes {
        let fs: Fs = MemoryFs::shared();
        let folder = folder_at(&fs, MANIFEST, &demo_project());
        folder.load().unwrap();
        // Unchanged, the rewritten cache is read.
        rewrite_header(&fs, |_| {});
        assert_eq!(folder.open_project(true).unwrap().1, Opened::Cache, "{what}");
        rewrite_header(&fs, change);
        let (loaded, opened) = folder.open_project(true).unwrap();
        assert_eq!(opened, Opened::Written, "{what}");
        assert!(loaded.project == from_files(&folder), "{what}");
        assert_eq!(folder.open_project(true).unwrap().1, Opened::Cache, "{what}");
    }
}

#[test]
fn the_codec_is_read_from_the_header() {
    let fs: Fs = MemoryFs::shared();
    let folder = folder_at(&fs, MANIFEST, &with_document());
    let mut prj = folder.load().unwrap().project;
    let files = read(&*fs, dir(), &ctx(), FOLDER_LAYOUT).unwrap().files;
    let encoded = sections::encode(&mut prj, Codec::MessagePack).unwrap().unwrap();
    let mut parts = vec![(FILES_PART.to_string(), Codec::MessagePack.encode(&Files { documents: encoded.documents, ..files }).unwrap())];
    parts.extend(encoded.sections);
    let header = Header { codec: Codec::MessagePack, parts: parts.iter().map(|(n, b)| (n.clone(), b.len() as u64)).collect(), ..header_of(&*fs, dir(), &ctx(), FOLDER_LAYOUT) };
    rewrite(&fs, &body(&header, &parts));
    let (loaded, opened) = folder.open_project(true).unwrap();
    assert_eq!(opened, Opened::Cache);
    assert!(loaded.project == from_files(&folder));
}

#[test]
fn a_cache_of_another_user_or_folder_is_written_anew() {
    let fs: Fs = MemoryFs::shared();
    let folder = folder_at(&fs, MANIFEST, &demo_project());
    folder.load().unwrap();
    let other = with_cache(&folder, Some(Context::new(b"another user's secret", "test build")));
    assert_eq!(other.open_project(true).unwrap().1, Opened::Written);
    assert_eq!(folder.open_project(true).unwrap().1, Opened::Written, "the cache of the other user is none of this one");
    // The folder copied with its cache.
    let copy = Path::new("/mem/copy/plant/Plant.oecproj");
    copy_dir(&fs, dir(), copy.parent().unwrap());
    assert!(fs.exists(&copy.parent().unwrap().join(FILE)));
    let copied = with_cache(&ProjectFolder::open_in(&fs, copy).unwrap(), Some(ctx()));
    assert_eq!(copied.open_project(true).unwrap().1, Opened::Written);
    assert_eq!(copied.open_project(true).unwrap().1, Opened::Cache);
}

fn copy_dir(fs: &Fs, from: &Path, to: &Path) {
    fs.create_dir_all(to).unwrap();
    for entry in fs.list(from).unwrap() {
        if entry.stat.is_dir {
            copy_dir(fs, &entry.path, &to.join(&entry.name));
        } else {
            fs.write(&to.join(&entry.name), &fs.read(&entry.path).unwrap()).unwrap();
        }
    }
}

#[test]
fn a_damaged_cache_is_written_anew_without_an_error() {
    let damages: [Change<Vec<u8>>; 4] = [
        ("cut short", |b| b.truncate(b.len() / 2)),
        ("a bit flipped", |b| {
            let at = b.len() * 2 / 3;
            b[at] ^= 0x10;
        }),
        ("empty", Vec::clear),
        ("one byte more", |b| b.push(0)),
    ];
    for (what, damage) in damages {
        let fs: Fs = MemoryFs::shared();
        let folder = folder_at(&fs, MANIFEST, &with_document());
        folder.load().unwrap();
        let mut bytes = fs.read(&cache_path()).unwrap();
        damage(&mut bytes);
        fs.write(&cache_path(), &bytes).unwrap();
        let (loaded, opened) = folder.open_project(true).unwrap();
        assert_eq!(opened, Opened::Written, "{what}");
        assert!(loaded.project == from_files(&folder), "{what}");
        assert_eq!(folder.open_project(true).unwrap().1, Opened::Cache, "{what}");
    }
}

#[test]
fn a_section_that_does_not_decode_is_a_miss() {
    let fs: Fs = MemoryFs::shared();
    let folder = folder_at(&fs, MANIFEST, &demo_project());
    folder.load().unwrap();
    let mut bytes = fs.read(&cache_path()).unwrap();
    // The last page section damaged under a hash that fits: a byte MessagePack never uses.
    let at = read(&*fs, dir(), &ctx(), FOLDER_LAYOUT).unwrap().sections.last().unwrap().1.start;
    bytes[at] = 0xc1;
    rewrite(&fs, &bytes[MAGIC.len() + HASH_LEN..]);
    let (loaded, opened) = folder.open_project(true).unwrap();
    assert_eq!(opened, Opened::Written);
    assert!(loaded.project == from_files(&folder));
}

#[test]
fn a_drawing_changed_or_an_embedded_file_gone_is_a_miss() {
    let fs: Fs = MemoryFs::shared();
    let prj = with_document();
    let folder = folder_at(&fs, MANIFEST, &prj);
    folder.load().unwrap();
    // The drawing that names the embedded file, the same content written anew.
    let drawing = dir().join(graphics::path(prj.pages.last().unwrap().id));
    let mut content = fs.read(&drawing).unwrap();
    content.push(b' ');
    fs.write(&drawing, &content).unwrap();
    assert_eq!(folder.open_project(true).unwrap().1, Opened::Written);
    let document = fs.list(&dir().join("documents")).unwrap().remove(0);
    assert_eq!(folder.open_project(true).unwrap().1, Opened::Cache);
    fs.remove_file(&document.path).unwrap();
    same_as_files(&folder);
}

#[test]
fn an_old_gitignore_learns_to_ignore_the_cache_at_the_first_open() {
    let fs: Fs = MemoryFs::shared();
    let folder = folder_at(&fs, MANIFEST, &demo_project());
    let ignore = dir().join(".gitignore");
    fs.write(&ignore, b"/journal/\n/backup.oecz\n").unwrap();
    folder.load().unwrap();
    assert_eq!(String::from_utf8(fs.read(&ignore).unwrap()).unwrap(), "/journal/\n/backup.oecz\n/.cache/\n");
}

#[test]
fn a_build_id_is_set_or_left_to_release_builds() {
    match (option_env!("OPENECRAFT_BUILD_ID").filter(|id| !id.trim().is_empty()), cfg!(debug_assertions)) {
        (Some(id), _) => assert_eq!(build_id(), Some(id)),
        (None, true) => assert_eq!(build_id(), None),
        (None, false) => assert_eq!(build_id(), Some(env!("CARGO_PKG_VERSION"))),
    }
    assert_ne!(Context::new(b"a", "b").key, Context::new(b"c", "b").key);
    assert!(!format!("{:?}", ctx()).contains("key"), "the key is never printed");
}
