use super::*;
use crate::engine::{ClientId, FieldValue, Op, Origin, TypedOp};
use crate::fsys::MemoryFs;
use crate::model::Page;

/// 2026-12-03T14:05:09.120Z
const TIME: u64 = 1_796_306_709_120;
const DAY: u64 = 86_400_000;

fn txn(command: &str) -> Txn {
    txn_at(command, TIME)
}

fn txn_at(command: &str, time_ms: u64) -> Txn {
    Txn::new(ClientId(1), Origin::Editor, command, time_ms, vec![Op::Typed(TypedOp::DeviceId { tag: "-K1".into(), before: None, after: Some(7) })])
}

fn folder() -> (Fs, PathBuf) {
    let fs: Fs = MemoryFs::shared();
    let dir = PathBuf::from("/Plant A");
    fs.create_dir_all(&dir).unwrap();
    (fs, dir)
}

fn list(fs: &dyn FileSystem, dir: &Path) -> Vec<Segment> {
    segments(fs, dir).unwrap().segments
}

fn commands(fs: &dyn FileSystem, dir: &Path) -> Vec<(u64, String)> {
    let mut all: Vec<(u64, String)> = list(fs, dir).into_iter().flat_map(|s| s.lines).map(|l| (l.seq, l.command)).collect();
    all.sort();
    all
}

fn names(fs: &dyn FileSystem, dir: &Path) -> Vec<String> {
    list(fs, dir).into_iter().map(|s| s.name).collect()
}

/// The journal of a folder in memory that can be made slow or failing: a failing append
/// writes its first line whole and a part of the next before it fails; a failing flush fails.
#[derive(Clone)]
struct Disk {
    fs: Fs,
    dir: PathBuf,
    sink: Arc<Mutex<FolderSink>>,
    full: Arc<Mutex<bool>>,
    sync_fails: Arc<Mutex<usize>>,
    delay: Duration,
    appends: Arc<Mutex<usize>>,
    syncs: Arc<Mutex<usize>>,
}

impl Disk {
    fn new() -> Disk {
        let (fs, dir) = folder();
        let sink = Arc::new(Mutex::new(FolderSink::new(fs.clone(), &dir)));
        Disk { fs, dir, sink, full: Arc::default(), sync_fails: Arc::default(), delay: Duration::ZERO, appends: Arc::default(), syncs: Arc::default() }
    }

    fn seqs(&self) -> Vec<u64> {
        let mut seqs: Vec<u64> = list(&*self.fs, &self.dir).into_iter().flat_map(|s| s.lines).map(|l| l.seq).collect();
        seqs.sort();
        seqs
    }
}

impl Sink for Disk {
    fn append(&mut self, segment: &str, bytes: &[u8]) -> io::Result<()> {
        std::thread::sleep(self.delay);
        *self.appends.lock().unwrap() += 1;
        let mut sink = self.sink.lock().unwrap();
        if *self.full.lock().unwrap() {
            let first = bytes.iter().position(|b| *b == b'\n').map_or(0, |n| n + 1);
            let part = if first < bytes.len() { first + 10.min(bytes.len() - first) } else { 10.min(bytes.len()) };
            sink.append(segment, &bytes[..part])?;
            return Err(io::Error::new(io::ErrorKind::StorageFull, "disk full"));
        }
        sink.append(segment, bytes)
    }

    fn sync(&mut self, segment: &str) -> io::Result<()> {
        *self.syncs.lock().unwrap() += 1;
        let mut fails = self.sync_fails.lock().unwrap();
        if *fails > 0 {
            *fails -= 1;
            return Err(io::Error::new(io::ErrorKind::TimedOut, "share gone"));
        }
        self.sink.lock().unwrap().sync(segment)
    }
}

#[test]
fn lines_go_to_the_segment_of_client_day_and_session() {
    let (fs, dir) = folder();
    let mut journal = Journal::start(FolderSink::new(fs.clone(), &dir), 12, "a1b2", 0, Timing::default());
    assert_eq!((journal.record(&txn("one")), journal.record(&txn("two"))), (1, 2));
    journal.flush().unwrap();
    assert_eq!(names(&*fs, &dir), vec!["12-2026-12-03-a1b2.jsonl"]);
    assert_eq!(commands(&*fs, &dir), vec![(1, "one".into()), (2, "two".into())]);
    let status = journal.status();
    assert_eq!((status.written, status.synced, status.unwritten, journal.is_read_only()), (2, 2, 0, false));
}

