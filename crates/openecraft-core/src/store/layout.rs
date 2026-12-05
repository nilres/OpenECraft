//! The project folder: `Name.oecproj` (JSON: name, format, project ID, standards)
//! next to `project.json` (the index of the split format), `pages/`, `data/`,
//! `documents/` (the embedded files by their hash, `storage::EMBEDDED` under another
//! name), `models/`, `.gitattributes` and `.gitignore`. A save writes what differs,
//! every file through a temporary file and a rename. Old project files (`.oec`,
//! `.oecp`, `.oecz`) become a folder with [`ProjectFolder::import`].
//! A save writes and removes only files that still hold what the project read from
//! them: what another program changed meanwhile (a pull) is kept and counted
//! ([`Saved::foreign`]).
//! With a database registered (`super::database`: the desktop editor, the command line)
//! the rows of the project (the index, `pages/`, `data/`) live in `project.oecdb` and a
//! save is one transaction; `library/`, `documents/` and `models/` stay files. A folder
//! of split files converts on its first open, after a backup of it
//! (`<folder>.split.bak`); [`ProjectFolder::export_split`] writes the split files again.
//! shortcut: no journal over several files and no `.lock`; the rows are safe in the database, `library/` files are written before its transaction, so a kill between the two mixes old library items with the old rows

use super::split_folder::{self, Saved};
use super::{database, Changeset, Loaded, Meta, ProjectStore, Revision, RowDb};
use crate::archive::{self, ArchiveOptions, Conversion};
use crate::model::{Page, Project};
use crate::storage::{self, library, Files, EMBEDDED, FILE_REF};
use crate::zip::{self, ZipWriter};
use openecraft_i18n::{io_error, tr, tr_fmt};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

pub const EXT: &str = "oecproj";
const DOCUMENTS: &str = "documents";
const MODELS: &str = "models";
/// The database of the rows.
const DB_FILE: &str = "project.oecdb";
const BACKUP_SUFFIX: &str = ".split.bak";
/// The index of the split format on disk.
const INDEX_FILE: &str = "project.json";
const LIBRARY: &str = library::DIR;
const MANIFEST_FILE: &str = "manifest.json";
const PDF_FILE: &str = "project.pdf";
const ATTRIBUTES: &str = "# OpenECraft project folder: no conversion of line ends, merged record by record\n# (git config merge.openecraft.driver, see docs/command-line.md).\n*.oecproj -text\nproject.json -text merge=openecraft\npages/*.json -text merge=openecraft\ndata/**/*.json -text merge=openecraft\ndocuments/** binary\nmodels/** binary\nlibrary/**/*.json -text\n*.oecdb binary\n";
const IGNORE: &str = "# OpenECraft: lock and files of a save in progress\n.lock\n*.tmp\n*.oecdb-wal\n*.oecdb-shm\n";

/// Hashes of the files of a folder as they were when its project was read or last
/// saved, by path in the folder (`documents/` files by their name: no hash).
type Seen = BTreeMap<String, String>;

/// `Seen` of every opened manifest. A front end opens the folder again for every
/// save, so the files read must outlive a `ProjectFolder`.
static SEEN: Mutex<BTreeMap<PathBuf, Seen>> = Mutex::new(BTreeMap::new());

/// The content of `Name.oecproj`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Manifest {
    pub name: String,
    /// File format of the project (`Project::format`).
    pub format: u32,
    /// Version of the file layout (`storage::LAYOUT`).
    pub layout: u32,
    /// Identifies the project through copies and renames.
    pub id: String,
    /// The standards of the project in the order of their precedence.
    pub standards: Vec<String>,
}

/// The path names the manifest of a project folder.
pub fn is_manifest(path: &Path) -> bool {
    path.extension().and_then(|e| e.to_str()).is_some_and(|e| e.eq_ignore_ascii_case(EXT))
}

/// Where a project folder saved as `chosen` goes: there, if the folder is empty or holds
/// a project folder already, otherwise into a new folder named like the file.
pub fn place(chosen: &Path) -> PathBuf {
    let mut manifest = chosen.to_path_buf();
    if !is_manifest(chosen) {
        manifest.as_mut_os_string().push(format!(".{EXT}"));
    }
    let dir = folder_of(&manifest);
    let free = manifest.is_file() || std::fs::read_dir(dir).map_or(true, |mut entries| entries.next().is_none());
    match (free, manifest.file_stem(), manifest.file_name()) {
        (false, Some(stem), Some(name)) => dir.join(stem).join(name),
        _ => manifest,
    }
}

/// Keeps the original of a folder that opening converted: a copy of the whole folder as
/// `<folder>.format<N>.bak` beside it (an earlier backup stays). Returns the copy, or
/// none when nothing was converted.
pub fn backup_original(manifest: &Path, conv: &Conversion) -> Result<Option<PathBuf>, String> {
    if !conv.converted() {
        return Ok(None);
    }
    let dir = folder_of(manifest).canonicalize().map_err(|e| cannot_read(manifest, &e))?;
    let mut name = dir.file_name().unwrap_or_default().to_owned();
    name.push(format!(".format{}.bak", conv.from));
    let backup = dir.with_file_name(name);
    if !backup.exists() {
        copy_dir(&dir, &backup)?;
    }
    Ok(Some(backup))
}

