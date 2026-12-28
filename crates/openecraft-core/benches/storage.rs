//! Storage benchmark of plan 3.25 PR 6 (`docs/roadmap/plans/3-25-readable-files.md`): the
//! files of today's split format against prototypes of the line format (one property per
//! line) and of kind blocks (records grouped by kind, `N` per file), on the benchmark plant
//! of the speed budgets (`sample::bench_project`):
//!
//!     cargo bench -p openecraft-core --bench storage                 # 500 pages
//!     cargo bench -p openecraft-core --bench storage -- 500 2000 5000
//!
//! `OEC_STORAGE_DIR` names the folder to write into (a network share); by default, or when
//! it is empty, the temporary folder. For every form: the number of files and their size,
//! the first save and a save after a macro-sized edit with the writer of the storage layer
//! (`storage::folder::write`), an open (`storage::folder::read` and every file parsed on all
//! threads; the operating system's cache is warm, a cold open needs a reboot or a fresh
//! share), and, when `git` is on the path, a commit, a `git gc`, a `git status` on the clean
//! tree and after the macro save, and a `git clone` of the folder. This part measures and prints; it
//! sets no limit. The prototypes reformat today's files: they are not the canonical writer of PR 1.
//!
//! Plan 3.26 PR 6 (`docs/roadmap/plans/3-26-operation-journal.md`) saves a project folder
//! (`.oecproj`, `ProjectFolderStore`) one edit at a time, as the editor did before the operation
//! journal (the whole project compared with the stored one, then committed) and as it does
//! with it (each transaction a line of the journal, a fold writes the files its operations
//! touched): the line, the durable flush of one transaction, the fold in its parts and a fold
//! of ten edits; and what Save writes after a fold (the whole project compared) and Save as (the new
//! folder). An error over a limit ([`LIMITS`], roadmap 3.14) ends it with exit code 1. The word `journal`
//! runs only this part, `forms` only the one of plan 3.25:
//!
//!     cargo bench -p openecraft-core --bench storage -- journal 500 2000 5000

use openecraft_core::changes::ChangeSet;
use openecraft_core::engine::{self, ClientId, Op, Origin, Txn, TypedOp};
use openecraft_core::fsys;
use openecraft_core::history::History;
use openecraft_core::model::Project;
use openecraft_core::parallel::{par_map, threads};
use openecraft_core::sample::bench_project;
use openecraft_core::storage::{self, folder, Files};
use openecraft_core::store::{fold, integrity, journal, ProjectFolderStore, ProjectStore, Saved};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Instant;

const SEED: u64 = 7;
/// Group sizes of the kind blocks (plan 3.25, section 1: 16 by default).
const GROUPS: [usize; 4] = [1, 16, 64, 256];

/// The sizes with limits: others are only reported.
const SIZES: [usize; 3] = [500, 2000, 5000];

/// The limits of what the window waits for or shows as "Saving…", in milliseconds by [`SIZES`] (roadmap
/// 3.14): the times of a desktop plus half (2026-12-27, `docs/architecture/storage.md`), but 1 ms
/// for the copy, which takes a fraction of it. A ratchet: lowered as work lands, never raised for a change.
const LIMITS: [(&str, [f64; 3]); 4] = [
    ("copy of the project (on the window's thread)", [1.0, 1.0, 1.0]),
    ("fold of one symbol", [100.0, 290.0, 850.0]),
    ("save of the whole project", [810.0, 3000.0, 7100.0]),
    ("save as a new folder", [1900.0, 8900.0, 24000.0]),
];

#[derive(Clone, Copy)]
enum Form {
    Today,
    Lines,
    Blocks(usize),
}

impl Form {
    fn name(self) -> String {
        match self {
            Form::Today => "today (one line per file)".into(),
            Form::Lines => "line format".into(),
            Form::Blocks(n) => format!("line format, blocks of {n}"),
        }
    }
}

/// A point: an array of numbers, or an object of `x`, `y` (and `z`) only.
fn is_point(v: &Value) -> bool {
    match v {
        Value::Array(items) => !items.is_empty() && items.iter().all(Value::is_number),
        Value::Object(map) => map.contains_key("x") && map.iter().all(|(k, v)| ["x", "y", "z"].contains(&k.as_str()) && v.is_number()),
        _ => false,
    }
}

