use super::*;
use crate::document::Document;
use crate::fsys::{Entry, Fs, MemoryFs, Stat};
use crate::model::{Page, PageKind, Shape};
use crate::sample::{demo_project, EXAMPLES};
use crate::store::layout::{CacheFor, Opened, ProjectFolder, FOLDER_LAYOUT, OPENED_CACHE};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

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
    dir().join(ctx().file())
}

/// A folder of `prj` on its own file system at `manifest`, read with the cache of [`ctx`].
fn folder_at(fs: &Fs, manifest: &str, prj: &Project) -> ProjectFolder {
    let mut folder = ProjectFolder::create_at_in(fs, Path::new(manifest), prj).unwrap();
    folder.cache = CacheFor::Given(ctx());
    folder
}

/// `folder` read with the cache of `cache`.
fn with_cache(folder: &ProjectFolder, cache: Option<Context>) -> ProjectFolder {
    let mut folder = folder.clone();
    folder.cache = cache.map_or(CacheFor::None, CacheFor::Given);
    folder
}

/// A file system in memory that records the files read, refuses to remove the files
/// whose path ends with `refused`, and before the next time is taken in a folder
/// (`stamps::CLOCK`) does what `before_clock` says.
#[derive(Debug, Default)]
struct Watched {
    inner: Arc<MemoryFs>,
    reads: Mutex<Vec<PathBuf>>,
    refused: Mutex<Option<String>>,
    before_clock: Mutex<Option<Foreign>>,
}

/// Another program replaces `from` by `to` in the file `path`, then `wait` passes.
#[derive(Debug)]
struct Foreign {
    path: PathBuf,
    from: &'static str,
    to: &'static str,
    wait: std::time::Duration,
}

impl Watched {
    fn clock(&self, path: &Path) {
        if !path.ends_with(stamps::CLOCK) {
            return;
        }
        if let Some(foreign) = self.before_clock.lock().unwrap().take() {
            let text = String::from_utf8(self.inner.read(&foreign.path).unwrap()).unwrap();
            assert!(text.contains(foreign.from));
            self.inner.write(&foreign.path, text.replacen(foreign.from, foreign.to, 1).as_bytes()).unwrap();
            self.inner.advance(foreign.wait);
        }
    }
}

