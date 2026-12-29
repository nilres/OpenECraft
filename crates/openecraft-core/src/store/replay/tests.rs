use super::*;
use crate::engine::object::{PropRef, Value};
use crate::engine::{ClientId, Op, Origin, Txn, TypedOp, PROJECT};
use crate::fsys::{Fs, MemoryFs};
use crate::sample::demo_project;
use crate::store::{ProjectFolderStore, ProjectStore};
use std::path::PathBuf;
use std::sync::Arc;

/// A project folder of the demo project on a memory file system.
fn folder() -> (Arc<MemoryFs>, PathBuf, Project) {
    let fs = MemoryFs::shared();
    let mem: Fs = fs.clone();
    let manifest = PathBuf::from("/plant/Plant.oecproj");
    ProjectFolderStore::create_in(&mem, &manifest, &demo_project()).unwrap();
    let prj = ProjectFolderStore::open_in(&mem, &manifest).unwrap().load().unwrap().project;
    (fs, manifest, prj)
}

/// The line `seq` that renames the page `page` from `before` to `after`.
fn rename(seq: u64, page: u64, before: &str, after: &str) -> String {
    let op = TypedOp::SetProp { object: page, page: PROJECT, prop: PropRef::PageName, before: Value::Text(before.into()), after: Value::Text(after.into()) };
    let txn = Txn::new(ClientId(1), Origin::Editor, "rename_page", 0, vec![Op::Typed(op)]);
    Line::at(seq, 1, "a1b2", &txn, 0).to_json()
}

fn write_segment(fs: &MemoryFs, dir: &Path, name: &str, content: &str) {
    fs.create_dir_all(&dir.join(journal::DIR)).unwrap();
    fs.write(&dir.join(journal::DIR).join(name), content.as_bytes()).unwrap();
}

#[test]
fn the_lines_after_the_folded_number_are_replayed_in_their_order() {
    let (fs, manifest, prj) = folder();
    let dir = manifest.parent().unwrap();
    let (page, name) = (prj.pages[0].id, prj.pages[0].name.clone());
    journal::write_seq(&*fs, dir, 4).unwrap();
    // Line 4 is folded; 6 comes after 5 though its segment's name comes first.
    write_segment(&fs, dir, "1-2026-12-03-a1b2.jsonl", &(rename(4, page, "folded", "x") + &rename(6, page, "B", "C")));
    write_segment(&fs, dir, "1-2026-12-03-a1b2-1.jsonl", &rename(5, page, &name, "B"));
    let pending = pending(&*fs, dir).unwrap();
    assert!(!pending.is_empty());
    let mut replayed_prj = prj.clone();
    let replayed = pending.replay(&mut replayed_prj, false);
    assert_eq!(replayed_prj.pages[0].name, "C");
    assert_eq!((replayed.seq, replayed.report.applied, replayed.report.lines), (6, 2, 2));
    assert_eq!(replayed.segments.len(), 2);
    assert!(replayed.notes().len() == 1 && replayed.errors.is_empty(), "{:?}", replayed.notes());
    // Replayed again, as after a crash before the fold: the same project.
    let mut again = replayed_prj.clone();
    let twice = super::pending(&*fs, dir).unwrap().replay(&mut again, false);
    assert!(again == replayed_prj && !twice.report.changed());
    // The fold records the number: the segments go.
    assert_eq!(drop_replayed(&*fs, dir, &replayed.segments, 5), 1, "a segment with a later line stays");
    assert_eq!(drop_replayed(&*fs, dir, &replayed.segments, 6), 1);
    assert!(super::pending(&*fs, dir).unwrap().is_empty());
    // Their lines are kept in the history of their session.
    let history = crate::store::journal_history::read(&*fs, dir);
    assert_eq!(history.iter().flat_map(|s| s.lines.iter().map(|l| l.seq)).max(), Some(6));
    assert!(history.iter().all(|s| s.lines.iter().all(|l| l.session == "a1b2")));
}

