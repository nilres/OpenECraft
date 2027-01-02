//! What changes on pages while they are copied (roadmap F02.4): their structure, names,
//! descriptions and device tags, and pages of the target they replace.

use super::*;
use crate::device_boxes::nested_in;
use crate::error_kind::{coded, ErrorKind};
use crate::structure::{Aspect, Dt};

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

/// The changes of copied pages.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Adapt {
    /// One per chosen page, in their order; a page without one stays as in the source.
    pub pages: Vec<PageAdapt>,
    /// Tags of the source (complete) and the tags their copies get, refused when the target
    /// uses the tag for another device. Devices nested in one follow it.
    pub tags: BTreeMap<String, String>,
    /// A page of the target with the name of a copy is replaced by it: the copy takes its place
    /// and its id, and the devices drawn on the replaced page keep their tags.
    pub overwrite: bool,
    /// The copies get the next number after the highest one of their structure or section.
    pub automatic_names: bool,
}

impl Adapt {
    /// The changes that leave out what the target does not use: structure aspects its pages do
    /// not have.
    pub fn fitting(from: &Project, chosen: &[usize], to: &Project) -> Adapt {
        let used = to.structures.page_aspects();
        let fit = |page: &Page| {
            let dt = Dt::of_page(page);
            let mut fitted = dt.clone();
            Aspect::ALL.into_iter().filter(|a| !used.contains(a)).for_each(|a| fitted.get_mut(a).clear());
            PageAdapt { structure: (fitted != dt).then_some(fitted), ..Default::default() }
        };
        Adapt { pages: chosen.iter().filter_map(|&i| from.pages.get(i)).map(fit).collect(), ..Default::default() }
    }

    /// Whether the copies are those of an unchanged copy.
    pub fn is_plain(&self) -> bool {
        *self == Adapt { pages: vec![PageAdapt::default(); self.pages.len()], ..Default::default() }
    }

    /// The changes as they can be used: a new identifier, code or tag follows the rules and the
    /// notation of the target, one the page has already stays.
    fn checked(&self, from: &Project, chosen: &[usize], to: &Project) -> Result<Adapt, String> {
        let notation = &to.structures.notation;
        let mut checked = self.clone();
        for (change, &i) in checked.pages.iter_mut().zip(chosen) {
            let page = &from.pages[i];
            if let Some(dt) = &mut change.structure {
                let old = Dt::of_page(page);
                for a in Aspect::ALL {
                    if dt.get(a) != old.get(a) {
                        *dt.get_mut(a) = crate::structure::check_identifier_in(notation, a, dt.get(a))?;
                    }
                }
                dt.name.clear();
            }
            for (key, code) in change.designation.iter_mut().flatten() {
                let kind = crate::structure::page_aspect(key).ok_or_else(|| tr_fmt!("Unknown page aspect: {}", key))?;
                if page.designation.get(key) != Some(&*code) {
                    *code = crate::structure::check_code(kind, code)?;
                }
            }
        }
        let known = tags_of(chosen.iter().map(|&i| &from.pages[i]));
        for (tag, new) in &mut checked.tags {
            if !known.contains(tag) {
                return Err(coded(ErrorKind::NotFound, tr_fmt!("Device {} is not on the pages to copy", tag)));
            }
            *new = new.trim().to_string();
            ops::check_tag_in(notation, new)?;
        }
        Ok(checked)
    }
}

/// What a copy would give.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Preview {
    pub pages: Vec<PreviewPage>,
    /// Tag in the source and tag of the copy, in the order of their names.
    pub tags: Vec<(String, String)>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct PreviewPage {
    /// The full names in the source and of the copy.
    pub from: String,
    pub to: String,
    /// The name of the copy without its designation.
    pub name: String,
    /// The id of the page of the target the copy replaces.
    pub replaces: Option<u64>,
}

