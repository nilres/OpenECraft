//! Autodesk Vault window: signing in, browsing and searching the folders of the vault,
//! importing one of its files (project, parts, 2D / 3D model of a part, drawing,
//! document, file of another system) and putting the project, exports and connector
//! exports into the vault. The client is `crate::vault`.

use crate::vault::Use;
use openecraft_client::vault::FileVersion;

/// Example address of a Vault server (not translated).
pub const URL_HINT: &str = "https://vault.example.com";

/// What is put into the vault.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum What {
    #[default]
    Project,
    /// An export of the registry, by name.
    Export(String),
    /// A connector of the integration layer, by index.
    Connector(usize),
}

#[derive(Default)]
pub struct VaultUi {
    /// Use of the selected file; None: by its name.
    pub using: Option<Use>,
    /// Project part that gets a downloaded model.
    pub model_part: String,
    /// Connector reading a file of another system.
    pub connector: usize,
    pub what: What,
    pub name: String,
    pub comment: String,
    /// History revision of the project when it was checked in.
    pub saving_rev: u64,
}

pub enum Action {
    SignIn,
    SignOut,
    Refresh,
    Up(usize),
    Enter(String, String),
    Search,
    Import(FileVersion, Use),
    Upload,
    CheckIn,
    SyncItems,
}
