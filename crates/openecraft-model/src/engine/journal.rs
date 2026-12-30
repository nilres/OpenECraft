//! The lines of the operation journal (roadmap 3.26, `docs/roadmap/plans/3-26-operation-journal.md`):
//! one transaction per line, JSON, with the sequence number of the writer, the client and the
//! editing session. Ops that hold whole top-level fields ([`Op::Rebase`],
//! [`TypedOp::is_whole_objects`]) are written as the names of the fields they changed only.
//! The writer that appends them is `openecraft_core::store::journal`.

use serde::de::{DeserializeOwned, IgnoredAny};
use serde::{Deserialize, Serialize};

use super::object::TypedOp;
use super::op::Op;
use super::txn::{Origin, Txn};

/// The version of the line format (`v`) this version writes. Version 2 gives a device row op the
/// id of its device beside the tag (roadmap 2.2b PR 5, `TypedOp::Device`); version 1 has the tag only.
pub const VERSION: u32 = 2;

/// The newest version of the line format this version reads; a line of a newer one is refused
/// (an error when read). Version 2 may also name a device by its id where version 1 has its tag
/// (`object::device_key`).
pub const READ_VERSION: u32 = 2;

/// One transaction of the journal.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Line {
    pub v: u32,
    /// The writer's own sequence number, never restarted (not the undo log's number).
    pub seq: u64,
    /// The client number of the working copy (`Project::client`).
    pub client: String,
    /// The editing session that wrote the line.
    pub session: String,
    /// UTC, `2026-12-03T14:05:09.120Z`.
    pub time: String,
    pub front_end: Origin,
    /// Who made the change: the identity of the editor or `--author` of the command line
    /// (roadmap 3.15). Left out when empty: lines written before it read, readers before it skip it.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub author: String,
    pub command: String,
    /// Left out for a step of no operation kind of a plugin (roadmap 2.47), as `author` when empty.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub operation: Option<super::Operation>,
    /// The name of a transaction a program sent to the host, or may send ([`Txn::sent`]): one sent
    /// again is known by it. Left out when empty, as `author`.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub sent: String,
    pub ops: Vec<LineOp>,
}

/// An op of a line: a typed op with its values, or the names of the whole fields an op set.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LineOp {
    Typed(TypedOp),
    ReplaceProject,
    /// The top-level fields an op set whole, without their values (a fold writes their files).
    Fields(Vec<String>),
}

impl LineOp {
    pub fn of(op: &Op) -> LineOp {
        match op {
            Op::Typed(t @ TypedOp::SetField { after, .. }) if t.is_whole_objects() => LineOp::Fields(vec![after.name().to_string()]),
            Op::Typed(t) => LineOp::Typed(t.clone()),
            Op::Rebase(patch) => LineOp::Fields(patch.changes.iter().map(|c| c.field().to_string()).collect()),
            Op::ReplaceProject => LineOp::ReplaceProject,
        }
    }
}

/// `value` as JSON that [`read_json`] gives back: with a number too large for its field where it holds one that is not
/// finite, which JSON has no form for. An error when it would not come back.
pub fn to_json<T: Serialize + DeserializeOwned>(value: &T) -> Result<String, String> {
    let plain = |value: &T| serde_json::to_string(value).map_err(|e| e.to_string());
    let text = plain(value)?;
    let Some(odd) = crate::finite::json_with_odd(value) else {
        return crate::finite::first_not_finite(value).map_or(Ok(text), Err);
    };
    let odd = odd.to_string();
    let back: T = read_json(odd.as_bytes()).map_err(|e| e.to_string())?;
    if plain(&back)? == text { Ok(odd) } else { Err("it does not read back as written".into()) }
}

/// Reads what [`to_json`] or [`Line::encode`] wrote.
pub fn read_json<T: DeserializeOwned>(text: &[u8]) -> Result<T, serde_json::Error> {
    crate::finite::read_with_odd(text)
}