/// The [`Preview`] of [`copy_pages_adapted`], made on a copy of `to`; its error is that of the copy.
pub fn preview(from: &Project, chosen: &[usize], to: &Project, at: usize, folders: Option<Folders>, adapt: &Adapt) -> Result<Preview, String> {
    let before: BTreeSet<u64> = to.pages.iter().map(|p| p.id).collect();
    let mut trial = to.clone();
    let copied = copy_pages_adapted(from, chosen, &mut trial, at, folders, adapt)?;
    let page = |(id, &i): (&u64, &usize)| {
        let page = trial.pages.iter().find(|p| p.id == *id)?;
        Some(PreviewPage {
            from: crate::structure::page_full_name(&from.pages[i]),
            to: crate::structure::page_full_name(page),
            name: page.name.clone(),
            replaces: before.contains(id).then_some(*id),
        })
    };
    let pages = copied.pages.iter().zip(chosen).filter_map(page).collect();
    let mut tags: Vec<(String, String)> = copied.tags.into_iter().collect();
    tags.sort_by(|a, b| natural_cmp(&a.0, &b.0));
    Ok(Preview { pages, tags })
}

/// The checked changes of a copy and the pages of the target its copies replace.
pub(super) struct Plan {
    adapt: Adapt,
    /// By chosen page: the id of the page of the target its copy replaces.
    replaces: Vec<Option<u64>>,
    /// The tags of the devices on the replaced pages: the copies may have them.
    kept: BTreeSet<String>,
    /// Those of them the target uses beside the replaced pages too: their data stays.
    stays: BTreeSet<String>,
}

impl Plan {
    /// Checks `adapt` and empties the pages of `to` its copies replace: each holds its place
    /// until its copy comes ([`Plan::take_place`]). Released pages are refused. `within`: a copy
    /// within the project, where no page is replaced by its own copy.
    pub(super) fn new(from: &Project, chosen: &[usize], to: &mut Project, at: usize, within: bool, adapt: &Adapt) -> Result<Plan, String> {
        let adapt = adapt.checked(from, chosen, to)?;
        let mut plan = Plan { adapt, replaces: vec![None; chosen.len()], kept: BTreeSet::new(), stays: BTreeSet::new() };
        if !plan.adapt.overwrite {
            return Ok(plan);
        }
        let section = crate::sections::prefix(to, crate::sections::section_at(to, at));
        for (n, &i) in chosen.iter().enumerate() {
            let mut page = outline(&from.pages[i]);
            plan.change(n, &mut page);
            let name = plan.name_of(n).map_or_else(|| format!("{section}{}", crate::sections::local_name(from, i)), String::from);
            let Some(old) = crate::structure::taken_by(to, None, &name, &crate::structure::page_designation(&page)) else { continue };
            let id = to.pages[old].id;
            let itself = within && chosen.iter().any(|&c| from.pages[c].id == id);
            if !itself && !plan.replaces.contains(&Some(id)) {
                plan.replaces[n] = Some(id);
            }
        }
        let refusal = released::Refusal::of(to, plan.replaces.iter().flatten().copied());
        if !refusal.is_empty() {
            return Err(refusal.refuse());
        }
        plan.empty_replaced(to);
        Ok(plan)
    }

    fn empty_replaced(&mut self, to: &mut Project) {
        let places: Vec<usize> = to.pages.iter().enumerate().filter(|(_, p)| self.replaces.contains(&Some(p.id))).map(|(i, _)| i).collect();
        self.kept = tags_of(places.iter().map(|&i| &to.pages[i]));
        for i in places {
            to.pages[i] = outline(&to.pages[i]);
        }
        let mounted = to.layout.enclosures.iter().flat_map(|e| std::iter::once(&e.device_tag).chain(e.items.iter().map(|i| &i.tag)));
        let off = to.switched_off().flat_map(|i| i.symbols()).map(|s| &s.tag);
        let used: BTreeSet<String> = tags_of(&to.pages).into_iter().chain(mounted.chain(off).cloned()).collect();
        self.stays = self.kept.intersection(&used).cloned().collect();
    }

    /// The name the copy of chosen page `n` is given.
    fn name_of(&self, n: usize) -> Option<&str> {
        self.adapt.pages.get(n)?.name.as_deref().map(str::trim).filter(|n| !n.is_empty())
    }

