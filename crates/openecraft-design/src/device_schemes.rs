//! Changing which structure aspects identify the devices of a kind (roadmap F03.1, [`crate::structure::schemes`]):
//! the tags of these devices follow, all in one step, or nothing changes.

use crate::issue::{Issue, Severity};
use crate::model::released::Refusal;
use crate::model::Project;
use crate::structure::schemes::{DeviceKind, DeviceScheme, Naming};
use crate::structure::{self, Aspect, Dt};
use openecraft_i18n::tr_fmt;
use std::collections::BTreeMap;

/// What a scheme does to the devices of its kind.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Plan {
    /// Tags that change, old and new.
    pub renames: Vec<(String, String)>,
    /// Devices that lose a value of their own: it is not that of their place, which a describing aspect shows from now on.
    pub lost: Vec<String>,
}

/// The renames of the devices of `kind` under `scheme`: aspects that no longer identify leave the tag, one that
/// identifies again comes from the place of the device. Refused when two devices would get one tag or a released
/// page would change.
pub fn plan(prj: &Project, kind: DeviceKind, scheme: &DeviceScheme) -> Result<Plan, String> {
    const SHOWN: usize = 10;
    let before = prj.structures.device_schemes.get(&kind).cloned().unwrap_or_default();
    if before == *scheme {
        return Ok(Plan::default());
    }
    let (kinds, places) = (prj.all_device_kinds(), prj.device_places());
    let is_new = |a: Aspect| before.naming(a) != Naming::Identifying && scheme.naming(a) == Naming::Identifying;
    let mut out = Plan::default();
    let mut names: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for tag in structure::device_tags(prj) {
        if kinds.get(&tag) != kind {
            names.entry(tag.clone()).or_default().push(tag);
            continue;
        }
        let (mut dt, place) = (Dt::parse(&tag), places.get(&tag));
        for a in Aspect::ALL {
            let own = dt.get(a);
            if scheme.naming(a) != Naming::Identifying {
                if !own.is_empty() && place.is_none_or(|p| p.get(a) != own) && out.lost.last() != Some(&tag) {
                    out.lost.push(tag.clone());
                }
                dt.get_mut(a).clear();
            } else if let Some(place) = place.filter(|_| own.is_empty() && is_new(a)) {
                *dt.get_mut(a) = place.get(a).to_string();
            }
        }
        let to = if dt == Dt::parse(&tag) { tag.clone() } else { dt.tag() };
        if to != tag {
            out.renames.push((tag.clone(), to.clone()));
        }
        names.entry(to).or_default().push(tag);
    }
    let mut clashes: Vec<String> = names.iter().filter(|(_, from)| from.len() > 1).map(|(to, from)| format!("{to} ({})", from.join(", "))).collect();
    if !clashes.is_empty() {
        if clashes.len() > SHOWN {
            clashes.truncate(SHOWN);
            clashes.push("…".into());
        }
        return Err(openecraft_base::error_kind::coded(openecraft_base::error_kind::ErrorKind::NameConflict, tr_fmt!("Several devices would have the same tag: {}. Rename them first", clashes.join("; "))));
    }
    let renamed: std::collections::HashSet<&str> = out.renames.iter().map(|(from, _)| from.as_str()).collect();
    let released = Refusal::of(prj, prj.pages.iter().filter(|pg| pg.symbols.iter().any(|s| renamed.contains(s.tag.as_str()))).map(|pg| pg.id));
    if !released.is_empty() {
        return Err(released.refuse());
    }
    Ok(out)
}

/// Gives the devices of `kind` the scheme and the tags that follow from it ([`plan`]).
pub fn set(prj: &mut Project, kind: DeviceKind, scheme: DeviceScheme) -> Result<Plan, String> {
    let plan = plan(prj, kind, &scheme)?;
    if scheme.is_default() {
        prj.structures.device_schemes.remove(&kind);
    } else {
        prj.structures.device_schemes.insert(kind, scheme);
    }
    crate::ops::rename_tags(prj, &plan.renames);
    Ok(plan)
}

/// Devices whose tag has an aspect that does not identify devices of their kind (from an import or a merge).
pub fn problems(prj: &Project) -> Vec<Issue> {
    if prj.structures.device_schemes.is_empty() {
        return Vec::new();
    }
    let kinds = prj.device_kinds();
    let mut v = Vec::new();
    for tag in structure::device_tags(prj) {
        let kind = kinds.get(&tag);
        if !prj.structures.foreign_aspects(kind, &tag).is_empty() {
            let at = prj.pages.iter().enumerate().find_map(|(i, p)| p.symbols.iter().find(|s| s.tag == tag).map(|s| (i, s.id)));
            v.push(crate::issue!(Severity::Warning, at, "The tag {} has an aspect that does not identify devices of its kind: it would be {}", tag, prj.structures.identity(kind, &tag)));
        }
    }
    v
}

#[cfg(test)]
mod tests;
