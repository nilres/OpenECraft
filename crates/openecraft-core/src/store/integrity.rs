//! Integrity of a project folder (roadmap 3.17a): the hashes of its files as this app
//! last wrote them, a check on open of the files that differ from them (a merge that
//! left both versions in a file, JSON that does not parse) and one daily backup,
//! `backup.oecz`, kept for seven days when it was taken at an upgrade.
//! The hashes live in `journal/folded.json`, which the operation journal (roadmap 3.26)
//! takes over; like the journal they stay out of git, so two branches never conflict
//! on them. They are BLAKE3 (`storage::stamps`); the SHA-256 hashes of the builds before
//! stay beside them, so that such a build still finds only the files really changed.

use crate::archive;
use crate::fsys::FileSystem;
use openecraft_i18n::tr_fmt;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::Path;

/// The hashes of the files as this app last wrote them, in the folder: a file that differs
/// is listed on every open until this app writes the folder again.
pub const HASHES: &str = "journal/folded.json";
/// The daily backup in the folder.
pub const BACKUP: &str = "backup.oecz";
/// How long a backup taken at an upgrade is kept.
pub const KEEP_DAYS: u64 = 7;

/// The content of [`HASHES`]: hash by path in the folder.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Folded {
    /// SHA-256, the hashes of the builds before BLAKE3, which read only these.
    /// shortcut: kept until the first release after the operation journal (plan 3.27, question 8)
    pub hashes: BTreeMap<String, String>,
    /// BLAKE3 (`storage::stamps::hash`); none in a record of a build before.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub blake3: BTreeMap<String, String>,
}

/// The hashes recorded in the folder, if any.
pub fn read_hashes(fs: &dyn FileSystem, dir: &Path) -> Option<Folded> {
    let bytes = fs.read(&dir.join(HASHES)).ok()?;
    serde_json::from_slice::<Folded>(&bytes).ok()
}

/// The JSON of [`HASHES`] for the files `seen` (files known by name only, without a hash,
/// left out).
pub fn hashes_json(seen: &Folded) -> String {
    hashes_json_of(&seen.hashes, &seen.blake3)
}

/// [`hashes_json`] of the hashes `sha256` and `blake3` as they are held (each in the order of its
/// paths, as a map holds them), without a copy of them: the same bytes, written as they come.
pub fn hashes_json_of<'a>(sha256: impl IntoIterator<Item = (&'a String, &'a String)>, blake3: impl IntoIterator<Item = (&'a String, &'a String)>) -> String {
    let known = |(_, hash): &(&'a String, &'a String)| !hash.is_empty();
    let mut out = Vec::with_capacity(1 << 16);
    out.extend_from_slice(b"{\n  \"hashes\": ");
    write_hashes(&mut out, sha256.into_iter().filter(known));
    // The field of the BLAKE3 hashes only with one of them (`Folded`).
    let mut blake3 = blake3.into_iter().filter(known).peekable();
    if blake3.peek().is_some() {
        out.extend_from_slice(b",\n  \"blake3\": ");
        write_hashes(&mut out, blake3);
    }
    out.extend_from_slice(b"\n}\n");
    String::from_utf8(out).unwrap_or_default()
}

/// A map of the record as `serde_json::to_string_pretty` writes it at the second level.
fn write_hashes<'a>(out: &mut Vec<u8>, hashes: impl Iterator<Item = (&'a String, &'a String)>) {
    let mut any = false;
    for (path, hash) in hashes {
        out.extend_from_slice(if any { b",\n    " } else { b"{\n    " });
        any = true;
        let _ = serde_json::to_writer(&mut *out, path);
        out.extend_from_slice(b": ");
        let _ = serde_json::to_writer(&mut *out, hash);
    }
    out.extend_from_slice(if any { b"\n  }" } else { b"{}" });
}