#[test]
fn a_page_number_given_before_a_kill_is_replayed_without_a_counter_also_from_two_sides() {
    let (fs, manifest, prj) = folder();
    let dir = manifest.parent().unwrap();
    let id = prj.pages[0].id;
    journal::write_seq(&*fs, dir, 4).unwrap();
    // Two sessions number the page, one after the other, and are killed before their folds.
    let number = |seq: u64, client: u16, session: &str, from: &Project, name: &str| {
        let mut after = from.clone();
        after.give_page_number(0, name.into());
        let ops = crate::engine::diff(from, &after).into_iter().map(Op::Typed).collect();
        after.numbering.given.clear();
        let txn = Txn::new(ClientId(client.into()), Origin::Editor, "renumber_pages", 0, ops);
        (Line::at(seq, client, session, &txn, 0).to_json(), after)
    };
    let (first, after) = number(5, 1, "a1b2", &prj, "77");
    let (second, _) = number(6, 2, "c3d4", &after, "78");
    write_segment(&fs, dir, "1-2026-12-03-a1b2.jsonl", &first);
    write_segment(&fs, dir, "2-2026-12-03-c3d4.jsonl", &second);
    let mut done = prj.clone();
    let replayed = pending(&*fs, dir).unwrap().replay(&mut done, false);
    assert_eq!((done.pages[0].name.as_str(), &done.numbering), ("78", &prj.numbering));
    assert!(replayed.report.conflicts.is_empty() && replayed.errors.is_empty(), "{:?}", replayed.report.conflicts);
    // Both numbered it from the same state: the conflict is the name's, none is a counter's.
    let (other, _) = number(6, 2, "c3d4", &prj, "79");
    write_segment(&fs, dir, "2-2026-12-03-c3d4.jsonl", &other);
    let mut both = prj.clone();
    let replayed = pending(&*fs, dir).unwrap().replay(&mut both, false);
    let conflicts: Vec<_> = replayed.report.conflicts.iter().map(|c| c.property.as_str()).collect();
    assert_eq!((conflicts, &both.numbering), (vec!["PageName"], &prj.numbering));
    // The marks are in the history, each with the id of its page.
    drop_replayed(&*fs, dir, &replayed.segments, 6);
    let marks: Vec<_> = crate::store::journal_history::read(&*fs, dir).iter().flat_map(|s| &s.lines).flat_map(|l| &l.ops).filter_map(|op| match op {
        crate::engine::journal::LineOp::Typed(TypedOp::Allocate { group, scope, value, before: None, after: None }) if group == crate::allocation::PAGE => Some((scope.clone(), value.clone())),
        _ => None,
    }).collect();
    assert_eq!(marks.len(), 2, "{marks:?}");
    assert!(marks.contains(&(id.to_string(), "77".into())) && marks.contains(&(id.to_string(), "79".into())));
}

#[test]
fn pages_two_sides_add_with_one_number_are_each_marked_under_their_own_id() {
    let (fs, manifest, prj) = folder();
    let dir = manifest.parent().unwrap();
    journal::write_seq(&*fs, dir, 4).unwrap();
    let mut added = Vec::new();
    for (seq, client, session) in [(5, 1, "a1b2"), (6, 2, "c3d4")] {
        let from = Project { client, ..prj.clone() };
        let mut after = from.clone();
        let at = after.pages.len();
        let at = crate::ops::add_page(&mut after, crate::model::PageKind::Schematic, at);
        let mark = after.numbering.given.last().unwrap();
        assert_eq!((&mark.scope, &mark.value), (&after.pages[at].id.to_string(), &after.pages[at].name));
        added.push((after.pages[at].id, after.pages[at].name.clone()));
        let ops = crate::engine::diff(&from, &after).into_iter().map(Op::Typed).collect();
        let txn = Txn::new(ClientId(client.into()), Origin::Editor, "add_page", 0, ops);
        write_segment(&fs, dir, &format!("{client}-2026-12-03-{session}.jsonl"), &Line::at(seq, client, session, &txn, 0).to_json());
    }
    assert!(added[0].0 != added[1].0 && added[0].1 == added[1].1, "one number, two pages: {added:?}");
    let mut both = prj.clone();
    let replayed = pending(&*fs, dir).unwrap().replay(&mut both, false);
    assert!(replayed.report.conflicts.iter().all(|c| !c.target.starts_with("counter:")), "{:?}", replayed.report.conflicts);
    assert_eq!(both.numbering, prj.numbering);
    for (id, name) in &added {
        assert!(both.pages.iter().any(|p| p.id == *id && p.name == *name), "the page the mark names is there");
    }
}

