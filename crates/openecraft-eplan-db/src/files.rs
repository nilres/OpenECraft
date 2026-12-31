//! The files of an EPLAN project that hold data, from a backup or from the project folder.

use openecraft_i18n::{tr, tr_fmt};
use sevenz_rust2::{ArchiveReader, Password};
use std::collections::BTreeMap;
use std::io::{Cursor, Read};
use std::path::Path;

/// The most bytes the files of a project may have together.
pub const MAX_UNPACKED: u64 = 2 << 30;
/// The most files a project may have.
const MAX_FILES: usize = 20_000;

/// Files by their name inside the project, `Page.eod` or `IEC_symbol.sdb/Symbol.eod`.
#[derive(Clone, Debug, Default)]
pub struct Files(BTreeMap<String, Vec<u8>>);

/// The folder with the pictures of the pages, and the most bytes one of them may have to be kept.
const PICTURES: &str = "images/";
const MAX_PICTURE: usize = 4 << 20;

/// The files of the tables, those that name the version, and the pictures.
fn wanted(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    lower.matches('/').count() < 2 && (lower.ends_with(".eod") || lower.ends_with(".eox") || lower == "_bakinfo.xml" || lower == "projectinfo.xml" || lower.starts_with(PICTURES))
}

/// Whether a file is kept: a large picture is not.
fn kept(name: &str, size: usize) -> bool {
    size <= MAX_PICTURE || !name.to_ascii_lowercase().starts_with(PICTURES)
}

impl Files {
    pub fn get(&self, name: &str) -> Option<&[u8]> {
        self.0.get(name).map(Vec::as_slice)
    }

    pub fn names(&self) -> impl Iterator<Item = &str> {
        self.0.keys().map(String::as_str)
    }

    /// The picture a page names by its path, which begins with a word for the folder of the pictures (`$(IMG)`).
    pub fn picture(&self, path: &str) -> Option<&[u8]> {
        let name = path.rsplit(['\\', '/']).next()?.to_lowercase();
        self.0.iter().find(|(n, _)| n.to_lowercase().strip_prefix(PICTURES) == Some(&name)).map(|(_, data)| data.as_slice())
    }

    /// The files of a backup (`.zw1`), which is a 7-Zip archive. A protected one is refused.
    pub fn from_backup(bytes: &[u8]) -> Result<Files, String> {
        Files::unpacked(bytes, MAX_UNPACKED)
    }

    fn unpacked(bytes: &[u8], limit: u64) -> Result<Files, String> {
        let unreadable = |e: sevenz_rust2::Error| match e {
            sevenz_rust2::Error::PasswordRequired => tr("The EPLAN backup is protected by a password: it is not opened").to_string(),
            e => tr_fmt!("Not a readable EPLAN backup: {}", e),
        };
        let mut reader = ArchiveReader::new(Cursor::new(bytes), Password::empty()).map_err(unreadable)?;
        let mut files = BTreeMap::new();
        let (mut left, mut count, mut too_large) = (limit, 0, false);
        reader
            .for_each_entries(|entry, data| {
                count += 1;
                let mut buf = Vec::new();
                Read::take(&mut *data, left + 1).read_to_end(&mut buf)?;
                if buf.len() as u64 > left || count > MAX_FILES {
                    too_large = true;
                    return Ok(false);
                }
                left -= buf.len() as u64;
                let name = entry.name().replace('\\', "/");
                if !entry.is_directory() && wanted(&name) && kept(&name, buf.len()) {
                    files.insert(name, buf);
                }
                Ok(true)
            })
            .map_err(unreadable)?;
        if too_large {
            return Err(large(limit));
        }
        Files::complete(files)
    }

    /// The files of the project folder (`.edb`) at `path`. Links are not followed.
    pub fn from_folder(path: &Path) -> Result<Files, String> {
        Files::in_folder(path, MAX_UNPACKED)
    }

    fn in_folder(path: &Path, limit: u64) -> Result<Files, String> {
        let error = |p: &Path, e: std::io::Error| format!("{}: {e}", p.display());
        let mut files = BTreeMap::new();
        let mut left = limit;
        let mut folders = vec![(String::new(), path.to_path_buf())];
        let mut count = 0;
        while let Some((inside, folder)) = folders.pop() {
            for entry in std::fs::read_dir(&folder).map_err(|e| error(&folder, e))? {
                let entry = entry.map_err(|e| error(&folder, e))?;
                let (at, kind) = (entry.path(), entry.file_type().map_err(|e| error(&folder, e))?);
                let Ok(name) = entry.file_name().into_string() else { continue };
                count += 1;
                if count > MAX_FILES {
                    return Err(large(limit));
                }
                if kind.is_dir() && inside.is_empty() {
                    folders.push((format!("{name}/"), at));
                } else if kind.is_file() && wanted(&format!("{inside}{name}")) {
                    let mut buf = Vec::new();
                    std::fs::File::open(&at).and_then(|f| f.take(left + 1).read_to_end(&mut buf)).map_err(|e| error(&at, e))?;
                    left = left.checked_sub(buf.len() as u64).ok_or_else(|| large(limit))?;
                    let name = format!("{inside}{name}");
                    if kept(&name, buf.len()) {
                        files.insert(name, buf);
                    }
                }
            }
        }
        Files::complete(files)
    }

    fn complete(files: BTreeMap<String, Vec<u8>>) -> Result<Files, String> {
        if files.contains_key("Blob.eod") {
            return Ok(Files(files));
        }
        Err(tr("There is no EPLAN project in it: the table Blob is missing").to_string())
    }

    #[cfg(test)]
    pub(crate) fn for_tests(files: Vec<(String, Vec<u8>)>) -> Files {
        Files(files.into_iter().collect())
    }

    /// The version of EPLAN that wrote a backup, as it stands there.
    pub fn version(&self) -> Option<String> {
        let text = String::from_utf8_lossy(self.get("_BAKINFO.XML")?);
        let from = text.find("<prodversion>")? + "<prodversion>".len();
        let value = &text[from..];
        Some(value[..value.find('<')?].trim().to_string()).filter(|v| !v.is_empty())
    }
}

pub(crate) fn large(limit: u64) -> String {
    tr_fmt!("The EPLAN project has more than {} MB or too many files: it is not opened", limit >> 20)
}

#[cfg(test)]
mod tests;
