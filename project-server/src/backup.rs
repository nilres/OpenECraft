//! Copies of stored projects from before their first save in a newer file format
//! (D-R5): `.backups/<name>/format<N>/` in the data directory holds the folder of the
//! project and its state file as they were. Beside them `changed-<revision>/` holds the files
//! another program had changed and the save of this revision replaced. No project has a name that starts with a dot
//! (`openecraft_core::collab::stored_name`), so nothing there is listed, opened or served.

use crate::store::{index, state_file, State};
use openecraft_core::fsys;
use openecraft_core::model::FileFormat;
use openecraft_core::storage::Files;
use openecraft_core::store::layout::copy_folder;
use std::io;
use std::path::{Path, PathBuf};

/// The folder of the copies in the data directory.
pub const DIR: &str = ".backups";

/// Keeps the project `name` of the data directory `dir` as it is on the disk before it is
/// written in the format `to`. Returns the new copy; none when the files have that format
/// already or this state was kept before (a save that failed or was stopped after the copy).
/// A copy gets its name when it is complete: a stopped one is made again.
pub fn keep(dir: &Path, name: &str, to: FileFormat) -> io::Result<Option<PathBuf>> {
    let bytes = match std::fs::read(index(dir, name)) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e),
    };
    let from = openecraft_core::storage::index_format(&bytes).unwrap_or_default();
    if from >= to {
        return Ok(None);
    }
    let backups = dir.join(DIR).join(name);
    let (backup, kept) = place(&backups, &format!("format{from}"), |backup| same(dir, backup, name, &bytes))?;
    if kept {
        return Ok(None);
    }
    let part = backups.join("incomplete.tmp");
    let made = copy(dir, name, &part).and_then(|()| rename(&part, &backup));
    if let Err(e) = made {
        let _ = std::fs::remove_dir_all(&part);
        return Err(e);
    }
    Ok(Some(backup))
}

/// Keeps the `files` of the project `name` another program changed, by their paths in its folder, before the save of
/// `revision` replaces them: they are on the disk when it returns. Gives the folder they are in, as a path in the data
/// directory; one that holds them already (a save that failed after the copy) is taken again.
pub fn keep_changed(dir: &Path, name: &str, revision: u64, files: &Files) -> io::Result<String> {
    let backups = dir.join(DIR).join(name);
    let holds = |backup: &Path| {
        for (path, content) in files {
            match std::fs::read(backup.join(path)) {
                Ok(kept) if kept == *content => {}
                Ok(_) => return Ok(false),
                Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(false),
                Err(e) => return Err(e),
            }
        }
        Ok(true)
    };
    let (backup, kept) = place(&backups, &format!("changed-{revision}"), holds)?;
    if !kept {
        let part = backups.join("incomplete.tmp");
        let made = clear(&part).and_then(|()| files.iter().try_for_each(|(path, content)| fsys::write_durable(&fsys::Native, &part.join(path), content))).and_then(|()| rename(&part, &backup));
        if let Err(e) = made {
            let _ = std::fs::remove_dir_all(&part);
            return Err(e);
        }
    }
    let folders = files.keys().filter_map(|path| backup.join(path).parent().map(Path::to_path_buf));
    fsys::flush_folders(&fsys::Native, dir, folders);
    Ok(format!("{DIR}/{name}/{}", backup.file_name().unwrap_or_default().to_string_lossy()))
}

/// The folder in `backups` for a copy named `base`: the first free name (`base`, `base.1`, …), or one that has the copy
/// already (`same`), which is told.
fn place(backups: &Path, base: &str, same: impl Fn(&Path) -> io::Result<bool>) -> io::Result<(PathBuf, bool)> {
    std::fs::create_dir_all(backups)?;
    let mut n = 0;
    loop {
        let backup = backups.join(if n == 0 { base.to_string() } else { format!("{base}.{n}") });
        if !backup.try_exists()? {
            return Ok((backup, false));
        }
        if same(&backup)? {
            return Ok((backup, true));
        }
        n += 1;
    }
}

/// Removes what a stopped copy left.
fn clear(part: &Path) -> io::Result<()> {
    match std::fs::remove_dir_all(part) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}

/// Removes the copies of the project `name`.
pub fn remove(dir: &Path, name: &str) -> io::Result<()> {
    std::fs::remove_dir_all(dir.join(DIR).join(name))
}

/// Whether `backup` holds the project as it is now: its index is `bytes` and its state the
/// same but for the ids given to sessions since.
fn same(dir: &Path, backup: &Path, name: &str, bytes: &[u8]) -> io::Result<bool> {
    let state = |dir: &Path| -> io::Result<State> {
        match std::fs::read(state_file(dir, name)) {
            Ok(text) => {
                let mut state: State = serde_json::from_slice(&text).map_err(io::Error::other)?;
                state.next_id = 0;
                state.files.clear();
                Ok(state)
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(State::default()),
            Err(e) => Err(e),
        }
    };
    let kept = match std::fs::read(index(backup, name)) {
        Ok(kept) => kept,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(false),
        Err(e) => return Err(e),
    };
    Ok(kept == bytes && state(backup)? == state(dir)?)
}

/// Copies the folder and the state file of the project into the new folder `to`.
fn copy(dir: &Path, name: &str, to: &Path) -> io::Result<()> {
    clear(to)?;
    copy_folder(&dir.join(name), &to.join(name)).map_err(io::Error::other)?;
    match std::fs::copy(state_file(dir, name), state_file(to, name)) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}

/// Renames the folder `from`. On Windows a virus scanner that reads the files just written
/// keeps it from being renamed for a moment.
pub fn rename(from: &Path, to: &Path) -> io::Result<()> {
    for _ in 0..20 {
        match std::fs::rename(from, to) {
            Err(e) if cfg!(windows) && e.kind() == io::ErrorKind::PermissionDenied => std::thread::sleep(std::time::Duration::from_millis(50)),
            done => return done,
        }
    }
    std::fs::rename(from, to)
}

#[cfg(test)]
mod tests;