#[test]
fn discarded_segments_go_but_those_of_other_clients_and_folded_lines_stay() {
    let (fs, manifest, prj) = folder();
    let dir = manifest.parent().unwrap();
    let (page, name) = (prj.pages[0].id, prj.pages[0].name.clone());
    journal::write_seq(&*fs, dir, 4).unwrap();
    write_segment(&fs, dir, "1-2026-12-03-a1b2.jsonl", &rename(5, page, &name, "B"));
    write_segment(&fs, dir, "1-2026-12-03-a1b2-1.jsonl", &(rename(4, page, "x", "y") + &rename(6, page, "B", "C")));
    write_segment(&fs, dir, "2-2026-12-03-c3d4.jsonl", &rename(7, page, &name, "Theirs"));
    write_segment(&fs, dir, "1-2026-12-03-e5f6.jsonl", &rename(8, page, "C", "D"));
    let from_run = rename(10, page, "C", "D").replace(r#""front_end":"editor""#, r#""front_end":"cli""#);
    write_segment(&fs, dir, "1-2026-12-03-e5f6-1.jsonl", &(rename(9, page, "B", "C") + &from_run));
    let names = ["1-2026-12-03-a1b2.jsonl", "1-2026-12-03-a1b2-1.jsonl", "2-2026-12-03-c3d4.jsonl", "1-2026-12-03-e5f6-1.jsonl"].map(String::from);
    assert_eq!(discard_replayed(&*fs, dir, &names, 1, &BTreeSet::new()), 1);
    assert_eq!(fs.read(&dir.join(journal::DIR).join("1-2026-12-03-e5f6-1.jsonl")).unwrap(), from_run.as_bytes(), "the line of a command line run stays");
    let left: Vec<String> = journal::segments(&*fs, dir).unwrap().segments.into_iter().map(|s| s.name).collect();
    assert_eq!(left, ["1-2026-12-03-a1b2-1.jsonl", "1-2026-12-03-e5f6.jsonl", "1-2026-12-03-e5f6-1.jsonl", "2-2026-12-03-c3d4.jsonl"], "a folded line, a segment not replayed and another client");
}

#[test]
fn a_folder_without_a_journal_has_nothing_to_replay() {
    let (fs, manifest, _) = folder();
    let pending = pending(&*fs, manifest.parent().unwrap()).unwrap();
    assert!(pending.is_empty() && pending.segments().is_empty());
}

#[test]
fn a_segment_that_cannot_be_read_stays_and_is_named() {
    let (fs, manifest, prj) = folder();
    let dir = manifest.parent().unwrap();
    let page = prj.pages[0].id;
    // A damaged line before the end, and a torn last line (from a crash: no error).
    write_segment(&fs, dir, "1-2026-12-03-a1b2.jsonl", &("not json\n".to_string() + &rename(1, page, &prj.pages[0].name, "B")));
    write_segment(&fs, dir, "1-2026-12-03-c3d4.jsonl", &(rename(2, page, "B", "C") + "{\"v\":1,\"se"));
    let replayed = pending(&*fs, dir).unwrap().replay(&mut prj.clone(), false);
    assert_eq!(replayed.segments, ["1-2026-12-03-c3d4.jsonl"]);
    assert_eq!(replayed.errors.len(), 1);
    assert!(replayed.notes().iter().any(|n| n.contains("1-2026-12-03-a1b2.jsonl")));
}

#[test]
fn the_hash_check_finds_files_changed_since_the_last_fold() {
    let (fs, manifest, prj) = folder();
    let mem: Fs = fs.clone();
    let store = ProjectFolderStore::open_in(&mem, &manifest).unwrap();
    assert_eq!(store.changed_since_fold(), Some(Vec::new()));
    // Another program (a git pull) writes a page.
    let page = manifest.parent().unwrap().join(format!("pages/{}.json", prj.pages[0].id));
    let mut content = fs.read(&page).unwrap();
    content.extend_from_slice(b"\n");
    fs.write(&page, &content).unwrap();
    // The files as read are those of the process; a new read sees the change.
    let store = ProjectFolderStore::open_in(&mem, &manifest).unwrap();
    let _ = store.load().unwrap();
    assert_eq!(store.changed_since_fold().map(|c| c.len()), Some(1));
}

#[test]
fn the_lines_of_a_running_session_are_left_to_it() {
    let (_, _, mut prj) = folder();
    let (page, name) = (prj.pages[0].id, prj.pages[0].name.clone());
    let fs = crate::fsys::Native;
    let dir = std::env::temp_dir().join(format!("openecraft-replay-{}-live", std::process::id()));
    _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join(journal::DIR)).unwrap();
    // A program killed before its fold wrote 5 and 7; one that runs now wrote 6 between them.
    std::fs::write(dir.join(journal::DIR).join("1-2026-12-03-dead.jsonl"), rename(5, page, &name, "B") + &rename(7, page, "Live", "C")).unwrap();
    std::fs::write(dir.join(journal::DIR).join("2-2026-12-03-live.jsonl"), rename(6, page, "B", "Live")).unwrap();
    std::fs::write(dir.join(journal::DIR).join(journal::live_name(1, "dead")), "").unwrap();
    let held = fs.hold(&dir.join(journal::DIR).join(journal::live_name(2, "live"))).unwrap();
    assert!(journal::is_live(&fs, &dir, "2-2026-12-03-live.jsonl") && !journal::is_live(&fs, &dir, "1-2026-12-03-dead.jsonl"));
    let pending = pending(&fs, &dir).unwrap();
    assert!(pending.has_live());
    assert_eq!(pending.segments(), ["1-2026-12-03-dead.jsonl"], "the running session's segment is not dropped");
    let replayed = pending.replay(&mut prj, false);
    assert_eq!(replayed.seq, 5, "below the running session's first line: a fold recording it leaves that line pending");
    assert_eq!(replayed.notes().len(), 3, "replayed, a conflict (7 expects the running session's value) and the running session");
    assert_eq!(drop_replayed(&fs, &dir, &replayed.segments, replayed.seq), 0, "line 7 is above the number: replayed again next time");
    assert_eq!(journal::live_floor(&fs, &dir, None), Some(6), "a fold records no number from 6 on");
    assert_eq!(journal::live_floor(&fs, &dir, Some((2, "live"))), None, "but that of the running session itself");
    drop(held);
    assert!(!journal::is_live(&fs, &dir, "2-2026-12-03-live.jsonl"), "a lock no program holds");
    assert_eq!(drop_replayed(&fs, &dir, &replayed.segments, 7), 1);
    assert!(!dir.join(journal::DIR).join(journal::live_name(1, "dead")).exists(), "the lock file of the killed program goes with its segment");
    _ = std::fs::remove_dir_all(&dir);
}

