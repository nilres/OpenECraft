//! Revision data per page (roadmap F19.3): a page changed since the last released revision is a draft until it is
//! completed with a description and a reason. A page completed and then changed is a draft again: its content is
//! compared with the fingerprint kept when it was completed.
//!
//! The content of a report page follows from the project and is not looked at, as in the revision marks.

use super::{last_released_index, next_name, open_revision, pending_since, status, unbound, PageChanges, PageRevision, Status};
use crate::model::{Page, Project};
use openecraft_i18n::{tr, tr_fmt};
use std::collections::BTreeSet;

/// The fingerprint of what a page shows, whether its drawing is loaded or on disk; none when that cannot be read.
fn content(page: &Page) -> Option<u64> {
    let mut v = serde_json::to_value(page).ok()?;
    let fields = v.as_object_mut()?;
    // The drawing is read below; the others are no content of the page or follow from it.
    for left_out in ["document", "shapes", "dimensions", "images", "ref_drawings", "conn_defs", "revision_data", "locked", "moved_lines", "groups"] {
        fields.remove(left_out);
    }
    fields.insert("conn_defs".into(), serde_json::to_value(unbound(&page.conn_defs, true)).ok()?);
    let drawing = page.try_with_graphics(|g| serde_json::to_string(&(g.document(), g.shapes(), g.dimensions(), g.images(), g.ref_drawings()))).ok()?.ok()?;
    let text = v.to_string() + &drawing;
    Some(text.bytes().fold(0xcbf2_9ce4_8422_2325u64, |h, b| (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)))
}

/// The page is completed for the revision `index` as it is.
fn is_completed(page: &Page, index: &str) -> bool {
    page.revision_data.last().is_some_and(|r| r.index == index && content(page) == Some(r.content))
}

/// Whether a page carries a completion that fits its content.
pub(crate) fn carries_completion(page: &Page) -> bool {
    page.revision_data.last().is_some_and(|r| content(page) == Some(r.content))
}

/// The pages (ids) changed since the last released revision and not completed; none before the first release.
pub fn drafts(prj: &Project) -> Vec<u64> {
    last_released_index(prj).map(|i| among(prj, &pending_since(prj, i))).unwrap_or_default()
}

/// [`drafts`] with the changes since the last released revision.
pub(crate) fn among(prj: &Project, changes: &[PageChanges]) -> Vec<u64> {
    let index = next_name(prj);
    let open = |i: usize| prj.pages.get(i).filter(|pg| !is_completed(pg, &index)).map(|pg| pg.id);
    changes.iter().filter_map(|c| open(c.page?)).collect()
}

/// What a page is completed with.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Completion {
    pub description: String,
    pub reason: String,
    pub date: String,
    pub user: String,
}

/// Completes the pages `ids` for the revision being prepared, else for the next one; gives its index. Refused as a
/// whole for a page that is no draft and while the revision is in review.
pub fn complete(prj: &mut Project, ids: &[u64], with: &Completion) -> Result<String, String> {
    if last_released_index(prj).is_none() {
        return Err(tr("No revision is released yet").into());
    }
    if open_revision(prj).is_some_and(|i| matches!(status(prj, i), Status::InReview | Status::Approved | Status::Rejected)) {
        return Err(tr("The revision is in review: withdraw it before pages are completed").into());
    }
    if with.description.trim().is_empty() && with.reason.trim().is_empty() {
        return Err(tr("A page is completed with a description or a reason for the change").into());
    }
    let drafts: BTreeSet<u64> = drafts(prj).into_iter().collect();
    let ids: BTreeSet<u64> = ids.iter().copied().collect();
    if ids.is_empty() {
        return Err(tr("No page is a draft: nothing to complete").into());
    }
    if let Some(id) = ids.difference(&drafts).next() {
        let name = prj.pages.iter().find(|p| p.id == *id).map_or_else(|| id.to_string(), |p| p.name.clone());
        return Err(tr_fmt!("Page {} is no draft: it has no changes since the last released revision that are not completed", name));
    }
    let index = next_name(prj);
    for page in prj.pages.iter_mut().filter(|p| ids.contains(&p.id)) {
        let content = content(page).ok_or_else(|| tr_fmt!("The drawing of page {} cannot be read", page.name))?;
        // Completed again for the same revision: one entry per revision.
        page.revision_data.retain(|r| r.index != index);
        page.revision_data.push(PageRevision {
            index: index.clone(),
            description: with.description.trim().into(),
            reason: with.reason.trim().into(),
            date: with.date.trim().into(),
            user: with.user.trim().into(),
            content,
            ..PageRevision::default()
        });
    }
    Ok(index)
}

/// The highest index a page was completed for, in the order of the revisions of the project; the revision of the
/// project when no page was.
pub fn highest(prj: &Project) -> String {
    let used: BTreeSet<&str> = prj.pages.iter().flat_map(|p| &p.revision_data).map(|r| r.index.as_str()).collect();
    let next = next_name(prj);
    if used.contains(next.as_str()) {
        return next;
    }
    prj.revisions.iter().rev().map(|r| &r.name).find(|name| used.contains(name.as_str())).unwrap_or(&prj.info.revision).clone()
}

#[cfg(test)]
mod tests;
