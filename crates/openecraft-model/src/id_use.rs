//! What gives the devices and the structure levels of a project their ids, counted per page (roadmap 1.2): after an edit
//! of what pages hold only the tags and levels that came or went are synced ([`Project::sync_ids_of`]), with the same
//! result as the walk of the whole project ([`Project::sync_device_ids`]).

use crate::identity::{bind_cable, bind_symbol, page_refs, page_settled, Cables, REF_FIELDS};
use crate::model::structure::{split_level, StructureSegment};
use crate::model::{natural_cmp, Page, PageList, Project, SymbolInst};
use crate::options::{item_ids, Item};
use crate::structure::segments::{dt_levels, page_levels, structure_prefix};
use crate::structure::{Aspect, Dt};
use std::collections::{BTreeSet, HashMap, HashSet};
use std::hash::Hash;
use std::sync::Arc;

/// The device tags and structure levels a project uses, each with how many use it, and the pages they were counted on:
/// a page changed since is told by its address, not by its content.
pub struct IdUse {
    pages: Vec<Arc<Page>>,
    tags: HashMap<String, usize>,
    /// Structures of the tags: most share one, so only the distinct ones are parsed.
    prefixes: HashMap<String, usize>,
    /// Per aspect; a level counts for every level above it too.
    levels: [HashMap<String, usize>; 6],
    /// The tags that holders beside the pages show (panel layout, side tables): one that comes or goes binds them anew.
    held: HashSet<String>,
    /// The functions the further placements name, and the devices with an auxiliary function.
    functions: HashMap<u64, usize>,
    auxiliary: HashMap<String, usize>,
    /// Two objects of the file counted have one id: that one is gone from its page does not tell that it is gone.
    repeats: bool,
}

/// The tags and levels whose count left zero or came to it.
#[derive(Default)]
struct Moved {
    tags: BTreeSet<String>,
    levels: HashSet<(Aspect, String)>,
}

/// Counts `key` once more (`add`) or once less. Whether it is the first or was the last.
fn count<K: Eq + Hash + std::borrow::Borrow<Q>, Q: ?Sized + Eq + Hash + ToOwned<Owned = K>>(counts: &mut HashMap<K, usize>, key: &Q, add: bool) -> bool {
    match counts.get_mut(key) {
        Some(n) if add => {
            *n += 1;
            false
        }
        Some(n) if *n > 1 => {
            *n -= 1;
            false
        }
        Some(_) => counts.remove(key).is_some(),
        None if add => counts.insert(key.to_owned(), 1).is_none(),
        None => false,
    }
}

/// The symbols of the page, then its switched-off ones.
fn symbols(pg: &Page) -> impl Iterator<Item = &SymbolInst> {
    pg.symbols.iter().chain(pg.switched_off.iter().flat_map(|s| s.item.symbols()))
}

/// The ids of what is on the page, also switched off.
fn ids_on(pg: &Page) -> impl Iterator<Item = u64> + '_ {
    let off = pg.switched_off.iter().flat_map(|s| {
        let on = if let Item::Page(pg) = &s.item { item_ids(pg) } else { Vec::new() };
        std::iter::once(s.item.id()).chain(on)
    });
    item_ids(pg).into_iter().chain(off)
}

impl IdUse {
    /// Counts what `prj` uses, whose ids are current with the pages `pages` ([`Project::device_ids_current`]): those it
    /// was edited from, when only what is on its pages changed since. The project stays as it is.
    pub fn of(prj: &mut Project, pages: &PageList) -> IdUse {
        let mut used = IdUse {
            pages: pages.as_arcs().to_vec(),
            tags: HashMap::new(),
            prefixes: HashMap::new(),
            levels: Default::default(),
            held: HashSet::new(),
            functions: HashMap::new(),
            auxiliary: HashMap::new(),
            repeats: false,
        };
        let mut moved = Moved::default();
        prj.tags_beside_pages().for_each(|t| used.count_tag(t, true, &mut moved));
        prj.levels_beside_pages(&mut |a, id| count_level(&mut used.levels, a, id, true, &mut moved));
        prj.model_options.held_items().flat_map(Item::symbols).for_each(|s| used.count_links(s, true));
        for pg in pages {
            used.count_page(pg, true, &mut moved);
        }
        // Read beside the walk, which takes every holder to change it: an enclosure another project shares would be copied.
        let enclosures = std::mem::take(&mut prj.layout.enclosures);
        for e in enclosures.iter() {
            let own = [(&e.device_tag, e.device), (&e.owner_device, e.owner)];
            let items = e.items.iter().flat_map(|i| [(&i.tag, i.device), (&i.owner_device, i.owner)]);
            for (text, r) in own.into_iter().chain(items) {
                if (!text.is_empty() || r.id().is_some()) && !used.held.contains(text.as_str()) {
                    used.held.insert(text.clone());
                }
            }
        }
        let held = std::cell::RefCell::new(&mut used.held);
        for field in REF_FIELDS.into_iter().filter(|f| *f != "pages") {
            prj.each_ref_mut(
                Some(field),
                false,
                |_, _, s| _ = held.borrow_mut().insert(s.tag.clone()),
                |_, _, _| {},
                |_, text, _| {
                    if !held.borrow().contains(text.as_str()) {
                        held.borrow_mut().insert(text.clone());
                    }
                },
            );
        }
        prj.layout.enclosures = enclosures;
        if !prj.property_rows.is_empty() {
            let mut ids = HashSet::new();
            // On the pages counted: the edit may have deleted one of the two.
            let now = std::mem::replace(&mut prj.pages, pages.clone());
            used.repeats = !prj.object_ids().into_iter().all(|id| ids.insert(id));
            prj.pages = now;
        }
        used
    }

