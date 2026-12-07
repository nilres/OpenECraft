use super::*;
use crate::engine::{ClientId, FieldValue, Op, Origin, TypedOp};
use crate::fsys::MemoryFs;
use crate::model::Page;
use std::collections::BTreeMap;

/// 2026-12-03T14:05:09.120Z
const TIME: u64 = 1_796_306_709_120;

fn txn(command: &str) -> Txn {
    Txn::new(ClientId(1), Origin::Editor, command, TIME, vec![Op::Typed(TypedOp::DeviceId { tag: "-K1".into(), before: None, after: Some(7) })])
}

fn folder() -> (Fs, PathBuf) {
    let fs: Fs = MemoryFs::shared();
    let dir = PathBuf::from("/Plant A");
    fs.create_dir_all(&dir).unwrap();
    (fs, dir)
}

fn commands(fs: &dyn FileSystem, dir: &Path) -> Vec<(u64, String)> {
    let mut all: Vec<(u64, String)> = segments(fs, dir).unwrap().into_iter().flat_map(|s| s.lines).map(|l| (l.seq, l.command)).collect();
    all.sort();
    all
}

/// A sink in memory that can be made slow or failing; a failing append writes a part of its first line.
#[derive(Clone, Default)]
struct Disk {
    files: Arc<Mutex<BTreeMap<String, Vec<u8>>>>,
    full: Arc<Mutex<bool>>,
    delay: Duration,
    syncs: Arc<Mutex<usize>>,
}

impl Sink for Disk {
    fn append(&mut self, segment: &str, bytes: &[u8]) -> io::Result<()> {
        std::thread::sleep(self.delay);
        let full = *self.full.lock().unwrap();
        let mut files = self.files.lock().unwrap();
        let file = files.entry(segment.to_string()).or_default();
        if full {
            file.extend_from_slice(&bytes[..bytes.len().min(10)]);
            return Err(io::Error::new(io::ErrorKind::StorageFull, "disk full"));
        }
        file.extend_from_slice(bytes);
        Ok(())
    }

    fn sync(&mut self, _segment: &str) -> io::Result<()> {
        *self.syncs.lock().unwrap() += 1;
        Ok(())
    }
}

impl Disk {
    fn lines(&self) -> Vec<u64> {
        let files = self.files.lock().unwrap();
        let mut seqs: Vec<u64> = files.values().flat_map(|b| lines::read_segment(b).unwrap()).map(|l| l.seq).collect();
        seqs.sort();
        seqs
    }
}

#[test]
fn lines_go_to_the_segment_of_client_day_and_session() {
    let (fs, dir) = folder();
    let mut journal = Journal::start(FolderSink::new(fs.clone(), &dir), 12, "a1b2", 0, Timing::default());
    assert_eq!((journal.record(&txn("one")), journal.record(&txn("two"))), (1, 2));
    journal.flush().unwrap();
    let names: Vec<String> = segments(&*fs, &dir).unwrap().into_iter().map(|s| s.name).collect();
    assert_eq!(names, vec!["12-2026-12-03-a1b2.jsonl"]);
    assert_eq!(commands(&*fs, &dir), vec![(1, "one".into()), (2, "two".into())]);
    let status = journal.status();
    assert_eq!((status.written, status.synced, status.unwritten, journal.is_read_only()), (2, 2, 0, false));
}

#[test]
fn the_sequence_goes_on_after_a_reopen() {
    let (fs, dir) = folder();
    let mut first = Journal::open(fs.clone(), &dir, 3);
    first.record(&txn("one"));
    first.record(&txn("two"));
    let session = first.session().to_string();
    drop(first);
    assert_eq!(last_seq(&*fs, &dir), 2);
    let mut second = Journal::open(fs.clone(), &dir, 3);
    assert_ne!(second.session(), session, "every opening is a session of its own");
    assert_eq!(second.record(&txn("three")), 3);
    drop(second);
    assert_eq!(commands(&*fs, &dir).len(), 3);
    assert_eq!(segments(&*fs, &dir).unwrap().len(), 2);
}

