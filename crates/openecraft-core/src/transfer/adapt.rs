//! What changes on pages while they are copied (roadmap F02.4): their structure, names,
//! descriptions and device tags, and pages of the target they replace.

use super::*;
use crate::sections;
use crate::structure::{Aspect, Dt, PageAspectKind};

/// The changes of one page; what is `None` stays as in the source.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PageAdapt {
    /// Its structure; its devices move along, as with a change of the page's structure.
    pub structure: Option<Dt>,
    /// The codes of its page aspects (`document`), all of them.
    pub designation: Option<BTreeMap<String, String>>,
    /// Its name within the target, refused when a page has it already. `None`: the name of
    /// the source, or the next free one.
    pub name: Option<String>,
    pub description: Option<String>,
}

impl PageAdapt {
    /// Changes structure, page aspects and description of a page; its name is the caller's.
    fn apply_to(&self, page: &mut Page) {
        if let Some(dt) = &self.structure {
            dt.apply_to(page);
        }
        if let Some(codes) = &self.designation {
            page.designation = codes.iter().filter(|(_, c)| !c.is_empty()).map(|(k, c)| (k.clone(), c.clone())).collect();
        }
        if let Some(description) = &self.description {
            page.description = description.trim().to_string();
        }
    }
}

/// The changes of copied pages.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Adapt {
    /// One per chosen page, in their order; a page without one stays as in the source.
    pub pages: Vec<PageAdapt>,
    /// Tags of the source (complete) and the tags their copies get, refused when the target
    /// uses the tag for another device.
    pub tags: BTreeMap<String, String>,
    /// A page of the target with the name of a copy is replaced by it: the copy takes its place
    /// and its id, and the devices drawn on the replaced page keep their tags.
    pub overwrite: bool,
    /// The copies get the next number after the highest one of their structure or section.
    pub automatic_names: bool,
}

impl Adapt {
    /// The changes that leave out what the target does not use: structure aspects its pages do
    /// not have and codes of page aspects it does not know. The structures of the other pages stay as they are.
    pub fn fitting(from: &Project, chosen: &[usize], to: &Project) -> Adapt {
        let used = to.structures.page_aspects();
        let fit = |page: &Page| {
            let dt = Dt::of_page(page);
            let mut fitted = dt.clone();
            Aspect::ALL.into_iter().filter(|a| !used.contains(a)).for_each(|a| fitted.get_mut(a).clear());
            let mut codes = page.designation.clone();
            codes.retain(|key, _| crate::structure::page_aspect(key).is_none_or(|k| to.structures.page_aspect(k.key).is_some() || to.pages.iter().any(|p| !k.of(p).is_empty())));
            PageAdapt { structure: (fitted != dt).then_some(fitted), designation: (codes != page.designation).then_some(codes), ..Default::default() }
        };
        Adapt { pages: chosen.iter().filter_map(|&i| from.pages.get(i)).map(fit).collect(), ..Default::default() }
    }

    /// The number the first copy gets by itself when the copies go on after the pages of the target.
    pub fn next_number(&self, from: &Project, chosen: &[usize], to: &Project, at: usize) -> u32 {
        let section = sections::section_at(to, at);
        let first = self.copies_alone(from, &chosen[..chosen.len().min(1)], to, at).pages.first().cloned().unwrap_or_default();
        let name = sections::next_page_name_like(to, section, &first);
        name.strip_prefix(sections::prefix(to, section).as_str()).unwrap_or(&name).parse().unwrap_or(1)
    }

    /// The target with only the copies, in the order of `chosen`: empty pages with the structure they get and the names
    /// of the source, for a numbering of them (`numbering::page_names`).
    pub fn copies_alone(&self, from: &Project, chosen: &[usize], to: &Project, at: usize) -> Project {
        let section = sections::section_at(to, at);
        let prefix = sections::prefix(to, section);
        let mut trial = Project { structures: to.structures.clone(), sections: to.sections.clone(), ..Default::default() };
        // A new project has a page already.
        trial.pages.clear();
        for (n, &i) in chosen.iter().enumerate().filter(|(_, i)| **i < from.pages.len()) {
            let source = &from.pages[i];
            let mut page = Page::new(n as u64 + 1, &format!("{prefix}{}", sections::local_name(from, i)), "", source.kind);
            Dt::of_page(source).apply_to(&mut page);
            page.designation = source.designation.clone();
            if let Some(change) = self.pages.get(n) {
                change.apply_to(&mut page);
            }
            page.section = section;
            trial.pages.push(page);
        }
        trial
    }