/// A line of version 1 that sets the row of the device `tag` (by its tag, as version 1 names it).
fn device_line_v1(seq: u64, tag: &str, before: &crate::model::DeviceData, after: &crate::model::DeviceData) -> String {
    let op = TypedOp::Device { tag: tag.into(), id: None, before: Some(Box::new(before.clone())), after: Some(Box::new(after.clone())) };
    let txn = Txn::new(ClientId(1), Origin::Editor, "set_device", 0, vec![Op::Typed(op)]);
    let mut line: serde_json::Value = serde_json::from_str(&Line::at(seq, 1, "a1b2", &txn, 0).to_json()).unwrap();
    line["v"] = 1.into();
    line["ops"][0]["typed"]["device"]["tag"] = tag.into();
    format!("{line}\n")
}

#[test]
fn lines_of_version_1_pending_at_the_upgrade_of_a_folder_of_layout_8_are_replayed() {
    let mem = MemoryFs::shared();
    let fs: Fs = mem.clone();
    let manifest = PathBuf::from("/plant/Plant.oecproj");
    let dir = manifest.parent().unwrap();
    let prj = crate::storage::with_keyed_maps(demo_project());
    ProjectFolderStore::create_in(&fs, &manifest, &prj).unwrap();
    crate::store::layout::as_layout_8(&*mem, &manifest, &prj);
    let (tag, row) = prj.devices.iter().find(|(t, _)| prj.names.get(*t).is_some()).map(|(t, r)| (t.clone(), r.clone())).unwrap();
    let mut changed = row.clone();
    changed.description = "Replayed".into();
    journal::write_seq(&*fs, dir, 4).unwrap();
    write_segment(&mem, dir, "1-2026-12-03-a1b2.jsonl", &device_line_v1(5, &tag, &row, &changed));
    // Opened: the folder of the older layout, the line replayed on it.
    let mut store = ProjectFolderStore::open_in(&fs, &manifest).unwrap();
    let base = store.load().unwrap().project;
    assert!(store.pages_stale(&base).unwrap());
    let mut replayed_prj = base.clone();
    let replayed = pending(&*fs, dir).unwrap().replay(&mut replayed_prj, false);
    assert!(replayed.errors.is_empty() && replayed.report.applied == 1, "{:?}", replayed.notes());
    assert_eq!(replayed_prj.devices.get(&tag).unwrap().description, "Replayed");
    // The fold upgrades the folder: the row of the device under its id.
    let set = store.changes(Some(&base), &replayed_prj, true).unwrap();
    store.commit(&set).unwrap();
    let store = ProjectFolderStore::open_in(&fs, &manifest).unwrap();
    let read = store.load().unwrap().project;
    assert!(!store.pages_stale(&read).unwrap());
    assert_eq!(read.devices.get(&tag).unwrap().description, "Replayed");
    let id = read.names.get(&tag).copied().unwrap();
    let key = format!("\"{}\"", crate::storage::id_key(id));
    assert!(mem.files().iter().any(|p| p.to_string_lossy().replace('\\', "/").contains("/data/devices/") && String::from_utf8(mem.read(p).unwrap()).unwrap().contains(&key)));
}

#[test]
fn the_lines_a_host_read_and_never_folded_are_replayed_by_the_next_one_though_their_program_runs() {
    let (_, _, prj) = folder();
    let (page, name) = (prj.pages[0].id, prj.pages[0].name.clone());
    let fs = crate::fsys::Native;
    let dir = std::env::temp_dir().join(format!("openecraft-replay-{}-cut", std::process::id()));
    _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join(journal::DIR)).unwrap();
    // The program asleep on another computer wrote line 1 before the takeover and line 2 after it.
    std::fs::write(dir.join(journal::DIR).join("1-2026-12-03-a1b2.jsonl"), rename(1, page, &name, "B") + &rename(2, page, "B", "C")).unwrap();
    let held = fs.hold(&dir.join(journal::DIR).join(journal::live_name(1, "a1b2"))).unwrap();
    assert!(pending(&fs, &dir).unwrap().has_live(), "its own until a host took it over");
    journal::write_cut(&fs, &dir, 1, "a1b2", 1).unwrap();
    // The host that read it went before its fold.
    let next = pending(&fs, &dir).unwrap();
    assert_eq!((next.seqs().collect::<Vec<_>>(), next.has_live()), (vec![1], false));
    drop(held);
    _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_line_after_the_cut_of_its_host_does_not_reach_the_history() {
    let (fs, manifest, prj) = folder();
    let dir = manifest.parent().unwrap();
    let (page, name) = (prj.pages[0].id, prj.pages[0].name.clone());
    write_segment(&fs, dir, "1-2026-12-03-a1b2.jsonl", &(rename(1, page, &name, "B") + &rename(2, page, "B", "Never read")));
    journal::write_cut(&*fs, dir, 1, "a1b2", 1).unwrap();
    let read = pending(&*fs, dir).unwrap();
    assert_eq!(drop_replayed(&*fs, dir, read.segments(), 1), 1);
    let kept: Vec<u64> = super::super::journal_history::read(&*fs, dir).iter().flat_map(|s| &s.lines).map(|l| l.seq).collect();
    assert_eq!(kept, [1]);
}