fn copy_dir(from: &Path, to: &Path) -> Result<(), String> {
    make_dir(to)?;
    for entry in std::fs::read_dir(from).map_err(|e| cannot_read(from, &e))?.flatten() {
        let target = to.join(entry.file_name());
        if entry.path().is_dir() {
            copy_dir(&entry.path(), &target)?;
        } else {
            std::fs::copy(entry.path(), &target).map_err(|e| cannot_write(&target, &e))?;
        }
    }
    Ok(())
}

/// An open project folder.
#[derive(Clone, Debug, PartialEq)]
pub struct ProjectFolder {
    manifest_path: PathBuf,
    pub manifest: Manifest,
}

impl ProjectFolder {
    /// Writes `prj` into the new or empty folder `dir` and opens it; the manifest is
    /// named after the project.
    pub fn create(dir: &Path, prj: &Project) -> Result<ProjectFolder, String> {
        ProjectFolder::create_at(&dir.join(format!("{}.{EXT}", file_stem(&prj.info.name))), prj)
    }

    /// Like [`ProjectFolder::create`] with the manifest as given; the folder is its parent.
    pub fn create_at(manifest_path: &Path, prj: &Project) -> Result<ProjectFolder, String> {
        let dir = folder_of(manifest_path);
        if std::fs::read_dir(dir).is_ok_and(|mut entries| entries.next().is_some()) {
            return Err(tr_fmt!("The folder {} is not empty: a project folder needs a folder of its own", dir.display()));
        }
        make_dir(dir)?;
        let manifest = Manifest { id: new_id(dir, &prj.info.name), standards: vec!["general".into()], ..Default::default() };
        let folder = ProjectFolder { manifest_path: manifest_path.to_path_buf(), manifest };
        folder.save(prj)?;
        ProjectFolder::open(manifest_path)
    }

    /// Opens the folder of a manifest.
    pub fn open(manifest: &Path) -> Result<ProjectFolder, String> {
        let bytes = std::fs::read(manifest).map_err(|e| cannot_read(manifest, &e))?;
        let data: Manifest = serde_json::from_slice(&bytes).map_err(|e| tr_fmt!("Not a valid project file: {}", e))?;
        if data.layout > DB_LAYOUT {
            return Err(tr_fmt!("The project was written by a newer version (file layout {})", data.layout));
        }
        Ok(ProjectFolder { manifest_path: manifest.to_path_buf(), manifest: data })
    }

    /// Raises the layout of the manifest on disk before library files appear.
    fn stamp(&self, layout: u32) -> Result<(), String> {
        let base = ProjectFolder::open(&self.manifest_path).map_or_else(|_| self.manifest.clone(), |f| f.manifest);
        if base.layout >= layout {
            return Ok(());
        }
        let json = serde_json::to_string_pretty(&Manifest { layout, ..base }).map_err(|e| e.to_string())? + "
";
        write_atomic(&self.manifest_path, json.as_bytes())
    }

    fn dir(&self) -> &Path {
        folder_of(&self.manifest_path)
    }

    fn db_path(&self) -> PathBuf {
        self.dir().join(DB_FILE)
    }

    /// A folder with a database needs an application that registered one: reading
    /// the split files beside it (or writing them) would lose the project.
    fn refuse_database(&self) -> Result<(), String> {
        if self.db_path().is_file() {
            return Err(tr_fmt!("The project folder {} keeps its project in the database {}, which this program cannot open", self.dir().display(), DB_FILE));
        }
        Ok(())
    }

    /// Makes sure the database exists when a folder of split files is opened: it is
    /// converted. A new folder has none until its first save (`creating`).
    fn ready(&self, db: &dyn RowDb, creating: bool) -> Result<(), String> {
        if self.db_path().is_file() {
            Ok(())
        } else if self.dir().join(INDEX_FILE).is_file() {
            self.convert(db, true)
        } else if creating {
            Ok(())
        } else {
            Err(tr_fmt!("The folder {} holds no project", self.dir().display()))
        }
    }

    /// Writes the database under a temporary name and moves it into place, so that
    /// a stopped write never leaves a database without its rows.
    fn create_db(&self, db: &dyn RowDb, rows: &Files) -> Result<usize, String> {
        let path = self.db_path();
        let mut name = path.as_os_str().to_owned();
        name.push(".tmp");
        let tmp = PathBuf::from(name);
        for end in ["", "-wal", "-shm"] {
            let mut stale = tmp.as_os_str().to_owned();
            stale.push(end);
            let _ = std::fs::remove_file(stale);
        }
        let (changed, _) = db.replace(&tmp, rows)?;
        db.close(&tmp);
        std::fs::rename(&tmp, &path).map_err(|e| cannot_write(&path, &e))?;
        Ok(changed)
    }

