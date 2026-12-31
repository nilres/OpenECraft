//! The kind and the place of the devices of a project, which its device schemes ([`crate::structure::schemes`]) go by.

use crate::geom::P;
use crate::model::{Page, Project, SymbolInst};
use crate::structure::schemes::{DeviceKind, Naming};
use crate::structure::{scope, Aspect, Dt};
use crate::symbols::{Func, SymbolDef, DEVICE_BOX};
use std::collections::{HashMap, HashSet};

/// The kind of a new device that starts with a function of `def`.
pub fn of_new(def: &SymbolDef) -> DeviceKind {
    match def.func {
        Func::Terminal => DeviceKind::TerminalStrip,
        _ if def.key == DEVICE_BOX => DeviceKind::DeviceBox,
        _ => DeviceKind::General,
    }
}

/// The kinds of the devices of a project by tag.
#[derive(Default)]
pub struct Kinds(HashMap<String, DeviceKind>);

impl Kinds {
    /// The kinds of the devices the symbols and cables draw; empty for `symbols` and `cables` without any.
    pub fn of<'a>(symbols: impl Iterator<Item = &'a SymbolInst>, def: impl Fn(&str) -> Option<DeviceFunc>, cables: impl Iterator<Item = &'a str>) -> Kinds {
        let mut kinds: HashMap<String, DeviceKind> = HashMap::new();
        let mut main: HashSet<&str> = HashSet::new();
        for s in symbols.filter(|s| !s.tag.is_empty()) {
            let Some(f) = def(&s.sym) else { continue };
            // A main function says what the device is, whatever terminals or points it has.
            if f.main && s.box_role.is_device() {
                main.insert(&s.tag);
                kinds.insert(s.tag.clone(), if f.device_box { DeviceKind::DeviceBox } else { DeviceKind::General });
            } else if f.terminal && !main.contains(s.tag.as_str()) {
                kinds.insert(s.tag.clone(), DeviceKind::TerminalStrip);
            } else {
                kinds.entry(s.tag.clone()).or_insert(DeviceKind::General);
            }
        }
        kinds.extend(cables.filter(|t| !t.is_empty()).map(|t| (t.to_string(), DeviceKind::Cable)));
        Kinds(kinds)
    }

    /// These kinds, and where they say nothing special those of `other`.
    pub fn or(mut self, other: Kinds) -> Kinds {
        for (tag, kind) in other.0 {
            let own = self.0.entry(tag).or_insert(kind);
            if *own == DeviceKind::General {
                *own = kind;
            }
        }
        self
    }

    /// The kind of the device, `General` for one nothing says more about.
    pub fn get(&self, tag: &str) -> DeviceKind {
        self.0.get(tag).copied().unwrap_or(DeviceKind::General)
    }
}

/// What a symbol definition says about the kind of its device.
#[derive(Clone, Copy)]
pub struct DeviceFunc {
    main: bool,
    terminal: bool,
    device_box: bool,
}

impl DeviceFunc {
    pub fn of(def: &SymbolDef) -> DeviceFunc {
        DeviceFunc { main: matches!(def.func, Func::Main { .. }), terminal: def.func == Func::Terminal, device_box: def.key == DEVICE_BOX }
    }
}

impl Project {
    /// The kind of every device; nothing to look up while no kind has a scheme.
    pub fn device_kinds(&self) -> Kinds {
        if self.structures.device_schemes.is_empty() { Kinds::default() } else { self.all_device_kinds() }
    }

    /// The kind of every device, whether a kind has a scheme or not.
    pub fn all_device_kinds(&self) -> Kinds {
        let table = self.symbol_table();
        let mut kinds = Kinds::of(self.pages.iter().flat_map(|p| &p.symbols), |key| table.get(key).map(|d| DeviceFunc::of(&d)), self.cables.iter().map(|c| c.tag.as_str()));
        for tag in self.strips.keys() {
            kinds.0.entry(tag.clone()).or_insert(DeviceKind::TerminalStrip);
        }
        kinds
    }

    /// The structure a new device of the kind at `q` is named with.
    pub fn naming_scope(&self, kind: DeviceKind, page: &Page, q: P) -> Dt {
        self.structures.identifying(kind, scope(page, q))
    }