/// Files in memory; those of the names in `pipes` are named pipes, whose reading would never end,
/// and those in `failing` cannot be read now.
#[derive(Debug)]
struct Pipes {
    fs: Arc<MemoryFs>,
    pipes: std::sync::Mutex<Vec<&'static str>>,
    failing: std::sync::Mutex<Vec<&'static str>>,
}

impl Pipes {
    fn is_pipe(&self, path: &Path) -> bool {
        self.pipes.lock().unwrap().iter().any(|name| path.ends_with(name))
    }
}

impl FileSystem for Pipes {
    fn read(&self, path: &Path) -> io::Result<Vec<u8>> {
        assert!(!self.is_pipe(path), "{} is read", path.display());
        self.fs.read(path)
    }
    fn write(&self, path: &Path, bytes: &[u8]) -> io::Result<()> {
        self.fs.write(path, bytes)
    }
    fn create_new(&self, path: &Path, bytes: &[u8]) -> io::Result<()> {
        self.fs.create_new(path, bytes)
    }
    fn rename(&self, from: &Path, to: &Path) -> io::Result<()> {
        self.fs.rename(from, to)
    }
    fn remove_file(&self, path: &Path) -> io::Result<()> {
        self.fs.remove_file(path)
    }
    fn remove_dir(&self, path: &Path) -> io::Result<()> {
        self.fs.remove_dir(path)
    }
    fn create_dir_all(&self, path: &Path) -> io::Result<()> {
        self.fs.create_dir_all(path)
    }
    fn list(&self, dir: &Path) -> io::Result<Vec<crate::fsys::Entry>> {
        let mut entries = self.fs.list(dir)?;
        for e in &mut entries {
            e.stat.is_special = self.is_pipe(&e.path);
        }
        Ok(entries)
    }
    fn stat(&self, path: &Path) -> io::Result<crate::fsys::Stat> {
        if self.failing.lock().unwrap().iter().any(|name| path.ends_with(name)) {
            return Err(io::Error::from(io::ErrorKind::TimedOut));
        }
        self.fs.stat(path).map(|stat| crate::fsys::Stat { is_special: self.is_pipe(path), ..stat })
    }
    fn flush(&self, path: &Path) -> io::Result<()> {
        self.fs.flush(path)
    }
    fn canonicalize(&self, path: &Path) -> io::Result<PathBuf> {
        self.fs.canonicalize(path)
    }
    fn is_held(&self, path: &Path) -> bool {
        path.ends_with(journal::live_name(2, "c3d4"))
    }
}

/// Lines 1 to 3 of a session with the cut 2, line 4 of a program that runs, and a segment that is a pipe.
fn with_pipes() -> (Pipes, PathBuf) {
    let (fs, manifest, prj) = folder();
    let dir = manifest.parent().unwrap().to_path_buf();
    let (page, name) = (prj.pages[0].id, prj.pages[0].name.clone());
    write_segment(&fs, &dir, "1-2026-12-03-a1b2.jsonl", &(rename(1, page, &name, "B") + &rename(2, page, "B", "C") + &rename(3, page, "C", "D")));
    write_segment(&fs, &dir, "2-2026-12-03-c3d4.jsonl", &rename(4, page, "D", "E"));
    write_segment(&fs, &dir, "2-2026-12-04-c3d4.jsonl", "");
    journal::write_cut(&*fs, &dir, 1, "a1b2", 2).unwrap();
    journal::write_seq(&*fs, &dir, 1).unwrap();
    (Pipes { fs, pipes: vec!["2-2026-12-04-c3d4.jsonl"].into(), failing: std::sync::Mutex::default() }, dir)
}

#[test]
fn a_named_pipe_among_the_segments_of_the_journal_is_not_read() {
    let (fs, dir) = with_pipes();
    assert_eq!(journal::last_seq(&fs, &dir).unwrap(), 4);
    assert_eq!(pending(&fs, &dir).unwrap().seqs().collect::<Vec<_>>(), [2]);
}

#[test]
fn a_named_pipe_among_the_segments_of_a_running_program_does_not_stop_a_fold() {
    let (fs, dir) = with_pipes();
    assert_eq!(journal::live_floor(&fs, &dir, None), Some(4));
}

#[test]
fn a_named_pipe_in_the_place_of_a_replayed_segment_is_not_read_when_it_is_dropped() {
    let (fs, dir) = with_pipes();
    fs.pipes.lock().unwrap().push("1-2026-12-03-a1b2.jsonl");
    assert_eq!(drop_replayed(&fs, &dir, &["1-2026-12-03-a1b2.jsonl".to_string()], 9), 0);
}

