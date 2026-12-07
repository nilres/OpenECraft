//! The writer of the operation journal (roadmap 3.26 PR 1): every transaction is a line
//! ([`crate::engine::journal::Line`]) appended to a segment in `journal/` of the project
//! folder, `<client>-<YYYY-MM-DD>-<session>.jsonl` (a later segment of the same session and
//! day `…-<session>-<n>.jsonl`). A thread fed through a channel appends the lines, so the
//! caller never waits for the disk: lines that arrive within a few milliseconds are handed
//! to the operating system together, and flushed to the disk at least once a second
//! ([`Timing`]). The sequence number is the writer's own: it goes on after the highest one
//! in `journal/` and `journal/folded.json`, and a replacement of the project starts a new
//! segment ([`Journal::new_segment`]) with the counter going on. The order of the lines is
//! that of their numbers, never that of the segments' names or times. Lines that cannot be
//! written (a full disk, a lost share) stay in memory, in order, and are tried again in the
//! next part of the segment; until then the journal reports an error
//! ([`Journal::is_read_only`]). An append that failed may have written some of its lines
//! whole before it failed: they are written again in the next part, so a number can occur
//! twice, and [`segments`] keeps only its first line. [`Journal::inline`] writes on the
//! caller's thread, for platforms without threads.
//! shortcut: standalone, no session or store feeds it yet; folding, replay and history are plan 3.26 PR 2 to 4

use crate::engine::journal::{self as lines, Line, LineError};
use crate::engine::Txn;
use crate::fsys::{FileSystem, Fs};
use super::integrity;
use openecraft_i18n::{io_error, tr, tr_fmt};
use std::collections::{BTreeSet, HashSet, VecDeque};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

/// The folder of the journal in a project folder.
pub const DIR: &str = "journal";
/// The extension of a segment.
pub const SEGMENT_EXT: &str = "jsonl";

/// Where the segments go.
pub trait Sink: Send + 'static {
    /// Adds `bytes`, whole lines, to the end of `segment` (made if missing).
    fn append(&mut self, segment: &str, bytes: &[u8]) -> io::Result<()>;
    /// Hands what was appended to `segment` to the disk.
    fn sync(&mut self, segment: &str) -> io::Result<()>;
}

/// The folder `journal/` of a project folder, through the file system layer.
pub struct FolderSink {
    fs: Fs,
    dir: PathBuf,
    /// The folder was made (or found); forgotten after a failure, since it may be gone (`git clean`).
    made: bool,
    /// The segments this sink appended to.
    known: HashSet<String>,
    /// Segments new to this sink whose entry in the folder is not flushed yet.
    fresh: BTreeSet<String>,
}

impl FolderSink {
    /// The journal of the project folder `project_dir` (the folder of `Name.oecproj`).
    pub fn new(fs: Fs, project_dir: &Path) -> FolderSink {
        FolderSink { fs, dir: project_dir.join(DIR), made: false, known: HashSet::new(), fresh: BTreeSet::new() }
    }

    fn try_append(&mut self, segment: &str, bytes: &[u8]) -> io::Result<()> {
        if !self.made {
            self.fs.create_dir_all(&self.dir)?;
            self.made = true;
        }
        self.fs.append(&self.dir.join(segment), bytes)
    }
}

impl Sink for FolderSink {
    fn append(&mut self, segment: &str, bytes: &[u8]) -> io::Result<()> {
        let mut done = self.try_append(segment, bytes);
        if done.as_ref().is_err_and(|e| e.kind() == io::ErrorKind::NotFound) {
            // The folder is gone: made again.
            self.made = false;
            done = self.try_append(segment, bytes);
        }
        if done.is_err() {
            self.made = false;
        }
        if self.known.insert(segment.to_string()) {
            self.fresh.insert(segment.to_string());
        }
        done
    }

    /// Flushes the segment and, for a segment new to this sink, the folder that names it.
    fn sync(&mut self, segment: &str) -> io::Result<()> {
        self.fs.flush(&self.dir.join(segment))?;
        if self.fresh.contains(segment) {
            self.fs.flush(&self.dir)?;
            self.fresh.remove(segment);
        }
        Ok(())
    }
}

/// The times of the writer thread.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Timing {
    /// Lines that arrive within this time after a first one are appended with it.
    pub batch: Duration,
    /// Appended lines reach the disk at most this long after they were appended.
    pub sync: Duration,
    /// Lines that could not be written are tried again after this time.
    pub retry: Duration,
}

