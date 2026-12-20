//! A parts folder (plan 3.10, #1071): one file per part below `parts/`, the library file of the
//! part as a project folder writes it (`library/general/part/SIE/3RT2015-1BB41.json` there,
//! `parts/SIE/3RT2015-1BB41.json` here, [`part_file::stem`]). Beside it its picture
//! (`parts/SIE/3RT2015-1BB41.jpg`), its 3D model (`parts/SIE/3RT2015-1BB41.mesh.json`) and its
//! other files (`files/SIE/3RT2015-1BB41/<name>`); [`read`] puts them into the part in memory,
//! [`write`] takes them out of it. [`check`] is the quality gate over a parts folder: the checks
//! of its files and those of the parts in them ([`check_parts`]).

use super::layout::{rel_path, walk_listed};
use crate::fsys::FileSystem;
use crate::model::Project;
use crate::storage::canonical::{written, Node};
use crate::storage::{canonical, library, part_file, split};
use openecraft_parts::portal::{Attachment, AttachmentKind};
use openecraft_parts::quality::{check_parts, Finding};
use openecraft_i18n::{tr_const, tr_fmt};
use openecraft_parts::{base64, Mesh3d, Part, Shared};
use std::collections::BTreeMap;
use serde::{Deserialize, Serialize};
use std::path::Path;

/// The folder of the part files in a parts folder.
pub const PARTS: &str = "parts";
/// The file of the catalog of a parts folder: `{ catalog, part_links }` as in a bundled catalog.
pub const CATALOG: &str = "catalog.json";
/// The folder of the other files of the parts (datasheets, manuals), a folder per part.
pub const FILES: &str = "files";
/// The picture of a part beside its part file: a JPEG.
const PICTURE: &str = ".jpg";
/// The 3D model of a part beside its part file: the [`Mesh3d`] written by [`canonical`].
const MODEL: &str = ".mesh.json";

/// The checks of the files of a parts folder, beside [`openecraft_parts::quality::CHECKS`].
pub const CHECKS: &[&str] = &["read", "file_name", "canonical", "beside", "clash", "stray"];

#[derive(Deserialize)]
struct Head {
    #[serde(default)]
    catalog: openecraft_parts::portal::Catalog,
}

/// A finding of [`check`] with the file it is about, relative to the parts folder.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct FileFinding {
    pub file: String,
    /// The number of the part, empty when the file holds none.
    pub number: String,
    #[serde(flatten)]
    pub finding: Finding,
}

/// The parts of a folder with what [`check`] finds in its files: the part files in the order of
/// their names and their parts, the files beside them put in.
struct Scan {
    files: Vec<String>,
    parts: Vec<Part>,
    findings: Vec<FileFinding>,
}