    fn count_tag(&mut self, tag: &str, add: bool, moved: &mut Moved) {
        if tag.is_empty() || !count(&mut self.tags, tag, add) {
            return;
        }
        moved.tags.insert(tag.to_string());
        let prefix = structure_prefix(tag);
        if !prefix.is_empty() && count(&mut self.prefixes, prefix, add) {
            dt_levels(&Dt::parse(prefix), &mut |a, id| count_level(&mut self.levels, a, id, add, moved));
        }
    }

    fn count_links(&mut self, s: &SymbolInst, add: bool) {
        if s.is_placement() {
            count(&mut self.functions, &s.function, add);
        }
        if s.auxiliary {
            count(&mut self.auxiliary, s.tag.as_str(), add);
        }
    }

    fn count_page(&mut self, pg: &Page, add: bool, moved: &mut Moved) {
        for s in symbols(pg) {
            self.count_tag(&s.tag, add, moved);
            self.count_links(s, add);
        }
        page_levels(pg, &mut |a, id| count_level(&mut self.levels, a, id, add, moved));
    }

    /// The places of the pages of `prj` that are others than those counted; `None`: the list of pages is another.
    fn changed(&self, prj: &Project) -> Option<Vec<usize>> {
        let now = prj.pages.as_arcs();
        let changed: Vec<usize> = (0..now.len()).filter(|&i| self.pages.get(i).is_none_or(|old| !Arc::ptr_eq(old, &now[i]))).collect();
        let same = now.len() == self.pages.len() && changed.iter().all(|&i| self.pages[i].id == now[i].id);
        same.then_some(changed)
    }

    /// Whether what changed on the pages of `prj` since they were counted may concern a further placement or an auxiliary
    /// function: what they have to follow ([`crate::placements::changes`]) and may refuse ([`crate::placements::refused`]).
    pub fn placements_concerned(&self, prj: &Project) -> bool {
        let Some(changed) = self.changed(prj) else { return true };
        let linked = |s: &SymbolInst| s.is_placement() || s.auxiliary || self.functions.contains_key(&s.id) || self.auxiliary.contains_key(s.tag.as_str());
        changed.into_iter().any(|i| {
            let (old, new) = (&*self.pages[i], &prj.pages[i]);
            let links = !self.functions.is_empty() || !self.auxiliary.is_empty() || symbols(new).any(|s| s.is_placement() || s.auxiliary);
            if !links {
                return false;
            }
            if old.locked != new.locked || old.kind != new.kind || old.type_key != new.type_key || old.switched_off != new.switched_off {
                return true;
            }
            let was: HashMap<u64, &SymbolInst> = old.symbols.iter().map(|s| (s.id, s)).collect();
            let is: HashMap<u64, &SymbolInst> = new.symbols.iter().map(|s| (s.id, s)).collect();
            let differs = |s: &SymbolInst, other: &HashMap<u64, &SymbolInst>| other.get(&s.id).is_none_or(|o| *o != s);
            old.symbols.iter().any(|s| differs(s, &is) && linked(s)) || new.symbols.iter().any(|s| differs(s, &was) && linked(s))
        })
    }
}

fn count_level(levels: &mut [HashMap<String, usize>; 6], aspect: Aspect, id: &str, add: bool, moved: &mut Moved) {
    let mut level = id;
    loop {
        if count(&mut levels[aspect as usize], level, add) {
            moved.levels.insert((aspect, level.to_string()));
        }
        match split_level(aspect, level) {
            Some((above, _, _)) => level = above,
            None => return,
        }
    }
}