    fn write_rows(&self, db: &dyn RowDb, rows: &Files) -> Result<(usize, usize), String> {
        if self.db_path().is_file() {
            db.replace(&self.db_path(), rows)
        } else {
            self.create_db(db, rows).map(|changed| (changed, 0))
        }
    }

    /// Moves the rows of the split files into the database. With `backup` the folder
    /// is copied first (`<folder>.split.bak`, an earlier copy stays); the split files
    /// go once the database is in place.
    fn convert(&self, db: &dyn RowDb, backup: bool) -> Result<(), String> {
        let dir = self.dir();
        let (mut rows, mut seen) = (Files::new(), Seen::new());
        read_rows(dir, &mut rows, &mut seen)?;
        if backup {
            backup_split(dir)?;
        }
        // The layout first: after a stop in between an older version refuses the folder, this one converts again.
        self.stamp(DB_LAYOUT)?;
        self.create_db(db, &rows)?;
        for rel in seen.keys() {
            let _ = std::fs::remove_file(dir.join(rel));
        }
        for top in ["pages", "data"] {
            remove_empty_dirs(&dir.join(top));
        }
        Ok(())
    }

    /// Writes the project as split files (the index `project.oecp` and its folders), an
    /// export for git and other tools; the folder keeps its database.
    pub fn export_split(&self, index: &Path) -> Result<(), String> {
        let prj = self.load()?.project;
        split_folder::save(index, &prj).map(|_| ())
    }

    /// The project of the folder; the files it was read from are remembered for
    /// [`ProjectFolder::save`]. Of `documents/` only the files the project names are read.
    pub fn load(&self) -> Result<Loaded, String> {
        let dir = self.dir();
        let (mut files, mut seen) = (Files::new(), Seen::new());
        match database() {
            Some(db) => match self.ready(db, false) {
                Ok(()) => {
                    files = db.read(&self.db_path())?;
                    if !files.contains_key(storage::INDEX) {
                        return Err(tr_fmt!("The project database {} holds no project", self.db_path().display()));
                    }
                }
                // A folder that cannot be converted (read-only) is read as split files; the next save converts it.
                Err(_) if !self.db_path().is_file() && dir.join(INDEX_FILE).is_file() => read_rows(dir, &mut files, &mut seen)?,
                Err(e) => return Err(e),
            },
            None => {
                self.refuse_database()?;
                read_rows(dir, &mut files, &mut seen)?;
            }
        }
        let mut items = Files::new();
        for path in walk(&dir.join(LIBRARY)) {
            let rel = rel_path(dir, &path);
            if library::is_file(&rel) {
                let content = std::fs::read(&path).map_err(|e| cannot_read(&path, &e))?;
                seen.insert(rel.clone(), storage::sha256(&content));
                items.insert(rel, content);
            }
        }
        library::restore(&mut files, &items)?;
        let named = format!("\"{FILE_REF}{EMBEDDED}");
        let mut wanted = BTreeSet::new();
        for content in files.values() {
            let Ok(text) = std::str::from_utf8(content) else { continue };
            for (at, _) in text.match_indices(&named) {
                let name = text[at + named.len()..].split('"').next().unwrap_or_default();
                if !name.is_empty() && !name.contains(['/', '\\']) {
                    wanted.insert(name.to_string());
                }
            }
        }
        for name in wanted {
            // A missing file is reported by the reader (`storage::join`).
            if let Ok(content) = std::fs::read(dir.join(DOCUMENTS).join(&name)) {
                seen.insert(format!("{DOCUMENTS}/{name}"), String::new());
                files.insert(format!("{EMBEDDED}{name}"), content);
            }
        }
        remember(&self.manifest_path, seen);
        storage::join(&files).map(|(project, conversion)| Loaded { project, conversion })
    }

