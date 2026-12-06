//! Storage benchmark of plan 3.25 PR 6 (`docs/roadmap/plans/3-25-readable-files.md`): the
//! files of today's split format against prototypes of the line format (one property per
//! line) and of kind blocks (records grouped by kind, `N` per file), on the benchmark plant
//! of the speed budgets (`sample::bench_project`):
//!
//!     cargo bench -p openecraft-analysis --bench storage                 # 500 pages
//!     cargo bench -p openecraft-analysis --bench storage -- 500 2000 5000
//!
//! `OEC_STORAGE_DIR` names the folder to write into (a network share); by default the
//! temporary folder. For every form: the number of files and their size, the first save,
//! an open (every file read and parsed; the operating system's cache is warm, a cold
//! open needs a reboot or a fresh share), a save after a macro-sized edit (one page and
//! ten devices changed: the files written), and, when `git` is on the path, a commit, a
//! `git status` and a `git clone` of the folder. It measures and prints; it sets no limit.
//! The prototypes reformat today's files: they are not the canonical writer of PR 1.

use openecraft_core::model::Project;
use openecraft_core::sample::bench_project;
use openecraft_core::storage::{self, Files};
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

/// One property per line: the JSON pretty-printed (the canonical writer keeps points inline).
fn lines(content: &[u8]) -> Vec<u8> {
    match serde_json::from_slice::<serde_json::Value>(content) {
        Ok(v) => (serde_json::to_string_pretty(&v).unwrap_or_default() + "\n").into_bytes(),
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

/// The files of `files` in `form`.
fn shape(files: &Files, form: Form) -> Files {
    match form {
        Form::Today => files.clone(),
        Form::Lines => files.iter().map(|(p, c)| (p.clone(), lines(c))).collect(),
        Form::Blocks(n) => {
            let mut out = Files::new();
            let mut kinds: BTreeMap<&str, Vec<(&str, serde_json::Value)>> = BTreeMap::new();
            for (path, content) in files {
                match record(path) {
                    Some((field, key)) => kinds.entry(field).or_default().push((key, serde_json::from_slice(content).unwrap_or(serde_json::Value::Null))),
                    None => {
                        out.insert(path.clone(), lines(content));
                    }
                }
            }
            for (field, mut records) in kinds {
                records.sort_by(|a, b| a.0.cmp(b.0));
                for (i, block) in records.chunks(n).enumerate() {
                    let map: serde_json::Map<String, serde_json::Value> = block.iter().map(|(k, v)| ((*k).to_string(), v.clone())).collect();
                    out.insert(format!("data/{field}/{i:05}.json"), (serde_json::to_string_pretty(&map).unwrap_or_default() + "\n").into_bytes());
                }
            }
            out
        }
    }
}

fn ms(start: Instant) -> f64 {
    start.elapsed().as_secs_f64() * 1000.0
}

fn write_all(dir: &Path, files: &Files) {
    for (path, content) in files {
        let path = dir.join(path);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).expect("folder");
        }
        std::fs::write(&path, content).expect("write");
    }
}

fn read_all(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).expect("list").flatten() {
        let path = entry.path();
        if entry.file_type().is_ok_and(|t| t.is_dir()) {
            if path.file_name().is_some_and(|n| n != ".git") {
                read_all(&path, out);
            }
        } else {
            out.push(path);
        }
    }
}

/// Reads and parses every file of the folder; returns the number of files read.
fn open(dir: &Path) -> usize {
    let mut paths = Vec::new();
    read_all(dir, &mut paths);
    for path in &paths {
        let bytes = std::fs::read(path).expect("read");
        let _: serde_json::Value = serde_json::from_slice(&bytes).unwrap_or(serde_json::Value::Null);
    }
    paths.len()
}

fn git(dir: &Path, args: &[&str]) -> Option<f64> {
    let start = Instant::now();
    let ok = Command::new("git").args(args).current_dir(dir).output().ok()?.status.success();
    ok.then(|| ms(start))
}

