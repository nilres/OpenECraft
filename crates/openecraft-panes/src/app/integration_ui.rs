//! Integration window: exchange with ERP, PDM, PLM, ECAD, MCAD, procurement and
//! wiring machines through the connectors of the integration layer. Imports are shown
//! as a list of changes (conflicts unchecked) and the checked ones are taken over.

use openecraft_integration::integration::Preview;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub enum Tab {
    #[default]
    Exchange,
    Profiles,
    Linked,
    Log,
}

/// A file of another system that was read.
pub struct Import {
    pub connector: usize,
    pub name: String,
    pub text: String,
    pub mapping: BTreeMap<String, String>,
    pub preview: Result<Preview, String>,
    /// History revision the preview was computed for.
    pub rev: u64,
    pub checked: BTreeSet<usize>,
}

#[derive(Default)]
pub struct IntegrationUi {
    pub open: bool,
    pub tab: Tab,
    pub connector: usize,
    /// Profile whose column mapping imports use, empty for none.
    pub profile: String,
    pub import: Option<Import>,
    pub new_profile: String,
}

pub enum Action {
    Export,
    ExportExchange,
    Import,
    Apply,
    Discard,
    AddProfile,
    RemoveProfile(usize),
}