#[test]
fn a_named_pipe_in_the_place_of_the_folded_number_is_an_error() {
    let (fs, dir) = with_pipes();
    fs.pipes.lock().unwrap().push(journal::SEQ_FILE);
    assert_eq!(journal::folded_seq(&fs, &dir).unwrap_err().kind(), io::ErrorKind::InvalidData);
}

#[test]
fn a_named_pipe_in_the_place_of_a_cut_is_no_cut() {
    let (fs, dir) = with_pipes();
    fs.pipes.lock().unwrap().push("1-a1b2.cut");
    assert_eq!(journal::cut(&fs, &dir, 1, "a1b2"), None);
}

#[test]
fn the_lines_after_a_cut_that_cannot_be_read_now_do_not_count() {
    let (fs, dir) = with_pipes();
    let segment = "1-2026-12-03-a1b2.jsonl";
    fs.failing.lock().unwrap().push("1-a1b2.cut");
    let mut read = pending(&fs, &dir).unwrap();
    assert_eq!(read.seqs().count(), 0);
    assert!(read.take_unread().is_some(), "a new host does not host then");
    assert_eq!(drop_replayed(&fs, &dir, &[segment.to_string()], 9), 0);
    assert!(fs.exists(&dir.join(journal::DIR).join(segment)));
    fs.failing.lock().unwrap().clear();
    assert_eq!(pending(&fs, &dir).unwrap().seqs().collect::<Vec<_>>(), [2]);
}

/// `base` with this description of its second page and a text on it, none without one.
fn described(base: &Project, id: u64, description: &str, text: Option<&str>) -> Project {
    let mut prj = base.clone();
    prj.pages[1].description = description.into();
    prj.pages[1].texts.extend(text.map(|text| crate::model::TextItem { id, text: text.into(), ..Default::default() }));
    prj.fix_next_id();
    prj
}

/// The table "Files another program changed" of `docs/architecture/storage.md`, row by row, for a value of a page and one of an object.
#[test]
fn what_the_files_hold_meets_what_was_changed_here_as_the_table_says() {
    let base = demo_project();
    let id = base.clone().new_id();
    let rows = [
        // Last written, in the files, here now: the result, a conflict.
        ("B", "B", "B", "B", false),
        ("B", "B", "C", "C", false),
        ("B", "X", "B", "X", false),
        // An older value of ours put back there on purpose.
        ("B", "A", "B", "A", false),
        ("B", "C", "C", "C", false),
        ("B", "X", "C", "X", true),
        ("B", "A", "C", "A", true),
        // Taken back here.
        ("B", "B", "A", "A", false),
        ("B", "X", "A", "X", true),
    ];
    for (written, files, now, result, conflict) in rows {
        for on_object in [false, true] {
            let with = |value: &str| if on_object { described(&base, id, "", Some(value)) } else { described(&base, id, value, None) };
            let mut files = with(files);
            files.pages[0].name = "Theirs".into();
            let (next, report) = redo(&files, &with(written), &with(now), 0);
            let expected = with(result);
            let row = format!("{written} {now} {result} {on_object}");
            assert_eq!((&next.pages[1].description, &next.pages[1].texts), (&expected.pages[1].description, &expected.pages[1].texts), "{row}");
            assert_eq!((next.pages[0].name.as_str(), report.conflicts.len()), ("Theirs", usize::from(conflict)), "{row}");
        }
    }
    let objects = [
        // Last written, in the files, here now: the result, a conflict.
        (Some("A"), None, Some("A"), None, false),
        (Some("A"), None, Some("B"), None, true),
        (Some("A"), Some("A"), None, None, false),
        (Some("A"), Some("X"), None, Some("X"), true),
        (None, None, Some("A"), Some("A"), false),
        (None, Some("X"), Some("A"), Some("X"), true),
        (None, Some("A"), Some("A"), Some("A"), false),
    ];
    for (written, files, now, result, conflict) in objects {
        let with = |text| described(&base, id, "", text);
        let (next, report) = redo(&with(files), &with(written), &with(now), 0);
        let row = format!("{written:?} {files:?} {now:?}");
        assert_eq!(next.pages[1].texts, with(result).pages[1].texts, "{row}");
        assert_eq!(report.conflicts.len(), usize::from(conflict), "{row}");
    }
}

/// The files of the page `page`.
fn files_of(prj: &Project, page: usize) -> BTreeSet<String> {
    crate::storage::page_files(&format!("pages/{}.json", prj.pages[page].id)).into_iter().collect()
}

