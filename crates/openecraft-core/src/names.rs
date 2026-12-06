//! The names of devices, cables and harnesses as rows (roadmap 2.2b PR 1,
//! `docs/architecture.md`).
//!
//! A name is `{ structure, name, verbatim }` ([`ObjectName`]) by the hidden id of its
//! object: `structure` holds the ids of the rows of [`crate::model::Structures::segments`]
//! the tag names (one per aspect, in the order of the aspects), `name` the own part
//! (`-K1`), stored once, and `verbatim` the whole text of a tag that cannot be rebuilt
//! from the two: an aspect twice (`=A1=B2-K1`), the aspects in another order
//! (`+L=F-K1`), a level without a row, blanks around it. A rename of a level of a
//! structure identifier changes one row, never a name.
//!
//! In memory the tag text of a device is the row of `Project::names` ([`crate::model::name_table`]; `Cable::tag`,
//! `Harness::tag` hold their own text: the references of the project still hold text, plan 2.2
//! decision 6), so the rows with their structure levels are the *store form*: [`Project::names`] makes them from the texts when a
//! project is written (the project file, the files of a folder, an archive) and
//! [`Project::resolve_names`] reads them back. The exchange form (clips, snapshots,
//! baselines, what external plugins get) keeps the map `device_ids` as it was. The tag written from
//! a row is always the text it was made from; [`problems`] lists the irregular tags.

use crate::issue::{Issue, Severity};
pub use crate::model::names::{lost_rows, Kind, ObjectName, Stored, Texts};
use crate::model::structure::{Aspect, Dt, Structures};
use crate::model::structure_refs::Rows;
use crate::model::Project;
use crate::structure::segments::structure_prefix;
use std::collections::HashMap;

/// Splits tags into rows; the structure of a tag is the text before its name, shared by most
/// tags of a project, so each distinct one is parsed once.
struct Namer {
    rows: Rows,
    /// By the text of the structure part of a tag: the rows of its levels and the length of
    /// the structure it writes, or `None` when a level has no row.
    parts: HashMap<String, Option<(Vec<u64>, String)>>,
}

impl Namer {
    fn new(structures: &Structures) -> Namer {
        Namer { rows: Rows::of(structures), parts: HashMap::new() }
    }

    fn part(&mut self, prefix: &str) -> &Option<(Vec<u64>, String)> {
        if !self.parts.contains_key(prefix) {
            let dt = Dt::parse(prefix);
            let structure = dt.structure();
            // The levels must be all there is before the name: no empty or repeated aspect, no text without a sign.
            let whole = structure == prefix.strip_suffix('-').unwrap_or(prefix);
            let ids: Option<Vec<u64>> = Aspect::ALL.into_iter().filter(|a| !dt.get(*a).is_empty()).map(|a| self.rows.id(a, dt.get(a))).collect();
            self.parts.insert(prefix.to_string(), ids.filter(|_| whole).map(|ids| (ids, structure)));
        }
        &self.parts[prefix]
    }

    fn name(&mut self, id: u64, kind: Kind, tag: &str) -> ObjectName {
        let verbatim = || ObjectName { id, kind, verbatim: tag.to_string(), ..Default::default() };
        if tag != tag.trim() {
            return verbatim();
        }
        match self.part(structure_prefix(tag)) {
            Some((ids, structure)) if tag.starts_with(structure.as_str()) => ObjectName { id, kind, structure: ids.clone(), name: tag[structure.len()..].to_string(), verbatim: String::new() },
            _ => verbatim(),
        }
    }
}

impl Project {
    /// The names of all devices, cables and harnesses by hidden id, as the store form writes
    /// them (devices without an id and objects without a tag are left out).
    pub fn names(&self) -> Vec<ObjectName> {
        let mut namer = Namer::new(&self.structures);
        let mut names: Vec<ObjectName> = self.names.iter().map(|(tag, id)| namer.name(*id, Kind::Device, tag)).collect();
        names.extend(self.cables.iter().filter(|c| c.id != 0 && !c.tag.is_empty()).map(|c| namer.name(c.id, Kind::Cable, &c.tag)));
        names.extend(self.harnesses.iter().filter(|h| h.id != 0 && !h.tag.is_empty()).map(|h| namer.name(h.id, Kind::Harness, &h.tag)));
        names.sort_by_key(|n| (n.id, n.kind));
        names
    }

    /// The tags kept verbatim: what no row rebuilds. Kind and tag, in tag order.
    pub fn irregular_tags(&self) -> Vec<(Kind, String)> {
        let texts = Texts::of(&self.structures);
        let mut tags: Vec<(Kind, String)> = self.names().into_iter().filter(ObjectName::is_irregular).map(|n| (n.kind, n.tag(&texts))).collect();
        tags.sort_by(|a, b| a.1.cmp(&b.1).then(a.0.cmp(&b.0)));
        tags
    }
}

/// The check of the irregular tags.
pub fn problems(prj: &Project) -> Vec<Issue> {
    prj.irregular_tags()
        .into_iter()
        .map(|(kind, tag)| match kind {
            Kind::Device => crate::issue!(Severity::Info, None, "The device tag {} cannot be built from its structure and name; it is kept as written", tag),
            Kind::Cable => crate::issue!(Severity::Info, None, "The cable tag {} cannot be built from its structure and name; it is kept as written", tag),
            Kind::Harness => crate::issue!(Severity::Info, None, "The harness tag {} cannot be built from its structure and name; it is kept as written", tag),
        })
        .collect()
}

#[cfg(test)]
mod tests;