impl Project {
    /// [`Project::sync_device_ids`] after an edit of what is on the pages, for what it changed: `used` was counted
    /// on the project before it, whose ids were current (or on another one an undo of such edits led away from, when no
    /// values of objects changed). It counts the pages as they are now afterwards. `false`: the list
    /// of pages changed or the counts are no longer of the project, nothing was done.
    pub fn sync_ids_of(&mut self, used: &mut IdUse) -> bool {
        let Some(changed) = used.changed(self) else { return false };
        if changed.is_empty() {
            return true;
        }
        let mut moved = Moved::default();
        // The new pages first: what stays in use never comes to zero.
        for &i in &changed {
            used.count_page(&self.pages[i], true, &mut moved);
        }
        let old: Vec<Arc<Page>> = changed.iter().map(|&i| used.pages[i].clone()).collect();
        for pg in &old {
            used.count_page(pg, false, &mut moved);
        }
        let (mut gone, rekeyed) = self.sync_levels_of(used, moved.levels);
        gone.extend(self.sync_names_of(used, &moved.tags));
        if moved.tags.iter().any(|t| used.held.contains(t)) {
            self.bind_devices();
        } else {
            let cables = Cables::of(&self.cables);
            for &i in &changed {
                if !page_settled(&self.pages[i], &self.names, &cables) {
                    page_refs(&mut self.pages[i], &self.names, &cables, &mut bind_symbol, &mut bind_cable);
                }
            }
        }
        if !self.property_rows.is_empty() {
            let there: HashSet<u64> = changed.iter().flat_map(|&i| ids_on(&self.pages[i])).collect();
            gone.extend(old.iter().flat_map(|pg| ids_on(pg)).filter(|id| !there.contains(id)));
            self.drop_rows_of(gone, used.repeats);
        }
        for i in changed {
            used.pages[i] = self.pages.as_arcs()[i].clone();
        }
        if rekeyed {
            // A counter now keeps the row it moved to, which the counts do not know: they are of no page list any more, so
            // the next sync is the whole one.
            used.pages.clear();
        }
        true
    }

    /// The rows of the structure levels `moved`: one that is needed now gets a row, that of one nothing needs goes. Gives
    /// the ids of the rows that went, and whether a counter moved from the text of a level to its row.
    fn sync_levels_of(&mut self, used: &IdUse, moved: HashSet<(Aspect, String)>) -> (Vec<u64>, bool) {
        let (mut gone, mut missing) = (Vec::new(), Vec::new());
        for (aspect, id) in moved {
            let segments = &mut self.structures.segments;
            let row = segments.iter().position(|s| s.aspect == aspect && s.identifier == id);
            match (used.levels[aspect as usize].contains_key(&id), row) {
                (false, Some(i)) => gone.push(segments.remove(i).id),
                (true, None) => missing.push((aspect, id)),
                _ => {}
            }
        }
        if gone.is_empty() && missing.is_empty() {
            return (gone, false);
        }
        missing.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| natural_cmp(&a.1, &b.1)));
        for (aspect, identifier) in missing {
            let id = self.new_id();
            self.structures.segments.push(StructureSegment::new(id, aspect, identifier));
        }
        self.structures.sort();
        let rekeyed = self.numbering.key_by_ids(&self.structures);
        (gone, rekeyed)
    }

    /// The ids of the devices `moved`, as [`Project::sync_levels_of`] for the levels.
    fn sync_names_of(&mut self, used: &IdUse, moved: &BTreeSet<String>) -> Vec<u64> {
        let mut gone = Vec::new();
        for tag in moved {
            if used.tags.contains_key(tag) {
                if !self.names.contains_key(tag) {
                    let id = self.new_id();
                    self.names.insert(tag.clone(), id);
                    self.adopt_device_id(tag);
                }
            } else if crate::model::names::lost_rows(tag).is_empty() {
                gone.extend(self.names.remove(tag));
            }
        }
        gone
    }

    /// Drops the values of the objects `gone`, but those of a removed definition or of a property this version does not know.
    fn drop_rows_of(&mut self, mut gone: Vec<u64>, repeats: bool) {
        gone.retain(|id| *id != 0 && self.property_rows.of_object(*id).next().is_some());
        if gone.is_empty() {
            return;
        }
        if repeats {
            let live = self.live_ids();
            gone.retain(|id| !live.contains(id));
        }
        let known: BTreeSet<_> = {
            let schema = crate::schema::Schema::of(self);
            gone.iter().flat_map(|id| self.property_rows.of_object(*id)).map(|(p, ..)| p).filter(|p| schema.by_id(*p).is_some()).collect()
        };
        self.property_rows.remove_objects(gone, |p| known.contains(&p));
    }
}

#[cfg(test)]
mod tests;
