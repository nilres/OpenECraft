//! The rows of the names of devices, cables and harnesses, the data side of [`crate::names`]
//! (roadmap 2.2b PR 1): what a project file holds and what is read from it.

use crate::model::structure::{Aspect, Structures};
use crate::model::structure_refs::{missing_row_text, Rows};
use crate::model::Project;
use serde::ser::{SerializeSeq, Serializer};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// What a name belongs to.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    #[default]
    Device,
    Cable,
    Harness,
}

fn is_device(kind: &Kind) -> bool {
    *kind == Kind::Device
}

/// The name of one object, by its hidden id.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ObjectName {
    pub id: u64,
    #[serde(skip_serializing_if = "is_device")]
    pub kind: Kind,
    /// Ids of the rows of the structure identifiers the tag names, in the order of the aspects.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub structure: Vec<u64>,
    /// The own part of the tag, with its sign: `-K1`.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub name: String,
    /// The whole tag when it cannot be rebuilt from `structure` and `name` (empty: it can).
    #[serde(skip_serializing_if = "String::is_empty")]
    pub verbatim: String,
    /// Only one side of a merge of two versions still had the row (`storage::merge`): it names what
    /// refers to its id and is no device of its own. The next save leaves it out.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub removed: bool,
}

/// The tags of ids a file names that have no row of their own ([`Project::resolve_names`]): of a device whose name
/// another row has too, and of a device or cable one side of a merge removed.
#[derive(Debug, Default, PartialEq)]
pub struct Rowless {
    pub devices: HashMap<u64, String>,
    pub cables: HashMap<u64, String>,
}

impl Rowless {
    pub fn is_empty(&self) -> bool {
        self.devices.is_empty() && self.cables.is_empty()
    }
}

impl ObjectName {
    /// Whether the tag is kept as written.
    pub fn is_irregular(&self) -> bool {
        !self.verbatim.is_empty()
    }

    /// The tag this row writes: the texts of its levels, then the name; or the text kept
    /// verbatim. A row the project lacks stands as [`missing_row_text`].
    pub fn tag(&self, structures: &Texts) -> String {
        if self.is_irregular() {
            return self.verbatim.clone();
        }
        let mut tag = String::new();
        for id in &self.structure {
            match structures.0.get(id) {
                Some((aspect, text)) => tag.push_str(&aspect.format(text)),
                None => tag.push_str(&missing_row_text(*id)),
            }
        }
        tag + &self.name
    }
}

/// The rows a tag names that the file lacked ([`missing_row_text`] inside it), each once.
pub fn lost_rows(tag: &str) -> Vec<u64> {
    if !tag.contains('?') {
        return Vec::new();
    }
    let mut ids: Vec<u64> = tag
        .split('?')
        .skip(1)
        .filter_map(|rest| {
            let digits = rest.find(|c: char| !c.is_ascii_digit()).unwrap_or(rest.len());
            rest[..digits].parse().ok()
        })
        .collect();
    ids.sort_unstable();
    ids.dedup();
    ids
}

/// The identifier of every row of the structure management by its id.
pub struct Texts<'a>(HashMap<u64, (Aspect, &'a str)>);

impl<'a> Texts<'a> {
    pub fn of(structures: &'a Structures) -> Texts<'a> {
        Texts(structures.segments.iter().filter(|s| s.id != 0).map(|s| (s.id, (s.aspect, s.identifier.as_str()))).collect())
    }
}

impl Project {
    /// Gives the devices of the rows read from a file their tags, built from the rows of the
    /// structure identifiers; the rows of cables and harnesses only repeat their tags, which
    /// the objects keep. An id `names` has already (an old file with both) stays. A row
    /// that names a structure row the file lacks (a merge lost it) gives its id to the one
    /// device tag with that name that has no id yet; with none or several, the id stays with the
    /// stand-in text of the missing row ([`missing_row_text`]) and `verify` lists it. Returns the
    /// tags of the ids that got no row: what the file names by them is to follow the tag.
    pub fn resolve_names(&mut self) -> Rowless {
        let rows = std::mem::take(&mut self.stored_names.0);
        let mut rowless = Rowless::default();
        if rows.is_empty() {
            return rowless;
        }
        let texts = Texts::of(&self.structures);
        let known: std::collections::HashSet<u64> = self.names.values().copied().collect();
        let cables: std::collections::HashSet<u64> = self.cables.iter().map(|c| c.id).collect();
        for row in rows.iter().filter(|r| r.kind == Kind::Cable && !cables.contains(&r.id)) {
            rowless.cables.insert(row.id, row.tag(&texts));
        }
        for row in rows.iter().filter(|r| r.kind == Kind::Device && r.removed && !known.contains(&r.id)) {
            rowless.devices.insert(row.id, row.tag(&texts));
        }
        let (lost, mut whole): (Vec<&ObjectName>, Vec<&ObjectName>) = rows.iter().filter(|r| r.kind == Kind::Device && !r.removed && !known.contains(&r.id)).partition(|r| !r.is_irregular() && r.structure.iter().any(|id| !texts.0.contains_key(id)));
        // Equal names with two ids (merged files, offline edits) are joined to the lower id (plan 2.2 decision 10).
        whole.sort_by_key(|r| r.id);
        for row in whole {
            let tag = row.tag(&texts);
            if *self.names.entry(tag.clone()).or_insert(row.id) != row.id {
                rowless.devices.insert(row.id, tag);
            }
        }
        let mut free: Vec<String> = self.device_tags().into_iter().filter(|t| !self.names.contains_key(*t)).map(String::from).collect();
        let mut claimed = std::collections::HashSet::new();
        for row in lost {
            let mut matching = free.iter().filter(|t| t.ends_with(&row.name));
            let tag = match (matching.next(), matching.next()) {
                (Some(t), None) => t.clone(),
                _ => row.tag(&texts),
            };
            if claimed.insert(tag.clone()) {
                free.retain(|t| *t != tag);
                if *self.names.entry(tag.clone()).or_insert(row.id) != row.id {
                    rowless.devices.insert(row.id, tag);
                }
            } else {
                rowless.devices.insert(row.id, tag);
            }
        }
        rowless
    }
}

/// The names as the project holds them while it is read and written: read from a file, they
/// wait here for [`Project::resolve_names`] and are never in memory afterwards; written, they
/// are the rows [`crate::model::structure_refs::store_form`] was given. Never compared.
#[derive(Clone, Debug, Default)]
pub struct Stored(pub Vec<ObjectName>);

impl PartialEq for Stored {
    fn eq(&self, _: &Stored) -> bool {
        true
    }
}

impl Stored {
    /// Whether no names are written: not in the store form, or none to write.
    pub fn skip(&self) -> bool {
        Rows::stored_names().is_none_or(|rows| rows.is_empty())
    }
}

impl Serialize for Stored {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        let rows = Rows::stored_names().unwrap_or_default();
        let mut seq = s.serialize_seq(Some(rows.len()))?;
        for row in rows.iter() {
            seq.serialize_element(row)?;
        }
        seq.end()
    }
}

impl<'de> Deserialize<'de> for Stored {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Stored, D::Error> {
        Vec::<ObjectName>::deserialize(d).map(Stored)
    }
}