impl Default for Timing {
    fn default() -> Timing {
        Timing { batch: Duration::from_millis(2), sync: Duration::from_secs(1), retry: Duration::from_secs(1) }
    }
}

/// Why lines could not be written: the segment and the error of the system, or none
/// when the writer thread stopped.
#[derive(Clone, Debug)]
pub struct WriteError {
    pub segment: String,
    pub error: Option<Arc<io::Error>>,
}

impl WriteError {
    fn of(segment: String, error: io::Error) -> WriteError {
        WriteError { segment, error: Some(Arc::new(error)) }
    }

    /// The message for the user, in the language of the moment.
    pub fn message(&self) -> String {
        match &self.error {
            Some(e) => tr_fmt!("The operation journal cannot be written ({}): {}", self.segment, io_error(e)),
            None => tr("The operation journal stopped: its lines are not written").to_string(),
        }
    }
}

/// What the writer has done so far.
#[derive(Clone, Debug, Default)]
pub struct Status {
    /// The last error while lines wait to be written again; none once all are written.
    pub error: Option<WriteError>,
    /// Lines handed to the writer and not yet appended.
    pub unwritten: usize,
    /// The highest sequence number appended (handed to the operating system).
    pub written: u64,
    /// The highest sequence number flushed to the disk.
    pub synced: u64,
}

/// One segment of `journal/` ([`lines::lines`]): its lines, the first line before its end
/// that cannot be read, and the highest number of its lines.
#[derive(Clone, Debug, PartialEq)]
pub struct Segment {
    pub name: String,
    pub lines: Vec<Line>,
    pub error: Option<LineError>,
    pub max_seq: u64,
}

/// The segments of a journal, and those that could not be read.
#[derive(Debug, Default)]
pub struct Segments {
    /// In the order of their names' parts, client and part as numbers ([`segment_key`]).
    pub segments: Vec<Segment>,
    /// Segments that could not be read (a file held by another program, a link that leads nowhere), by name.
    pub unreadable: Vec<(String, io::Error)>,
}

/// The segments of the journal of the project folder `project_dir`; none without a journal.
/// A line whose number an earlier one has (an append that failed after writing it whole, then
/// written again in the next part) is left out. A segment that cannot be read is listed apart;
/// an error only when the folder cannot be listed.
pub fn segments(fs: &dyn FileSystem, project_dir: &Path) -> io::Result<Segments> {
    let dir = project_dir.join(DIR);
    let entries = match fs.list(&dir) {
        Ok(entries) => entries,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Segments::default()),
        Err(e) => return Err(e),
    };
    let mut out = Segments::default();
    for entry in entries.into_iter().filter(|e| !e.stat.is_dir && Path::new(&e.name).extension().is_some_and(|x| x == SEGMENT_EXT)) {
        match fs.read(&entry.path) {
            Ok(bytes) => {
                let read = lines::lines(&bytes);
                out.segments.push(Segment { name: entry.name, lines: read.lines, error: read.error, max_seq: read.max_seq });
            }
            Err(e) => out.unreadable.push((entry.name, e)),
        }
    }
    out.segments.sort_by_cached_key(|s| segment_key(&s.name));
    let mut seen = HashSet::new();
    for segment in &mut out.segments {
        segment.lines.retain(|l| seen.insert(l.seq));
    }
    Ok(out)
}

/// The order of segment names: client, day, session and part, client and part as numbers;
/// a name of another form after them, by name.
pub fn segment_key(name: &str) -> (bool, u16, String, String, u32, String) {
    let parsed = || {
        let stem = name.strip_suffix(&format!(".{SEGMENT_EXT}"))?;
        let (client, rest) = stem.split_once('-')?;
        let (date, rest) = (rest.get(..10)?, rest.get(10..)?.strip_prefix('-')?);
        let (session, part) = match rest.split_once('-') {
            Some((session, part)) => (session, part.parse().ok()?),
            None => (rest, 0),
        };
        Some((false, client.parse().ok()?, date.to_string(), session.to_string(), part, String::new()))
    };
    parsed().unwrap_or_else(|| (true, 0, String::new(), String::new(), 0, name.to_string()))
}

/// The highest sequence number of the journal of `project_dir`: of its segments (every line
/// but a torn last one, lines that cannot be read in full included) and of
/// `journal/folded.json`; 0 without either. An error when a segment or the folder cannot be
/// read: the number is not known then, and a writer must not start (it would give numbers twice).
pub fn last_seq(fs: &dyn FileSystem, project_dir: &Path) -> io::Result<u64> {
    let folded = integrity::read_hashes(fs, project_dir).map_or(0, |f| f.seq);
    let mut found = segments(fs, project_dir)?;
    if let Some((name, e)) = found.unreadable.pop() {
        return Err(io::Error::new(e.kind(), format!("{name}: {e}")));
    }
    Ok(found.segments.iter().map(|s| s.max_seq).fold(folded, u64::max))
}