impl FileSystem for Watched {
    fn read(&self, path: &Path) -> std::io::Result<Vec<u8>> {
        self.reads.lock().unwrap().push(path.to_path_buf());
        self.inner.read(path)
    }
    fn write(&self, path: &Path, bytes: &[u8]) -> std::io::Result<()> {
        self.clock(path);
        self.inner.write(path, bytes)
    }
    fn create_new(&self, path: &Path, bytes: &[u8]) -> std::io::Result<()> {
        self.clock(path);
        self.inner.create_new(path, bytes)
    }
    fn rename(&self, from: &Path, to: &Path) -> std::io::Result<()> {
        self.inner.rename(from, to)
    }
    fn remove_file(&self, path: &Path) -> std::io::Result<()> {
        if self.refused.lock().unwrap().as_ref().is_some_and(|end| path.to_string_lossy().ends_with(end.as_str())) {
            return Err(std::io::Error::new(std::io::ErrorKind::PermissionDenied, "refused"));
        }
        self.inner.remove_file(path)
    }
    fn remove_dir(&self, path: &Path) -> std::io::Result<()> {
        self.inner.remove_dir(path)
    }
    fn create_dir_all(&self, path: &Path) -> std::io::Result<()> {
        self.inner.create_dir_all(path)
    }
    fn list(&self, dir: &Path) -> std::io::Result<Vec<Entry>> {
        self.inner.list(dir)
    }
    fn stat(&self, path: &Path) -> std::io::Result<Stat> {
        self.inner.stat(path)
    }
    fn flush(&self, path: &Path) -> std::io::Result<()> {
        self.inner.flush(path)
    }
    fn canonicalize(&self, path: &Path) -> std::io::Result<PathBuf> {
        self.inner.canonicalize(path)
    }
    fn link_target(&self, path: &Path) -> Option<PathBuf> {
        self.inner.link_target(path)
    }
    fn id(&self) -> u64 {
        self.inner.id()
    }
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
    let theirs = Context::new(b"another user's secret", "test build");
    let other = with_cache(&folder, Some(theirs.clone()));
    assert_eq!(other.open_project(true).unwrap().1, Opened::Written);
    assert_ne!(theirs.file(), ctx().file(), "a cache file each");
    assert_eq!(folder.open_project(true).unwrap().1, Opened::Cache, "the cache of the other user leaves this one's");
    assert_eq!(other.open_project(true).unwrap().1, Opened::Cache);
    // The cache of the other user under this one's name.
    fs.write(&cache_path(), &fs.read(&dir().join(theirs.file())).unwrap()).unwrap();
    assert_eq!(folder.open_project(true).unwrap().1, Opened::Written, "the cache of the other user is none of this one");
    // The folder copied with its cache.
    let copy = Path::new("/mem/copy/plant/Plant.oecproj");
    copy_dir(&fs, dir(), copy.parent().unwrap());
    assert!(fs.exists(&copy.parent().unwrap().join(ctx().file())));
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
    // The last page section damaged under a hash that fits: a byte that starts no JSON value
    // (and no MessagePack one).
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
fn an_open_changes_no_file_git_tracks_and_the_cache_ignores_itself() {
    let fs: Fs = MemoryFs::shared();
    let folder = folder_at(&fs, MANIFEST, &demo_project());
    let ignore = dir().join(".gitignore");
    fs.write(&ignore, b"/journal/\n/backup.oecz\n").unwrap();
    assert_eq!(folder.open_project(true).unwrap().1, Opened::Written);
    assert_eq!(fs.read(&ignore).unwrap(), b"/journal/\n/backup.oecz\n");
    assert_eq!(fs.read(&dir().join(DIR).join(".gitignore")).unwrap(), b"*\n");
    // A save still adds the lines of the files of the program.
    folder.save(&demo_project()).unwrap();
    assert!(String::from_utf8(fs.read(&ignore).unwrap()).unwrap().contains("/.cache/"));
}

#[test]
fn an_empty_build_id_is_none() {
    assert_eq!(build_id_of(None), None);
    assert_eq!(build_id_of(Some("")), None);
    assert_eq!(build_id_of(Some("  ")), None);
    assert_eq!(build_id_of(Some("abc")), Some("abc"));
}

#[test]
fn the_key_is_the_users_and_never_printed() {
    assert_ne!(Context::new(b"a", "b").key, Context::new(b"c", "b").key);
    assert!(!format!("{:?}", ctx()).contains("key"), "the key is never printed");
}


#[test]
fn a_name_in_a_drawing_never_reads_outside_the_documents() {
    let watched = Arc::new(Watched::default());
    let fs: Fs = watched.clone();
    let mut prj = demo_project();
    let names = ["file:files/../outside.bin", "file:files//mem/outside.bin", "file:files/..", "file:files/C:outside.bin"];
    for name in names {
        let id = prj.new_id();
        prj.pages[0].graphics_mut().shapes_mut().push(Shape { id, layer: name.into(), ..Default::default() });
    }
    let folder = folder_at(&fs, MANIFEST, &prj);
    fs.write(&dir().join("outside.bin"), b"not of the project").unwrap();
    fs.write(Path::new("/mem/outside.bin"), b"not of the project").unwrap();
    let outside = |reads: &[PathBuf]| reads.iter().filter(|p| p.to_string_lossy().contains("outside") || p.ends_with("..")).cloned().collect::<Vec<_>>();
    for expected in [Opened::Written, Opened::Cache] {
        watched.reads.lock().unwrap().clear();
        let (loaded, opened) = folder.open_project(true).unwrap();
        assert_eq!(opened, expected);
        assert!(loaded.project.pages[0].graphics().shapes().iter().any(|s| s.layer == names[0]), "the text stays as it is");
        assert_eq!(outside(&watched.reads.lock().unwrap()), Vec::<PathBuf>::new(), "{expected:?}");
    }
}

#[test]
fn a_save_leaves_stamps_the_next_opens_find_clean() {
    let fs: Fs = MemoryFs::shared();
    let folder = folder_at(&fs, MANIFEST, &with_document());
    let mut prj = folder.load().unwrap().project;
    prj.pages[0].name.push_str(" (edited)");
    folder.save(&prj).unwrap();
    let saved = read(&*fs, dir(), &ctx(), FOLDER_LAYOUT).unwrap();
    assert!(saved.files.stamps.values().filter(|s| !s.hash.is_empty()).all(|s| s.taken.is_some()), "every file stamped with a time");
    // The clock of the memory file system counts writes (a microsecond each): past the
    // resolution of the times, as a person's next open is.
    for _ in 0..3_000 {
        fs.write(Path::new("/mem/tick"), b"").unwrap();
    }
    // The first open hashes what was written within the resolution of the save's time and
    // keeps the new stamps; from then on the files are clean.
    assert_eq!(folder.open_project(true).unwrap().1, Opened::Cache);
    let first = fs.read(&cache_path()).unwrap();
    assert_eq!(folder.open_project(true).unwrap().1, Opened::Cache);
    assert!(fs.read(&cache_path()).unwrap() == first, "no stamp to take anew: the files are clean");
}

#[test]
fn a_file_another_program_wrote_in_the_time_step_of_a_save_is_hashed_again() {
    // Time steps of 2 seconds: another program writes a page file the save wrote, with the
    // same size, in the time step of the save, and time passes before the save takes the
    // time for the stamps of its cache.
    let watched = Arc::new(Watched { inner: Arc::new(MemoryFs::coarse()), ..Default::default() });
    let fs: Fs = watched.clone();
    let folder = folder_at(&fs, MANIFEST, &demo_project());
    let mut prj = folder.load().unwrap().project;
    prj.pages[0].name = "Saved".into();
    let page = dir().join(sections::page_section(prj.pages[0].id));
    *watched.before_clock.lock().unwrap() = Some(Foreign { path: page, from: "\"Saved\"", to: "\"Other\"", wait: std::time::Duration::from_secs(5) });
    folder.save(&prj).unwrap();
    assert!(watched.before_clock.lock().unwrap().is_none(), "the save took the time");
    watched.inner.advance(std::time::Duration::from_secs(5));
    let (loaded, opened) = folder.open_project(true).unwrap();
    assert_eq!(opened, Opened::Written, "the stamp of the save is never taken for the file another program wrote");
    assert_eq!(loaded.project.pages[0].name, "Other");
}

#[test]
fn a_save_that_could_not_remove_a_file_writes_no_cache() {
    let watched = Arc::new(Watched::default());
    let fs: Fs = watched.clone();
    let folder = folder_at(&fs, MANIFEST, &demo_project());
    let mut prj = folder.load().unwrap().project;
    let before = fs.read(&cache_path()).unwrap();
    let gone = prj.pages.remove(0);
    *watched.refused.lock().unwrap() = Some(format!("{}.json", gone.id));
    folder.save(&prj).unwrap();
    assert!(fs.exists(&dir().join(sections::page_section(gone.id))), "the file stayed");
    assert_eq!(fs.read(&cache_path()).unwrap(), before, "no cache of a folder the save did not leave as the project");
}

#[test]
fn pages_held_in_the_index_write_no_cache() {
    let fs: Fs = MemoryFs::shared();
    let mut prj = demo_project();
    // Pages that share an id stay in the index.
    let twin = prj.pages[0].clone();
    prj.pages.push(twin);
    let folder = folder_at(&fs, MANIFEST, &prj);
    assert_eq!(folder.open_project(true).unwrap().1, Opened::Files);
    assert!(!fs.exists(&cache_path()));
}

#[test]
fn a_folder_of_an_older_layout_gets_no_cache() {
    let fs: Fs = MemoryFs::shared();
    folder_at(&fs, MANIFEST, &demo_project());
    let mut manifest: serde_json::Value = serde_json::from_slice(&fs.read(Path::new(MANIFEST)).unwrap()).unwrap();
    manifest["layout"] = (FOLDER_LAYOUT - 1).into();
    fs.write(Path::new(MANIFEST), manifest.to_string().as_bytes()).unwrap();
    let folder = with_cache(&ProjectFolder::open_in(&fs, Path::new(MANIFEST)).unwrap(), Some(ctx()));
    for _ in 0..2 {
        assert_eq!(folder.open_project(true).unwrap().1, Opened::Files);
        assert!(!fs.exists(&dir().join(DIR)), "an open of an older layout writes nothing");
    }
}

/// Renames the embedded file of the document page of `with_document` in the folder by
/// `rename` and gives it the content `content`, the drawing naming it as renamed.
fn change_document(fs: &Fs, rename: fn(&str) -> String, content: Option<&[u8]>) {
    let document = fs.list(&dir().join("documents")).unwrap().remove(0);
    let name = rename(&document.name);
    let bytes = content.map_or_else(|| fs.read(&document.path).unwrap(), <[u8]>::to_vec);
    fs.remove_file(&document.path).unwrap();
    fs.write(&dir().join("documents").join(&name), &bytes).unwrap();
    for page in fs.list(&dir().join("pages")).unwrap() {
        let text = String::from_utf8(fs.read(&page.path).unwrap()).unwrap();
        if text.contains(&document.name) {
            fs.write(&page.path, text.replace(&document.name, &name).as_bytes()).unwrap();
        }
    }
}

#[test]
fn a_document_under_a_name_of_another_version_opens_without_a_cache() {
    // A drawn document whose file has an extension in capitals: the cache would not read it.
    let fs: Fs = MemoryFs::shared();
    let folder = folder_at(&fs, MANIFEST, &with_document());
    change_document(&fs, |name| name.replace(".pdf", ".PDF"), None);
    for _ in 0..2 {
        let (loaded, opened) = folder.open_project(true).unwrap();
        assert_eq!(loaded.project.pages.last().unwrap().document.as_ref().unwrap().bytes().unwrap(), b"%PDF-1.4 test");
        assert_eq!(opened, Opened::Files);
        assert!(!fs.exists(&dir().join(DIR)), "no `.cache/` for a cache not written");
    }
    // A document of the project data whose file holds another content than its name says:
    // its section would name it by its content.
    let mut prj = demo_project();
    prj.info.logo = Some(crate::model::forms::Picture { file: Document::new("logo.png", b"logo"), px: [1, 1] });
    let fs: Fs = MemoryFs::shared();
    let folder = folder_at(&fs, MANIFEST, &prj);
    change_document(&fs, str::to_string, Some(b"other logo"));
    for _ in 0..2 {
        let (loaded, opened) = folder.open_project(true).unwrap();
        assert_eq!(loaded.project.info.logo.as_ref().unwrap().file.bytes().unwrap(), b"other logo");
        assert_eq!(opened, Opened::Files);
        assert!(!fs.exists(&dir().join(DIR)));
    }
}

#[test]
fn the_cache_never_writes_through_a_link_in_the_folder() {
    let memory = MemoryFs::shared();
    let fs: Fs = memory.clone();
    let folder = folder_at(&fs, MANIFEST, &demo_project());
    // Links where the cache writes its temporary files and its clock.
    fs.create_dir_all(&dir().join(DIR)).unwrap();
    let victims: Vec<PathBuf> = (0..3).map(|n| PathBuf::from(format!("/mem/victim{n}"))).collect();
    let planted = [stamps::CLOCK.to_string(), ".gitignore.tmp".into(), format!("{}.tmp", Path::new(&ctx().file()).file_name().unwrap().to_string_lossy())];
    for (victim, name) in victims.iter().zip(&planted) {
        fs.write(victim, b"not of the project").unwrap();
        memory.link(&dir().join(DIR).join(name), victim).unwrap();
    }
    assert_eq!(folder.open_project(true).unwrap().1, Opened::Written);
    assert_eq!(folder.open_project(true).unwrap().1, Opened::Cache);
    folder.save(&demo_project()).unwrap();
    for victim in &victims {
        assert_eq!(fs.read(victim).unwrap(), b"not of the project");
    }
    // `.cache` itself a link: no cache.
    let memory = MemoryFs::shared();
    let fs: Fs = memory.clone();
    let folder = folder_at(&fs, MANIFEST, &demo_project());
    let elsewhere = Path::new("/mem/elsewhere");
    fs.create_dir_all(elsewhere).unwrap();
    memory.link(&dir().join(DIR), elsewhere).unwrap();
    assert_eq!(folder.open_project(true).unwrap().1, Opened::Files);
    folder.save(&demo_project()).unwrap();
    assert_eq!(fs.list(elsewhere).unwrap().len(), 0);
}

/// The manifest of the project folder `dir` on the disk.
fn manifest_in(dir: &Path) -> PathBuf {
    std::fs::read_dir(dir).unwrap().map(|e| e.unwrap().path()).find(|p| p.extension().is_some_and(|e| e == "oecproj")).unwrap()
}

/// The files below `dir` on the disk.
fn files_below(dir: &Path) -> Vec<PathBuf> {
    let mut files = Vec::new();
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            files.extend(files_below(&path));
        } else {
            files.push(path);
        }
    }
    files.sort();
    files
}

