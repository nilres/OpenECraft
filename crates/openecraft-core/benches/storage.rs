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
//! tree and after the macro save, and a `git clone` of the folder. It measures and prints; it
//! sets no limit. The prototypes reformat today's files: they are not the canonical writer of PR 1.

use openecraft_core::model::Project;
use openecraft_core::parallel::{par_map, threads};
use openecraft_core::sample::bench_project;
use openecraft_core::storage::{self, folder, Files};
use serde_json::Value;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Instant;

const SEED: u64 = 7;
/// Group sizes of the kind blocks (plan 3.25, section 1: 16 by default).
const GROUPS: [usize; 4] = [1, 16, 64, 256];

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
    let mut edited = prj.clone();
    let half = edited.pages.len() / 2;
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
        let tag = if i == 0 { "-A0001".to_string() } else { format!("{}.1", tags[i * tags.len() / 10]) };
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

fn main() {
    let mut sizes = Vec::new();
    for arg in std::env::args().skip(1).filter(|a| !a.starts_with('-')) {
        match arg.parse::<usize>() {
            Ok(pages) if pages > 0 => sizes.push(pages),
            _ => {
                eprintln!("unknown size '{arg}': a number of pages, e.g. 500 2000 5000");
                std::process::exit(2);
            }
        }
    }
    if sizes.is_empty() {
        sizes.push(500);
    }
    let root = std::env::var_os("OEC_STORAGE_DIR").filter(|dir| !dir.is_empty()).map_or_else(std::env::temp_dir, PathBuf::from);
    std::fs::create_dir_all(&root).expect("folder");
    let root = std::path::absolute(&root).expect("absolute folder");
    // An empty hooks folder: no hook of the user's configuration runs.
    let hooks = root.join("oec-storage-hooks");
    std::fs::create_dir_all(&hooks).expect("folder");
    let has_git = Command::new("git").arg("--version").output().is_ok_and(|o| o.status.success());
    println!("Storage benchmark (plan 3.25 PR 6) in {}, {} threads", root.display(), threads());
    for pages in sizes {
        measure(pages, &root, &hooks, has_git);
    }
    let _ = std::fs::remove_dir_all(&hooks);
}