    /// Does anything change on the way that an unchanged copy keeps.
    pub fn is_plain(&self) -> bool {
        *self == Adapt { pages: vec![PageAdapt::default(); self.pages.len()], ..Default::default() }
    }

    /// The structure identifiers and tags can be used: what a command or a dialog hands over.
    fn check(&self, from: &Project, chosen: &[usize]) -> Result<Adapt, String> {
        let mut checked = self.clone();
        for page in &mut checked.pages {
            if let Some(dt) = &mut page.structure {
                for a in Aspect::ALL {
                    if !dt.get(a).is_empty() {
                        *dt.get_mut(a) = crate::structure::existing_identifier(a, dt.get(a))?;
                    }
                }
                dt.name.clear();
            }
            for (key, code) in page.designation.iter_mut().flatten() {
                let kind = kind_of(key)?;
                *code = if code.trim().is_empty() { String::new() } else { crate::structure::existing_code(kind, code)? };
            }
        }
        let known = tags_of(chosen.iter().filter_map(|&i| from.pages.get(i)));
        for (tag, new) in &mut checked.tags {
            if !known.contains(tag) {
                return Err(tr_fmt!("Device {} is not on the pages to copy", tag));
            }
            *new = new.trim().to_string();
            ops::check_tag(new)?;
        }
        Ok(checked)
    }
}

/// What a copy would give: the full names of its pages with those of the source, whether they
/// replace a page, and the device tags that change or not.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Preview {
    pub pages: Vec<PreviewPage>,
    /// Tag in the source and tag of the copy, in the order of their names.
    pub tags: Vec<(String, String)>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct PreviewPage {
    pub from: String,
    pub to: String,
    /// The name without its designation.
    pub name: String,
    pub replaces: bool,
}

/// The [`Preview`] of [`copy_pages_adapted`], made on a copy of `to`; its error is that of the copy.
pub fn preview(from: &Project, chosen: &[usize], to: &Project, at: usize, folders: Option<Folders>, adapt: &Adapt) -> Result<Preview, String> {
    let before: BTreeSet<u64> = to.pages.iter().map(|p| p.id).collect();
    let mut trial = to.clone();
    let copied = copy_pages_adapted(from, chosen, &mut trial, at, folders, adapt)?;
    let page = |(id, &i): (&u64, &usize)| {
        let page = trial.pages.iter().find(|p| p.id == *id)?;
        Some(PreviewPage { from: from.page_full_name(&from.pages[i]), to: trial.page_full_name(page), name: page.name.clone(), replaces: before.contains(id) })
    };
    let pages = copied.pages.iter().zip(chosen).filter_map(page).collect();
    let mut tags: Vec<(String, String)> = copied.tags.into_iter().collect();
    tags.sort_by(|a, b| natural_cmp(&a.0, &b.0));
    Ok(Preview { pages, tags })
}

fn kind_of(key: &str) -> Result<&'static PageAspectKind, String> {
    crate::structure::page_aspect(key).ok_or_else(|| tr_fmt!("Unknown page aspect: {}", key))
}

/// The checked changes of a copy and the pages of the target its copies replace.
pub(super) struct Plan {
    adapt: Adapt,
    /// By chosen page: the id of the page of the target its copy replaces.
    replaces: Vec<Option<u64>>,
    /// The tags of the devices on the replaced pages.
    kept: BTreeSet<String>,
}

impl Plan {
    /// Checks `adapt` and takes the pages its copies replace out of `to`: an empty page holds
    /// the place of each until its copy comes ([`Plan::take_place`]).
    pub(super) fn new(from: &Project, chosen: &[usize], to: &mut Project, at: usize, adapt: &Adapt) -> Result<Plan, String> {
        let adapt = adapt.check(from, chosen)?;
        let mut plan = Plan { adapt, replaces: vec![None; chosen.len()], kept: BTreeSet::new() };
        if !plan.adapt.overwrite {
            return Ok(plan);
        }
        let section = crate::sections::prefix(to, crate::sections::section_at(to, at.min(to.pages.len())));
        for (n, &i) in chosen.iter().enumerate() {
            let mut page = Page::new(0, &from.pages[i].name, "", from.pages[i].kind);
            Dt::of_page(&from.pages[i]).apply_to(&mut page);
            page.designation = from.pages[i].designation.clone();
            plan.change(n, &mut page);
            let given = plan.name_of(n);
            let name = given.unwrap_or_else(|| format!("{section}{}", crate::sections::local_name(from, i)));
            let Some(old) = crate::structure::taken_by(to, None, &name, &to.page_designation(&page)) else { continue };
            let id = to.pages[old].id;
            if to.pages[old].locked {
                return Err(tr_fmt!("Page {} is released and cannot be replaced", to.page_full_name(&to.pages[old])));
            }
            if !plan.replaces.contains(&Some(id)) {
                plan.replaces[n] = Some(id);
            }
        }
        plan.empty_replaced(to);
        Ok(plan)
    }