impl Line {
    /// Whether the line only names what an op set whole ([`LineOp::Fields`]): a replay does not have it.
    pub fn lacks_values(&self) -> bool {
        self.ops.iter().any(|op| !matches!(op, LineOp::Typed(_)))
    }

    /// The line of `txn` with the sequence number `seq`, written by `client` in `session` at
    /// the time `time_ms` (milliseconds since 1970, UTC).
    pub fn at(seq: u64, client: u16, session: &str, txn: &Txn, time_ms: u64) -> Line {
        Line {
            v: VERSION,
            seq,
            client: client.to_string(),
            session: session.to_string(),
            time: utc_time(time_ms),
            front_end: txn.origin,
            author: String::new(),
            command: txn.command.clone(),
            operation: txn.operation.clone(),
            sent: txn.sent.clone(),
            ops: txn.ops.iter().map(LineOp::of).collect(),
        }
    }

    /// The line as JSON with its newline. Panics for an op with a page whose drawing cannot be
    /// read: what is written goes through [`Line::encode`].
    pub fn to_json(&self) -> String {
        let json = self.json().expect("a line is plain data");
        if crate::finite::holds_null(&json) { self.with_odd(&json).unwrap_or(json) } else { json }
    }

    /// The line with numbers too large for their fields where they are not finite (`null` in `json`), which [`Line::read`]
    /// takes as infinite: the change of an object that holds one from its file is not lost with the program. None without
    /// one, or when it would not come back (a field wider than an `f32`). Older builds tell of a line they cannot read.
    fn with_odd(&self, json: &str) -> Option<String> {
        // One a step brings is refused here as by the engine; an undo gives back what was there.
        let typed = || self.ops.iter().filter_map(|op| if let LineOp::Typed(op) = op { Some(op) } else { None });
        if !matches!(self.command.as_str(), "undo" | "redo") && super::ctx::not_finite(typed()).is_some() {
            return None;
        }
        let text = crate::finite::json_with_odd(self)?.to_string() + "\n";
        let back = Line::read(text.as_bytes()).ok()?;
        (back.json().as_deref() == Ok(json)).then_some(text)
    }

    /// A line as [`Line::encode`] writes it.
    pub fn read(text: &[u8]) -> Result<Line, serde_json::Error> {
        read_json(text)
    }

    fn json(&self) -> Result<String, String> {
        serde_json::to_string(self).map(|json| json + "\n").map_err(|e| e.to_string())
    }

    /// [`Line::to_json`], or an error when the text would not read back to the same text:
    /// JSON has no numbers that are not finite (written as `null`), so a line holding one in
    /// a number field is written with one too large for it ([`Line::read`]) where the object held it before, and refused otherwise; so is one with a page whose drawing cannot be read
    /// (`Page::graphics_checked`).
    pub fn encode(&self) -> Result<String, String> {
        let json = self.json()?;
        let why = match serde_json::from_str::<Line>(&json) {
            Ok(back) if back.json().as_ref() == Ok(&json) => return Ok(json),
            Ok(_) => format!("line {} does not read back as written", self.seq),
            Err(e) => format!("line {} does not read back: {e}", self.seq),
        };
        self.with_odd(&json).ok_or(why)
    }

    /// [`Line::encode`] without the content of embedded files, and whether the line has any: such a line is large, and as
    /// their content is text, which always reads back, [`Line::to_json`] does not fail for one that passed here.
    pub fn encode_beside_files(&self) -> Result<(String, bool), String> {
        let files = std::rc::Rc::new(std::cell::Cell::new(false));
        let seen = files.clone();
        let left_out = move |d: &crate::model::document::Document| {
            seen.set(seen.get() || !d.data.is_empty());
            Some(String::new())
        };
        let json = crate::model::document::with_writer(Box::new(left_out), || self.encode())?;
        Ok((json, files.get()))
    }

    /// The line naming `author` as who made it.
    pub fn by(mut self, author: &str) -> Line {
        self.author = author.to_string();
        self
    }