#[test]
fn each_file_counts_as_the_last_fold_that_wrote_it_left_it() {
    let base = demo_project();
    let fold = |first: &str, second: &str, name: &str| {
        let mut prj = base.clone();
        (prj.pages[0].description, prj.pages[1].description, prj.info.name) = (first.into(), second.into(), name.into());
        prj
    };
    let (one, two) = (fold("Ours", "A", "One"), fold("Ours", "B", "Two"));
    let held = as_written(&base, &base, &one, &Changeset::between(Some(&base), &one).unwrap(), &files_of(&base, 0), &storage::nothing_present);
    assert_eq!((&held.pages[0].description, held.pages[1].description.as_str(), held.info.name.as_str()), (&base.pages[0].description, "A", "One"));
    let changes = Changeset::between(Some(&one), &two).unwrap();
    let kept = files_of(&base, 1).into_iter().chain([crate::storage::INDEX.to_string()]).collect();
    let after = as_written(&held, &one, &two, &changes, &kept, &storage::nothing_present);
    assert_eq!((&after.pages[0].description, after.pages[1].description.as_str(), after.info.name.as_str()), (&base.pages[0].description, "A", "One"));
    let after = as_written(&held, &one, &two, &changes, &BTreeSet::new(), &storage::nothing_present);
    assert_eq!((&after.pages[0].description, after.pages[1].description.as_str(), after.info.name.as_str()), (&base.pages[0].description, "B", "Two"));
}

/// The page an object was moved to is gone in the files: a conflict, and the object stays where the files have it.
#[test]
fn a_move_to_a_page_another_program_deleted_is_told_and_loses_nothing() {
    let base = demo_project();
    let id = base.clone().new_id();
    let text = crate::model::TextItem { id, text: "Moved".into(), ..Default::default() };
    let with = |page: usize| {
        let mut prj = base.clone();
        prj.pages[page].texts.push(text.clone());
        prj.fix_next_id();
        prj
    };
    let mut files = with(0);
    let gone = files.pages[1].id;
    files.pages = files.pages.iter().filter(|pg| pg.id != gone).cloned().collect::<Vec<_>>().into();
    let (next, report) = redo(&files, &with(0), &with(1), 0);
    assert_eq!(report.conflicts.iter().map(|c| c.target.clone()).collect::<Vec<_>>(), [id.to_string()]);
    assert_eq!(next.pages[0].texts, files.pages[0].texts);
}

/// A fold wrote the page an object was moved to and kept the one it came from, which another program changed. Since then it stayed
/// there, was deleted or moved on.
#[test]
fn an_object_moved_from_a_page_the_fold_kept_is_on_one_page() {
    let base = demo_project();
    let id = base.clone().new_id();
    for (from, to) in [(0, 1), (1, 0)] {
        let with = |page: Option<usize>, text: &str| {
            let mut prj = base.clone();
            if let Some(page) = page {
                prj.pages[page].texts.push(crate::model::TextItem { id, text: text.into(), ..Default::default() });
            }
            prj.fix_next_id();
            prj
        };
        let (before, folded) = (with(Some(from), "Ours"), with(Some(to), "Ours"));
        let changes = Changeset::between(Some(&before), &folded).unwrap();
        let held = as_written(&before, &before, &folded, &changes, &files_of(&base, from), &storage::nothing_present);
        assert_eq!(engine::id_count(&held, id), 2);
        for (theirs, now) in ["Ours", "Theirs"].into_iter().flat_map(|theirs| [Some(to), None, Some(2)].map(|now| (theirs, now))) {
            let mut files = folded.clone();
            files.pages[from] = with(Some(from), theirs).pages[from].clone();
            files.pages[from].name = "Theirs".into();
            let (next, report) = redo(&files, &held, &with(now, "Ours"), 0);
            let (page, conflicts) = if theirs == "Ours" { (now, 0) } else { (Some(from), 1) };
            let on: Vec<(usize, &str)> = next.pages.iter().enumerate().flat_map(|(page, pg)| pg.texts.iter().filter(|t| t.id == id).map(move |t| (page, t.text.as_str()))).collect();
            assert_eq!(on, page.map(|page| (page, theirs)).into_iter().collect::<Vec<_>>(), "{from} {theirs} {now:?}");
            assert_eq!((report.conflicts.len(), next.pages[from].name.as_str()), (conflicts, "Theirs"), "{from} {theirs} {now:?}");
        }
    }
}

/// A drawing that is on disk is not loaded to see that one of its items is on another page too.
#[test]
fn an_item_drawn_on_two_pages_is_found_without_loading_them() {
    struct Panics;
    impl crate::model::page_graphics::GraphicsSource for Panics {
        fn load(&self, page: u64, _hash: &str) -> Result<(crate::model::page_graphics::Drawing, String), String> {
            panic!("the drawing of page {page} was loaded")
        }
    }
    let mut prj = demo_project();
    let id = prj.new_id();
    for pg in prj.pages.iter_mut().take(2) {
        pg.graphics_mut().shapes_mut().push(crate::model::Shape { id, ..Default::default() });
    }
    let pages: BTreeSet<u64> = prj.pages[..2].iter().map(|pg| pg.id).collect();
    for on_disk in 0..=2 {
        let mut prj = prj.clone();
        for pg in prj.pages.iter_mut().take(on_disk) {
            let summary = pg.graphics().summary();
            pg.put_on_disk(Arc::new(Panics), "h".into(), summary);
        }
        assert_eq!(on_pages(&prj).get(&id), Some(&pages), "{on_disk}");
    }
}