/// A new name of an editing session: 8 hexadecimal digits of `random`. The caller draws the
/// number: std has no entropy in the browser, where every page would draw the same.
pub fn new_session(random: u64) -> String {
    format!("{:08x}", random as u32)
}

/// Milliseconds since 1970 by the clock of the computer (not in the browser, whose std has no clock).
pub fn system_time_ms() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64)
}

/// The name of segment `part` of `session` of `client` on `date`.
pub fn segment_name(client: u16, date: &str, session: &str, part: u32) -> String {
    match part {
        0 => format!("{client}-{date}-{session}.{SEGMENT_EXT}"),
        n => format!("{client}-{date}-{session}-{n}.{SEGMENT_EXT}"),
    }
}

/// A line waiting to be appended.
struct Queued {
    seq: u64,
    /// The day of its segment, which names it with the part.
    date: String,
    part: u32,
    json: String,
}

/// The writing itself, without a thread or a clock.
struct Writer {
    sink: Box<dyn Sink>,
    client: u16,
    session: String,
    /// The part of the segments now written; a replacement and a failed append start the next.
    part: u32,
    /// The day of the segment now written: the day of its first line, later when a line has a
    /// later day, never earlier (a clock set back keeps it).
    day: String,
    /// Lines not yet appended, oldest first.
    queue: VecDeque<Queued>,
    /// Segments appended to since their last flush.
    unsynced: BTreeSet<String>,
    /// The highest sequence number appended.
    appended: u64,
    /// The errors of the last append and the last flush that failed, until one succeeds.
    write_error: Option<WriteError>,
    sync_error: Option<WriteError>,
    status: Arc<Mutex<Status>>,
}

impl Writer {
    fn push(&mut self, line: &Line) {
        if line.date() > self.day.as_str() {
            self.day = line.date().to_string();
        }
        self.queue.push_back(Queued { seq: line.seq, date: self.day.clone(), part: self.part, json: line.to_json() });
    }

    fn new_segment(&mut self) {
        self.part += 1;
    }

    fn segment(&self, q: &Queued) -> String {
        segment_name(self.client, &q.date, &self.session, q.part)
    }

    /// Appends the waiting lines in order, the lines of one segment at once. Stops at the
    /// first failure: those lines stay and go to the next part, as the failed segment may
    /// end in a part of a line (left as a torn last line). Returns whether all were written.
    fn write(&mut self) -> bool {
        while let Some(first) = self.queue.front() {
            let segment = self.segment(first);
            let run = self.queue.iter().take_while(|q| self.segment(q) == segment).count();
            let bytes: String = self.queue.iter().take(run).map(|q| q.json.as_str()).collect();
            match self.sink.append(&segment, bytes.as_bytes()) {
                Ok(()) => {
                    let last = self.queue.drain(..run).next_back().map_or(0, |q| q.seq);
                    self.appended = self.appended.max(last);
                    self.unsynced.insert(segment);
                    let written = self.appended;
                    self.report(|s| {
                        s.unwritten = s.unwritten.saturating_sub(run);
                        s.written = written;
                    });
                }
                Err(e) => {
                    self.part += 1;
                    let part = self.part;
                    self.queue.iter_mut().for_each(|q| q.part = part);
                    self.write_error = Some(WriteError::of(segment, e));
                    self.publish();
                    return false;
                }
            }
        }
        self.write_error = None;
        self.publish();
        true
    }

    /// Flushes the segments appended to since their last flush.
    fn sync(&mut self) -> bool {
        let segments: Vec<String> = self.unsynced.iter().cloned().collect();
        for segment in segments {
            if let Err(e) = self.sink.sync(&segment) {
                self.sync_error = Some(WriteError::of(segment, e));
                self.publish();
                return false;
            }
            self.unsynced.remove(&segment);
        }
        self.sync_error = None;
        let synced = self.appended;
        self.report(|s| s.synced = synced);
        self.publish();
        true
    }

    /// Puts the error of the writer into the status: an append that failed, else a flush.
    fn publish(&self) {
        let error = self.write_error.clone().or_else(|| self.sync_error.clone());
        self.report(|s| s.error = error);
    }

