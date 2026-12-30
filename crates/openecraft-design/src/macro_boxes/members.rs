//! The groups of the page (roadmap F02.8) and the project options (F12.6) the items of a box belong to, kept when an
//! update replaces the items.

use crate::model::page_groups::{remapped, Group};
use crate::model::{Page, Project};
use std::collections::{BTreeMap, BTreeSet};

/// What the items of a box belong to before they are replaced.
pub(super) struct Members {
    old: BTreeSet<u64>,
    /// The ones that say whether the whole box belongs somewhere: its symbols, else all.
    of_box: BTreeSet<u64>,
    groups: Vec<Group>,
}

impl Members {
    pub fn of(page: &Page, old: &BTreeSet<u64>) -> Self {
        let symbols: BTreeSet<u64> = page.symbols.iter().map(|s| s.id).filter(|id| old.contains(id)).collect();
        let of_box = if symbols.is_empty() { old.clone() } else { symbols };
        let touched = page.groups.iter().any(|g| old.iter().any(|id| g.contains(*id)));
        Members { old: old.clone(), of_box, groups: if touched { page.groups.clone() } else { Vec::new() } }
    }

    /// Puts the new items `ids` where the old ones were: each of `same` (new ids by the old ones) in the place of its own,
    /// the others where the whole box was. The groups the macro brings itself come in the place of those it had.
    pub fn follow(self, prj: &mut Project, pi: usize, same: &BTreeMap<u64, u64>, ids: &BTreeSet<u64>) {
        let taken: BTreeSet<u64> = same.values().copied().collect();
        let further: Vec<u64> = ids.difference(&taken).copied().collect();
        for o in prj.model_options.options.iter_mut().filter(|o| self.old.iter().any(|id| o.members.contains(id))) {
            let before = o.clone();
            o.take_members(&before, |id| same.get(&id).copied());
            if self.of_box.is_subset(&before.members) {
                o.members.extend(&further);
                let section = self.of_box.first().and_then(|id| before.section_of(*id));
                if let Some(name) = section.filter(|name| self.of_box.is_subset(&before.sections[*name])) {
                    o.sections.entry(name.into()).or_default().extend(&further);
                }
            }
            o.retain(|id| !self.old.contains(&id));
        }
        if self.groups.is_empty() {
            return;
        }
        let page = &mut prj.pages[pi];
        let brought: Vec<Group> = page.groups.iter().filter(|g| ids.iter().any(|id| g.contains(*id))).cloned().collect();
        let mut groups = self.groups;
        if brought.is_empty() {
            if let Some(g) = innermost(&mut groups, &|g| g.all().is_superset(&self.of_box)) {
                g.items.extend(further);
            }
            page.groups = remapped(&groups, |id| if self.old.contains(&id) { same.get(&id).copied() } else { Some(id) });
            return;
        }
        // The box within a group of more than its items.
        match innermost(&mut groups, &|g| {
            let all = g.all();
            all.is_superset(&self.of_box) && !all.is_subset(&self.old)
        }) {
            Some(g) => {
                let grouped: BTreeSet<u64> = brought.iter().flat_map(Group::all).collect();
                g.items.extend(ids.difference(&grouped));
                g.groups.extend(brought);
            }
            None => groups.extend(brought),
        }
        page.groups = remapped(&groups, |id| (!self.old.contains(&id)).then_some(id));
    }
}

/// The deepest group that `takes` says yes to.
fn innermost<'a>(groups: &'a mut [Group], takes: &impl Fn(&Group) -> bool) -> Option<&'a mut Group> {
    let g = groups.iter_mut().find(|g| takes(g))?;
    if g.groups.iter().any(takes) { innermost(&mut g.groups, takes) } else { Some(g) }
}
