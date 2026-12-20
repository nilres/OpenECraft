//! A parts folder (plan 3.10, #1071): one file per part below `parts/`, the library file of the
//! part as a project folder writes it (`library/general/part/SIE/3RT2015-1BB41.json` there,
//! `parts/SIE/3RT2015-1BB41.json` here, [`part_file::stem`]). [`check`] is the quality gate over
//! one: the checks of its files and those of the parts in them ([`check_parts`]).

use super::layout::{rel_path, walk_listed};
use crate::fsys::FileSystem;
use crate::model::Project;
use crate::storage::canonical::{written, Node};
use crate::storage::{library, part_file, split};
use openecraft_parts::quality::{check_parts, Finding};
use openecraft_i18n::tr_const;
use openecraft_parts::Part;
use serde::{Deserialize, Serialize};
use std::path::Path;

/// The folder of the part files in a parts folder.
pub const PARTS: &str = "parts";
/// The file of the catalog of a parts folder: `{ catalog, part_links }` as in a bundled catalog.
pub const CATALOG: &str = "catalog.json";

#[derive(Deserialize)]
struct Head {
    #[serde(default)]
    catalog: openecraft_parts::portal::Catalog,
}

/// The checks of the files of a parts folder, beside [`openecraft_parts::quality::CHECKS`].
pub const CHECKS: &[&str] = &["read", "file_name", "canonical"];

/// A finding of [`check`] with the file it is about, relative to the parts folder.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct FileFinding {
    pub file: String,
    /// The number of the part, empty when the file holds none.
    pub number: String,
    #[serde(flatten)]
    pub finding: Finding,
}

/// The findings of the parts folder `dir`, file by file: a file that is no part (`read`), a
/// file whose name is not the one of its number (`file_name`), a file not laid out as
/// [`crate::storage::canonical`] writes it (`canonical`), and the findings of [`check_parts`]
/// over all parts, which take the licence of the folder's `catalog.json` when they name none.
/// The 3D models beside the parts (`.mesh.json`) are not read.
pub fn check(fs: &dyn FileSystem, dir: &Path) -> Vec<FileFinding> {
    let mut listed: Vec<String> = walk_listed(fs, &dir.join(PARTS)).into_iter().map(|(path, _)| rel_path(dir, &path)).filter(|rel| rel.ends_with(".json") && !rel.ends_with(".mesh.json")).collect();
    listed.sort();
    let (mut files, mut parts, mut out) = (Vec::new(), Vec::new(), Vec::new());
    for rel in listed {
        let found = |check, number: &str, text, args| FileFinding { file: rel.clone(), number: number.into(), finding: Finding::error(check, text, args) };
        let bytes = match fs.read(&dir.join(&rel)) {
            Ok(bytes) => bytes,
            Err(e) => {
                out.push(found("read", "", tr_const!("the file cannot be read: {}"), vec![e.to_string()]));
                continue;
            }
        };
        let Some(part) = library::read_part(&bytes) else {
            out.push(found("read", "", tr_const!("the file holds no part"), Vec::new()));
            continue;
        };
        let expected = format!("{PARTS}/{}.json", part_file::stem(&part.number));
        if rel != expected {
            out.push(found("file_name", &part.number, tr_const!("the file of the part '{}' is {}"), vec![part.number.clone(), expected]));
        }
        // Line ends of Windows are those of a checkout by git with `core.autocrlf`, not of the writer.
        let lf = unix_line_ends(&bytes);
        if serde_json::from_slice::<Node>(&lf).is_ok_and(|node| written(&node) != lf) {
            out.push(found("canonical", &part.number, tr_const!("the file is not written as a project writes it (one property per line)"), Vec::new()));
        }
        files.push(rel);
        parts.push(part);
    }
    // The licence of the catalog is the one of its parts that name none (plan 3.10, decision 7).
    // A catalog.json that does not read is named, not taken as one without a licence.
    let licence = match fs.read(&dir.join(CATALOG)).map(|bytes| serde_json::from_slice::<Head>(&bytes)) {
        Ok(Ok(head)) => head.catalog.licence,
        Ok(Err(e)) => {
            out.push(FileFinding { file: CATALOG.into(), number: String::new(), finding: Finding::error("read", tr_const!("the catalog cannot be read: {}"), vec![e.to_string()]) });
            String::new()
        }
        Err(_) => String::new(),
    };
    for part in parts.iter_mut().filter(|part| part.licence.trim().is_empty()) {
        part.licence = licence.clone();
    }
    out.extend(check_parts(&parts).into_iter().map(|(i, finding)| FileFinding { file: files[i].clone(), number: parts[i].number.clone(), finding }));
    out
}

/// `bytes` with each `\r\n` as `\n`.
fn unix_line_ends(bytes: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(bytes.len());
    for (i, b) in bytes.iter().enumerate() {
        if *b != b'\r' || bytes.get(i + 1) != Some(&b'\n') {
            out.push(*b);
        }
    }
    out
}

/// Writes `parts` as a parts folder below `dir`: the library files of the parts as a project
/// folder writes them.
pub fn write(fs: &dyn FileSystem, dir: &Path, parts: &[Part]) -> Result<(), String> {
    let prj = Project { parts: parts.to_vec(), ..Default::default() };
    let mut files = split(&prj)?;
    library::extract(&mut files)?;
    let from = library::part_dir();
    for (rel, content) in files.iter().filter(|(rel, _)| rel.starts_with(from.as_str()) && rel.ends_with(".json")) {
        let path = dir.join(PARTS).join(&rel[from.len()..]);
        if library::read_part(content).is_none() {
            continue;
        }
        if let Some(parent) = path.parent() {
            fs.create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        fs.write(&path, content).map_err(|e| e.to_string())?;
    }
    Ok(())
}

#[cfg(test)]
mod tests;