#[test]
fn the_sequence_goes_on_after_a_reopen() {
    let (fs, dir) = folder();
    let mut first = Journal::open(fs.clone(), &dir, 3, 1).unwrap();
    first.record(&txn("one"));
    first.record(&txn("two"));
    drop(first);
    assert_eq!(last_seq(&*fs, &dir).unwrap(), 2);
    let mut second = Journal::open(fs.clone(), &dir, 3, 2).unwrap();
    assert_eq!(second.record(&txn("three")), 3);
    drop(second);
    assert_eq!(commands(&*fs, &dir).len(), 3);
    assert_eq!(names(&*fs, &dir), vec!["3-2026-12-03-00000001.jsonl", "3-2026-12-03-00000002.jsonl"]);
}

#[test]
fn the_session_is_named_by_the_random_number_of_the_caller() {
    assert_eq!(new_session(0xdead_beef_0000_00ab), "000000ab");
    let (fs, dir) = folder();
    assert_ne!(Journal::open(fs.clone(), &dir, 1, 5).unwrap().session(), Journal::open(fs, &dir, 1, 6).unwrap().session());
}

#[test]
fn the_sequence_goes_on_after_the_folded_number() {
    let (fs, dir) = folder();
    fs.create_dir_all(&dir.join(DIR)).unwrap();
    let record = integrity::Folded { seq: 40, ..integrity::Folded::default() };
    fs.write(&dir.join(integrity::HASHES), integrity::hashes_json(&record).as_bytes()).unwrap();
    assert_eq!(Journal::open(fs.clone(), &dir, 1, 1).unwrap().record(&txn("x")), 41);
    fs.write(&dir.join(integrity::HASHES), br#"{"hashes": {}}"#).unwrap();
    assert_eq!(last_seq(&*fs, &dir).unwrap(), 41, "a record without a number: the lines decide");
}

#[test]
fn lines_of_a_newer_build_count_for_the_sequence() {
    let (fs, dir) = folder();
    fs.create_dir_all(&dir.join(DIR)).unwrap();
    let known = lines::Line::of(3, 1, "s", &txn("x")).to_json();
    let newer = r#"{"v":2,"seq":50,"ops":[]}"#.to_string() + "\n";
    let unknown_op = r#"{"v":1,"seq":60,"client":"1","session":"s","time":"2026-12-03T14:05:09.120Z","front_end":"editor","command":"x","ops":[{"typed":{"weld":{}}}]}"#.to_string() + "\n";
    fs.write(&dir.join(DIR).join("1-2026-12-03-s.jsonl"), (known + &newer + &unknown_op).as_bytes()).unwrap();
    assert_eq!(last_seq(&*fs, &dir).unwrap(), 60);
    assert_eq!(Journal::open(fs, &dir, 1, 1).unwrap().record(&txn("y")), 61);
}

#[test]
fn an_unreadable_segment_refuses_the_journal() {
    let dir = PathBuf::from("/Plant A");
    let memory = MemoryFs::shared();
    memory.create_dir_all(&dir.join(DIR)).unwrap();
    memory.write(&dir.join(DIR).join("1-2026-12-03-a.jsonl"), lines::Line::of(300, 1, "a", &txn("x")).to_json().as_bytes()).unwrap();
    memory.link(&dir.join(DIR).join("1-2026-12-03-b.jsonl"), &dir.join("gone.jsonl")).unwrap();
    let found = segments(&*memory, &dir).unwrap();
    assert_eq!((found.segments.len(), found.unreadable.len()), (1, 1), "the readable segment is still listed");
    assert!(last_seq(&*memory, &dir).is_err(), "the number is not known");
    let fs: Fs = memory;
    assert!(Journal::open(fs, &dir, 1, 1).is_err(), "no journal that could give numbers twice");
}

#[test]
fn segments_are_ordered_by_client_day_session_and_part_as_numbers() {
    let mut names = ["10-2026-12-03-aa.jsonl", "2-2026-12-03-aa-10.jsonl", "2-2026-12-03-aa-2.jsonl", "2-2026-12-03-aa.jsonl", "2-2026-12-02-zz.jsonl", "notes.jsonl"];
    names.sort_by_key(|n| segment_key(n));
    assert_eq!(names, ["2-2026-12-02-zz.jsonl", "2-2026-12-03-aa.jsonl", "2-2026-12-03-aa-2.jsonl", "2-2026-12-03-aa-10.jsonl", "10-2026-12-03-aa.jsonl", "notes.jsonl"]);
}

#[test]
fn a_replacement_starts_a_new_segment_and_the_numbers_go_on() {
    let (fs, dir) = folder();
    let mut journal = Journal::start(FolderSink::new(fs.clone(), &dir), 12, "a1b2", 0, Timing::default());
    journal.record(&txn("before"));
    journal.new_segment();
    assert_eq!(journal.record(&txn("open")), 2);
    journal.flush().unwrap();
    let found: Vec<(String, Vec<u64>)> = list(&*fs, &dir).into_iter().map(|s| (s.name, s.lines.iter().map(|l| l.seq).collect())).collect();
    assert_eq!(found, vec![("12-2026-12-03-a1b2.jsonl".to_string(), vec![1]), ("12-2026-12-03-a1b2-1.jsonl".to_string(), vec![2])]);
}

#[test]
fn whole_objects_are_journaled_as_field_names() {
    let (fs, dir) = folder();
    let mut journal = Journal::start(FolderSink::new(fs.clone(), &dir), 1, "s", 0, Timing::default());
    let pages = TypedOp::set_field(FieldValue::pages(Vec::new()), FieldValue::pages(vec![Page::default(); 50]));
    journal.record(&Txn::new(ClientId(1), Origin::Editor, "paste", TIME, vec![Op::Typed(pages)]));
    journal.flush().unwrap();
    let segment = &list(&*fs, &dir)[0];
    assert_eq!(segment.lines[0].ops, vec![lines::LineOp::Fields(vec!["pages".into()])]);
    let bytes = fs.read(&dir.join(DIR).join(&segment.name)).unwrap();
    assert!(bytes.len() < 400, "no values: {}", String::from_utf8_lossy(&bytes));
}

#[test]
fn a_transaction_without_a_time_gets_the_time_of_the_clock() {
    let disk = Disk::new();
    let mut journal = Journal::start(disk.clone(), 1, "s", 0, Timing::default()).with_clock(|| TIME + DAY);
    journal.record(&txn_at("now", 0));
    journal.flush().unwrap();
    let segment = &list(&*disk.fs, &disk.dir)[0];
    assert_eq!((segment.name.as_str(), segment.lines[0].time.as_str()), ("1-2026-12-04-s.jsonl", "2026-12-04T14:05:09.120Z"));
    assert_ne!(system_time_ms(), 0, "the computer's clock is the default");
}

#[test]
fn a_clock_set_back_keeps_the_day_of_the_segment() {
    let disk = Disk::new();
    let mut journal = Journal::inline(disk.clone(), 1, "s", 0, || TIME);
    journal.record(&txn_at("today", TIME));
    journal.record(&txn_at("tomorrow", TIME + DAY));
    journal.record(&txn_at("back", TIME));
    let found: Vec<(String, Vec<u64>)> = list(&*disk.fs, &disk.dir).into_iter().map(|s| (s.name, s.lines.iter().map(|l| l.seq).collect())).collect();
    assert_eq!(found, vec![("1-2026-12-03-s.jsonl".to_string(), vec![1]), ("1-2026-12-04-s.jsonl".to_string(), vec![2, 3])]);
}

#[test]
fn the_caller_never_waits_for_a_slow_writer() {
    let disk = Disk { delay: Duration::from_millis(300), ..Disk::new() };
    let mut journal = Journal::start(disk.clone(), 1, "s", 0, Timing::default());
    let started = Instant::now();
    for i in 0..20 {
        journal.record(&txn(&format!("edit {i}")));
    }
    assert!(started.elapsed() < Duration::from_millis(200), "recording took {:?}", started.elapsed());
    journal.flush().unwrap();
    assert_eq!(disk.seqs(), (1..=20).collect::<Vec<_>>());
}

#[test]
fn lines_that_arrive_together_are_appended_and_flushed_together() {
    let disk = Disk::new();
    let mut journal = Journal::start(disk.clone(), 1, "s", 0, Timing { batch: Duration::from_millis(500), ..Timing::default() });
    for i in 0..10 {
        journal.record(&txn(&format!("edit {i}")));
    }
    journal.flush().unwrap();
    assert_eq!(disk.seqs().len(), 10);
    assert_eq!(*disk.appends.lock().unwrap(), 1, "one append for the batch");
    assert_eq!(*disk.syncs.lock().unwrap(), 1, "one flush for the batch");
}

#[test]
fn appended_lines_reach_the_disk_within_the_sync_time() {
    let disk = Disk::new();
    let mut journal = Journal::start(disk.clone(), 1, "s", 0, Timing { sync: Duration::from_millis(50), ..Timing::default() });
    journal.record(&txn("one"));
    let started = Instant::now();
    while journal.status().synced < 1 {
        assert!(started.elapsed() < Duration::from_secs(5), "never flushed");
        std::thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn a_full_disk_keeps_the_lines_and_loses_nothing() {
    let disk = Disk::new();
    let mut journal = Journal::start(disk.clone(), 1, "s", 0, Timing { retry: Duration::from_secs(3600), batch: Duration::from_millis(300), ..Timing::default() });
    journal.record(&txn("one"));
    journal.flush().unwrap();
    *disk.full.lock().unwrap() = true;
    journal.record(&txn("two"));
    journal.record(&txn("three"));
    journal.record(&txn("four"));
    let error = journal.flush().unwrap_err();
    assert!(journal.is_read_only());
    assert!(error.message().contains("1-2026-12-03-s.jsonl"), "{}", error.message());
    assert_eq!(journal.status().unwritten, 3, "the lines wait in memory");
    *disk.full.lock().unwrap() = false;
    journal.retry();
    journal.flush().unwrap();
    assert!(!journal.is_read_only());
    assert_eq!(journal.status().unwritten, 0);
    let found = list(&*disk.fs, &disk.dir);
    assert_eq!(found.iter().map(|s| s.name.as_str()).collect::<Vec<_>>(), vec!["1-2026-12-03-s.jsonl", "1-2026-12-03-s-1.jsonl"], "the lines after a failure go to a new segment");
    let raw = lines::lines(&disk.fs.read(&disk.dir.join(DIR).join("1-2026-12-03-s-1.jsonl")).unwrap());
    assert_eq!(raw.lines.iter().map(|l| l.seq).collect::<Vec<_>>(), vec![2, 3, 4], "the line written whole before the failure is written again");
    let read: Vec<Vec<u64>> = found.iter().map(|s| s.lines.iter().map(|l| l.seq).collect()).collect();
    assert_eq!(read, vec![vec![1, 2], vec![3, 4]], "read once, at its first place; the half line is a torn last line");
}

#[test]
fn a_flush_that_failed_once_clears_when_the_retry_succeeds() {
    let disk = Disk::new();
    *disk.sync_fails.lock().unwrap() = 1;
    let mut journal = Journal::start(disk.clone(), 1, "s", 0, Timing { retry: Duration::from_millis(20), ..Timing::default() });
    journal.record(&txn("one"));
    assert!(journal.flush().is_err(), "the flush failed");
    let started = Instant::now();
    while journal.is_read_only() {
        assert!(started.elapsed() < Duration::from_secs(5), "the error stayed after a flush succeeded");
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(journal.status().synced, 1);
    journal.flush().unwrap();
}

#[test]
fn the_writer_tries_failed_lines_again_by_itself() {
    let disk = Disk::new();
    *disk.full.lock().unwrap() = true;
    let mut journal = Journal::start(disk.clone(), 1, "s", 0, Timing { retry: Duration::from_millis(20), ..Timing::default() });
    journal.record(&txn("one"));
    assert!(journal.flush().is_err());
    *disk.full.lock().unwrap() = false;
    let started = Instant::now();
    while journal.is_read_only() {
        assert!(started.elapsed() < Duration::from_secs(5), "never retried");
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(disk.seqs(), vec![1]);
}

#[test]
fn a_journal_folder_removed_meanwhile_is_made_again() {
    let (fs, dir) = folder();
    let mut journal = Journal::inline(FolderSink::new(fs.clone(), &dir), 1, "s", 0, || TIME);
    journal.record(&txn("one"));
    for file in fs.list(&dir.join(DIR)).unwrap() {
        fs.remove_file(&file.path).unwrap();
    }
    fs.remove_dir(&dir.join(DIR)).unwrap();
    journal.record(&txn("two"));
    assert!(!journal.is_read_only(), "{:?}", journal.error().map(|e| e.message()));
    assert_eq!(commands(&*fs, &dir), vec![(2, "two".into())]);
}

/// A file system in memory that lists what it flushes.
#[derive(Debug)]
struct Flushes(MemoryFs, Arc<Mutex<Vec<PathBuf>>>);

impl FileSystem for Flushes {
    fn read(&self, path: &Path) -> io::Result<Vec<u8>> {
        self.0.read(path)
    }
    fn write(&self, path: &Path, bytes: &[u8]) -> io::Result<()> {
        self.0.write(path, bytes)
    }
    fn create_new(&self, path: &Path, bytes: &[u8]) -> io::Result<()> {
        self.0.create_new(path, bytes)
    }
    fn rename(&self, from: &Path, to: &Path) -> io::Result<()> {
        self.0.rename(from, to)
    }
    fn remove_file(&self, path: &Path) -> io::Result<()> {
        self.0.remove_file(path)
    }
    fn remove_dir(&self, path: &Path) -> io::Result<()> {
        self.0.remove_dir(path)
    }
    fn create_dir_all(&self, path: &Path) -> io::Result<()> {
        self.0.create_dir_all(path)
    }
    fn list(&self, dir: &Path) -> io::Result<Vec<crate::fsys::Entry>> {
        self.0.list(dir)
    }
    fn stat(&self, path: &Path) -> io::Result<crate::fsys::Stat> {
        self.0.stat(path)
    }
    fn flush(&self, path: &Path) -> io::Result<()> {
        self.1.lock().unwrap().push(path.to_path_buf());
        self.0.flush(path)
    }
    fn canonicalize(&self, path: &Path) -> io::Result<PathBuf> {
        self.0.canonicalize(path)
    }
}

#[test]
fn a_new_segment_flushes_its_folder() {
    let flushed = Arc::new(Mutex::new(Vec::new()));
    let fs: Fs = Arc::new(Flushes(MemoryFs::new(), Arc::clone(&flushed)));
    let dir = PathBuf::from("/Plant A");
    fs.create_dir_all(&dir).unwrap();
    let mut journal = Journal::inline(FolderSink::new(fs, &dir), 1, "s", 0, || TIME);
    journal.record(&txn("one"));
    journal.record(&txn("two"));
    let segment = dir.join(DIR).join("1-2026-12-03-s.jsonl");
    assert_eq!(*flushed.lock().unwrap(), vec![segment.clone(), dir.join(DIR), segment], "the folder once, when the segment is new");
}

#[test]
fn a_stopped_writer_has_a_message_of_its_own() {
    let error = WriteError { segment: DIR.into(), error: None };
    assert_eq!(error.message(), "The operation journal stopped: its lines are not written");
}

#[test]
fn an_inline_journal_writes_at_once() {
    let disk = Disk::new();
    let mut journal = Journal::inline(disk.clone(), 1, "s", 9, || TIME);
    assert_eq!(journal.record(&txn("one")), 10);
    assert_eq!(disk.seqs(), vec![10]);
    *disk.full.lock().unwrap() = true;
    journal.record(&txn("two"));
    assert!(journal.is_read_only());
    *disk.full.lock().unwrap() = false;
    journal.retry();
    assert!(!journal.is_read_only());
    assert_eq!(disk.seqs(), vec![10, 11]);
}

#[test]
fn a_bad_line_before_the_end_of_a_segment_is_reported() {
    let (fs, dir) = folder();
    fs.create_dir_all(&dir.join(DIR)).unwrap();
    let line = |seq| lines::Line::of(seq, 1, "s", &txn("x")).to_json();
    fs.write(&dir.join(DIR).join("1-2026-12-03-s.jsonl"), (line(1) + "{\"v\":1,\n" + &line(5)).as_bytes()).unwrap();
    fs.write(&dir.join(DIR).join("folded.json"), b"{}").unwrap();
    let found = list(&*fs, &dir);
    assert_eq!(found.len(), 1, "only segments");
    assert_eq!(found[0].error.as_ref().map(|e| e.line), Some(2));
    assert_eq!(last_seq(&*fs, &dir).unwrap(), 5, "the lines around it still count");
}