#[test]
fn the_sequence_goes_on_after_the_folded_number() {
    let (fs, dir) = folder();
    fs.create_dir_all(&dir.join(DIR)).unwrap();
    fs.write(&dir.join(crate::store::integrity::HASHES), br#"{"seq": 40, "hashes": {}}"#).unwrap();
    assert_eq!(Journal::open(fs.clone(), &dir, 1).record(&txn("x")), 41);
    fs.write(&dir.join(crate::store::integrity::HASHES), br#"{"hashes": {}}"#).unwrap();
    assert_eq!(last_seq(&*fs, &dir), 41, "a record without a number: the lines decide");
}

#[test]
fn a_replacement_starts_a_new_segment_and_the_numbers_go_on() {
    let (fs, dir) = folder();
    let mut journal = Journal::start(FolderSink::new(fs.clone(), &dir), 12, "a1b2", 0, Timing::default());
    journal.record(&txn("before"));
    journal.new_segment();
    assert_eq!(journal.record(&txn("open")), 2);
    journal.flush().unwrap();
    let found: Vec<(String, Vec<u64>)> = segments(&*fs, &dir).unwrap().into_iter().map(|s| (s.name, s.lines.iter().map(|l| l.seq).collect())).collect();
    assert_eq!(found, vec![("12-2026-12-03-a1b2-1.jsonl".to_string(), vec![2]), ("12-2026-12-03-a1b2.jsonl".to_string(), vec![1])]);
}

#[test]
fn whole_objects_are_journaled_as_field_names() {
    let (fs, dir) = folder();
    let mut journal = Journal::start(FolderSink::new(fs.clone(), &dir), 1, "s", 0, Timing::default());
    let pages = TypedOp::set_field(FieldValue::pages(Vec::new()), FieldValue::pages(vec![Page::default(); 50]));
    journal.record(&Txn::new(ClientId(1), Origin::Editor, "paste", TIME, vec![Op::Typed(pages)]));
    journal.flush().unwrap();
    let segment = &segments(&*fs, &dir).unwrap()[0];
    assert_eq!(segment.lines[0].ops, vec![lines::LineOp::Fields(vec!["pages".into()])]);
    let bytes = fs.read(&dir.join(DIR).join(&segment.name)).unwrap();
    assert!(bytes.len() < 400, "no values: {}", String::from_utf8_lossy(&bytes));
}

#[test]
fn the_caller_never_waits_for_a_slow_writer() {
    let disk = Disk { delay: Duration::from_millis(300), ..Disk::default() };
    let mut journal = Journal::start(disk.clone(), 1, "s", 0, Timing::default());
    let started = Instant::now();
    for i in 0..20 {
        journal.record(&txn(&format!("edit {i}")));
    }
    assert!(started.elapsed() < Duration::from_millis(200), "recording took {:?}", started.elapsed());
    journal.flush().unwrap();
    assert_eq!(disk.lines(), (1..=20).collect::<Vec<_>>());
}

#[test]
fn lines_that_arrive_together_are_appended_and_flushed_together() {
    let disk = Disk::default();
    let mut journal = Journal::start(disk.clone(), 1, "s", 0, Timing { batch: Duration::from_millis(200), ..Timing::default() });
    for i in 0..10 {
        journal.record(&txn(&format!("edit {i}")));
    }
    journal.flush().unwrap();
    assert_eq!(disk.lines().len(), 10);
    assert_eq!(*disk.syncs.lock().unwrap(), 1, "one flush for the batch");
}

#[test]
fn appended_lines_reach_the_disk_within_the_sync_time() {
    let disk = Disk::default();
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
    let disk = Disk::default();
    let mut journal = Journal::start(disk.clone(), 1, "s", 0, Timing { retry: Duration::from_secs(3600), ..Timing::default() });
    journal.record(&txn("one"));
    journal.flush().unwrap();
    *disk.full.lock().unwrap() = true;
    journal.record(&txn("two"));
    journal.record(&txn("three"));
    let error = journal.flush().unwrap_err();
    assert!(journal.is_read_only());
    assert!(error.message().contains("1-2026-12-03-s.jsonl"), "{}", error.message());
    assert_eq!(journal.status().unwritten, 2, "the lines wait in memory");
    *disk.full.lock().unwrap() = false;
    journal.retry();
    journal.flush().unwrap();
    assert!(!journal.is_read_only());
    assert_eq!(journal.status().unwritten, 0);
    assert_eq!(disk.lines(), vec![1, 2, 3], "the half line of the failed write is a torn last line of its segment");
    let files = disk.files.lock().unwrap();
    assert_eq!(files.keys().cloned().collect::<Vec<_>>(), vec!["1-2026-12-03-s-1.jsonl", "1-2026-12-03-s.jsonl"], "the lines after a failure go to a new segment");
}

#[test]
fn the_writer_tries_failed_lines_again_by_itself() {
    let disk = Disk::default();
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
    assert_eq!(disk.lines(), vec![1]);
}

#[test]
fn an_inline_journal_writes_at_once() {
    let disk = Disk::default();
    let mut journal = Journal::inline(disk.clone(), 1, "s", 9);
    assert_eq!(journal.record(&txn("one")), 10);
    assert_eq!(disk.lines(), vec![10]);
    *disk.full.lock().unwrap() = true;
    journal.record(&txn("two"));
    assert!(journal.is_read_only());
    *disk.full.lock().unwrap() = false;
    journal.retry();
    assert!(!journal.is_read_only());
    assert_eq!(disk.lines(), vec![10, 11]);
}

#[test]
fn a_bad_line_before_the_end_of_a_segment_is_reported() {
    let (fs, dir) = folder();
    fs.create_dir_all(&dir.join(DIR)).unwrap();
    let line = |seq| lines::Line::of(seq, 1, "s", &txn("x")).to_json();
    fs.write(&dir.join(DIR).join("1-2026-12-03-s.jsonl"), (line(1) + "{\"v\":1,\n" + &line(5)).as_bytes()).unwrap();
    fs.write(&dir.join(DIR).join("folded.json"), b"{}").unwrap();
    let found = segments(&*fs, &dir).unwrap();
    assert_eq!(found.len(), 1, "only segments");
    assert_eq!(found[0].error.as_ref().map(|e| e.line), Some(2));
    assert_eq!(last_seq(&*fs, &dir), 5, "the lines around it still count");
}