    /// The tag of the device meant by one typed where `here` is in effect, for a function of the kind: the
    /// device that exists, first one of that kind, else the tag of a new one.
    pub fn entered_tag(&self, here: &Dt, kind: DeviceKind, typed: &str) -> String {
        let full = here.complete(typed);
        if self.structures.device_schemes.is_empty() {
            return full;
        }
        let kinds = self.device_kinds();
        let own = self.structures.identity(kind, &full);
        let there = |k: DeviceKind| Some(self.structures.identity(k, &full)).filter(|t| kinds.0.get(t) == Some(&k));
        there(kind).or_else(|| DeviceKind::ALL.into_iter().find_map(there)).unwrap_or(own)
    }

    /// The structure of the place of a device: of its main function, else of its first symbol, for a cable of the
    /// page it is drawn on. `None` for one without a place.
    pub fn device_place(&self, tag: &str) -> Option<Dt> {
        let mut first = None;
        for page in &self.pages {
            for s in page.symbols.iter().filter(|s| s.tag == tag) {
                if !s.is_placement() && !s.auxiliary && s.box_role.is_device() && self.symbol(&s.sym).is_some_and(|d| matches!(d.func, Func::Main { .. })) {
                    return Some(scope(page, s.pos));
                }
                first.get_or_insert((page, s.pos));
            }
        }
        if let Some((page, q)) = first {
            return Some(scope(page, q));
        }
        self.pages.iter().find(|p| p.cable_defs.iter().any(|c| c.cable == tag) || p.wires.iter().any(|w| w.cable == tag)).map(Dt::of_page)
    }

    /// [`Project::device_place`] of every device with a place.
    pub fn device_places(&self) -> HashMap<String, Dt> {
        let table = self.symbol_table();
        let mut places: HashMap<String, (bool, Dt)> = HashMap::new();
        for page in &self.pages {
            for s in page.symbols.iter().filter(|s| !s.tag.is_empty()) {
                let main = !s.is_placement() && !s.auxiliary && s.box_role.is_device() && table.get(&s.sym).is_some_and(|d| matches!(d.func, Func::Main { .. }));
                if places.get(&s.tag).is_none_or(|(led, _)| main && !led) {
                    places.insert(s.tag.clone(), (main, scope(page, s.pos)));
                }
            }
        }
        for page in &self.pages {
            let drawn = page.cable_defs.iter().map(|c| &c.cable).chain(page.wires.iter().map(|w| &w.cable));
            for tag in drawn.filter(|t| !t.is_empty()) {
                places.entry(tag.clone()).or_insert_with(|| (false, Dt::of_page(page)));
            }
        }
        places.into_iter().map(|(tag, (_, dt))| (tag, dt)).collect()
    }

    /// The kind of one device; [`Project::device_kinds`] for many.
    pub fn device_kind(&self, tag: &str) -> DeviceKind {
        let symbols = self.pages.iter().flat_map(|p| &p.symbols).filter(|s| s.tag == tag);
        let kinds = Kinds::of(symbols, |key| self.symbol(key).map(|d| DeviceFunc::of(&d)), self.cables.iter().map(|c| c.tag.as_str()).filter(|t| *t == tag));
        kinds.0.get(tag).copied().unwrap_or(if self.strips.contains_key(tag) { DeviceKind::TerminalStrip } else { DeviceKind::General })
    }

    /// The structure of a device with its describing aspects, which are those of its place.
    pub fn device_structure(&self, tag: &str) -> Dt {
        let mut dt = Dt::parse(tag);
        if self.structures.device_schemes.values().all(|s| s.describing.is_empty()) {
            return dt;
        }
        let kind = self.device_kind(tag);
        let describing: Vec<Aspect> = Aspect::ALL.into_iter().filter(|a| self.structures.naming(kind, *a) == Naming::Describing).collect();
        if let Some(place) = (!describing.is_empty()).then(|| self.device_place(tag)).flatten() {
            for a in describing {
                if dt.get(a).is_empty() {
                    *dt.get_mut(a) = place.get(a).to_string();
                }
            }
        }
        dt
    }
}