fn scan(fs: &dyn FileSystem, dir: &Path) -> Scan {
    let listed = |top: &str| -> BTreeMap<String, u64> { walk_listed(fs, &dir.join(top)).into_iter().map(|(path, stat)| (rel_path(dir, &path), stat.len)).collect() };
    let mut beside = listed(PARTS);
    let mut others = listed(FILES);
    let part_files: Vec<String> = beside.keys().filter(|rel| rel.ends_with(".json") && !rel.ends_with(MODEL)).cloned().collect();
    let mut scan = Scan { files: Vec::new(), parts: Vec::new(), findings: Vec::new() };
    let error = |file: &str, check, number: &str, text, args| FileFinding { file: file.into(), number: number.into(), finding: Finding::error(check, text, args) };
    for rel in part_files {
        beside.remove(&rel);
        let bytes = match fs.read(&dir.join(&rel)) {
            Ok(bytes) => bytes,
            Err(e) => {
                scan.findings.push(error(&rel, "read", "", tr_const!("the file cannot be read: {}"), vec![e.to_string()]));
                continue;
            }
        };
        let Some(mut part) = library::read_part(&bytes) else {
            scan.findings.push(error(&rel, "read", "", tr_const!("the file holds no part"), Vec::new()));
            continue;
        };
        let number = part.number.clone();
        let expected = format!("{PARTS}/{}.json", part_file::stem(&number));
        if rel != expected {
            scan.findings.push(error(&rel, "file_name", &number, tr_const!("the file of the part '{}' is {}"), vec![number.clone(), expected]));
        }
        // Line ends of Windows are those of a checkout by git with `core.autocrlf`, not of the writer.
        let lf = unix_line_ends(&bytes);
        if serde_json::from_slice::<Node>(&lf).is_ok_and(|node| written(&node) != lf) {
            scan.findings.push(error(&rel, "canonical", &number, tr_const!("the file is not written as a project writes it (one property per line)"), Vec::new()));
        }
        if !part.picture.is_empty() || part.model_3d.is_some() {
            scan.findings.push(error(&rel, "beside", &number, tr_const!("the picture or the 3D model is in the part file: it belongs in a file beside it"), Vec::new()));
        }
        // A part file names no path (plan 3.10, decision 5): an id below `files/` in it is not
        // taken, so no reader opens a path a part file chose (`files/../..`).
        let named = part.attachments.len();
        part.attachments.retain(|a| !a.id.starts_with(&format!("{FILES}/")));
        if part.attachments.len() != named {
            scan.findings.push(error(&rel, "beside", &number, tr_const!("the part file names a file of the folder: the files of a part are found by its folder"), Vec::new()));
        }
        let stem = &rel[..rel.len() - ".json".len()];
        let picture = format!("{stem}{PICTURE}");
        if beside.remove(&picture).is_some() {
            match fs.read(&dir.join(&picture)) {
                Ok(bytes) => part.picture = base64::encode(&bytes),
                Err(e) => scan.findings.push(error(&picture, "read", &number, tr_const!("the file cannot be read: {}"), vec![e.to_string()])),
            }
        }
        let model = format!("{stem}{MODEL}");
        if beside.remove(&model).is_some() {
            match fs.read(&dir.join(&model)).map_err(|e| e.to_string()) {
                // A part whose file name is that of a model (`ACME.K1.mesh` beside `ACME.K1`).
                Ok(bytes) if library::read_part(&bytes).is_some() => {
                    scan.findings.push(error(&model, "clash", &number, tr_const!("the file holds a part but has the name of the 3D model of the part beside it"), Vec::new()));
                }
                Ok(bytes) => match serde_json::from_slice::<Mesh3d>(&bytes) {
                    Ok(mesh) => part.model_3d = Some(Shared::new(mesh)),
                    Err(e) => scan.findings.push(error(&model, "read", &number, tr_const!("the file is no 3D model: {}"), vec![e.to_string()])),
                },
                Err(e) => scan.findings.push(error(&model, "read", &number, tr_const!("the file cannot be read: {}"), vec![e])),
            }
        }
        let folder = format!("{FILES}/{}/", &stem[PARTS.len() + 1..]);
        let mine: Vec<String> = others.range(folder.clone()..).take_while(|(rel, _)| rel.starts_with(&folder)).map(|(rel, _)| rel.clone()).collect();
        for rel in mine {
            let size = others.remove(&rel).unwrap_or_default();
            let name = rel[folder.len()..].to_string();
            if !part.attachments.iter().any(|a| a.name == name) {
                part.attachments.push(Attachment { kind: AttachmentKind::guess(&name), id: rel, name, size });
            }
        }
        scan.files.push(rel);
        scan.parts.push(part);
    }
    for rel in beside.into_keys().chain(others.into_keys()) {
        scan.findings.push(error(&rel, "stray", "", tr_const!("the file belongs to no part (a part file of the same name, or the folder of its files)"), Vec::new()));
    }
    // The licence of the catalog is the one of its parts that name none (plan 3.10, decision 7).
    // A catalog.json that does not read is named, not taken as one without a licence.
    let licence = match fs.read(&dir.join(CATALOG)).map(|bytes| serde_json::from_slice::<Head>(&bytes)) {
        Ok(Ok(head)) => head.catalog.licence,
        Ok(Err(e)) => {
            scan.findings.push(error(CATALOG, "read", "", tr_const!("the catalog cannot be read: {}"), vec![e.to_string()]));
            String::new()
        }
        Err(_) => String::new(),
    };
    for part in scan.parts.iter_mut().filter(|part| part.licence.trim().is_empty()) {
        part.licence = licence.clone();
    }
    scan
}

/// The parts of the parts folder `dir`, the files beside them put in: the picture, the 3D model
/// and an attachment for each of the other files (its `id` the path in the folder). A part
/// without a licence takes the one of `catalog.json`. What cannot be read is left out
/// ([`check`] names it).
pub fn read(fs: &dyn FileSystem, dir: &Path) -> Vec<Part> {
    scan(fs, dir).parts
}

