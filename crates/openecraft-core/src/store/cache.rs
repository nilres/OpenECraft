//! The open cache of a project folder (plan 3.27, section 2): `.cache/open.bin`, the project
//! as its files gave it, in sections (`storage::sections`), with the stamps of the files it
//! was read from. An open whose files all hold their stamps decodes the sections on all
//! threads instead of reading and converting every file; any other reads the files.
//!
//! ```text
//! OECOPEN\0                magic
//! hash                     keyed BLAKE3 of everything after it (32 bytes)
//! header length, header    JSON: cache format, program version, build ID, layouts,
//!                          model format, codec, canonical folder path, parts and lengths
//! parts                    the files (stamps, SHA-256 hashes, embedded files named),
//!                          then the sections
//! ```
//!
//! - A miss is never an error: another format, version, build ID, layout, codec or folder,
//!   a hash that does not match (a cache damaged, cut short, or written by another user:
//!   the hash is keyed by a secret of the user), or a section that does not decode reads
//!   the files and writes the cache anew. The folder's `.gitignore` lists `.cache/`, and
//!   archives and backups leave it out.
//! - Written through the file system layer, a temporary file and a rename; never by a
//!   read-only open. A build without a build ID writes and reads none ([`build_id`]).
//! - Not in the cache: the graphics of the pages (their files are read with the sections)
//!   and the embedded files (read from `documents/`).
//!
//! shortcut: written synchronously after an open from files and after a save; in the background at most once a minute is PR 4
//! shortcut: one changed file reads every file; patching its section alone is PR 3

use crate::fsys::FileSystem;
use crate::model::{Project, FORMAT as MODEL_FORMAT};
use crate::storage::sections::{self, Codec};
use crate::storage::stamps::{self, Table};
use crate::storage::{self, graphics, EMBEDDED};
use crate::working_copy;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::path::Path;
use std::time::SystemTime;

/// The folder of the caches in a project folder.
pub const DIR: &str = ".cache";
/// The open cache in a project folder.
pub const FILE: &str = ".cache/open.bin";
const MAGIC: &[u8; 8] = b"OECOPEN\0";
/// Version of the layout of the cache file: a cache of another one is a miss.
pub const FORMAT: u32 = 1;
/// The codec this build writes.
pub const CODEC: Codec = Codec::MessagePack;
/// The context of the key derived from the user's secret (BLAKE3 `derive_key`).
const KEY_CONTEXT: &str = "OpenECraft 2026-12-07 open cache key";
const HASH_LEN: usize = 32;
/// The part of the files the sections came from.
const FILES_PART: &str = "files";

/// What tells this build from others that may read the model another way: the variable
/// `OPENECRAFT_BUILD_ID` of the build (CI and the Docker builds set the commit), else in a
/// release build the program version; a debug build without one has none and keeps no
/// cache.
pub fn build_id() -> Option<&'static str> {
    match option_env!("OPENECRAFT_BUILD_ID") {
        Some(id) if !id.trim().is_empty() => Some(id),
        _ if cfg!(debug_assertions) => None,
        _ => Some(env!("CARGO_PKG_VERSION")),
    }
}

/// Who a cache is for: the key of its hash, from a secret of the user, and the build.
#[derive(Clone)]
pub struct Context {
    key: [u8; 32],
    build: String,
}

impl fmt::Debug for Context {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Context").field("build", &self.build).finish_non_exhaustive()
    }
}

impl Context {
    /// The context of the user with `secret` and the build `build`.
    pub fn new(secret: &[u8], build: &str) -> Context {
        Context { key: blake3::derive_key(KEY_CONTEXT, secret), build: build.to_string() }
    }

    /// The context of this build and the user of the computer's record
    /// (`working_copy::Installed::secret`); none without a build ID or a kept record.
    pub fn installed() -> Option<Context> {
        let build = build_id()?;
        let secret = working_copy::with_installed(|record| record.secret().map(str::to_string)).flatten()?;
        Some(Context::new(secret.as_bytes(), build))
    }
}