fn pretty(v: &Value, indent: usize, out: &mut String) {
    let pad = |out: &mut String, n: usize| out.push_str(&"  ".repeat(n));
    match v {
        Value::Array(items) if !items.is_empty() && !is_point(v) => {
            out.push_str("[\n");
            for (i, item) in items.iter().enumerate() {
                pad(out, indent + 1);
                pretty(item, indent + 1, out);
                out.push_str(if i + 1 < items.len() { ",\n" } else { "\n" });
            }
            pad(out, indent);
            out.push(']');
        }
        Value::Object(map) if !map.is_empty() && !is_point(v) => {
            out.push_str("{\n");
            for (i, (key, item)) in map.iter().enumerate() {
                pad(out, indent + 1);
                out.push_str(&Value::String(key.clone()).to_string());
                out.push_str(": ");
                pretty(item, indent + 1, out);
                out.push_str(if i + 1 < map.len() { ",\n" } else { "\n" });
            }
            pad(out, indent);
            out.push('}');
        }
        Value::Array(items) if !items.is_empty() => {
            let numbers: Vec<String> = items.iter().map(Value::to_string).collect();
            out.push_str(&format!("[{}]", numbers.join(", ")));
        }
        Value::Object(map) if !map.is_empty() => {
            let numbers: Vec<String> = map.iter().map(|(k, v)| format!("{}: {v}", Value::String(k.clone()))).collect();
            out.push_str(&format!("{{{}}}", numbers.join(", ")));
        }
        _ => out.push_str(&v.to_string()),
    }
}

/// One property per line, points inline, as the canonical writer will write them.
fn pretty_bytes(v: &Value) -> Vec<u8> {
    let mut out = String::new();
    pretty(v, 0, &mut out);
    out.push('\n');
    out.into_bytes()
}

fn lines(content: &[u8]) -> Vec<u8> {
    match serde_json::from_slice::<Value>(content) {
        Ok(v) => pretty_bytes(&v),
        Err(_) => content.to_vec(),
    }
}

/// `data/<field>/<x>/<key>.json` → `(field, key)`: the record files of a map or a keyed list.
fn record(path: &str) -> Option<(&str, &str)> {
    let rest = path.strip_prefix("data/")?;
    let mut parts = rest.split('/');
    let (field, _, file) = (parts.next()?, parts.next()?, parts.next()?);
    (parts.next().is_none()).then_some((field, file.strip_suffix(".json")?))
}

/// The records of each kind in the order they were made: those of the base project by key
/// (it made them all at once), and the ones a later edit adds after them.
type Order = BTreeMap<String, BTreeMap<String, usize>>;

fn order(base: &Files) -> Order {
    let mut keys: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    for (field, key) in base.keys().filter_map(|path| record(path)) {
        keys.entry(field).or_default().push(key);
    }
    keys.into_iter()
        .map(|(field, mut keys)| {
            keys.sort_unstable();
            (field.to_string(), keys.into_iter().enumerate().map(|(i, key)| (key.to_string(), i)).collect())
        })
        .collect()
}

/// The files of `files` in `form`. Kind blocks keep the records of a kind in the order of
/// `order`, `n` per file: a record the base project lacks goes after all of them, into the
/// last block or a new one, so blocks never shift.
fn shape(files: &Files, form: Form, order: &Order) -> Files {
    match form {
        Form::Today => files.clone(),
        Form::Lines => files.iter().map(|(p, c)| (p.clone(), lines(c))).collect(),
        Form::Blocks(n) => {
            let mut out = Files::new();
            let mut kinds: BTreeMap<&str, Vec<(&str, Value)>> = BTreeMap::new();
            for (path, content) in files {
                match record(path) {
                    Some((field, key)) => kinds.entry(field).or_default().push((key, serde_json::from_slice(content).unwrap_or(Value::Null))),
                    None => {
                        out.insert(path.clone(), lines(content));
                    }
                }
            }
            let empty = BTreeMap::new();
            for (field, mut records) in kinds {
                let made = order.get(field).unwrap_or(&empty);
                // New keys after the old ones, by key among themselves.
                records.sort_by(|a, b| made.get(a.0).unwrap_or(&usize::MAX).cmp(made.get(b.0).unwrap_or(&usize::MAX)).then(a.0.cmp(b.0)));
                for (i, block) in records.chunks(n).enumerate() {
                    let map: serde_json::Map<String, Value> = block.iter().map(|(k, v)| ((*k).to_string(), v.clone())).collect();
                    out.insert(format!("data/{field}/{i:05}.json"), pretty_bytes(&Value::Object(map)));
                }
            }
            out
        }
    }
}