    /// Makes the folder hold `prj`. A file another program changed since the project
    /// was read stays as it is (counted in `foreign`): the project lacks its changes
    /// until it is read again.
    pub fn save(&self, prj: &Project) -> Result<Saved, String> {
        let mut prj = prj.clone();
        prj.sync_device_ids();
        prj.format = prj.file_format();
        let mut files = storage::split(&prj)?;
        library::extract(&mut files)?;
        let db = database();
        match db {
            Some(db) => self.ready(db, true)?,
            None => self.refuse_database()?,
        }
        let rows = if db.is_some() { take_rows(&mut files) } else { Files::new() };
        let dir = self.dir();
        make_dir(&dir.join(MODELS))?;
        // shortcut: a folder this process did not read is taken as it is now, so a save over it keeps nothing of others
        let mut seen = SEEN.lock().ok().and_then(|all| all.get(&self.manifest_path).cloned()).unwrap_or_else(|| hash_disk(dir));
        let mut saved = Saved::default();
        let layout = layout_of(files.keys()).max(if db.is_some() { DB_LAYOUT } else { 0 });
        if layout > self.manifest.layout {
            self.stamp(layout)?;
        }
        // The library files first (the record files lose their items), the index last.
        for (name, content) in write_order(files.iter()) {
            write_file(dir, name, content, &mut seen, &mut saved)?;
        }
        if let Some(db) = db {
            let (changed, foreign) = self.write_rows(db, &rows)?;
            saved.changed += changed;
            saved.foreign += foreign;
        }
        // Pages and records the project dropped, and embedded files it replaced: only
        // those it read itself; the others came from elsewhere.
        let tops: &[&str] = if db.is_some() { &[DOCUMENTS, LIBRARY] } else { &["pages", "data", DOCUMENTS, LIBRARY] };
        for top in tops.iter().copied() {
            for path in walk(&dir.join(top)) {
                let rel = rel_path(dir, &path);
                if top == LIBRARY && !library::is_file(&rel) {
                    continue;
                }
                let named = if top == DOCUMENTS { format!("{EMBEDDED}{}", &rel[DOCUMENTS.len() + 1..]) } else { rel.clone() };
                if (top == DOCUMENTS || rel.ends_with(".json")) && !files.contains_key(&named) {
                    let known = match seen.get(&rel) {
                        Some(h) if top == DOCUMENTS => h.is_empty(),
                        Some(h) => std::fs::read(&path).is_ok_and(|old| *h == storage::sha256(&old)),
                        None => false,
                    };
                    if known && std::fs::remove_file(&path).is_ok() {
                        seen.remove(&rel);
                        saved.changed += 1;
                    } else if !known && top != DOCUMENTS {
                        saved.foreign += 1;
                    }
                }
            }
        }
        for (name, content) in [(".gitattributes", ATTRIBUTES), (".gitignore", IGNORE)] {
            if !dir.join(name).exists() {
                write_atomic(&dir.join(name), content.as_bytes())?;
            }
        }
        // The ID and the standards may have been changed on disk meanwhile.
        let base = ProjectFolder::open(&self.manifest_path).map_or_else(|_| self.manifest.clone(), |f| f.manifest);
        let manifest = Manifest { name: prj.info.name.clone(), format: prj.format, layout, ..base };
        let json = serde_json::to_string_pretty(&manifest).map_err(|e| e.to_string())? + "\n";
        if std::fs::read(&self.manifest_path).map_or(true, |old| old != json.as_bytes()) {
            write_atomic(&self.manifest_path, json.as_bytes())?;
            saved.changed += 1;
        }
        remember(&self.manifest_path, seen);
        Ok(saved)
    }

    /// Applies the changes of one operation: only the files of the changeset are written
    /// (the index last) and removed, with the rules of [`ProjectFolder::save`]: what
    /// another program changed is kept and counted. The manifest stays as it is until a
    /// full save. Needs the project read through [`ProjectFolder::load`] in this process
    /// (otherwise the files are taken as they are now).
    pub fn commit(&self, changes: &Changeset) -> Result<Saved, String> {
        let db = database();
        match db {
            Some(db) => self.ready(db, false)?,
            None => self.refuse_database()?,
        }
        let dir = self.dir();
        let mut seen = SEEN.lock().ok().and_then(|all| all.get(&self.manifest_path).cloned()).unwrap_or_else(|| hash_disk(dir));
        let mut saved = Saved::default();
        // The items of the library go to their own files; their record files in `data/`
        // (a folder written before) go with them.
        let mut records = changes.records.clone();
        let mut removed = changes.removed.clone();
        removed.extend(library::extract(&mut records)?);
        removed.extend(library::removals(&changes.removed));
        removed.extend(library::stale(&records, &changes.records, &changes.removed, seen.keys()));
        let all = [&changes.pages, &records, &changes.files];
        let layout = layout_of(all.iter().flat_map(|set| set.keys())).max(if db.is_some() { DB_LAYOUT } else { 0 });
        if layout > self.manifest.layout {
            self.stamp(layout)?;
        }
        // With a database the rows go into it, the other files stay files.
        let rows = Changeset {
            pages: changes.pages.clone(),
            records: records.iter().filter(|(n, _)| is_row(n)).map(|(n, c)| (n.clone(), c.clone())).collect(),
            removed: removed.iter().filter(|n| is_row(n)).cloned().collect(),
            files: Files::new(),
        };
        let in_files = |name: &String| db.is_none() || !is_row(name);
        for (name, content) in write_order(all.iter().flat_map(|set| set.iter()).filter(|(n, _)| in_files(n))) {
            write_file(dir, name, content, &mut seen, &mut saved)?;
        }
        if let (Some(db), false) = (db, rows.is_empty()) {
            let (changed, foreign) = db.apply(&self.db_path(), &rows)?;
            saved.changed += changed;
            saved.foreign += foreign;
        }
        for name in removed.iter().filter(|n| in_files(n)) {
            let rel = disk_name(name);
            let path = dir.join(&rel);
            let known = match (seen.get(&rel), std::fs::read(&path)) {
                (Some(h), Ok(old)) => *h == storage::sha256(&old),
                _ => false,
            };
            if known && std::fs::remove_file(&path).is_ok() {
                seen.remove(&rel);
                saved.changed += 1;
            } else if path.is_file() {
                saved.foreign += 1;
            }
        }
        remember(&self.manifest_path, seen);
        Ok(saved)
    }