#[derive(Debug, PartialEq, Serialize, Deserialize)]
struct Header {
    format: u32,
    version: String,
    build: String,
    layout: u32,
    folder_layout: u32,
    model_format: u32,
    codec: Codec,
    folder: String,
    parts: Vec<(String, u64)>,
}

/// The files of the folder the sections came from.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Files {
    /// The stamps of the files read, by path in the folder (`documents/` by name: no hash).
    pub stamps: Table,
    /// Their SHA-256 hashes, for the record of the builds before BLAKE3.
    pub sha256: BTreeMap<String, String>,
    /// The embedded files the sections name (`files/<hash>.<ext>`).
    pub documents: BTreeSet<String>,
}

/// A cache read and checked: its header fits this build, the folder and the user.
pub struct Cached {
    pub files: Files,
    codec: Codec,
    bytes: Vec<u8>,
    /// The sections: name and place in `bytes`.
    sections: Vec<(String, std::ops::Range<usize>)>,
}

/// The canonical path of the folder `dir`, as the header names it.
fn folder_name(fs: &dyn FileSystem, dir: &Path) -> String {
    fs.canonicalize(dir).unwrap_or_else(|_| dir.to_path_buf()).display().to_string()
}

/// Reads the cache of the folder `dir` of the folder layout `folder_layout`; the error says
/// why it does not fit (a miss, never shown).
pub fn read(fs: &dyn FileSystem, dir: &Path, ctx: &Context, folder_layout: u32) -> Result<Cached, String> {
    let bytes = fs.read(&dir.join(FILE)).map_err(|e| e.to_string())?;
    let start = MAGIC.len() + HASH_LEN;
    if bytes.len() < start + 4 || !bytes.starts_with(MAGIC) {
        return Err("no open cache".into());
    }
    if blake3::keyed_hash(&ctx.key, &bytes[start..]).as_bytes() != &bytes[MAGIC.len()..start] {
        return Err("the hash does not match".into());
    }
    let len = u32::from_le_bytes(bytes[start..start + 4].try_into().unwrap_or_default()) as usize;
    let at = start + 4;
    let header: Header = bytes.get(at..at + len).ok_or("cut short").and_then(|h| serde_json::from_slice(h).map_err(|_| "no header"))?;
    let expected = Header { parts: header.parts.clone(), codec: header.codec, ..header_of(fs, dir, ctx, folder_layout) };
    if header != expected {
        return Err(format!("written for another build, layout or folder: {header:?}"));
    }
    let mut parts = Vec::new();
    let mut from = at + len;
    for (name, len) in &header.parts {
        let to = usize::try_from(*len).ok().and_then(|len| from.checked_add(len)).filter(|to| *to <= bytes.len()).ok_or("cut short")?;
        parts.push((name.clone(), from..to));
        from = to;
    }
    if from != bytes.len() {
        return Err("longer than its parts".into());
    }
    let mut parts = parts.into_iter();
    let files = match parts.next() {
        Some((name, range)) if name == FILES_PART => header.codec.decode::<Files>(&bytes[range])?,
        _ => return Err("no files".into()),
    };
    Ok(Cached { files, codec: header.codec, bytes, sections: parts.collect() })
}

/// The header of a cache of the folder `dir` written now, without its parts.
fn header_of(fs: &dyn FileSystem, dir: &Path, ctx: &Context, folder_layout: u32) -> Header {
    Header {
        format: FORMAT,
        version: env!("CARGO_PKG_VERSION").into(),
        build: ctx.build.clone(),
        layout: storage::LAYOUT,
        folder_layout,
        model_format: MODEL_FORMAT,
        codec: CODEC,
        folder: folder_name(fs, dir),
        parts: Vec::new(),
    }
}