    /// Names the copy of chosen page `n` that comes to position `at` of `to`, in the place of `old` if it
    /// replaces a page: as that page, as given, or by its number `local` in the source (see [`page_name`]).
    /// Returns whether the name is a new number.
    pub(super) fn name(&self, n: usize, local: &str, to: &Project, at: usize, old: Option<&Page>, page: &mut Page) -> Result<bool, String> {
        let (name, number) = match (old, self.name_of(n)) {
            (Some(old), _) => (old.name.clone(), false),
            (None, Some(name)) => (crate::structure::page_name::check(to, None, name, &crate::structure::page_designation(page))?, false),
            (None, None) => page_name(to, at, if self.adapt.automatic_names { "" } else { local }, page),
        };
        page.name = name;
        Ok(number)
    }

    /// Changes structure, page aspects and description of the copy of chosen page `n`.
    fn change(&self, n: usize, page: &mut Page) {
        let Some(change) = self.adapt.pages.get(n) else { return };
        if let Some(dt) = &change.structure {
            dt.apply_to(page);
        }
        if let Some(codes) = &change.designation {
            page.designation = codes.iter().filter(|(_, c)| !c.is_empty()).map(|(k, c)| (k.clone(), c.clone())).collect();
        }
        if let Some(description) = &change.description {
            page.description = description.trim().to_string();
        }
    }

    /// Takes out the page the copy of chosen page `n` replaces: its place, and the page (emptied).
    pub(super) fn take_place(&self, n: usize, to: &mut Project) -> Option<(usize, Page)> {
        let id = self.replaces[n]?;
        let at = to.pages.iter().position(|p| p.id == id)?;
        Some((at, to.pages.remove(at)))
    }

    /// Gives the staged pages their changes; returns the tags their devices are to have: the given one,
    /// that of the device they are nested in with theirs, else the one of the new structure. A device
    /// drawn on several pages follows the first of them.
    fn wanted(&self, stage: &mut Project, tags: &BTreeSet<String>) -> BTreeMap<String, String> {
        let mut wanted: BTreeMap<String, String> = BTreeMap::new();
        for n in 0..stage.pages.len() {
            let old = Dt::of_page(&stage.pages[n]);
            self.change(n, &mut stage.pages[n]);
            let new = Dt::of_page(&stage.pages[n]);
            for tag in tags_of([&stage.pages[n]]) {
                let moved = if old == new { tag.clone() } else { new.complete(&old.relative(&tag)) };
                wanted.entry(tag).or_insert(moved);
            }
        }
        let given = &self.adapt.tags;
        for tag in tags {
            let outer = given.iter().filter(|(outer, _)| *outer == tag || nested_in(tag, outer)).max_by_key(|(outer, _)| outer.len());
            if let Some((outer, new)) = outer {
                wanted.insert(tag.clone(), format!("{new}{}", &tag[outer.len()..]));
            }
        }
        wanted
    }