    fn empty_replaced(&mut self, to: &mut Project) {
        let replaced: BTreeSet<u64> = self.replaces.iter().flatten().copied().collect();
        self.kept = tags_of(to.pages.iter().filter(|p| replaced.contains(&p.id)));
        for page in to.pages.iter_mut().filter(|p| replaced.contains(&p.id)) {
            let mut empty = Page::new(page.id, &page.name, "", page.kind);
            Dt::of_page(page).apply_to(&mut empty);
            (empty.section, empty.designation) = (page.section, page.designation.clone());
            *page = empty;
        }
        // Drawn nowhere else: the copies bring the data of these devices, as the source has it.
        let still: BTreeSet<String> = tags_of(&to.pages).into_iter().chain(to.switched_off().flat_map(|i| i.symbols()).map(|s| s.tag.clone())).chain(to.layout.enclosures.iter().flat_map(|e| &e.items).map(|i| i.tag.clone())).collect();
        for tag in self.kept.iter().filter(|t| !still.contains(*t)) {
            to.devices.remove(tag);
            to.strips.remove(tag);
            to.plugs.remove(tag);
            to.plc_cards.remove(tag);
            to.cables.retain(|c| &c.tag != tag);
        }
    }

    /// Tags the copies keep although the target uses them: those of the replaced pages.
    pub(super) fn keeps(&self, tag: &str) -> bool {
        self.kept.contains(tag)
    }

    /// The name the copy of chosen page `n` is given.
    pub(super) fn name_of(&self, n: usize) -> Option<String> {
        self.adapt.pages.get(n).and_then(|p| p.name.as_deref()).map(str::trim).filter(|n| !n.is_empty()).map(String::from)
    }

    pub(super) fn automatic_names(&self) -> bool {
        self.adapt.automatic_names
    }

    /// Changes structure, page aspects and description of the copy of chosen page `n`.
    fn change(&self, n: usize, page: &mut Page) {
        if let Some(change) = self.adapt.pages.get(n) {
            change.apply_to(page);
        }
    }

    /// Takes the place of the page the copy of chosen page `n` replaces: where to insert the copy, and
    /// the page that was there (emptied) with its id and section.
    pub(super) fn take_place(&self, n: usize, to: &mut Project) -> Option<(usize, Page)> {
        let id = self.replaces[n]?;
        let at = to.pages.iter().position(|p| p.id == id)?;
        Some((at, to.pages.remove(at)))
    }