    /// The day of the line, `YYYY-MM-DD` (UTC).
    pub fn date(&self) -> &str {
        self.time.get(..10).unwrap_or(&self.time)
    }
}

/// `2026-12-03T14:05:09.120Z` of milliseconds since 1970 (UTC).
pub fn utc_time(ms: u64) -> String {
    let secs = ms / 1000;
    let day = secs % 86_400;
    format!("{}T{:02}:{:02}:{:02}.{:03}Z", openecraft_parts::date_from_unix(secs), day / 3600, day % 3600 / 60, day % 60, ms % 1000)
}

/// A line of a segment that cannot be read: its number (from 1) and why.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LineError {
    pub line: usize,
    pub message: String,
}

/// What a segment holds.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Read {
    /// The lines that can be read, in the order of the segment.
    pub lines: Vec<Line>,
    /// The first line that cannot be read, before a torn last line.
    pub error: Option<LineError>,
    /// The highest sequence number of every line but a torn last one, lines that cannot be
    /// read in full included (a newer format, an op this version does not know): a writer
    /// goes on after it, so that no number is given twice.
    pub max_seq: u64,
}

/// The lines of a segment. Only a last line without its newline, or one that is not JSON,
/// is from a crash and is left out without an error; any other line that cannot be read
/// (not JSON before the end, a newer format, an unknown op) is the error. Empty lines are
/// skipped. A line is parsed once; only one that cannot be read is looked at again for its
/// number and version.
pub fn lines(bytes: &[u8]) -> Read {
    let mut read = Read::default();
    for (n, text, is_last) in complete(bytes) {
        let message = match Line::read(text) {
            Ok(line) => {
                read.max_seq = read.max_seq.max(line.seq);
                if line.v <= READ_VERSION {
                    read.lines.push(line);
                    continue;
                }
                newer(line.v)
            }
            Err(e) => match serde_json::from_slice::<Head>(text) {
                Ok(head) => {
                    read.max_seq = read.max_seq.max(head.seq.unwrap_or(0));
                    head.v.filter(|v| *v > READ_VERSION).map_or_else(|| e.to_string(), newer)
                }
                Err(_) if is_last && serde_json::from_slice::<IgnoredAny>(text).is_err() => break,
                Err(_) => e.to_string(),
            },
        };
        read.error.get_or_insert(LineError { line: n, message });
    }
    read
}

/// The highest sequence number of a segment as [`lines`] counts it, without reading the ops.
pub fn max_seq(bytes: &[u8]) -> u64 {
    complete(bytes).filter_map(|(_, text, _)| serde_json::from_slice::<Head>(text).ok()?.seq).max().unwrap_or(0)
}

/// The number and version of a line, whatever else it holds.
#[derive(Deserialize)]
struct Head {
    #[serde(default)]
    seq: Option<u64>,
    #[serde(default)]
    v: Option<u32>,
}

fn newer(v: u32) -> String {
    format!("line format {v} is newer than {READ_VERSION}")
}

/// The lines of a segment that are not empty and have their newline: number (from 1), text
/// without the line end, and whether it is the last of them.
fn complete(bytes: &[u8]) -> impl Iterator<Item = (usize, &[u8], bool)> {
    // A last piece without its newline was not finished: torn.
    let done = bytes.iter().rposition(|b| *b == b'\n').map_or(0, |n| n + 1);
    let parts: Vec<(usize, &[u8])> = bytes[..done]
        .split(|b| *b == b'\n')
        .enumerate()
        .map(|(i, p)| (i + 1, p.strip_suffix(b"\r").unwrap_or(p)))
        .filter(|(_, p)| !p.iter().all(u8::is_ascii_whitespace))
        .collect();
    let count = parts.len();
    parts.into_iter().enumerate().map(move |(i, (n, p))| (n, p, i + 1 == count))
}

#[cfg(test)]
mod tests;