fn ms(start: Instant) -> f64 {
    start.elapsed().as_secs_f64() * 1000.0
}

/// Reads the files with the reader of the storage layer and parses each, on all threads;
/// returns the number of files read.
fn open(index: &Path) -> usize {
    let files = folder::read(index).expect("read");
    let contents: Vec<&Vec<u8>> = files.values().collect();
    let parsed = par_map(&contents, |bytes| serde_json::from_slice::<Value>(bytes).is_ok());
    assert!(parsed.iter().all(|ok| *ok), "every file is JSON");
    files.len()
}

/// The time of a git command; `Err` when it failed (its error is printed).
fn git(dir: &Path, hooks: &Path, args: &[&str]) -> Result<f64, ()> {
    let start = Instant::now();
    // The measurement must not depend on the user's configuration: a folder owned by
    // another account (a share), commit signing, hooks. No automatic gc either: above
    // 6,700 loose objects a commit packs the repository first (in the foreground on
    // Windows), so the commit would time a gc in some forms and not in others.
    let config = ["safe.directory=*", "commit.gpgsign=false", "gc.auto=0", "maintenance.auto=false"];
    let out = Command::new("git").args(config.iter().flat_map(|c| ["-c", c])).arg("-c").arg(format!("core.hooksPath={}", hooks.display())).args(args).current_dir(dir).output();
    match out {
        Ok(out) if out.status.success() => Ok(ms(start)),
        Ok(out) => {
            eprintln!("git {} failed in {}: {}", args.join(" "), dir.display(), String::from_utf8_lossy(&out.stderr).trim());
            Err(())
        }
        Err(e) => {
            eprintln!("git {} failed in {}: {e}", args.join(" "), dir.display());
            Err(())
        }
    }
}

/// What a macro inserted on a page does: eight symbols of a page moved, ten devices of
/// that page changed (spread over the kind as their tags are, not ten neighbours) and ten
/// new devices, with tags spread over the range of the existing ones (the first before all
/// of them).
fn macro_edit(prj: &Project) -> Project {
    macro_round(prj, 0)
}

/// [`macro_edit`] for the `round`th time on the same project: on another page, with new tags.
fn macro_round(prj: &Project, round: usize) -> Project {
    let mut edited = prj.clone();
    let half = (edited.pages.len() / 2 + round * 7) % edited.pages.len();
    let page = (half..edited.pages.len()).chain(0..half).find(|&i| !edited.pages[i].symbols.is_empty()).expect("a page with symbols");
    for sym in edited.pages[page].symbols.iter_mut().take(8) {
        sym.pos.x += 4.0;
    }
    let mut on_page: Vec<String> = edited.pages[page].symbols.iter().map(|sym| sym.tag.clone()).filter(|tag| edited.devices.contains_key(tag)).collect();
    on_page.sort_unstable();
    on_page.dedup();
    assert!(on_page.len() >= 10, "the page holds ten devices");
    for tag in on_page.iter().take(10) {
        edited.devices.get_mut(tag).expect("a device of the page").description.push_str(" (macro)");
    }
    let tags: Vec<String> = edited.devices.keys().cloned().collect();
    let template = edited.devices.values().next().cloned().expect("a device");
    for i in 0..10 {
        let tag = if i == 0 { format!("-A{:04}", round + 1) } else { format!("{}.{}", tags[i * tags.len() / 10], round + 1) };
        assert!(!edited.devices.contains_key(&tag), "{tag} is new");
        let mut device = template.clone();
        device.description = "Macro".into();
        edited.devices.insert(tag, device);
    }
    edited
}

fn cell(git: bool, t: Result<f64, ()>) -> String {
    match (git, t) {
        (false, _) => "-".into(),
        (true, Ok(t)) => format!("{t:.0} ms"),
        (true, Err(())) => "failed".into(),
    }
}