/// The findings of the parts folder `dir`, file by file: a file that is no part, picture or 3D
/// model (`read`), a part file whose name is not the one of its number (`file_name`) or that is
/// not laid out as [`canonical`] writes it (`canonical`), a picture or 3D model in the part
/// file instead of beside it (`beside`), a part in a file named as a 3D model (`clash`), a file
/// that belongs to no part (`stray`), and the
/// findings of [`check_parts`] over the parts as [`read`] gives them.
pub fn check(fs: &dyn FileSystem, dir: &Path) -> Vec<FileFinding> {
    let scan = scan(fs, dir);
    let mut out = scan.findings;
    out.extend(check_parts(&scan.parts).into_iter().map(|(i, finding)| FileFinding { file: scan.files[i].clone(), number: scan.parts[i].number.clone(), finding }));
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
/// folder writes them, the picture and the 3D model of each beside its file. The attachments
/// of the folder's own files (`id` below `files/`) are left out of the part file: [`read`]
/// finds them by their folder, so such a file has to be in the part's folder of `dir` already
/// (written by the caller). Refuses parts that would take the same file, a part whose file
/// would have the name of a 3D model (`ACME.K1.MESH`) and an attachment of the folder that is
/// not in it, before it writes anything.
pub fn write(fs: &dyn FileSystem, dir: &Path, parts: &[Part]) -> Result<(), String> {
    let put = |rel: &str, content: &[u8]| -> Result<(), String> {
        let path = dir.join(rel);
        if let Some(parent) = path.parent() {
            fs.create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        fs.write(&path, content).map_err(|e| e.to_string())
    };
    // Every file the parts take, so that no part's file is written over another's, also where
    // case is ignored (a number with a lower-case letter gets a hash in its name: `ACME.K1.MESH`).
    let mut taken: BTreeMap<String, &str> = BTreeMap::new();
    for part in parts {
        let stem = format!("{PARTS}/{}", part_file::stem(&part.number));
        if stem.to_lowercase().ends_with(".mesh") {
            return Err(tr_fmt!("the file of the part '{}' would have the name of a 3D model ({})", part.number, format!("{stem}.json")));
        }
        for file in [format!("{stem}.json"), format!("{stem}{PICTURE}"), format!("{stem}{MODEL}")] {
            if let Some(other) = taken.insert(file.to_lowercase(), &part.number) {
                return Err(tr_fmt!("the parts '{}' and '{}' would have the same file {}", other, part.number, file));
            }
        }
        // Left out of the part file, a file of the folder that is not in the part's folder would
        // be lost: read finds the files of a part only there.
        let folder = format!("{FILES}/{}/", &stem[PARTS.len() + 1..]);
        for a in part.attachments.iter().filter(|a| a.id.starts_with(&format!("{FILES}/"))) {
            if !a.id.starts_with(&folder) || a.id.contains("..") || !fs.exists(&dir.join(&a.id)) {
                return Err(tr_fmt!("the file {} of the part '{}' is not in its folder {} of the parts folder", a.id, part.number, folder));
            }
        }
    }
    let mut stored = Vec::with_capacity(parts.len());
    for part in parts {
        let stem = format!("{PARTS}/{}", part_file::stem(&part.number));
        if !part.picture.is_empty() {
            let bytes = base64::decode(&part.picture).ok_or_else(|| tr_fmt!("the picture of the part '{}' is no base64", part.number))?;
            put(&format!("{stem}{PICTURE}"), &bytes)?;
        }
        if let Some(mesh) = &part.model_3d {
            put(&format!("{stem}{MODEL}"), &canonical(&**mesh)?)?;
        }
        let mut part = part.clone();
        part.picture.clear();
        part.model_3d = None;
        part.attachments.retain(|a| !a.id.starts_with(&format!("{FILES}/")));
        stored.push(part);
    }
    let prj = Project { parts: stored, ..Default::default() };
    let mut files = split(&prj)?;
    library::extract(&mut files)?;
    let from = library::part_dir();
    for (rel, content) in files.iter().filter(|(rel, _)| rel.starts_with(from.as_str()) && rel.ends_with(".json")) {
        if library::read_part(content).is_some() {
            put(&format!("{PARTS}/{}", &rel[from.len()..]), content)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests;
