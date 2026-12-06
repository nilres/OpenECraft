//! Project folders copied by hand (roadmap 3.18), as the editor and the command line both
//! tell them: [`CopyNotice`] keeps what opening a folder found (`layout::recognise`) and
//! what the user answered, [`renew`] gives a folder a project ID of its own. No UI code.

use openecraft_core::fsys::display_path;
use openecraft_core::store::layout;
use openecraft_core::working_copy::Place;
use std::collections::BTreeSet;
use std::path::Path;

/// Whether the open project folder looks like a copy made by hand of another one.
#[derive(Clone, Debug, Default)]
pub struct CopyNotice {
    /// The canonical manifest of the folder the open one looks like a copy of.
    of: Option<String>,
    /// The project file the notice is about.
    file: Option<String>,
    /// Folders whose notice was closed: not told again in this session.
    dismissed: BTreeSet<String>,
}

impl CopyNotice {
    /// Looks at the project file `file` (opened, saved or replaced): a project folder
    /// copied by hand is told, unless its notice was closed in this session; any other
    /// file tells nothing. The place of the folder is recorded otherwise.
    pub fn check(&mut self, file: Option<&Path>) {
        self.of = None;
        self.file = file.map(|f| f.display().to_string());
        let Some(manifest) = file.filter(|f| layout::is_manifest(f)) else { return };
        if let Place::Copy { of } = layout::recognise(manifest) {
            if !self.dismissed.contains(&manifest.display().to_string()) {
                self.of = Some(of);
            }
        }
    }

    /// The manifest of the folder the open one looks like a copy of, as recorded
    /// (canonical, the key of the record).
    pub fn of(&self) -> Option<&str> {
        self.of.as_deref()
    }

    /// [`CopyNotice::of`] as people write paths, for messages and answers.
    pub fn shown(&self) -> Option<String> {
        self.of.as_deref().map(|of| display_path(Path::new(of)))
    }

    /// The notice was closed: not told again for this folder in this session.
    pub fn dismiss(&mut self) {
        if let (Some(_), Some(file)) = (self.of.take(), &self.file) {
            self.dismissed.insert(file.clone());
        }
    }

    /// The copy keeps the project ID of its original: it is no longer told, also in
    /// later sessions. Nothing is recorded for a folder that was not told as a copy.
    /// Returns whether the folder was told as a copy and is kept.
    pub fn keep(&mut self) -> bool {
        match (self.of.take(), &self.file) {
            (Some(_), Some(file)) => {
                layout::keep_place(Path::new(file));
                true
            }
            _ => false,
        }
    }
}

/// Gives the project folder `file` a new project ID; `keep_counter` keeps the counter of
/// the old ID first, since the folder it was copied from goes on with it. Returns the
/// new ID; the caller then makes the project a working copy of the folder again.
pub fn renew(file: Option<&Path>, keep_counter: impl FnOnce() -> Result<(), String>) -> Result<String, String> {
    let manifest = project_folder(file)?;
    keep_counter()?;
    layout::renew_id(manifest)
}

/// The manifest of the project folder `file`; an error for any other project file,
/// which has no project ID.
pub fn project_folder(file: Option<&Path>) -> Result<&Path, String> {
    file.filter(|f| layout::is_manifest(f)).ok_or_else(|| openecraft_i18n::tr("Only a project folder (.oecproj) has a project ID").to_string())
}