    /// Turns a project file (`.oec`), an archive (`.oecz`) or a split project (`.oecp`
    /// index) into the new project folder `dir`. The original stays; when opening it
    /// converted it, a backup of it is made beside it (`archive::backup_original`).
    /// Returns the folder, what was converted and the backup.
    pub fn import(source: &Path, dir: &Path) -> Result<(ProjectFolder, Conversion, Option<PathBuf>), String> {
        let packed = std::fs::read(source).ok().filter(|b| archive::is_archive(b));
        if let Some(bytes) = packed.filter(|b| archive::manifest(b).is_ok_and(|m| m.version >= archive::ARCHIVE_VERSION)) {
            let (folder, conv) = ProjectFolder::unpack(&bytes, dir)?;
            return Ok((folder, conv, None));
        }
        let (prj, conv, backup) = if split_folder::is_index(source) {
            let (prj, conv) = split_folder::open(source)?;
            (prj, conv, None)
        } else {
            let bytes = std::fs::read(source).map_err(|e| cannot_read(source, &e))?;
            let (prj, conv) = archive::read_project(&bytes)?;
            let backup = archive::backup_original(source, &bytes, &conv)?;
            (prj, conv, backup)
        };
        Ok((ProjectFolder::create(dir, &prj)?, conv, backup))
    }

    /// The archive (`.oecz`, version 3) of this folder with `prj` as its project: the
    /// files the folder would hold after a save (the manifest with the project's name,
    /// `project.json`, `pages/`, `data/`, `documents/`) and the `models/` and `library/`
    /// files of the disk, never locks, temporary files, journals, `.cache/`, `output/` or
    /// `history/`. The `manifest.json` and the optional PDF are those of other archives.
    /// The PDF is drawn with the reports of a registry (built-in and of plugins), as
    /// `archive::archive_with`.
    pub fn archive_with(&self, prj: &Project, opts: &ArchiveOptions, reports: archive::Reports) -> Result<Vec<u8>, String> {
        let mut prj = prj.clone();
        prj.sync_device_ids();
        prj.format = prj.file_format();
        if opts.compact {
            prj.baselines.clear();
            prj.wiring_marks.clear();
        }
        let mut split = storage::split(&prj)?;
        library::extract(&mut split)?;
        let layout = layout_of(split.keys());
        let manifest = Manifest { name: prj.info.name.clone(), format: prj.format, layout, ..self.manifest.clone() };
        let manifest_name = self.manifest_path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| format!("{}.{EXT}", file_stem(&prj.info.name)));
        let mut entries: Vec<(String, Vec<u8>)> = vec![(manifest_name, (serde_json::to_string_pretty(&manifest).map_err(|e| e.to_string())? + "\n").into_bytes())];
        entries.extend(split.get_key_value(storage::INDEX).into_iter().chain(split.iter().filter(|(n, _)| *n != storage::INDEX)).map(|(n, c)| (disk_name(n), c.clone())));
        entries.extend([(".gitattributes".to_string(), ATTRIBUTES.as_bytes().to_vec()), (".gitignore".to_string(), IGNORE.as_bytes().to_vec())]);
        for top in [MODELS, LIBRARY] {
            for path in walk(&self.dir().join(top)) {
                let rel = rel_path(self.dir(), &path);
                if !volatile(&rel) && !library::is_file(&rel) {
                    entries.push((rel, std::fs::read(&path).map_err(|e| cannot_read(&path, &e))?));
                }
            }
        }
        let mut zip = ZipWriter::new(&opts.date);
        for (name, content) in &entries {
            zip.add(name, content);
        }
        let mut files: Vec<String> = entries.into_iter().map(|(n, _)| n).collect();
        if let Some(pdf) = opts.pdf {
            zip.add(PDF_FILE, archive::pdf_with(pdf, &prj, reports).as_bytes());
            files.push(PDF_FILE.into());
        }
        let info = archive::Manifest {
            generator: format!("OpenECraft {}", env!("CARGO_PKG_VERSION")),
            version: archive::ARCHIVE_VERSION,
            format: prj.format,
            name: prj.info.name.clone(),
            description: prj.info.description.clone(),
            revision: prj.info.revision.clone(),
            archived: opts.date.clone(),
            comment: opts.comment.clone(),
            pages: prj.pages.len(),
            files,
        };
        zip.add(MANIFEST_FILE, serde_json::to_string_pretty(&info).unwrap_or_default().as_bytes());
        Ok(zip.finish())
    }

    /// Unpacks an archive of a project folder into the new or empty folder `dir` (every
    /// file through a temporary file and a rename) and opens it. The project is read
    /// before anything is written, so a damaged archive leaves the folder as it was.
    pub fn unpack(bytes: &[u8], dir: &Path) -> Result<(ProjectFolder, Conversion), String> {
        let version = archive::manifest(bytes).map_or(0, |m| m.version);
        if version > archive::ARCHIVE_VERSION {
            return Err(tr_fmt!("The archive was written by a newer version (archive version {})", version));
        }
        let entries = zip::read_zip(bytes)?;
        let (manifest, files) = archive::folder_files(&entries)?.ok_or_else(|| tr("The archive contains no project folder").to_string())?;
        let (_, conv) = storage::join(&files)?;
        if std::fs::read_dir(dir).is_ok_and(|mut found| found.next().is_some()) {
            return Err(tr_fmt!("The folder {} is not empty: a project folder needs a folder of its own", dir.display()));
        }
        make_dir(dir)?;
        let manifest_path = dir.join(&manifest);
        // The manifest last: a folder without one is no project yet.
        for (name, content) in entries.iter().filter(|(n, _)| *n != manifest && in_folder(n)) {
            write_atomic(&dir.join(name), content)?;
        }
        if let Some((_, content)) = entries.iter().find(|(n, _)| *n == manifest) {
            write_atomic(&manifest_path, content)?;
        }
        let folder = ProjectFolder::open(&manifest_path)?;
        // The archive is the original: no backup of it.
        if let Some(db) = database() {
            folder.convert(db, false)?;
        }
        Ok((ProjectFolder::open(&manifest_path)?, conv))
    }

    /// Writes the project as a project file (`.oec`), the exchange and git format.
    pub fn export(&self, file: &Path) -> Result<(), String> {
        let json = self.load()?.project.to_json();
        std::fs::write(file, json).map_err(|e| tr_fmt!("Cannot write {}: {}", file.display(), io_error(&e)))
    }
}

