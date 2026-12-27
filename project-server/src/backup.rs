//! Copies of stored projects from before their first save in a newer file format
//! (D-R5): `.backups/<name>/format<N>/` in the data directory holds the folder of the
//! project and its state file as they were. No project has a name that starts with a dot
//! (`openecraft_core::collab::stored_name`), so nothing there is listed, opened or served.

use crate::store::{index, state_file, State};
use openecraft_core::model::FileFormat;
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
    std::fs::create_dir_all(&backups)?;
    let mut n = 0;
    let backup = loop {
        let backup = backups.join(if n == 0 { format!("format{from}") } else { format!("format{from}.{n}") });
        if !backup.try_exists()? {
            break backup;
        }
        if same(dir, &backup, name, &bytes)? {
            return Ok(None);
        }
        n += 1;
    };
    let part = backups.join("incomplete.tmp");
    let made = copy(dir, name, &part).and_then(|()| rename(&part, &backup));
    if let Err(e) = made {
        let _ = std::fs::remove_dir_all(&part);
        return Err(e);
    }
    Ok(Some(backup))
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
    match std::fs::remove_dir_all(to) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
        _ => {}
    }
    copy_folder(&dir.join(name), &to.join(name)).map_err(io::Error::other)?;
    match std::fs::copy(state_file(dir, name), state_file(to, name)) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}

/// Renames the folder `from`. On Windows a virus scanner that reads the files just written
/// keeps it from being renamed for a moment.
fn rename(from: &Path, to: &Path) -> io::Result<()> {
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