fn measure(pages: usize, root: &Path, hooks: &Path, has_git: bool) {
    let prj = bench_project(pages, SEED);
    let start = Instant::now();
    let files = storage::split(&prj).expect("split");
    let split_ms = ms(start);
    let start = Instant::now();
    storage::join(&files).expect("join");
    println!("\n{pages} pages, {} devices: split {split_ms:.0} ms, join {:.0} ms", prj.devices.len(), ms(start));
    let made = order(&files);
    let edited = storage::split(&macro_edit(&prj)).expect("split");
    println!(
        "{:<30} {:>8} {:>8} {:>11} {:>9} {:>16} {:>10} {:>10} {:>9} {:>12} {:>9}",
        "form", "files", "MB", "first save", "open", "macro save", "commit", "gc", "status", "status saved", "clone"
    );
    let forms = [Form::Today, Form::Lines].into_iter().chain(GROUPS.map(Form::Blocks));
    for form in forms {
        let shaped = shape(&files, form, &made);
        let dir = root.join(format!("oec-storage-{pages}-{}", form.name().replace([' ', ',', '(', ')'], "")));
        let index = dir.join("bench.oecp");
        let _ = std::fs::remove_dir_all(&dir);
        let bytes: usize = shaped.values().map(Vec::len).sum();
        let start = Instant::now();
        let written = folder::write(&index, &shaped).expect("first save");
        let first = ms(start);
        assert_eq!(written, shaped.len(), "every file is written");
        let start = Instant::now();
        let read = open(&index);
        let open_ms = ms(start);
        assert_eq!(read, shaped.len(), "every file is read back");
        let ready = has_git
            && ["init -q", "config user.email bench@openecraft.invalid", "config user.name bench", "config core.autocrlf false", "add -A"]
                .iter()
                .all(|args| git(&dir, hooks, &args.split(' ').collect::<Vec<_>>()).is_ok());
        let run = |args: &[&str]| if ready { git(&dir, hooks, args) } else { Err(()) };
        let commit = run(&["commit", "-q", "-m", "bench"]);
        // Packed, as a repository is after its first maintenance: the clone below then
        // starts from a pack in every form.
        let gc = run(&["gc", "-q"]);
        let status = run(&["status", "--porcelain"]);
        let next = shape(&edited, form, &made);
        let changed = next.iter().filter(|(p, c)| shaped.get(*p) != Some(*c)).count() + shaped.keys().filter(|p| !next.contains_key(*p)).count();
        assert!(next.iter().any(|(p, c)| p.starts_with("pages/") && shaped.get(p) != Some(c)), "the macro changes a page");
        let start = Instant::now();
        let saved = folder::write(&index, &next).expect("macro save");
        let save = ms(start);
        assert_eq!(saved, changed, "the save writes the changed files");
        let status_saved = run(&["status", "--porcelain"]);
        let clone = if ready {
            let target = root.join(format!("{}-clone", dir.file_name().unwrap_or_default().to_string_lossy()));
            let _ = std::fs::remove_dir_all(&target);
            let t = git(root, hooks, &["clone", "-q", "--no-local", &dir.to_string_lossy(), &target.to_string_lossy()]);
            let _ = std::fs::remove_dir_all(&target);
            t
        } else {
            Err(())
        };
        println!(
            "{:<30} {:>8} {:>8.1} {:>8.0} ms {:>6.0} ms {:>4} files {:>5.0} ms {:>10} {:>10} {:>9} {:>12} {:>9}",
            form.name(),
            shaped.len(),
            bytes as f64 / 1e6,
            first,
            open_ms,
            changed,
            save,
            cell(has_git, commit),
            cell(has_git, gc),
            cell(has_git, status),
            cell(has_git, status_saved),
            cell(has_git, clone)
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}

/// One symbol of a page moved by `dx`: one page changed. `round` picks the page.
fn symbol_move(prj: &Project, round: usize, dx: f32) -> Project {
    let mut edited = prj.clone();
    let start = (round * 13 + 1) % edited.pages.len();
    let page = (start..edited.pages.len()).chain(0..start).find(|&i| !edited.pages[i].symbols.is_empty()).expect("a page with symbols");
    edited.pages[page].symbols[0].pos.x += dx;
    edited
}

/// The project after the edits `news` of `base`, one transaction each, as the history of the
/// session records them: the inputs they changed and their typed operations.
fn edited(base: &Project, news: Vec<Project>) -> (Project, ChangeSet, Vec<Vec<Op>>) {
    let mut history = History::new(base);
    let rev = history.rev;
    let mut txns = Vec::new();
    for new in news {
        let typed = engine::diff(history.committed(), &new);
        // A whole-field op would put the device map into the line instead of the values.
        assert!(!typed.iter().any(TypedOp::is_whole_objects), "the edit is typed operations");
        let ops: Vec<Op> = typed.into_iter().map(Op::Typed).collect();
        assert!(history.track_ops(&new, ops.clone(), "macro"), "the edit changes the project");
        txns.push(ops);
    }
    (history.committed().clone(), history.changes_since(rev), txns)
}

fn median(mut times: Vec<f64>) -> f64 {
    times.sort_by(f64::total_cmp);
    times[times.len() / 2]
}

fn count_files(dir: &Path) -> usize {
    std::fs::read_dir(dir).map_or(0, |entries| {
        entries.flatten().map(|e| if e.path().is_dir() { count_files(&e.path()) } else { 1 }).sum()
    })
}

/// The edit of a kind for the `round`th time on `prj`.
#[derive(Clone, Copy)]
enum Edit {
    Nothing,
    Symbol,
    Macro,
}

impl Edit {
    fn apply(self, prj: &Project, round: usize) -> Project {
        match self {
            Edit::Nothing => prj.clone(),
            Edit::Symbol => symbol_move(prj, round, 1.0),
            Edit::Macro => {
                let mut edited = macro_round(prj, round);
                // The ids of the new devices and their parts belong to the step, as in the session; without
                // them every later save numbers those devices anew and writes them again.
                edited.sync_device_ids();
                edited
            }
        }
    }
}

/// The whole-compare save of the editor before the journal: (compare ms, write ms, files written).
fn before(store: &mut ProjectFolderStore, base: &mut Project, edit: Edit, runs: usize, round: &mut usize) -> (f64, f64, usize) {
    let (mut compare, mut write, mut files) = (Vec::new(), Vec::new(), 0);
    for _ in 0..runs {
        *round += 1;
        let new = edit.apply(base, *round);
        let start = Instant::now();
        let changes = store.changes(Some(base), &new, false).expect("changes");
        compare.push(ms(start));
        let start = Instant::now();
        let saved: Saved = store.commit_counted(&changes).expect("whole save");
        write.push(ms(start));
        assert_eq!(saved.foreign, 0, "no other program wrote");
        files = files.max(saved.changed);
        *base = new;
    }
    (median(compare), median(write), files)
}

/// The times of one fold in its parts.
#[derive(Default, Clone, Copy)]
struct Fold {
    record: f64,
    flush: f64,
    segment: f64,
    changes: f64,
    write: f64,
    history: f64,
    files: usize,
    /// Files the changeset names: compared with the disk by the write, written or not.
    named: usize,
}

impl Fold {
    fn total(&self) -> f64 {
        self.segment + self.changes + self.write + self.history
    }
}

/// Records the transactions of `news` in the journal, flushes their lines at once (for one
/// transaction what a host pays before it confirms it) and folds them as the session does.
fn fold_edits(store: &mut ProjectFolderStore, dir: &Path, journal: &mut journal::Journal, base: &mut Project, news: Vec<Project>, pages: Option<usize>) -> Fold {
    let (new, set, txns) = edited(base, news);
    let client = ClientId(u64::from(journal.client()));
    let mut out = Fold::default();
    let mut records = Vec::new();
    for ops in txns {
        let txn = Txn::new(client, Origin::Editor, "macro", 0, ops);
        let start = Instant::now();
        journal.record(&txn).expect("line");
        records.push(ms(start));
    }
    out.record = median(records);
    let start = Instant::now();
    journal.flush().expect("flush");
    out.flush = ms(start);
    let start = Instant::now();
    journal.new_segment();
    journal.flush().expect("flush");
    out.segment = ms(start);
    let seq = journal.seq();
    let start = Instant::now();
    let changes = store.touched(base, &new, &set).expect("touched");
    out.changes = ms(start);
    if let Some(pages) = pages {
        let page_files: BTreeSet<&str> = changes.pages.keys().map(|p| p.split('.').next().unwrap_or(p)).collect();
        assert!(page_files.len() <= pages, "the fold names the pages of the edits, not {} pages", page_files.len());
    }
    let start = Instant::now();
    let saved = store.commit_folded(&changes, Some(seq), &fold::Retry::default(), None).expect("fold");
    out.write = ms(start);
    assert_eq!(saved.foreign, 0, "no other program wrote");
    out.files = saved.changed;
    out.named = changes.pages.len() + changes.records.len() + changes.files.len();
    let start = Instant::now();
    let dropped = journal::drop_folded(&fsys::Native, dir, journal.client(), journal.session(), seq);
    out.history = ms(start);
    assert_eq!(dropped, 1, "the folded segment went to the history");
    *base = new;
    out
}

fn median_fold(folds: &[Fold]) -> Fold {
    let pick = |f: fn(&Fold) -> f64| median(folds.iter().map(f).collect());
    Fold {
        record: pick(|f| f.record),
        flush: pick(|f| f.flush),
        segment: pick(|f| f.segment),
        changes: pick(|f| f.changes),
        write: pick(|f| f.write),
        history: pick(|f| f.history),
        files: folds.iter().map(|f| f.files).max().unwrap_or(0),
        named: folds.iter().map(|f| f.named).max().unwrap_or(0),
    }
}

/// Saves a project folder of `pages` pages one edit at a time, before and with the journal;
/// returns the median time of the fold of a macro, and whether [`LIMITS`] hold.
fn measure_journal(pages: usize, root: &Path) -> (f64, bool) {
    let prj = bench_project(pages, SEED);
    let dir = root.join(format!("oec-journal-{pages}"));
    let _ = std::fs::remove_dir_all(&dir);
    let manifest = dir.join("Bench.oecproj");
    let start = Instant::now();
    ProjectFolderStore::create(&manifest, &prj).expect("first save");
    let first = ms(start);
    let files = count_files(&dir);
    let mut store = ProjectFolderStore::open(&manifest).expect("open");
    // Read once: the folder then knows its files and compares no hashes of the disk per commit.
    let mut base = store.load().expect("load").project;
    // The first commit of a day writes the backup of the day: not measured.
    let mut round = 0;
    before(&mut store, &mut base, Edit::Symbol, 1, &mut round);
    let runs = if pages > 2000 { 1 } else { 3 };
    let nothing = before(&mut store, &mut base, Edit::Nothing, runs, &mut round);
    let symbol = before(&mut store, &mut base, Edit::Symbol, runs, &mut round);
    let mac = before(&mut store, &mut base, Edit::Macro, runs, &mut round);

    let mut journal = journal::Journal::open(fsys::native(), &dir, base.client).expect("journal");
    let mut folds = |edit: Edit, round: &mut usize| {
        let all: Vec<Fold> = (0..runs)
            .map(|_| {
                *round += 1;
                let new = edit.apply(&base, *round);
                fold_edits(&mut store, &dir, &mut journal, &mut base, vec![new], Some(1))
            })
            .collect();
        median_fold(&all)
    };
    let fold_symbol = folds(Edit::Symbol, &mut round);
    let fold_macro = folds(Edit::Macro, &mut round);
    let mut news = Vec::new();
    let mut last = base.clone();
    for _ in 0..10 {
        round += 1;
        last = Edit::Macro.apply(&last, round);
        news.push(last.clone());
    }
    let burst = fold_edits(&mut store, &dir, &mut journal, &mut base, news, Some(10));
    // Both ways on the same edit, not timed: every round changes another page with other devices, so other files.
    round += 1;
    let new = Edit::Macro.apply(&base, round);
    let whole = store.changes(Some(&base), &new, false).expect("changes");
    let whole = whole.pages.len() + whole.records.len() + whole.files.len();
    let fold = fold_edits(&mut store, &dir, &mut journal, &mut base, vec![new], Some(1));
    assert!(fold.files <= whole, "the fold writes {} files, the whole save {whole}", fold.files);
    let hashes = std::fs::metadata(dir.join(integrity::HASHES)).map_or(0, |m| m.len());
    let whole = (0..runs).map(|_| {
        let start = Instant::now();
        store.save_with(&base, None).expect("save");
        ms(start)
    });
    let whole = median(whole.collect());
    let copies = (0..5).map(|_| {
        let start = Instant::now();
        let copy = std::hint::black_box(base.clone());
        let time = ms(start);
        drop(copy);
        time
    });
    let copy = median(copies.collect());
    drop(journal);
    let _ = std::fs::remove_dir_all(&dir);

    println!("\n{pages} pages, {} devices, {files} files: first save {first:.0} ms, {} of {:.1} MB", prj.devices.len(), integrity::HASHES, hashes as f64 / 1e6);
    println!("  before (whole compare)    compare ms   write ms   files");
    for (name, (compare, write, n)) in [("nothing changed", nothing), ("one symbol moved", symbol), ("macro", mac)] {
        println!("  {name:<24} {compare:>10.1} {write:>10.1} {n:>7}");
    }
    println!("  journal line {:.3} ms, durable flush of one transaction {:.1} ms", fold_macro.record, fold_macro.flush);
    println!("  fold (journal)            segment ms   changes ms   write ms   history ms   total ms   files   named");
    for (name, f) in [("one symbol moved", fold_symbol), ("macro", fold_macro), ("burst of 10 macros", burst)] {
        println!("  {name:<24} {:>10.1} {:>12.1} {:>10.1} {:>12.1} {:>10.1} {:>7} {:>7}", f.segment, f.changes, f.write, f.history, f.total(), f.files, f.named);
    }
    let mut ok = true;
    for ((name, limits), time) in LIMITS.iter().zip([copy, fold_symbol.total(), whole, first]) {
        let limit = SIZES.iter().position(|&size| size == pages).map(|at| limits[at]);
        let over = limit.is_some_and(|limit| time > limit);
        ok &= !over;
        println!("  {name:<46} {time:>10.2} ms{}{}", limit.map_or(String::new(), |limit| format!(", limit {limit:.0}")), if over { "  OVER THE LIMIT" } else { "" });
    }
    (fold_macro.total(), ok)
}

fn main() {
    let mut sizes = Vec::new();
    let (mut journal, mut forms) = (false, false);
    for arg in std::env::args().skip(1).filter(|a| !a.starts_with('-')) {
        match arg.as_str() {
            "journal" => journal = true,
            "forms" => forms = true,
            _ => match arg.parse::<usize>() {
                Ok(pages) if pages > 0 => sizes.push(pages),
                _ => {
                    eprintln!("unknown argument '{arg}': a number of pages (e.g. 500 2000 5000), 'journal' or 'forms'");
                    std::process::exit(2);
                }
            },
        }
    }
    if !journal && !forms {
        (journal, forms) = (true, true);
    }
    if sizes.is_empty() {
        sizes.push(500);
    }
    let root = std::env::var_os("OEC_STORAGE_DIR").filter(|dir| !dir.is_empty()).map_or_else(std::env::temp_dir, PathBuf::from);
    std::fs::create_dir_all(&root).expect("folder");
    let root = std::path::absolute(&root).expect("absolute folder");
    if forms {
        // An empty hooks folder: no hook of the user's configuration runs.
        let hooks = root.join("oec-storage-hooks");
        std::fs::create_dir_all(&hooks).expect("folder");
        let has_git = Command::new("git").arg("--version").output().is_ok_and(|o| o.status.success());
        println!("Storage benchmark (plan 3.25 PR 6) in {}, {} threads", root.display(), threads());
        for &pages in &sizes {
            measure(pages, &root, &hooks, has_git);
        }
        let _ = std::fs::remove_dir_all(&hooks);
    }
    if journal {
        println!("\nOperation journal (plan 3.26 PR 6) in {}, {} threads", root.display(), threads());
        let mut ok = true;
        let folds: Vec<(usize, f64)> = sizes.iter().map(|&pages| {
            let (time, held) = measure_journal(pages, &root);
            ok &= held;
            (pages, time)
        }).collect();
        let (small, large) = (folds.iter().min_by_key(|f| f.0), folds.iter().max_by_key(|f| f.0));
        if let (Some(&(p0, t0)), Some(&(p1, t1))) = (small, large) {
            if p1 > p0 {
                let (pages, time) = (p1 as f64 / p0 as f64, t1 / t0.max(1e-9));
                let verdict = if time > pages.sqrt() { "grows with the project" } else { "stays flat" };
                println!("\nFold of a macro: {time:.1} times the time at {p1} pages as at {p0}, {pages:.1} times the pages: {verdict}");
            }
        }
        if !ok {
            std::process::exit(1);
        }
    }
}