/// Files of an archive that belong into a project folder.
fn in_folder(name: &str) -> bool {
    let top = ["pages/", "data/", "documents/", "models/", "library/"].iter().any(|t| name.starts_with(t));
    !name.ends_with('/') && !volatile(name) && (top || (!name.contains('/') && name != MANIFEST_FILE && name != PDF_FILE))
}

/// Files that are no part of a project: locks, files of a save in progress, journals and
/// caches of the folder.
fn volatile(rel: &str) -> bool {
    let file = rel.rsplit('/').next().unwrap_or(rel);
    rel.split('/').any(|c| matches!(c, ".cache" | "output" | "history")) || [".tmp", ".lock", ".journal", "-journal", "-wal", "-shm"].iter().any(|e| file.ends_with(e))
}

/// Version of the folder with a database: an older version refuses it instead of
/// reading split files that no longer hold the project.
const DB_LAYOUT: u32 = 3;

/// The rows of the project as the split format names them: the index, pages and
/// records (the other files of a project folder are files).
fn is_row(name: &str) -> bool {
    name == storage::INDEX || name.starts_with("pages/") || name.starts_with("data/")
}

fn take_rows(files: &mut Files) -> Files {
    let names: Vec<String> = files.keys().filter(|n| is_row(n)).cloned().collect();
    names.into_iter().filter_map(|n| files.remove(&n).map(|c| (n, c))).collect()
}

/// Reads the split files of the rows (`project.json`, `pages/`, `data/`) with their hashes.
fn read_rows(dir: &Path, files: &mut Files, seen: &mut Seen) -> Result<(), String> {
    let index = dir.join(INDEX_FILE);
    let content = std::fs::read(&index).map_err(|e| cannot_read(&index, &e))?;
    seen.insert(INDEX_FILE.into(), storage::sha256(&content));
    files.insert(storage::INDEX.to_string(), content);
    for top in ["pages", "data"] {
        for path in walk(&dir.join(top)) {
            let rel = rel_path(dir, &path);
            let content = std::fs::read(&path).map_err(|e| cannot_read(&path, &e))?;
            seen.insert(rel.clone(), storage::sha256(&content));
            files.insert(rel, content);
        }
    }
    Ok(())
}

/// A copy of the whole folder as `<folder>.split.bak` beside it.
fn backup_split(dir: &Path) -> Result<PathBuf, String> {
    let dir = dir.canonicalize().map_err(|e| cannot_read(dir, &e))?;
    let mut name = dir.file_name().unwrap_or_default().to_owned();
    name.push(BACKUP_SUFFIX);
    let backup = dir.with_file_name(name);
    if !backup.exists() {
        copy_dir(&dir, &backup)?;
    }
    Ok(backup)
}

fn remove_empty_dirs(dir: &Path) {
    for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        if entry.path().is_dir() {
            remove_empty_dirs(&entry.path());
        }
    }
    let _ = std::fs::remove_dir(dir);
}

