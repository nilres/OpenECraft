//! The hidden ids ([`crate::objectid`]) of the objects of a project: all of them
//! listed, the ids of the devices (named by their tags), the client of a working copy.

use crate::model::Project;
use std::collections::{BTreeMap, BTreeSet};

impl Project {
    /// Every hidden id stored in the project: pages and the objects on them, the
    /// panel layout, cables, harnesses, field wiring, the parked content of options,
    /// the devices and the levels of the structure identifiers.
    pub fn object_ids(&self) -> Vec<u64> {
        let mut ids = Vec::new();
        for pg in &self.pages {
            ids.push(pg.id);
            ids.extend(crate::options::item_ids(pg));
        }
        for e in &self.layout.enclosures {
            ids.push(e.id);
            ids.extend(e.items.iter().map(|i| i.id));
            ids.extend(e.inner_walls.iter().map(|w| w.id).chain(e.paths.iter().map(|p| p.id)));
            ids.extend(e.planes.iter().map(|p| p.id));
        }
        for b in &self.layout.buildings {
            ids.push(b.id);
            ids.extend(b.levels.iter().map(|l| l.id).chain(b.shafts.iter().map(|s| s.id)));
        }
        ids.extend(self.layout.site_links.iter().map(|l| l.id));
        ids.extend(self.cables.iter().map(|c| c.id));
        ids.extend(self.harnesses.iter().map(|h| h.id));
        let f = &self.field;
        ids.extend(f.nodes.iter().map(|x| x.id).chain(f.segments.iter().map(|x| x.id)).chain(f.outlines.iter().map(|x| x.id)));
        ids.extend(f.bonds.iter().map(|x| x.id).chain(f.accessories.iter().map(|x| x.id)));
        ids.extend(self.model_options.ids());
        ids.extend(self.names.values());
        ids.extend(self.structures.segments.iter().map(|s| s.id).filter(|id| *id != 0));
        ids
    }

    /// The hidden id of the device with `tag`.
    pub fn device_id(&self, tag: &str) -> Option<u64> {
        self.names.get(tag).copied()
    }

    /// Tags that name a device: placed, unplaced and of the cabinet layouts.
    pub(crate) fn device_tags(&self) -> BTreeSet<&str> {
        let placed = self.pages.iter().flat_map(|pg| pg.symbols.iter()).map(|s| s.tag.as_str());
        placed.chain(self.unplaced_tags()).filter(|t| !t.is_empty()).collect()
    }

    /// Whether every device and every structure identifier has an id and no id is left
    /// over.
    pub(crate) fn device_ids_current(&self) -> bool {
        let tags = self.device_tags();
        tags.len() == self.names.keys().filter(|t| crate::model::names::lost_rows(t).is_empty()).count()
            && tags.iter().all(|t| self.names.contains_key(*t))
            && !self.has_dead_rows()
            && self.structure_ids_current()
    }

    /// Whether property rows of objects that are gone are left (see [`Project::sync_device_ids`]).
    fn has_dead_rows(&self) -> bool {
        if self.property_rows.is_empty() {
            return false;
        }
        let live = self.live_ids();
        let schema = crate::schema::Schema::of(self);
        self.property_rows.has_dead(|id| live.contains(&id), |p| schema.by_id(p).is_some())
    }

    /// The ids of all objects, and 0 for the project itself.
    fn live_ids(&self) -> BTreeSet<u64> {
        self.object_ids().into_iter().chain([0]).collect()
    }

    /// Gives every device without one an id and drops the ids of devices that are
    /// gone. A renamed device brings its id along ([`crate::ops::rename_device`]). The
    /// levels of the structure identifiers get theirs too ([`Project::sync_structure_ids`]).
    pub fn sync_device_ids(&mut self) {
        self.sync_structure_ids();
        let tags: BTreeSet<String> = self.device_tags().into_iter().map(String::from).collect();
        // The id of a name whose structure row the file lacks stays (`verify` lists it): its values stay with it.
        self.names.retain(|t, _| tags.contains(t) || !crate::model::names::lost_rows(t).is_empty());
        for tag in tags {
            if !self.names.contains_key(&tag) {
                let id = self.new_id();
                self.names.insert(tag, id);
            }
        }
        self.adopt_device_ids();
        self.bind_devices();
        // The values of an object that is gone go with it; those of a removed definition
        // or of a property this version does not know stay, hidden.
        if self.has_dead_rows() {
            let live = self.live_ids();
            let known: BTreeSet<_> = self.property_rows.props().into_iter().filter(|p| crate::schema::Schema::of(self).by_id(*p).is_some()).collect();
            self.property_rows.retain_objects(|id| live.contains(&id), |p| known.contains(&p));
        }
    }