    /// Gives the staged pages their changes and their devices their tags: the wanted one, or a free
    /// number where the target or another copy has it. A tag given by hand that is used is refused.
    pub(super) fn apply(&self, from: &Project, stage: &mut Project, to: &mut Project, copied: &mut Copied) -> Result<(), String> {
        let tags = tags_of(&stage.pages);
        let wanted = self.wanted(stage, &tags);
        let by_hand = |tag: &str| self.adapt.tags.contains_key(tag);
        let used = |prj: &Project| -> BTreeSet<String> {
            prj.all_tags().into_iter().chain(prj.unplaced_tags().map(String::from))
                .chain(prj.cables.iter().map(|c| c.tag.clone())).chain(prj.harnesses.iter().map(|h| h.tag.clone())).collect()
        };
        let in_target = used(to);
        // The stage still holds the devices and cables of the source's other pages: a new
        // tag must name none of them, or the copy would take their data.
        let mut reserved: BTreeSet<String> = tags.iter().chain(&in_target).chain(wanted.values()).cloned().chain(used(from)).collect();
        let taken: BTreeSet<String> = in_target.difference(&self.kept).cloned().collect();
        let mut given: BTreeSet<String> = BTreeSet::new();
        for new in self.adapt.tags.values() {
            if taken.contains(new) || !given.insert(new.clone()) {
                return Err(coded(ErrorKind::NameConflict, tr_fmt!("Device {} already exists", new)));
            }
        }
        let come: BTreeSet<String> = wanted.iter().filter(|(tag, _)| !by_hand(tag)).map(|(_, want)| want.clone()).collect();
        let mut nested = std::collections::HashMap::new();
        ops::renumber_nested(to, &come, |t| taken.contains(t), &taken, &mut reserved, &mut nested);
        // Those that got a free number here, and the devices nested in them follow: a tag comes before those nested in it.
        let mut numbered: Vec<(&String, String)> = Vec::new();
        for tag in &tags {
            let want = &wanted[tag];
            let new = if by_hand(tag) {
                want.clone()
            } else {
                let outer = numbered.iter().rev().find(|(outer, _)| nested_in(tag, outer));
                let like = outer.map_or_else(|| nested.get(want).unwrap_or(want).clone(), |(outer, new)| format!("{new}{}", &tag[outer.len()..]));
                if taken.contains(&like) || given.contains(&like) {
                    let dt = Dt::parse(&like);
                    let letter = crate::structure::letters_of(&dt.name).unwrap_or_else(|| "X".into());
                    let new = to.allocate_tag_reserved(&dt.structure(), &letter, &reserved);
                    reserved.insert(new.clone());
                    numbered.push((tag, new.clone()));
                    new
                } else {
                    like
                }
            };
            given.insert(new.clone());
            if new != *want {
                copied.renamed.push((tag.clone(), new.clone()));
            }
            copied.tags.insert(tag.clone(), new);
        }
        rename_all(stage, copied.tags.iter().filter(|(old, new)| old != new).map(|(old, new)| (old.clone(), new.clone())).collect());
        // A device of a replaced page that is used elsewhere too keeps the data it has in the target, another gets that of the source.
        for tag in copied.tags.values().filter(|t| self.kept.contains(*t)) {
            forget_data(if self.stays.contains(tag) { &mut *stage } else { &mut *to }, tag);
        }
        Ok(())
    }
}

/// An empty page with the id, name, kind, section and designation of `page`.
fn outline(page: &Page) -> Page {
    let mut empty = Page::new(page.id, &page.name, "", page.kind);
    Dt::of_page(page).apply_to(&mut empty);
    (empty.section, empty.designation) = (page.section, page.designation.clone());
    empty
}

/// Removes the data of the device, strip, plug, PLC card or cable `tag`; the device keeps its id.
fn forget_data(prj: &mut Project, tag: &String) {
    if let Some(id) = prj.device_id(tag) {
        prj.property_rows.remove_objects([id], |_| true);
    }
    prj.devices.remove(tag);
    prj.strips.remove(tag);
    prj.plugs.remove(tag);
    prj.plc_cards.remove(tag);
    prj.cables.retain(|c| c.tag != *tag);
}

/// Renames devices of the staged project at once: another device that has a new tag first goes to a
/// tag nothing has, so that tags can be exchanged and no device joins another.
fn rename_all(stage: &mut Project, mut renames: Vec<(String, String)>) {
    let mut names: BTreeSet<String> = stage.all_tags().into_iter().chain(stage.unplaced_tags().map(String::from)).chain(stage.cables.iter().map(|c| c.tag.clone())).collect();
    for i in 0..renames.len() {
        let new = renames[i].1.clone();
        if !names.remove(&new) {
            continue;
        }
        let aside = (1..).map(|n| format!("-X{n}.aside")).find(|t| !names.contains(t)).unwrap_or_default();
        ops::rename_device(stage, &new, &aside);
        names.insert(aside.clone());
        for r in renames.iter_mut().filter(|r| r.0 == new) {
            r.0.clone_from(&aside);
        }
    }
    for (old, new) in &renames {
        ops::rename_device(stage, old, new);
    }
}

#[cfg(test)]
mod tests;