#[test]
fn tools_that_only_read_a_folder_write_no_cache() {
    let dir = std::env::temp_dir().join(format!("openecraft-cache-{}-read-only", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    ProjectFolder::create(&dir.join("plant"), &demo_project()).unwrap();
    let manifest = manifest_in(&dir.join("plant"));
    let before = files_below(&dir.join("plant"));
    OPENED_CACHE.with(|cache| *cache.borrow_mut() = CacheFor::Given(ctx()));
    let entry = crate::projects::Entry::load(&manifest.to_string_lossy(), None);
    let folder = ProjectFolder::open(&manifest).unwrap();
    folder.export(&dir.join("plant.oec")).unwrap();
    let after = files_below(&dir.join("plant"));
    folder.load().unwrap();
    let loaded = files_below(&dir.join("plant"));
    OPENED_CACHE.with(|cache| *cache.borrow_mut() = CacheFor::None);
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(entry.error, "");
    assert_eq!(after, before, "an index entry and an export read the folder only");
    assert!(loaded.len() > before.len(), "an open writes the cache");
}

#[test]
fn a_folder_opened_while_the_record_is_held_reads_its_cache_later() {
    // `recognise` opens the folder while it holds the computer's record: the cache context is
    // looked up when the project is read, never when the folder is opened.
    working_copy::install(working_copy::Computer::new(|| 7), Some(working_copy::Store { read: Box::new(|| None), write: Box::new(|_| Ok(())) }));
    let dir = std::env::temp_dir().join(format!("openecraft-cache-{}-record", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    ProjectFolder::create(&dir.join("plant"), &demo_project()).unwrap();
    let manifest = manifest_in(&dir.join("plant"));
    let (done, wait) = std::sync::mpsc::channel();
    let opening = manifest.clone();
    std::thread::spawn(move || {
        let place = crate::store::layout::recognise(&opening);
        let mut folder = ProjectFolder::open(&opening).unwrap();
        folder.cache = CacheFor::Installed(Some("test build"));
        let _ = done.send((place, folder.open_project(true).map(|(_, opened)| opened)));
    });
    let outcome = wait.recv_timeout(std::time::Duration::from_secs(120));
    // A record without a store again. The folders the other tests open have no cache
    // meanwhile either (`layout::OPENED_CACHE`).
    working_copy::install(working_copy::Computer::new(|| 7), None);
    let (place, opened) = outcome.expect("recognise and the open finish");
    assert_eq!(place, working_copy::Place::Known);
    assert_eq!(opened, Ok(Opened::Written));
    assert!(std::fs::read_dir(dir.join("plant").join(DIR)).unwrap().any(|e| e.unwrap().file_name().to_string_lossy().starts_with("open-")));
    let _ = std::fs::remove_dir_all(&dir);
}