    /// The keys of the library items by kind, as the library files of a project folder
    /// name them (`storage::library`): one item of a kind per key.
    pub fn library_keys(&self) -> [(&'static str, Vec<&str>); 12] {
        fn names<T>(list: &[T], key: impl Fn(&T) -> &str) -> Vec<&str> {
            list.iter().map(key).filter(|k| !k.is_empty()).collect()
        }
        let (forms, db) = (&self.forms, &self.property_db);
        [
            ("part", names(&self.parts, |p| &p.number)),
            ("symbol", names(&self.symbols[..], |s| &s.key)),
            ("title_block", names(&forms.title_blocks, |f| &f.name)),
            ("plot_frame", names(&forms.frames, |f| &f.name)),
            ("macro", names(&self.layout.macros, |m| &m.name)),
            ("report_scheme", names(&forms.schemes, |s| &s.name)),
            ("property_scheme", names(&db.schemes, |s| &s.name)),
            ("function_definition", names(&db.functions, |f| &f.key)),
            ("property", names(&db.properties, |p| &p.key)),
            ("table", names(&db.replacements, |t| &t.name)),
            ("page_template", names(&self.page_templates, |t| &t.name)),
            ("layer", names(&self.layers, |l| &l.name)),
        ]
    }

    /// Whether every library item has its own hidden id and no id is left over.
    fn library_ids_current(&self) -> bool {
        let mut seen = BTreeSet::new();
        let mut kinds = 0;
        for (kind, keys) in self.library_keys() {
            if keys.is_empty() {
                continue;
            }
            kinds += 1;
            let Some(ids) = self.library_ids.get(kind) else { return false };
            if !keys.iter().all(|k| ids.contains_key(*k)) || ids.len() != keys.iter().collect::<BTreeSet<_>>().len() || !ids.values().all(|id| !id.is_empty() && seen.insert(id.as_str())) {
                return false;
            }
        }
        kinds == self.library_ids.len()
    }

    /// Gives every library item without one a hidden id (a UUIDv7) and drops the ids of
    /// items that are gone. When the keys of a kind lost one key and gained one since
    /// the last call, that is a rename: the id goes along. An id two items share stays
    /// with the first. Called where an edit is committed ([`Project::follow_library_ids`]),
    /// not when a project is read or built: an item without an id is written with the id
    /// derived from its key (`storage::library`), so the files of a project stay the same
    /// until its items are added, removed or renamed.
    /// shortcut: a rename is told from the keys alone (one gone, one new); the typed ops of 3.5 carry the id instead
    pub fn sync_library_ids(&mut self) {
        if self.library_ids_current() {
            return;
        }
        let mut old = std::mem::take(&mut self.library_ids);
        let mut used = BTreeSet::new();
        let mut out = BTreeMap::new();
        for (kind, keys) in self.library_keys() {
            let mut ids = old.remove(kind).unwrap_or_default();
            let keys: BTreeSet<&str> = keys.into_iter().collect();
            if keys.is_empty() {
                continue;
            }
            let gone: Vec<String> = ids.keys().filter(|k| !keys.contains(k.as_str())).cloned().collect();
            let new: Vec<&str> = keys.iter().filter(|k| !ids.contains_key(**k)).copied().collect();
            if let ([gone], [new]) = (&gone[..], &new[..]) {
                if let Some(id) = ids.remove(gone) {
                    ids.insert((*new).to_string(), id);
                }
            }
            let mut kept = BTreeMap::new();
            for key in keys {
                let id = ids.remove(key).filter(|id| !id.is_empty() && !used.contains(id)).unwrap_or_else(crate::uuid::v7);
                used.insert(id.clone());
                kept.insert(key.to_string(), id);
            }
            out.insert(kind.to_string(), kept);
        }
        self.library_ids = out;
    }

    /// [`Project::sync_library_ids`] after an edit from `before`, when it added, removed or
    /// renamed library items: an edit of their content alone leaves the ids as they are,
    /// so that a project read with the ids derived from the keys keeps its files.
    pub fn follow_library_ids(&mut self, before: &Project) {
        if !self.library_ids.is_empty() && self.library_ids_current() {
            return;
        }
        if self.library_ids != before.library_ids || self.library_keys() != before.library_keys() {
            self.sync_library_ids();
        }
    }

    /// Calls `f` with every symbol on a page and parked in an option, and the name table
    /// (the references that name a device by id, [`crate::model::device_ref`]).
    fn each_symbol_mut(&mut self, mut f: impl FnMut(&crate::model::name_table::NameTable, &mut crate::model::SymbolInst)) {
        use crate::model::options::Item;
        let names = &self.names;
        for pg in &mut self.pages {
            pg.symbols.iter_mut().for_each(|s| f(names, s));
        }
        for parked in self.model_options.options.iter_mut().flat_map(|o| &mut o.parked) {
            match &mut parked.item {
                Item::Symbol(s) => f(names, s),
                Item::Page(pg) => pg.symbols.iter_mut().for_each(|s| f(names, s)),
                _ => {}
            }
        }
    }

    /// Binds every symbol to the device of its tag: a tag that has a row joins that device,
    /// a reference that disagrees with its text (a copy from another project, a text set
    /// without the setter) is looked up again. Tags without a row stay unbound.
    pub fn bind_devices(&mut self) {
        self.each_symbol_mut(|names, s| {
            if s.tag.is_empty() || s.is_cable_symbol() {
                s.device = Default::default();
            } else if names.tag_of(s.device.0) != Some(s.tag.as_str()) {
                s.device = crate::model::device_ref::DeviceRef(names.get(s.tag.as_str()).copied().unwrap_or(0));
            }
        });
    }

    /// Binds the symbols that are not bound to the device of their tag, if it has a row; the
    /// bound ones keep their id even when their text is behind the row
    /// ([`Project::settle_device_refs`] brings it up).
    pub fn bind_unbound_devices(&mut self) {
        self.each_symbol_mut(|names, s| {
            if s.device.id().is_none() && !s.tag.is_empty() && !s.is_cable_symbol() {
                s.device = crate::model::device_ref::DeviceRef(names.get(s.tag.as_str()).copied().unwrap_or(0));
            }
        });
    }

    /// After a set of ops, patches or fields came back (undo, redo, a change set): the row of a
    /// device decides the text of the symbols bound to it, then every symbol is bound by its text.
    pub fn settle_device_refs(&mut self) {
        self.refresh_device_tags();
        self.bind_devices();
    }

    /// Makes the text of every bound symbol the tag of its device: after the row of a device
    /// got another name, every symbol shows it without a text edit.
    pub fn refresh_device_tags(&mut self) {
        self.each_symbol_mut(|names, s| {
            if let Some(tag) = s.device.id().and_then(|id| names.tag_of(id)).filter(|_| !s.is_cable_symbol()) {
                if s.tag != tag {
                    s.tag = tag.to_string();
                }
            }
        });
    }

    /// Whether the text and the id of every symbol agree: a bound symbol shows the tag of
    /// its device, and a tag that names a device is bound.
    pub fn device_refs_agree(&self) -> bool {
        use crate::model::options::Item;
        let ok = |s: &crate::model::SymbolInst| match s.device.id() {
            None if s.is_cable_symbol() => true,
            Some(id) => self.names.tag_of(id) == Some(s.tag.as_str()),
            None => s.tag.is_empty() || !self.names.contains_key(s.tag.as_str()),
        };
        self.pages.iter().flat_map(|pg| &pg.symbols).all(ok)
            && self.model_options.options.iter().flat_map(|o| &o.parked).all(|p| match &p.item {
                Item::Symbol(s) => ok(s),
                Item::Page(pg) => pg.symbols.iter().all(ok),
                _ => true,
            })
    }

    /// Keeps the rows of the four device tables under the ids `names` has for their tags.
    pub(crate) fn adopt_device_ids(&mut self) {
        let ids = &self.names;
        let (devices, strips, plugs, cards) = (&mut self.devices, &mut self.strips, &mut self.plugs, &mut self.plc_cards);
        for (tag, id) in ids {
            devices.set_id(tag, *id);
            strips.set_id(tag, *id);
            plugs.set_id(tag, *id);
            cards.set_id(tag, *id);
        }
    }

    /// Keeps the rows of `tag` in the four device tables under the id `names` has for it.
    pub(crate) fn adopt_device_id(&mut self, tag: &str) {
        let Some(id) = self.names.get(tag).copied() else { return };
        self.devices.set_id(tag, id);
        self.strips.set_id(tag, id);
        self.plugs.set_id(tag, id);
        self.plc_cards.set_id(tag, id);
    }

    /// Whether every row of the four device tables is kept under the id of its tag.
    pub fn device_tables_agree(&self) -> bool {
        let id = |t: &str| self.names.get(t).copied();
        self.devices.ids_agree(id) && self.strips.ids_agree(id) && self.plugs.ids_agree(id) && self.plc_cards.ids_agree(id)
    }

    /// The project as it is written: with the ids of all its devices.
    pub(crate) fn complete(&self) -> std::borrow::Cow<'_, Project> {
        if self.device_ids_current() {
            return std::borrow::Cow::Borrowed(self);
        }
        let mut prj = self.clone();
        prj.sync_device_ids();
        std::borrow::Cow::Owned(prj)
    }

    /// Makes this working copy create its objects as client `number`.
    pub fn use_client(&mut self, number: u16) {
        self.client = number;
        self.next_id = u64::from(number == 0);
        self.id_floor = Default::default();
        self.fix_next_id();
    }

    /// Joins the project's client table as `name` and creates objects as that client.
    pub fn join_as(&mut self, name: &str) -> Result<u16, String> {
        let number = self.clients.join(name)?;
        self.use_client(number);
        Ok(number)
    }
}

#[cfg(test)]
mod tests;
