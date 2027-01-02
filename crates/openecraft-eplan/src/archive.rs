//! The files of a project: a backup (`.zw1`, 7-Zip) or a ZIP archive of the project folder.

use openecraft_i18n::{tr, tr_fmt};
use crate::eod::Table;
use crate::pxf::{self, Export};
use sevenz_rust2::{ArchiveReader, Password};
use std::collections::{BTreeMap, BTreeSet};
use std::io::{Cursor, Read};

/// Most an archive may unpack to (all files together): more is refused rather than running out of memory.
const MAX_UNPACKED: u64 = 4 << 30;
/// Most files of an archive.
const MAX_FILES: usize = 50_000;

/// The files below their lower-case paths with `/`.
#[derive(Clone, Debug, Default)]
pub struct Files {
    all: BTreeMap<String, Vec<u8>>,
    /// The tables of an export of the project (`.epj`) with its symbol libraries, and the folder of these.
    export: Option<(String, Export)>,
}

impl Files {
    /// Unpacks the archive.
    pub fn read(bytes: &[u8]) -> Result<Files, String> {
        Files::read_with_limit(bytes, MAX_UNPACKED)
    }

    fn read_with_limit(bytes: &[u8], limit: u64) -> Result<Files, String> {
        if bytes.starts_with(b"PK\x03\x04") {
            let files = openecraft_core::zip::read_zip(bytes).map_err(|e| tr_fmt!("not a readable archive: {}", e))?;
            let files: Vec<_> = files.into_iter().filter(|(name, _)| !name.ends_with(['/', '\\'])).collect();
            let whole = match parts(&files)? {
                Some(whole) => Some(whole),
                None => backup(&files)?,
            };
            return match whole {
                Some(whole) => Files::read_with_limit(&whole, limit),
                None => files.into_iter().collect::<Files>().with_export(),
            };
        }
        if let Some(length) = stated_length(bytes).filter(|&l| l > bytes.len() as u64) {
            return Err(tr_fmt!("the backup is not complete: {} of {} bytes; put all of its parts (.000.zw1, .001.zw1 …) into one ZIP file", bytes.len(), length));
        }
        let mut reader = ArchiveReader::new(Cursor::new(bytes), Password::empty()).map_err(|e| tr_fmt!("not a readable archive: {}", e))?;
        let files = &reader.archive().files;
        // The sizes the archive states, before anything is unpacked.
        if files.len() > MAX_FILES || files.iter().try_fold(0u64, |sum, f| sum.checked_add(f.size())).is_none_or(|sum| sum > limit) {
            return Err(tr("the archive is too large").into());
        }
        let (mut out, mut left) = (Vec::new(), limit);
        reader
            .for_each_entries(|entry, data| {
                if entry.is_directory() {
                    return Ok(true);
                }
                let mut content = Vec::new();
                let n = data.take(left + 1).read_to_end(&mut content)? as u64;
                if n > left {
                    return Err(std::io::Error::other(tr("the archive is too large")).into());
                }
                left -= n;
                out.push((entry.name().to_string(), content));
                Ok(true)
            })
            .map_err(|e| tr_fmt!("not a readable archive: {}", e))?;
        Ok(out.into_iter().collect())
    }

    /// Reads the export of a project that stands beside symbol libraries, unless there are tables of the project.
    fn with_export(mut self) -> Result<Files, String> {
        let exports: Vec<&String> = self.all.keys().filter(|p| p.ends_with(".epj")).collect();
        if exports.is_empty() || self.paths().any(|p| p.ends_with("function.eod")) {
            return Ok(self);
        }
        let [path] = exports[..] else {
            return Err(tr_fmt!("several project exports in the archive ({}): one for each file", exports.iter().map(|p| p.as_str()).collect::<Vec<_>>().join(", ")));
        };
        let folders: BTreeSet<String> = self.paths().filter_map(|p| p.strip_suffix("/variant.eod")?.strip_suffix(".sdb")).map(|p| p.rfind('/').map_or("", |i| &p[..=i]).to_string()).collect();
        let mut folders = folders.into_iter();
        let (Some(folder), None) = (folders.next(), folders.next()) else {
            return Err(tr("the symbol libraries (.sdb) have to be in one folder of the archive").into());
        };
        let export = pxf::read(&self.all[path])?;
        self.export = Some((folder, export));
        Ok(self)
    }

    /// The export of the project, if there is one instead of its tables.
    pub(crate) fn export(&self) -> Option<&Export> {
        self.export.as_ref().map(|(_, e)| e)
    }

    /// The table with this path in the export.
    pub(crate) fn exported_table(&self, path: &str) -> Option<&Table> {
        let (folder, export) = self.export.as_ref()?;
        export.tables.get(path.to_lowercase().strip_prefix(folder.as_str())?)
    }

    /// The file of this path.
    pub fn get(&self, path: &str) -> Option<&[u8]> {
        self.all.get(&path.to_lowercase()).map(Vec::as_slice)
    }

    /// The paths, in lower case and in order.
    pub fn paths(&self) -> impl Iterator<Item = &str> {
        self.all.keys().map(String::as_str)
    }

    /// The paths of the files directly in this folder (`""`: the top one).
    pub fn in_folder<'a>(&'a self, folder: &'a str) -> impl Iterator<Item = &'a str> {
        self.paths().filter(move |p| folder_of(p) == folder)
    }