impl Cached {
    /// The project of the sections with the graphics files of its pages and the embedded
    /// files it names, read from the folder `dir`: a graphics file must hold the hash of its
    /// stamp. Also gives the embedded files read (`documents/<name>`).
    pub fn project(&self, fs: &dyn FileSystem, dir: &Path) -> Result<(Project, BTreeSet<String>), String> {
        let sections: Vec<(&str, &[u8])> = self.sections.iter().map(|(name, range)| (name.as_str(), &self.bytes[range.clone()])).collect();
        let drawn: Vec<(String, String)> = sections
            .iter()
            .filter(|(name, _)| *name != sections::REST)
            .map(|(name, _)| (name.to_string(), format!("{}{}", name.strip_suffix(".json").unwrap_or(name), graphics::EXT)))
            .filter(|(_, file)| self.files.stamps.contains_key(file))
            .collect();
        let read = crate::parallel::par_map(&drawn, |(page, file)| -> Result<(String, Vec<u8>), String> {
            let content = fs.read(&dir.join(file)).map_err(|e| e.to_string())?;
            if self.files.stamps.get(file).is_none_or(|stamp| stamp.hash != stamps::hash(&content)) {
                return Err(format!("{file} changed"));
            }
            Ok((page.clone(), content))
        });
        let drawn: BTreeMap<String, Vec<u8>> = read.into_iter().collect::<Result<_, _>>()?;
        let mut named = self.files.documents.clone();
        for content in drawn.values() {
            named.extend(sections::named_documents(content));
        }
        let mut documents = BTreeMap::new();
        for path in &named {
            let name = path.strip_prefix(EMBEDDED).unwrap_or(path);
            let content = fs.read(&dir.join(super::layout::DOCUMENTS).join(name)).map_err(|e| e.to_string())?;
            documents.insert(path.clone(), content);
        }
        let project = sections::decode(&sections, self.codec, &drawn, &documents)?;
        Ok((project, named.iter().map(|path| path.strip_prefix(EMBEDDED).unwrap_or(path).to_string()).collect()))
    }
}

/// Writes the cache of `prj`, read from the files `files` of the folder `dir` (stamps and
/// SHA-256 hashes; the embedded files are added), through a temporary file and a rename.
/// Returns whether it was written: a project whose pages share an id has none.
pub fn write(fs: &dyn FileSystem, dir: &Path, ctx: &Context, folder_layout: u32, prj: &mut Project, files: Files) -> Result<bool, String> {
    let Some(encoded) = sections::encode(prj, CODEC)? else { return Ok(false) };
    let files = Files { documents: encoded.documents, ..files };
    let mut parts = vec![(FILES_PART.to_string(), CODEC.encode(&files)?)];
    parts.extend(encoded.sections);
    let header = Header { parts: parts.iter().map(|(name, bytes)| (name.clone(), bytes.len() as u64)).collect(), ..header_of(fs, dir, ctx, folder_layout) };
    let header = serde_json::to_vec(&header).map_err(|e| e.to_string())?;
    let mut body = Vec::with_capacity(4 + header.len() + parts.iter().map(|(_, b)| b.len()).sum::<usize>());
    body.extend_from_slice(&u32::try_from(header.len()).map_err(|e| e.to_string())?.to_le_bytes());
    body.extend_from_slice(&header);
    for (_, bytes) in &parts {
        body.extend_from_slice(bytes);
    }
    let mut out = Vec::with_capacity(MAGIC.len() + HASH_LEN + body.len());
    out.extend_from_slice(MAGIC);
    out.extend_from_slice(blake3::keyed_hash(&ctx.key, &body).as_bytes());
    out.extend_from_slice(&body);
    let path = dir.join(FILE);
    fs.create_dir_all(&dir.join(DIR)).map_err(|e| e.to_string())?;
    fs.write_atomic(&path, &out).map_err(|e| e.to_string())?;
    Ok(true)
}

/// The time of the file system now in the folder `dir` (`stamps::now` in `.cache/`, which
/// git ignores): taken by an open that will write the cache, before it lists the files.
pub fn clock(fs: &dyn FileSystem, dir: &Path) -> Option<SystemTime> {
    let cache = dir.join(DIR);
    fs.create_dir_all(&cache).ok()?;
    stamps::now(fs, &cache)
}

/// Says what the cache did when `OPENECRAFT_CACHE_LOG` is set (on the error output).
pub fn log(dir: &Path, what: &str) {
    if std::env::var_os("OPENECRAFT_CACHE_LOG").is_some() {
        eprintln!("open cache of {}: {what}", dir.display());
    }
}

#[cfg(test)]
mod tests;