/// Version of the folder format: 2 once `library/` holds files (an older version
/// would ignore them and overwrite their items with stale ones); `storage::LAYOUT`,
/// which the split and archive formats of released versions share, stays 1.
const FOLDER_LAYOUT: u32 = 2;

fn layout_of<'a>(names: impl IntoIterator<Item = &'a String>) -> u32 {
    if names.into_iter().any(|n| library::is_file(n)) { FOLDER_LAYOUT } else { storage::LAYOUT }
}

/// Library files first, the index last, the rest between: the record files lose their
/// items, so a failure after them must not leave the items nowhere.
fn write_order<'a>(files: impl Iterator<Item = (&'a String, &'a Vec<u8>)>) -> Vec<(&'a String, &'a Vec<u8>)> {
    let mut files: Vec<_> = files.collect();
    files.sort_by_key(|(name, _)| if name.starts_with("library/") { 0 } else if *name == storage::INDEX { 2 } else { 1 });
    files
}

/// Writes one file of the split format into the folder unless it holds the content
/// already; a file another program changed since it was read is kept and counted.
fn write_file(dir: &Path, name: &str, content: &[u8], seen: &mut Seen, saved: &mut Saved) -> Result<(), String> {
    let rel = disk_name(name);
    let path = dir.join(&rel);
    if name.starts_with(EMBEDDED) {
        // Named by their content.
        if !path.is_file() {
            write_atomic(&path, content)?;
            saved.changed += 1;
        }
        seen.insert(rel, String::new());
        return Ok(());
    }
    let new = storage::sha256(content);
    match std::fs::read(&path) {
        Ok(old) if old == content => {}
        Ok(old) if seen.get(&rel) != Some(&storage::sha256(&old)) => {
            saved.foreign += 1;
            return Ok(());
        }
        _ => {
            write_atomic(&path, content)?;
            saved.changed += 1;
        }
    }
    seen.insert(rel, new);
    Ok(())
}

/// `files/<hash>.<ext>` is `documents/<hash>.<ext>` on disk, the index is `project.json`.
fn disk_name(name: &str) -> String {
    if name == storage::INDEX {
        INDEX_FILE.into()
    } else if let Some(file) = name.strip_prefix(EMBEDDED) {
        format!("{DOCUMENTS}/{file}")
    } else {
        name.into()
    }
}

fn rel_path(dir: &Path, path: &Path) -> String {
    path.strip_prefix(dir).map(|p| p.to_string_lossy().replace('\\', "/")).unwrap_or_default()
}

fn folder_of(manifest: &Path) -> &Path {
    match manifest.parent() {
        Some(dir) if !dir.as_os_str().is_empty() => dir,
        _ => Path::new("."),
    }
}

fn remember(manifest: &Path, seen: Seen) {
    if let Ok(mut all) = SEEN.lock() {
        all.insert(manifest.to_path_buf(), seen);
    }
}

/// The files of the folder as they are now.
fn hash_disk(dir: &Path) -> Seen {
    let mut seen = Seen::new();
    for top in ["pages", "data", DOCUMENTS, LIBRARY] {
        for path in walk(&dir.join(top)) {
            if top == LIBRARY && !library::is_file(&rel_path(dir, &path)) {
                continue;
            }
            let hash = if top == DOCUMENTS { String::new() } else { std::fs::read(&path).map(|c| storage::sha256(&c)).unwrap_or_default() };
            seen.insert(rel_path(dir, &path), hash);
        }
    }
    if let Ok(content) = std::fs::read(dir.join(INDEX_FILE)) {
        seen.insert(INDEX_FILE.into(), storage::sha256(&content));
    }
    seen
}

/// All files below `dir`, without the temporary files of a save.
fn walk(dir: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let path = entry.path();
        if path.is_dir() {
            found.extend(walk(&path));
        } else if path.extension().is_none_or(|e| e != "tmp") {
            found.push(path);
        }
    }
    found.sort();
    found
}

fn write_atomic(path: &Path, content: &[u8]) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        make_dir(parent)?;
    }
    let mut tmp = path.as_os_str().to_owned();
    tmp.push(".tmp");
    let tmp = PathBuf::from(tmp);
    std::fs::write(&tmp, content).and_then(|_| std::fs::rename(&tmp, path)).map_err(|e| cannot_write(path, &e))
}

fn make_dir(dir: &Path) -> Result<(), String> {
    std::fs::create_dir_all(dir).map_err(|e| cannot_write(dir, &e))
}

fn cannot_read(path: &Path, e: &std::io::Error) -> String {
    tr_fmt!("Cannot read {}: {}", path.display(), io_error(e))
}

fn cannot_write(path: &Path, e: &std::io::Error) -> String {
    tr_fmt!("Cannot write {}: {}", path.display(), io_error(e))
}