/// The files of the split format that differ, the library items in files of their own.
fn other_files(a: &Project, b: &Project) -> BTreeSet<String> {
    let files = |prj: &Project| {
        let mut files = storage::split(prj).unwrap();
        library::extract(&mut files).unwrap();
        files
    };
    let (a, b) = (files(a), files(b));
    a.keys().chain(b.keys()).filter(|name| a.get(*name) != b.get(*name) && *name != storage::INDEX).cloned().collect()
}

/// Two devices of the project whose rows are in two group files.
fn devices_apart(prj: &Project) -> (String, String) {
    let path = |tag: &String| storage::device_path(prj.names.get(tag.as_str()).copied().unwrap());
    let first = prj.devices.keys().next().unwrap().clone();
    let other = prj.devices.keys().find(|tag| path(tag) != path(&first)).expect("a device in another group").clone();
    (first, other)
}

/// A fold kept the file of one device and wrote that of another: each counts by its own file, also after the next fold.
#[test]
fn a_field_in_several_files_counts_file_by_file() {
    let base = demo_project().complete().into_owned();
    let (x, y) = devices_apart(&base);
    let with = |on_x: &str, on_y: &str| {
        let mut prj = base.clone();
        prj.devices.get_mut(&x).unwrap().description = on_x.into();
        prj.devices.get_mut(&y).unwrap().description = on_y.into();
        prj
    };
    let was = |tag: &str| base.devices[tag].description.clone();
    let mut folded = with("Ours", "B");
    folded.devices.insert("-NEW901".into(), crate::model::DeviceData { description: "New".into(), ..Default::default() });
    let folded = folded.complete().into_owned();
    let kept = other_files(&base, &with("Ours", &was(&y)));
    assert_eq!(kept.len(), 1);
    let changes = Changeset::between(Some(&base), &folded).unwrap();
    let held = as_written(&base, &base, &folded, &changes, &kept, &storage::nothing_present);
    let row = |prj: &Project, tag: &str| prj.devices.get(tag).map(|row| row.description.clone());
    assert_eq!([row(&held, &x), row(&held, &y), row(&held, "-NEW901")], [Some(was(&x)), Some("B".into()), Some("New".into())]);
    let mut files = folded.clone();
    files.devices.get_mut(&x).unwrap().description = "Theirs".into();
    // Taken back here, the new device too; changed once more.
    for (now, on_y) in [(with("Ours", &was(&y)), was(&y)), (with("Ours", "C"), "C".into())] {
        let (next, report) = redo(&files, &held, &now, 0);
        assert_eq!([row(&next, &x), row(&next, &y), row(&next, "-NEW901")], [Some("Theirs".into()), Some(on_y), None]);
        assert_eq!(report.conflicts.len(), 1, "{:?}", report.conflicts);
    }
    // The next fold writes the other file again and keeps none: the change of the first device still is to be made.
    let mut second = folded.clone();
    second.devices.get_mut(&y).unwrap().description = "C".into();
    let changes = Changeset::between(Some(&folded), &second).unwrap();
    let held = as_written(&held, &folded, &second, &changes, &BTreeSet::new(), &storage::nothing_present);
    assert_eq!([row(&held, &x), row(&held, &y)], [Some(was(&x)), Some("C".into())]);
    // The parts, in library files.
    let with = |parts: usize| {
        let mut prj = base.clone();
        prj.parts.iter_mut().take(parts).for_each(|part| part.description = "Ours".into());
        prj
    };
    let folded = with(2);
    let kept = other_files(&base, &with(1));
    assert!(kept.iter().all(|name| name.starts_with("library/general/part/")), "{kept:?}");
    let held = as_written(&base, &base, &folded, &Changeset::between(Some(&base), &folded).unwrap(), &kept, &storage::nothing_present);
    assert_eq!((held.parts[0].description.clone(), held.parts[1].description.as_str()), (base.parts[0].description.clone(), "Ours"));
}

/// An external plugin counts the ids of its objects itself, so two programs may still give the same one.
#[test]
fn a_new_object_under_an_id_the_files_have_for_another_is_a_conflict() {
    let before = crate::sample::demo_project();
    let id = before.clone().new_id();
    let with = |page: usize, text: &str| {
        let mut prj = before.clone();
        prj.pages[page].texts.push(crate::model::TextItem { id, text: text.into(), ..Default::default() });
        prj.fix_next_id();
        prj
    };
    for page in [0, 1] {
        let files = with(0, "Theirs");
        let (next, report) = redo(&files, &before, &with(page, "Ours"), 0);
        assert_eq!(report.conflicts.iter().map(|c| c.target.clone()).collect::<Vec<_>>(), [id.to_string()], "page {page}");
        assert!(next.pages[0].texts.iter().any(|t| t.text == "Theirs"));
    }
    // The same object made twice is one.
    let (next, report) = redo(&with(0, "Both"), &before, &with(0, "Both"), 0);
    assert!(report.conflicts.is_empty() && next.pages[0].texts.iter().filter(|t| t.id == id).count() == 1);
}