    fn report(&self, f: impl FnOnce(&mut Status)) {
        if let Ok(mut status) = self.status.lock() {
            f(&mut status);
        }
    }
}

enum Msg {
    Line(Box<Line>),
    NewSegment,
    /// Write and flush now, then answer.
    Flush(Sender<()>),
    Retry,
    Stop,
}

enum Mode {
    Thread { tx: Sender<Msg>, handle: Option<JoinHandle<()>> },
    Inline(Box<Writer>),
}

/// The journal of one editing session: hands every transaction to the writer.
pub struct Journal {
    client: u16,
    session: String,
    /// The sequence number of the last line handed to the writer.
    seq: u64,
    /// The time of a transaction that carries none, in milliseconds since 1970.
    clock: Box<dyn Fn() -> u64 + Send>,
    status: Arc<Mutex<Status>>,
    mode: Mode,
}

impl Journal {
    /// The journal of the project folder `project_dir` for `client`: a new session named by
    /// `random` ([`new_session`]) whose sequence numbers go on after those of the folder
    /// ([`last_seq`]), written by a thread. Refused when the numbers of the folder cannot be
    /// read in full (a segment held by another program): it would give numbers twice.
    pub fn open(fs: Fs, project_dir: &Path, client: u16, random: u64) -> io::Result<Journal> {
        let after = last_seq(&*fs, project_dir)?;
        Ok(Journal::start(FolderSink::new(fs, project_dir), client, &new_session(random), after, Timing::default()))
    }

    /// A journal written by a thread of its own to `sink`; its first line has the number
    /// `after + 1`. A transaction without a time gets the time of the computer ([`Journal::with_clock`]).
    pub fn start(sink: impl Sink, client: u16, session: &str, after: u64, timing: Timing) -> Journal {
        let (writer, status) = Journal::writer(Box::new(sink), client, session, after);
        let (tx, rx) = mpsc::channel();
        let handle = std::thread::Builder::new().name("journal".into()).spawn(move || run(writer, &rx, timing)).expect("the journal thread starts");
        Journal { client, session: session.to_string(), seq: after, clock: Box::new(system_time_ms), status, mode: Mode::Thread { tx, handle: Some(handle) } }
    }

    /// A journal written on the caller's thread, each line at once and flushed (no threads, as
    /// in the browser). `clock` gives the time of a transaction that carries none (the
    /// browser's clock: std has none there).
    pub fn inline(sink: impl Sink, client: u16, session: &str, after: u64, clock: impl Fn() -> u64 + Send + 'static) -> Journal {
        let (writer, status) = Journal::writer(Box::new(sink), client, session, after);
        Journal { client, session: session.to_string(), seq: after, clock: Box::new(clock), status, mode: Mode::Inline(Box::new(writer)) }
    }

    /// Takes the time of a transaction that carries none (`Txn::time_ms` 0) from `clock`.
    pub fn with_clock(mut self, clock: impl Fn() -> u64 + Send + 'static) -> Journal {
        self.clock = Box::new(clock);
        self
    }

    fn writer(sink: Box<dyn Sink>, client: u16, session: &str, after: u64) -> (Writer, Arc<Mutex<Status>>) {
        let status = Arc::new(Mutex::new(Status { written: after, synced: after, ..Status::default() }));
        let writer = Writer {
            sink,
            client,
            session: session.to_string(),
            part: 0,
            day: String::new(),
            queue: VecDeque::new(),
            unsynced: BTreeSet::new(),
            appended: after,
            write_error: None,
            sync_error: None,
            status: Arc::clone(&status),
        };
        (writer, status)
    }

    /// Hands `txn` to the writer as the next line and returns its sequence number. Never
    /// waits for the disk. A transaction without a time is written at the time of the clock.
    pub fn record(&mut self, txn: &Txn) -> u64 {
        self.seq += 1;
        let time = if txn.time_ms == 0 { (self.clock)() } else { txn.time_ms };
        let line = Line::at(self.seq, self.client, &self.session, txn, time);
        if let Ok(mut s) = self.status.lock() {
            s.unwritten += 1;
        }
        match &mut self.mode {
            Mode::Thread { tx, .. } => {
                if tx.send(Msg::Line(Box::new(line))).is_err() {
                    self.stopped();
                }
            }
            Mode::Inline(w) => {
                w.push(&line);
                if w.write() {
                    w.sync();
                }
            }
        }
        self.seq
    }

    /// Starts a new segment for the lines that follow (a replacement of the project); the numbers go on.
    pub fn new_segment(&mut self) {
        match &mut self.mode {
            Mode::Thread { tx, .. } => {
                if tx.send(Msg::NewSegment).is_err() {
                    self.stopped();
                }
            }
            Mode::Inline(w) => w.new_segment(),
        }
    }