/// One page and ten devices changed, as a macro inserted on a page does.
fn macro_edit(prj: &Project) -> Project {
    let mut edited = prj.clone();
    let page = edited.pages.len() / 2;
    for sym in edited.pages[page].symbols.iter_mut().take(8) {
        sym.pos.x += 4.0;
    }
    for (_, device) in edited.devices.iter_mut().take(10) {
        device.description.push_str(" (macro)");
    }
    edited
}

fn measure(pages: usize, root: &Path) {
    let prj = bench_project(pages, SEED);
    let start = Instant::now();
    let files = storage::split(&prj).expect("split");
    let split_ms = ms(start);
    let start = Instant::now();
    storage::join(&files).expect("join");
    println!("\n{pages} pages, {} devices: split {split_ms:.0} ms, join {:.0} ms", prj.devices.len(), ms(start));
    let edited = storage::split(&macro_edit(&prj)).expect("split");
    let has_git = Command::new("git").arg("--version").output().is_ok_and(|o| o.status.success());
    println!("{:<30} {:>8} {:>8} {:>11} {:>9} {:>14} {:>10} {:>9} {:>9}", "form", "files", "MB", "first save", "open", "macro save", "commit", "status", "clone");
    let forms = [Form::Today, Form::Lines].into_iter().chain(GROUPS.map(Form::Blocks));
    for form in forms {
        let shaped = shape(&files, form);
        let dir = root.join(format!("oec-storage-{pages}-{}", form.name().replace([' ', ',', '(', ')'], "")));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("folder");
        let bytes: usize = shaped.values().map(Vec::len).sum();
        let start = Instant::now();
        write_all(&dir, &shaped);
        let first = ms(start);
        let start = Instant::now();
        let read = open(&dir);
        let open_ms = ms(start);
        assert_eq!(read, shaped.len(), "every file is read back");
        let (commit, status) = if has_git {
            let _ = git(&dir, &["init", "-q"]);
            let _ = git(&dir, &["config", "user.email", "bench@openecraft.invalid"]);
            let _ = git(&dir, &["config", "user.name", "bench"]);
            let _ = git(&dir, &["config", "core.autocrlf", "false"]);
            let _ = git(&dir, &["add", "-A"]);
            (git(&dir, &["commit", "-q", "-m", "bench"]), git(&dir, &["status", "--porcelain"]))
        } else {
            (None, None)
        };
        let next = shape(&edited, form);
        let changed: Files = next.iter().filter(|(p, c)| shaped.get(*p) != Some(*c)).map(|(p, c)| (p.clone(), c.clone())).collect();
        let start = Instant::now();
        write_all(&dir, &changed);
        let save = ms(start);
        let clone = if has_git {
            let target = root.join(format!("{}-clone", dir.file_name().unwrap_or_default().to_string_lossy()));
            let _ = std::fs::remove_dir_all(&target);
            let t = git(root, &["clone", "-q", "--no-local", &dir.to_string_lossy(), &target.to_string_lossy()]);
            let _ = std::fs::remove_dir_all(&target);
            t
        } else {
            None
        };
        let opt = |t: Option<f64>| t.map_or("-".to_string(), |t| format!("{t:.0} ms"));
        println!(
            "{:<30} {:>8} {:>8.1} {:>8.0} ms {:>6.0} ms {:>4} files {:>3.0} ms {:>10} {:>9} {:>9}",
            form.name(),
            shaped.len(),
            bytes as f64 / 1e6,
            first,
            open_ms,
            changed.len(),
            save,
            opt(commit),
            opt(status),
            opt(clone)
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}

fn main() {
    let sizes: Vec<usize> = std::env::args().skip(1).filter_map(|a| a.parse().ok()).collect();
    let sizes = if sizes.is_empty() { vec![500] } else { sizes };
    let root = std::env::var_os("OEC_STORAGE_DIR").map_or_else(std::env::temp_dir, PathBuf::from);
    println!("Storage benchmark (plan 3.25 PR 6) in {}", root.display());
    for pages in sizes {
        measure(pages, &root);
    }
}