    /// The folder with the tables of the project, with its last `/`: of several the one the project file (`.elk`)
    /// names, else the one with the name of that file.
    pub fn project_folder(&self) -> Result<&str, String> {
        if let Some((folder, _)) = &self.export {
            return Ok(folder);
        }
        let folders: Vec<&str> = self.paths().filter_map(|p| p.strip_suffix("function.eod")).filter(|f| f.is_empty() || f.ends_with('/')).collect();
        if let [folder] = folders[..] {
            return Ok(folder);
        }
        let of = |f: &str| f.trim_end_matches('/').rsplit('/').next().unwrap_or_default().to_string();
        let links = || self.all.iter().filter(|(path, _)| path.ends_with(".elk"));
        let named: Vec<String> = links().flat_map(|(_, data)| text(data).lines().map(|l| l.trim().to_lowercase()).collect::<Vec<_>>()).filter(|l| l.ends_with(".edb")).collect();
        let stems: Vec<String> = links().map(|(path, _)| format!("{}.edb", of(path).trim_end_matches(".elk"))).collect();
        for names in [named, stems] {
            if let [folder] = folders.iter().filter(|f| names.contains(&of(f))).collect::<Vec<_>>()[..] {
                return Ok(folder);
            }
        }
        if folders.is_empty() { Err(tr("no EPLAN project in the archive (Function.eod is missing)").into()) } else { Err(tr_fmt!("several EPLAN projects in the archive ({}): one for each file", folders.iter().map(|f| of(f)).collect::<Vec<_>>().join(", "))) }
    }
}

/// How long a 7-Zip archive is as its head states.
fn stated_length(bytes: &[u8]) -> Option<u64> {
    let head = bytes.strip_prefix(b"7z\xBC\xAF\x27\x1C")?;
    let number = |at: usize| Some(u64::from_le_bytes(head.get(at..at + 8)?.try_into().ok()?));
    number(6)?.checked_add(number(14)?)?.checked_add(32)
}

/// The name of a backup and the number of the part a file `name.000.zw1` is.
fn part(path: &str) -> Option<(String, usize)> {
    let name = path.rsplit(['/', '\\']).next()?.to_lowercase();
    let (name, number) = name.strip_suffix(".zw1")?.rsplit_once('.')?;
    let number = number.parse().ok().filter(|_| number.len() == 3 && number.bytes().all(|b| b.is_ascii_digit()))?;
    Some((name.to_string(), number)).filter(|p| !p.0.is_empty())
}

/// The whole backup (`name.zw1`) in an archive without the tables of a project.
fn backup(files: &[(String, Vec<u8>)]) -> Result<Option<Vec<u8>>, String> {
    if files.iter().any(|(path, _)| path.to_lowercase().ends_with("function.eod")) {
        return Ok(None);
    }
    let backups: Vec<_> = files.iter().filter(|(path, data)| path.to_lowercase().ends_with(".zw1") && part(path).is_none() && data.starts_with(b"7z")).collect();
    match backups[..] {
        [] => Ok(None),
        [(_, data)] => Ok(Some(data.clone())),
        _ => Err(tr_fmt!("several project backups in the archive ({}): one for each file", backups.iter().map(|(path, _)| path.as_str()).collect::<Vec<_>>().join(", "))),
    }
}

/// The backup whose parts all these files are, one behind the other.
fn parts(files: &[(String, Vec<u8>)]) -> Result<Option<Vec<u8>>, String> {
    let mut parts = BTreeMap::new();
    let mut names = BTreeSet::new();
    for (path, data) in files {
        let Some((name, number)) = part(path) else { return Ok(None) };
        names.insert(name);
        parts.insert(number, data);
    }
    let Some(name) = names.pop_first().filter(|_| names.is_empty()) else { return Ok(None) };
    let missing = |number: usize| tr_fmt!("the backup is not complete: {} is missing", format!("{name}.{number:03}.zw1"));
    let length = stated_length(parts.get(&0).ok_or_else(|| missing(0))?).ok_or(tr("the first part is not a 7-Zip archive"))?;
    let mut whole = Vec::new();
    for number in 0.. {
        if number > 0 && whole.len() as u64 >= length {
            break;
        }
        whole.extend_from_slice(parts.get(&number).ok_or_else(|| missing(number))?);
    }
    Ok(Some(whole))
}

impl FromIterator<(String, Vec<u8>)> for Files {
    fn from_iter<T: IntoIterator<Item = (String, Vec<u8>)>>(files: T) -> Files {
        Files { all: files.into_iter().map(|(name, data)| (name.replace('\\', "/").trim_start_matches("./").to_lowercase(), data)).collect(), export: None }
    }
}

/// The text of a small file in UTF-16 or UTF-8.
fn text(data: &[u8]) -> String {
    let data = &data[..data.len().min(1 << 16)];
    if !data.starts_with(&[0xFF, 0xFE]) && !data.iter().take(8).any(|b| *b == 0) {
        return String::from_utf8_lossy(data).trim_start_matches('\u{FEFF}').to_string();
    }
    let units: Vec<u16> = data.chunks_exact(2).map(|b| u16::from_le_bytes([b[0], b[1]])).collect();
    String::from_utf16_lossy(&units).trim_start_matches('\u{FEFF}').to_string()
}

/// The folder of a path, without the last `/`.
pub fn folder_of(path: &str) -> &str {
    path.rsplit_once('/').map_or("", |(folder, _)| folder)
}

#[cfg(test)]
mod tests;