    /// Writes the waiting lines and flushes them to the disk, waiting for it (close, fold;
    /// never per edit). The error if lines are still unwritten.
    pub fn flush(&mut self) -> Result<(), WriteError> {
        match &mut self.mode {
            Mode::Thread { tx, .. } => {
                let (ack, done) = mpsc::channel();
                if tx.send(Msg::Flush(ack)).is_err() || done.recv().is_err() {
                    self.stopped();
                }
            }
            Mode::Inline(w) => {
                if w.write() {
                    w.sync();
                }
            }
        }
        self.error().map_or(Ok(()), Err)
    }

    /// Asks the writer to try the waiting lines again now, without waiting for it.
    pub fn retry(&mut self) {
        match &mut self.mode {
            Mode::Thread { tx, .. } => _ = tx.send(Msg::Retry),
            Mode::Inline(w) => {
                if w.write() {
                    w.sync();
                }
            }
        }
    }

    /// The writer thread is gone (it panicked): the lines are not written.
    fn stopped(&self) {
        if let Ok(mut s) = self.status.lock() {
            s.error.get_or_insert(WriteError { segment: DIR.into(), error: None });
        }
    }

    pub fn status(&self) -> Status {
        self.status.lock().map(|s| s.clone()).unwrap_or_default()
    }

    /// Why lines wait to be written; none when all are.
    pub fn error(&self) -> Option<WriteError> {
        self.status().error
    }

    /// Lines could not be written: the editor takes no edits until they are.
    pub fn is_read_only(&self) -> bool {
        self.error().is_some()
    }

    /// The sequence number of the last line recorded.
    pub fn seq(&self) -> u64 {
        self.seq
    }

    pub fn session(&self) -> &str {
        &self.session
    }

    pub fn client(&self) -> u16 {
        self.client
    }
}

impl Drop for Journal {
    /// Writes and flushes what waits, once more, and ends the thread.
    fn drop(&mut self) {
        match &mut self.mode {
            Mode::Thread { tx, handle } => {
                _ = tx.send(Msg::Stop);
                if let Some(handle) = handle.take() {
                    _ = handle.join();
                }
            }
            Mode::Inline(w) => {
                if w.write() {
                    w.sync();
                }
            }
        }
    }
}

/// The writer thread: appends what arrives, flushes on time, retries what failed.
fn run(mut w: Writer, rx: &Receiver<Msg>, timing: Timing) {
    let (mut sync_at, mut retry_at): (Option<Instant>, Option<Instant>) = (None, None);
    loop {
        let wake = [sync_at, retry_at].into_iter().flatten().min();
        let first = match wake {
            Some(at) => rx.recv_timeout(at.saturating_duration_since(Instant::now())),
            None => rx.recv().map_err(|_| RecvTimeoutError::Disconnected),
        };
        let (mut acks, mut stop, mut lines, mut until) = (Vec::new(), false, false, None);
        let mut next = Some(first);
        while let Some(msg) = next.take() {
            match msg {
                Ok(Msg::Line(line)) => {
                    w.push(&line);
                    lines = true;
                }
                Ok(Msg::NewSegment) => w.new_segment(),
                Ok(Msg::Flush(ack)) => acks.push(ack),
                Ok(Msg::Retry) | Err(RecvTimeoutError::Timeout) => {}
                Ok(Msg::Stop) | Err(RecvTimeoutError::Disconnected) => stop = true,
            }
            // Lines that arrive within a few milliseconds of a first one go with it.
            if lines && !stop && acks.is_empty() {
                let until = *until.get_or_insert_with(|| Instant::now() + timing.batch);
                match rx.recv_timeout(until.saturating_duration_since(Instant::now())) {
                    Err(RecvTimeoutError::Timeout) => {}
                    msg => next = Some(msg),
                }
            }
        }
        let now = Instant::now();
        let before = w.appended;
        retry_at = (!w.queue.is_empty() && !w.write()).then(|| now + timing.retry);
        if w.appended > before && sync_at.is_none() {
            sync_at = Some(now + timing.sync);
        }
        if !acks.is_empty() || stop || sync_at.is_some_and(|at| at <= now) {
            sync_at = (!w.sync()).then(|| now + timing.retry);
        }
        acks.into_iter().for_each(|ack| _ = ack.send(()));
        if stop {
            return;
        }
    }
}

#[cfg(test)]
mod tests;
