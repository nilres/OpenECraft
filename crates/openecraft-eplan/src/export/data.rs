//! Data of the project as a whole: its properties and the structure of the plant.

use super::Export;
use crate::import::data::{is_personal, CREATED, FIELDS, YEAR};
use crate::import::drawing::date;
use openecraft_import::sort::natural;
use crate::manifest::bare;
use crate::project::in_language;
use openecraft_import::model::{LossKind, Structure};
use serde_json::{json, Map, Value};
use std::collections::BTreeMap;

/// Signs of the levels of structure identifiers, longer ones first.
const ASPECTS: [(&str, &str); 5] = [("==", "Assignment"), ("++", "Installation"), ("=", "Function"), ("+", "Location"), ("#", "Other")];
/// Where a function is in the structure.
const FUNCTION_STRUCTURE: [(i64, &str); 2] = [(1140, "Function"), (1240, "Location")];
/// Class of a route of the topology.
const ROUTE: u32 = 203;
/// Properties OpenECraft has no field for: mounting site, engraving, stripped lengths; type of a connection.
const KEPT: [i64; 5] = [20024, 20025, 20081, 20082, 36003];
const KEPT_OF_CONNECTIONS: i64 = 31048;

impl Export<'_> {
    pub(super) fn data(&mut self) {
        self.properties();
        self.structures();
        self.kept();
    }

    fn properties(&mut self) {
        let p = &self.m.project;
        for (id, value) in p.numbered() {
            if !is_personal(id) && !value.trim().is_empty() {
                self.out.info.insert(format!("eplan.{id}"), value.to_string());
            }
        }
        for (id, name) in FIELDS {
            let text = in_language(p.get(id.into()), None);
            let text = if id == CREATED { date(&text) } else { text.trim().to_string() };
            if !text.is_empty() && (id != YEAR || text.bytes().all(|b| b.is_ascii_digit())) {
                self.out.info.insert(format!("project.{name}"), text);
            }
        }
    }

    /// The identifiers in use, and those the project defines. All are defined: a `-` in one is no border of its own.
    fn structures(&mut self) {
        let m = self.m;
        let pages = m.pages.iter().flat_map(|p| [("Function", &p.function), ("Location", &p.location), ("Assignment", &p.higher_function)]);
        let functions = m.functions.iter().flat_map(|f| FUNCTION_STRUCTURE.map(|(id, aspect)| (aspect, bare(f.properties.get(id))))).filter(|v| !v.1.is_empty());
        let mut found: BTreeMap<(&str, String), String> = pages.filter(|(_, v)| !v.trim().is_empty()).map(|(aspect, v)| ((aspect, v.trim().to_string()), String::new())).collect();
        found.extend(functions.map(|f| (f, String::new())));
        for s in m.structures.iter().filter(|s| !s.name.trim().is_empty()) {
            let sign = s.full_name.trim();
            let Some((_, aspect)) = ASPECTS.iter().find(|a| sign.starts_with(a.0)) else {
                self.report.find(LossKind::Missing, "structure identifier of a kind that is not known", sign);
                continue;
            };
            let description = found.entry((aspect, s.name.trim().to_string())).or_default();
            if description.is_empty() {
                description.clone_from(&s.description);
            }
        }
        let mut found: Vec<_> = found.into_iter().collect();
        found.sort_by_cached_key(|((aspect, name), _)| (*aspect, natural(name)));
        self.out.structures = found.into_iter().map(|((aspect, identifier), description)| Structure { aspect: aspect.into(), identifier, description, defined: true }).collect();
    }

    /// Values the project has no field for, and routes of the topology: they have no place in the export.
    fn kept(&mut self) {
        let m = self.m;
        let mut values = Vec::new();
        for f in &m.functions {
            let own: Map<String, Value> = KEPT.iter().map(|&id| (id.to_string(), f.properties.trimmed(id))).filter(|v| !v.1.is_empty()).map(|(k, v)| (k, v.into())).collect();
            if !own.is_empty() {
                values.push(json!({ "function": f.row, "tag": f.tag, "properties": own }));
            }
        }
        for c in &m.connections {
            let kind = c.properties.trimmed(KEPT_OF_CONNECTIONS);
            if !kind.is_empty() {
                values.push(json!({ "connection": c.row, "from": c.from, "to": c.to, "properties": { KEPT_OF_CONNECTIONS.to_string(): kind } }));
            }
        }
        if !values.is_empty() {
            self.out.raw.insert("eplan:properties".into(), values.into());
        }
        let routes: Vec<Value> = m.functions.iter().filter(|f| f.class == ROUTE).map(|f| {
            let own: Map<String, Value> = f.properties.numbered().filter(|p| !p.1.trim().is_empty()).map(|(id, v)| (id.to_string(), v.trim().into())).collect();
            json!({ "function": f.row, "tag": f.tag, "device": f.device, "kind": f.definition_name, "properties": own })
        }).collect();
        if !routes.is_empty() {
            self.report.find_some(LossKind::Missing, "route of the topology, kept with the project", routes.len(), "");
            self.out.raw.insert("eplan:routes".into(), routes.into());
        }
        for name in &m.ambiguous_files {
            self.report.find(LossKind::Ambiguous, "file whose name is in several folders of the archive, none taken", name.clone());
        }
    }
}