/// The files of `read` whose hash is not the recorded one, and recorded files that are
/// gone; nothing without a record (a folder no version with these checks wrote). Compared
/// by BLAKE3, or by SHA-256 when a build before BLAKE3 wrote the record.
pub fn changed(recorded: Option<&Folded>, read: &Folded) -> Vec<String> {
    let Some(recorded) = recorded else { return Vec::new() };
    let (recorded, read) = if recorded.blake3.is_empty() { (&recorded.hashes, &read.hashes) } else { (&recorded.blake3, &read.blake3) };
    let read: BTreeMap<_, _> = read.iter().filter(|(_, h)| !h.is_empty()).collect();
    let mut changed: Vec<String> = read.iter().filter(|(p, h)| recorded.get(p.as_str()) != Some(**h)).map(|(p, _)| p.to_string()).collect();
    changed.extend(recorded.keys().filter(|p| !read.contains_key(p)).cloned());
    changed.sort();
    changed
}

/// A line git writes where it merged a file as text and both versions stayed in it.
fn conflict_marker(line: &str) -> bool {
    let line = line.trim_end_matches('\r');
    ["<<<<<<<", "|||||||", ">>>>>>>"].iter().any(|m| line.strip_prefix(m).is_some_and(|rest| rest.is_empty() || rest.starts_with(' '))) || line == "======="
}

/// Checks one file of the folder for the conflict markers of a merge; the error names
/// the file (`rel`, its path in the folder).
pub fn check_markers(rel: &str, content: &[u8]) -> Result<(), String> {
    if String::from_utf8_lossy(content).lines().any(conflict_marker) {
        if crate::storage::merge::client_file(rel) {
            return Err(crate::storage::merge::client_conflict(rel));
        }
        return Err(tr_fmt!("{} holds both sides of a merge conflict: resolve the conflict in git, then open the project again", rel));
    }
    Ok(())
}

/// Checks one JSON file of the folder: no conflict markers of a merge, and JSON that
/// parses. The error names the file (`rel`, its path in the folder).
pub fn check_file(rel: &str, content: &[u8]) -> Result<(), String> {
    check_markers(rel, content)?;
    serde_json::from_slice::<serde::de::IgnoredAny>(content).map_err(|e| tr_fmt!("{} is damaged: {}", rel, e))?;
    Ok(())
}

/// Whether a backup is to be written now (`Some(true)`: taken at an upgrade, kept for
/// [`KEEP_DAYS`]): none yet, one written by another version of the app (an upgrade or a
/// step back), or one from before `today`; a backup held after an upgrade is kept until
/// its date. `unrecorded`: the folder has no [`HASHES`], so a version without these
/// backups wrote it last and the first backup is one of an upgrade too. A backup dated
/// after `today` (a clock set wrong) is replaced. `today` and the dates are `YYYY-MM-DD`.
pub fn backup_due(existing: Option<&archive::Manifest>, today: &str, generator: &str, unrecorded: bool) -> Option<bool> {
    let Some(old) = existing else { return Some(unrecorded) };
    if old.archived.as_str() > today {
        return Some(false);
    }
    // A held backup stays its week whoever writes the folder meanwhile (a step back to
    // the older version, a colleague with another one).
    if !old.keep_until.is_empty() && today < old.keep_until.as_str() {
        return None;
    }
    if old.generator != generator {
        return Some(true);
    }
    (old.archived.as_str() < today).then_some(false)
}

/// An error of opening the folder `dir`, with the date of its daily backup when there is one.
pub fn with_backup(fs: &dyn FileSystem, dir: &Path, error: String) -> String {
    let backup = fs.read(&dir.join(BACKUP)).ok().and_then(|b| archive::manifest(&b).ok());
    match backup {
        Some(m) => format!("{error}\n{}", tr_fmt!("The project folder holds a backup of {}: {}", m.archived, BACKUP)),
        None => error,
    }
}

/// The generator of the archives of this version.
pub fn generator() -> String {
    format!("OpenECraft {}", env!("CARGO_PKG_VERSION"))
}

#[cfg(test)]
mod tests;
