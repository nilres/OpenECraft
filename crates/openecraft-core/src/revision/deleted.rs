//! The pages deleted since the last released revision, with a reason, and those of the revisions before (roadmap F19.3).
//! A release records those nobody gave a reason for too, so that the list stays whole.

use super::{last_released_index, next_name, State};
use crate::model::revision::DeletedPage;
use crate::model::Project;
use openecraft_i18n::{tr, tr_fmt};
use std::collections::BTreeSet;

/// The pages of the revision `i` the project no longer has, as deleted for the revision `index`.
fn gone_since(prj: &Project, i: usize, index: &str) -> Vec<DeletedPage> {
    let now: BTreeSet<u64> = prj.pages.iter().map(|p| p.id).collect();
    let old = prj.revisions[i].pages.0.iter().filter(|p| !now.contains(&p.id));
    old.map(|p| DeletedPage { page: p.id, name: prj.page_full_name(p), description: p.description.clone(), index: index.into(), ..DeletedPage::default() }).collect()
}

/// The pages deleted since the last released revision, with the reason where one is given.
pub fn pending(prj: &Project) -> Vec<DeletedPage> {
    let Some(i) = last_released_index(prj) else { return Vec::new() };
    let index = next_name(prj);
    let given = |d: &DeletedPage| prj.revision_marking.deleted.iter().find(|g| g.page == d.page && g.index == index).cloned();
    gone_since(prj, i, &index).into_iter().map(|d| given(&d).unwrap_or(d)).collect()
}

/// All deleted pages: those of the released revisions, then the ones since the last of them.
pub fn all(prj: &Project) -> Vec<DeletedPage> {
    let index = next_name(prj);
    let mut out: Vec<DeletedPage> = prj.revision_marking.deleted.iter().filter(|d| d.index != index).cloned().collect();
    out.extend(pending(prj));
    out
}

/// Gives the reason why the pages `ids` were deleted since the last released revision. Refused as a whole for a page
/// that was not.
pub fn explain(prj: &mut Project, ids: &[u64], reason: &str, date: &str, user: &str) -> Result<(), String> {
    if reason.trim().is_empty() {
        return Err(tr("Give the reason why the pages were deleted").into());
    }
    if ids.is_empty() {
        return Err(tr("No page was deleted since the last released revision").into());
    }
    let pending = pending(prj);
    if let Some(id) = ids.iter().find(|id| !pending.iter().any(|d| d.page == **id)) {
        let name = prj.pages.iter().find(|p| p.id == *id).map_or_else(|| id.to_string(), |p| prj.page_full_name(p));
        return Err(tr_fmt!("Page {} was not deleted since the last released revision", name));
    }
    for page in pending.iter().filter(|d| ids.contains(&d.page)) {
        let list = &mut prj.revision_marking.deleted;
        list.retain(|d| (d.page, &d.index) != (page.page, &page.index));
        list.push(DeletedPage { reason: reason.trim().into(), date: date.trim().into(), user: user.trim().into(), ..page.clone() });
    }
    Ok(())
}

/// The revision `i` is released: the pages deleted since the released one before are recorded for it, and what was
/// given for the index `expected` goes to its name when that is another one.
pub(super) fn released(prj: &mut Project, i: usize, expected: &str) {
    let (name, date, author) = (prj.revisions[i].name.clone(), prj.revisions[i].date.clone(), prj.revisions[i].author.clone());
    let used = prj.revisions.iter().enumerate().any(|(k, r)| k != i && r.name == expected);
    if expected != name && !used {
        prj.pages.iter_mut().filter(|p| p.revision_data.iter().any(|r| r.index == expected)).for_each(|p| p.revision_data.iter_mut().filter(|r| r.index == expected).for_each(|r| r.index.clone_from(&name)));
        prj.revision_marking.deleted.iter_mut().filter(|d| d.index == expected).for_each(|d| d.index.clone_from(&name));
    }
    let gone = prj.revisions[..i].iter().rposition(|r| r.state == State::Released).map(|k| gone_since(prj, k, &name)).unwrap_or_default();
    // A page that is back is not deleted, whatever was given for it.
    prj.revision_marking.deleted.retain(|d| d.index != name || gone.iter().any(|g| g.page == d.page));
    for d in gone {
        if !prj.revision_marking.deleted.iter().any(|g| g.page == d.page && g.index == name) {
            prj.revision_marking.deleted.push(DeletedPage { date: date.clone(), user: author.clone(), ..d });
        }
    }
}

#[cfg(test)]
mod tests;