    /// Gives the staged pages their structure and their devices their tags: the given one, else
    /// the one of the new structure, else a free number where the target uses the tag.
    pub(super) fn apply(&self, from: &Project, stage: &mut Project, to: &mut Project, copied: &mut Copied) -> Result<(), String> {
        let tags = tags_of(&stage.pages);
        let mut wanted: BTreeMap<String, String> = BTreeMap::new();
        let kinds = if to.structures.device_schemes.is_empty() { Default::default() } else { stage.all_device_kinds() };
        // With the aspects that only describe a device in the source: the target can name it by them.
        let full: BTreeMap<String, String> = tags.iter().filter(|_| !stage.structures.device_schemes.is_empty()).map(|t| (t.clone(), stage.device_structure(t).tag())).collect();
        let full = |tag: &String| full.get(tag).unwrap_or(tag).clone();
        for n in 0..stage.pages.len() {
            let old = Dt::of_page(&stage.pages[n]);
            self.change(n, &mut stage.pages[n]);
            let new = Dt::of_page(&stage.pages[n]);
            if old != new {
                // A device drawn on several pages follows the first of them.
                for tag in tags_of([&stage.pages[n]]) {
                    let moved = to.structures.identity(kinds.get(&tag), &new.complete(&old.relative(&full(&tag))));
                    wanted.entry(tag).or_insert(moved);
                }
            }
        }
        // The target names devices by its own schemes, on pages that keep their structure too.
        for tag in &tags {
            let named = to.structures.identity(kinds.get(tag), &full(tag));
            if named != *tag {
                wanted.entry(tag.clone()).or_insert(named);
            }
        }
        for (tag, new) in &self.adapt.tags {
            wanted.insert(tag.clone(), new.clone());
        }
        let used = |prj: &Project| -> BTreeSet<String> {
            prj.all_tags().into_iter().chain(prj.unplaced_tags().map(String::from))
                .chain(prj.cables.iter().map(|c| c.tag.clone())).chain(prj.harnesses.iter().map(|h| h.tag.clone())).collect()
        };
        let taken: BTreeSet<String> = used(to).into_iter().filter(|t| !self.keeps(t)).collect();
        // The stage still holds the devices and cables of the source's other pages: a new number
        // must name none of them, or the copy would take their data.
        let mut reserved: BTreeSet<String> = tags.iter().cloned().chain(used(to)).chain(used(from)).chain(wanted.values().cloned()).collect();
        // The devices nested in one that gets a new number follow it, but for those with a tag of their own.
        let free: BTreeSet<String> = tags.iter().filter(|t| !self.adapt.tags.contains_key(*t)).map(|t| wanted.get(t).unwrap_or(t).clone()).collect();
        let mut nested = std::collections::HashMap::new();
        crate::ops::renumber_nested(to, &free, |t| taken.contains(t), &taken, &mut reserved, &mut nested);
        let mut given: BTreeSet<String> = BTreeSet::new();
        let mut renames: Vec<(String, String)> = Vec::new();
        for tag in &tags {
            let want = wanted.get(tag).unwrap_or(tag);
            let follows = nested.get(want).filter(|_| !self.adapt.tags.contains_key(tag)).filter(|n| !given.contains(*n));
            let new = if let Some(follows) = follows {
                follows.clone()
            } else if !taken.contains(want) && !given.contains(want) {
                want.clone()
            } else if self.adapt.tags.contains_key(tag) {
                return Err(crate::error_kind::coded(crate::error_kind::ErrorKind::NameConflict, tr_fmt!("Device {} already exists", want)));
            } else {
                let dt = Dt::parse(want);
                let letter = crate::structure::letters_of(&dt.name).unwrap_or_else(|| "X".into());
                let new = to.allocate_tag_reserved(&dt.structure(), &letter, &reserved);
                reserved.insert(new.clone());
                new
            };
            given.insert(new.clone());
            copied.tags.insert(tag.clone(), new.clone());
            if &new != tag {
                if taken.contains(want) || self.adapt.tags.contains_key(tag) || &new != want {
                    copied.renamed.push((tag.clone(), new.clone()));
                }
                renames.push((tag.clone(), new));
            }
        }
        rename_all(stage, renames);
        // A device that stays in the target beside its replaced page keeps the data it has there.
        for tag in &self.kept {
            if to.devices.contains_key(tag) || to.strips.contains_key(tag) || to.plugs.contains_key(tag) || to.plc_cards.contains_key(tag) || to.cable(tag).is_some() {
                stage.devices.remove(tag);
                stage.strips.remove(tag);
                stage.plugs.remove(tag);
                stage.plc_cards.remove(tag);
                stage.cables.retain(|c| &c.tag != tag);
            }
        }
        Ok(())
    }
}

/// Renames devices of the staged project at once: a tag another one has first goes through a
/// name nothing has, so that tags can be exchanged and no device joins another.
fn rename_all(stage: &mut Project, mut renames: Vec<(String, String)>) {
    let mut names: BTreeSet<String> = stage.all_tags().into_iter().chain(stage.unplaced_tags().map(String::from)).chain(stage.cables.iter().map(|c| c.tag.clone())).collect();
    let mut n = 0;
    for i in 0..renames.len() {
        let new = renames[i].1.clone();
        if !names.contains(&new) {
            continue;
        }
        let aside = loop {
            n += 1;
            let name = format!("-X{n}.aside");
            if !names.contains(&name) {
                break name;
            }
        };
        ops::rename_device(stage, &new, &aside);
        names.remove(&new);
        names.insert(aside.clone());
        for r in renames.iter_mut().filter(|r| r.0 == new) {
            r.0 = aside.clone();
        }
    }
    for (old, new) in &renames {
        ops::rename_device(stage, old, new);
    }
}

#[cfg(test)]
mod tests;