/// The name of the manifest: the project name without characters a file name cannot hold.
fn file_stem(name: &str) -> String {
    let stem: String = name.chars().map(|c| if c.is_alphanumeric() || matches!(c, ' ' | '-' | '_' | '.') { c } else { '_' }).collect();
    let stem = stem.trim().trim_matches('.');
    if stem.is_empty() {
        "project".into()
    } else {
        stem.into()
    }
}

/// shortcut: derived from name, folder and time, not unique across machines; the ID of 2.1 / 3.18 replaces it
fn new_id(dir: &Path, name: &str) -> String {
    let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos());
    storage::sha256(format!("{name}|{}|{nanos}|{}", dir.display(), std::process::id()).as_bytes())[..32].to_string()
}

/// A project folder as a [`ProjectStore`]: the same trait the memory and database
/// stores implement, so the engine and the conformance suite reach a folder like any
/// store. Reads go to the rows (database or split files) and `documents/`.
pub struct ProjectFolderStore {
    folder: ProjectFolder,
    revision: Revision,
    last: Saved,
}

impl ProjectFolderStore {
    /// Opens the folder of a manifest; the project is read with [`ProjectStore::load`].
    pub fn open(manifest: &Path) -> Result<ProjectFolderStore, String> {
        Ok(ProjectFolderStore { folder: ProjectFolder::open(manifest)?, revision: 0, last: Saved::default() })
    }

    /// Writes `prj` into the new or empty folder of `manifest` and opens it.
    pub fn create(manifest: &Path, prj: &Project) -> Result<ProjectFolderStore, String> {
        Ok(ProjectFolderStore { folder: ProjectFolder::create_at(manifest, prj)?, revision: 0, last: Saved::default() })
    }

    /// Saves `prj` as the project of `manifest`: a new folder is created, an existing one
    /// is saved over. Files another program changed are kept and counted in [`Saved::foreign`].
    pub fn save_to(manifest: &Path, prj: &Project) -> Result<Saved, String> {
        if manifest.is_file() {
            ProjectFolderStore::open(manifest)?.save_counted(prj)
        } else {
            ProjectFolderStore::create(manifest, prj).map(|_| Saved::default())
        }
    }

    /// A save or commit that kept files of another program is refused as the trait says:
    /// the other files are written, the caller reads the project again and saves what is left.
    fn finished(&mut self) -> Result<Revision, String> {
        if self.last.foreign > 0 {
            return Err(tr_fmt!("{} files were changed by another program and kept as they are", self.last.foreign));
        }
        self.revision += 1;
        Ok(self.revision)
    }
}

impl ProjectStore for ProjectFolderStore {
    fn load(&self) -> Result<Loaded, String> {
        self.folder.load()
    }
    fn commit(&mut self, changes: &Changeset) -> Result<Revision, String> {
        self.last = Saved::default();
        self.last = self.folder.commit(changes)?;
        self.finished()
    }
    fn save(&mut self, prj: &Project) -> Result<Revision, String> {
        self.last = Saved::default();
        self.last = self.folder.save(prj)?;
        self.finished()
    }
    fn saved(&self) -> Saved {
        self.last
    }
    // shortcut: loads the whole project for one page, until pages are read on demand (roadmap 3.3)
    fn read_page(&self, id: u64) -> Result<Option<Page>, String> {
        Ok(self.load()?.project.pages.into_iter().find(|pg| pg.id == id))
    }
    fn put_file(&mut self, ext: &str, bytes: &[u8]) -> Result<String, String> {
        let (hash, path) = storage::embedded_path(ext, bytes);
        if self.get_file(&hash)?.is_none() {
            let mut set = Changeset::default();
            set.files.insert(path, bytes.to_vec());
            self.commit(&set)?;
        }
        Ok(hash)
    }
    fn get_file(&self, hash: &str) -> Result<Option<Vec<u8>>, String> {
        let prefix = format!("{hash}.");
        let found = walk(&self.folder.dir().join(DOCUMENTS)).into_iter().find(|p| p.file_name().is_some_and(|n| n.to_string_lossy().starts_with(&prefix)));
        found.map(|p| std::fs::read(&p).map_err(|e| cannot_read(&p, &e))).transpose()
    }
    // shortcut: reads the whole database for one row, until single rows are read (roadmap 3.3)
    fn read_file(&self, path: &str) -> Result<Option<Vec<u8>>, String> {
        if let (true, Some(db)) = (is_row(path) && self.folder.db_path().is_file(), database()) {
            return Ok(db.read(&self.folder.db_path())?.remove(path));
        }
        let file = self.folder.dir().join(disk_name(path));
        match std::fs::read(&file) {
            Ok(bytes) => Ok(Some(bytes)),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(cannot_read(&file, &e)),
        }
    }
    // shortcut: `files` counts only `documents/`, until the metadata counts every file
    fn meta(&self) -> Meta {
        Meta { revision: self.revision, layout: storage::LAYOUT, files: walk(&self.folder.dir().join(DOCUMENTS)).len() }
    }
}

#[cfg(test)]
mod tests;
