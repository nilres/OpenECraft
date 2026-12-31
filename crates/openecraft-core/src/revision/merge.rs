//! Merging released revisions (roadmap F19.3): several that follow each other become one, which keeps the state of the
//! last of them; what lies between is gone. The changes since the revision before them stay comparable.

use super::{by_name, Revision, State};
use crate::model::Project;
use openecraft_i18n::{tr, tr_fmt};
use std::collections::BTreeSet;

/// Merges the released revisions from `from` to `to` into one with the index `name` (blank: that of the last one),
/// signed by `author` on `date`; a blank `description` joins those of the merged ones. Refused as a whole. Checkpoints
/// between them stay, and so do the approvals recorded for each of them.
pub fn merge(prj: &mut Project, from: &str, to: &str, name: &str, description: &str, date: &str, author: &str) -> Result<String, String> {
    let find = |n: &str| by_name(prj, n).ok_or_else(|| tr_fmt!("No revision {}", n.trim()));
    let (first, last) = (find(from)?, find(to)?);
    if first >= last {
        return Err(tr("Give the earlier revision first and a later one to merge it with").into());
    }
    let merged: Vec<usize> = (first..=last).filter(|i| prj.revisions[*i].is_revision()).collect();
    if let Some(i) = merged.iter().chain([&first, &last]).find(|i| prj.revisions[**i].state != State::Released) {
        return Err(tr_fmt!("Only released revisions are merged: {} is none", prj.revisions[*i].name));
    }
    let gone: BTreeSet<String> = merged.iter().map(|i| prj.revisions[*i].name.clone()).collect();
    let name = Some(name.trim()).filter(|n| !n.is_empty()).unwrap_or(&prj.revisions[last].name).to_string();
    if !gone.contains(&name) && prj.revisions.iter().any(|r| r.name == name) {
        return Err(tr_fmt!("A revision or checkpoint {} exists already", name));
    }
    let joined = |texts: Vec<&str>| texts.into_iter().map(str::trim).filter(|t| !t.is_empty()).collect::<Vec<_>>().join("\n");
    let description = Some(description.trim()).filter(|d| !d.is_empty()).map_or_else(|| joined(merged.iter().map(|i| prj.revisions[*i].description.as_str()).collect()), str::to_string);
    let one = Revision { name: name.clone(), description, date: date.trim().into(), author: author.trim().into(), ..prj.revisions[last].clone() };
    prj.revisions[last] = one;
    let mut at = 0;
    prj.revisions.retain(|_| {
        at += 1;
        at - 1 == last || !merged.contains(&(at - 1))
    });
    if gone.contains(&prj.info.revision) {
        prj.info.revision.clone_from(&name);
    }
    if gone.contains(prj.revision_marking.since.trim()) {
        prj.revision_marking.since.clone_from(&name);
    }
    for deleted in prj.revision_marking.deleted.iter_mut().filter(|d| gone.contains(&d.index)) {
        deleted.index.clone_from(&name);
    }
    // One entry per revision: the last one of the page, with the texts of all.
    for page in prj.pages.iter_mut().filter(|p| p.revision_data.iter().any(|r| gone.contains(&r.index))) {
        let (of, others): (Vec<_>, Vec<_>) = page.revision_data.iter().cloned().partition(|r| gone.contains(&r.index));
        let at = page.revision_data.iter().position(|r| gone.contains(&r.index)).unwrap_or_default();
        let mut entry = of.last().cloned().unwrap_or_default();
        entry.index.clone_from(&name);
        entry.description = joined(of.iter().map(|r| r.description.as_str()).collect());
        entry.reason = joined(of.iter().map(|r| r.reason.as_str()).collect());
        page.revision_data = others;
        page.revision_data.insert(at.min(page.revision_data.len()), entry);
    }
    Ok(name)
}

#[cfg(test)]
mod tests;
