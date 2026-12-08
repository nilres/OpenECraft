//! The standards of a project (roadmap 3.6, ADR 0006): an ordered list, first match wins
//! down to General, for every kind of library item. The project's own fields (`parts`,
//! `symbols`, `forms.title_blocks`, …) are the items of General; [`Standards::libraries`]
//! holds those of the other standards. Every lookup of a library item by its key walks the
//! list ([`Project::resolve_with`]): the kind's own list if it has one, else the project's,
//! always ending at General. An item can be pinned to a standard: its key then resolves
//! from that standard while it has the item, whatever stands in front of it.

use super::forms::{Form, ReportForm, ReportScheme};
use super::frame::PlotFrame;
use super::functions::FunctionDef;
use super::graphics::{Layer, PlotTable};
use super::page_templates::PageTemplate;
use super::panel::PanelMacro;
use super::properties::{PropDef, ReplacementTable};
use super::props::Scheme;
use super::rules::RuleSet;
use super::symlib::{SymbolList, UserSymbol};
use super::{Part, Project, ReportId};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};

/// The standard that holds what is the same everywhere; it ends every list.
pub const GENERAL: &str = "general";
/// The key of a kind that is one item (the plot style table, the dictionary).
pub const ONE: &str = "project";

/// The kinds of library items, as `Project::library_keys` and the library files name them.
pub const KINDS: [&str; 16] = [
    "part",
    "symbol",
    "title_block",
    "plot_frame",
    "macro",
    "report_scheme",
    "property_scheme",
    "function_definition",
    "property",
    "table",
    "page_template",
    "layer",
    "report_form",
    "rule_set",
    "plot_style_table",
    "dictionary",
];

/// A dictionary: translations of a line by language.
pub type Dictionary = BTreeMap<String, BTreeMap<String, String>>;

/// The standards of a project and the items of those other than General.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Standards {
    /// The standards in front of General, first match wins (`["acme", "nfpa"]`); empty: General alone.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub order: Vec<String>,
    /// Kinds with a list of their own (the client's plot frames before IEC), by kind.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub kinds: BTreeMap<String, Vec<String>>,
    /// Items pinned to a standard, by kind and key.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub pins: BTreeMap<String, BTreeMap<String, String>>,
    /// The items of the standards other than General, by standard.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub libraries: BTreeMap<String, Library>,
}

impl Standards {
    pub fn is_default(&self) -> bool {
        *self == Standards::default()
    }

    /// The name of a standard as lists and folders hold it: trimmed and in lower case;
    /// `None` for an empty one or one with characters a folder name cannot have.
    pub fn name(text: &str) -> Option<String> {
        let name = text.trim().to_lowercase();
        let fits = |c: char| c.is_alphanumeric() || matches!(c, '_' | '-' | '.');
        (!name.is_empty() && name != "." && name != ".." && name.chars().all(fits)).then_some(name)
    }

    /// The list a lookup of `kind` walks: the kind's own, else the project's, each standard
    /// once and General last.
    pub fn list(&self, kind: &str) -> Vec<&str> {
        let own = self.kinds.get(kind).unwrap_or(&self.order);
        let mut out: Vec<&str> = Vec::with_capacity(own.len() + 1);
        for s in own.iter().map(String::as_str).filter(|s| *s != GENERAL) {
            if !out.contains(&s) {
                out.push(s);
            }
        }
        out.push(GENERAL);
        out
    }

    /// The standard the item `key` of `kind` is pinned to.
    pub fn pin(&self, kind: &str, key: &str) -> Option<&str> {
        self.pins.get(kind)?.get(key).map(String::as_str)
    }
}

/// The items of one standard other than General, by kind; the fields have the names of
/// the kinds ([`KINDS`]).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Library {
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub part: Vec<Part>,
    #[serde(skip_serializing_if = "no_symbols")]
    pub symbol: SymbolList,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub title_block: Vec<Form>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub plot_frame: Vec<PlotFrame>,
    #[serde(rename = "macro", skip_serializing_if = "Vec::is_empty")]
    pub macros: Vec<PanelMacro>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub report_scheme: Vec<ReportScheme>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub property_scheme: Vec<Scheme>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub function_definition: Vec<FunctionDef>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub property: Vec<PropDef>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub table: Vec<ReplacementTable>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub page_template: Vec<PageTemplate>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub layer: Vec<Layer>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub report_form: BTreeMap<ReportId, ReportForm>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub rule_set: Vec<RuleSet>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub plot_style_table: Option<PlotTable>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub dictionary: Dictionary,
}

fn no_symbols(list: &SymbolList) -> bool {
    list.is_empty()
}

impl Library {
    /// Whether the standard holds no item.
    pub fn is_empty(&self) -> bool {
        let Library { part, symbol, title_block, plot_frame, macros, report_scheme, property_scheme, function_definition, property, table, page_template, layer, report_form, rule_set, plot_style_table, dictionary } = self;
        part.is_empty()
            && symbol.is_empty()
            && title_block.is_empty()
            && plot_frame.is_empty()
            && macros.is_empty()
            && report_scheme.is_empty()
            && property_scheme.is_empty()
            && function_definition.is_empty()
            && property.is_empty()
            && table.is_empty()
            && page_template.is_empty()
            && layer.is_empty()
            && report_form.is_empty()
            && rule_set.is_empty()
            && plot_style_table.is_none()
            && dictionary.is_empty()
    }

    pub fn shelf(&self) -> Shelf<'_> {
        Shelf {
            part: &self.part,
            symbol: &self.symbol,
            title_block: &self.title_block,
            plot_frame: &self.plot_frame,
            macros: &self.macros,
            report_scheme: &self.report_scheme,
            property_scheme: &self.property_scheme,
            function_definition: &self.function_definition,
            property: &self.property,
            table: &self.table,
            page_template: &self.page_template,
            layer: &self.layer,
            report_form: &self.report_form,
            rule_set: &self.rule_set,
            plot_style_table: self.plot_style_table.as_ref(),
            dictionary: &self.dictionary,
        }
    }
}

/// The items of one standard, borrowed: General's from the project's fields, the others'
/// from their [`Library`].
#[derive(Clone, Copy)]
pub struct Shelf<'a> {
    pub part: &'a [Part],
    pub symbol: &'a [UserSymbol],
    pub title_block: &'a [Form],
    pub plot_frame: &'a [PlotFrame],
    pub macros: &'a [PanelMacro],
    pub report_scheme: &'a [ReportScheme],
    pub property_scheme: &'a [Scheme],
    pub function_definition: &'a [FunctionDef],
    pub property: &'a [PropDef],
    pub table: &'a [ReplacementTable],
    pub page_template: &'a [PageTemplate],
    pub layer: &'a [Layer],
    pub report_form: &'a BTreeMap<ReportId, ReportForm>,
    pub rule_set: &'a [RuleSet],
    pub plot_style_table: Option<&'a PlotTable>,
    pub dictionary: &'a Dictionary,
}

impl<'a> Shelf<'a> {
    /// The keys of the items by kind ([`KINDS`], in that order); an empty key is no item's.
    pub fn keys(&self) -> [(&'static str, Vec<&'a str>); 16] {
        fn names<T>(list: &[T], key: impl Fn(&T) -> &str) -> Vec<&str> {
            list.iter().map(key).filter(|k| !k.is_empty()).collect()
        }
        [
            ("part", names(self.part, |p| &p.number)),
            ("symbol", names(self.symbol, |s| &s.key)),
            ("title_block", names(self.title_block, |f| &f.name)),
            ("plot_frame", names(self.plot_frame, |f| &f.name)),
            ("macro", names(self.macros, |m| &m.name)),
            ("report_scheme", names(self.report_scheme, |s| &s.name)),
            ("property_scheme", names(self.property_scheme, |s| &s.name)),
            ("function_definition", names(self.function_definition, |f| &f.key)),
            ("property", names(self.property, |p| &p.key)),
            ("table", names(self.table, |t| &t.name)),
            ("page_template", names(self.page_template, |t| &t.name)),
            ("layer", names(self.layer, |l| &l.name)),
            ("report_form", self.report_form.keys().map(|r| r.as_str()).filter(|k| !k.is_empty()).collect()),
            ("rule_set", names(self.rule_set, |r| &r.name)),
            ("plot_style_table", self.plot_style_table.iter().map(|_| ONE).collect()),
            ("dictionary", (!self.dictionary.is_empty()).then_some(ONE).into_iter().collect()),
        ]
    }

    /// Whether the standard has the item `key` of `kind`.
    pub fn has(&self, kind: &str, key: &str) -> bool {
        fn any<T>(list: &[T], key: &str, of: impl Fn(&T) -> &str) -> bool {
            !key.is_empty() && list.iter().any(|x| of(x) == key)
        }
        match kind {
            "part" => any(self.part, key, |p| &p.number),
            "symbol" => any(self.symbol, key, |s| &s.key),
            "title_block" => any(self.title_block, key, |f| &f.name),
            "plot_frame" => any(self.plot_frame, key, |f| &f.name),
            "macro" => any(self.macros, key, |m| &m.name),
            "report_scheme" => any(self.report_scheme, key, |s| &s.name),
            "property_scheme" => any(self.property_scheme, key, |s| &s.name),
            "function_definition" => any(self.function_definition, key, |f| &f.key),
            "property" => any(self.property, key, |p| &p.key),
            "table" => any(self.table, key, |t| &t.name),
            "page_template" => any(self.page_template, key, |t| &t.name),
            "layer" => any(self.layer, key, |l| &l.name),
            "report_form" => self.report_form.keys().any(|r| r.as_str() == key),
            "rule_set" => any(self.rule_set, key, |r| &r.name),
            "plot_style_table" => key == ONE && self.plot_style_table.is_some(),
            "dictionary" => key == ONE && !self.dictionary.is_empty(),
            _ => false,
        }
    }

    /// Whether the standard has any item of `kind`.
    pub fn holds(&self, kind: &str) -> bool {
        self.keys().iter().any(|(k, keys)| *k == kind && !keys.is_empty())
    }
}

/// Where a key resolved from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Resolved<'a> {
    pub standard: &'a str,
    /// The item is pinned to its standard.
    pub pinned: bool,
}

/// An item of a standard further down the list ([`Project::lower_standard_items`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Lower<'a> {
    pub kind: &'static str,
    pub key: String,
    pub standard: &'a str,
    /// The first standard of the list that has items of the kind.
    pub first: &'a str,
}

impl Project {
    /// The items of General: the project's own fields.
    pub fn general_shelf(&self) -> Shelf<'_> {
        let (forms, db) = (&self.forms, &self.property_db);
        Shelf {
            part: &self.parts,
            symbol: &self.symbols,
            title_block: &forms.title_blocks,
            plot_frame: &forms.frames,
            macros: &self.layout.macros,
            report_scheme: &forms.schemes,
            property_scheme: &db.schemes,
            function_definition: &db.functions,
            property: &db.properties,
            table: &db.replacements,
            page_template: &self.page_templates,
            layer: &self.layers,
            report_form: &forms.reports,
            rule_set: &self.electrical.rule_sets,
            plot_style_table: self.plot_table.as_ref(),
            dictionary: &self.languages.dictionary,
        }
    }

    /// The items of the standard `standard` (`general`: the project's own fields).
    pub fn shelf(&self, standard: &str) -> Option<Shelf<'_>> {
        if standard == GENERAL {
            return Some(self.general_shelf());
        }
        self.standards.libraries.get(standard).map(Library::shelf)
    }

    /// Whether every key resolves from General: no other standard holds an item.
    fn general_only(&self) -> bool {
        self.standards.libraries.values().all(Library::is_empty)
    }

    /// The standard the item `key` of `kind` resolves from: the one it is pinned to while
    /// that has it, else the first of the kind's list that has it ([`Standards::list`]).
    pub fn resolve(&self, kind: &str, key: &str) -> Option<Resolved<'_>> {
        if let Some(pin) = self.standards.pin(kind, key) {
            if let Some((name, _)) = self.standards.libraries.get_key_value(pin).filter(|(_, l)| l.shelf().has(kind, key)) {
                return Some(Resolved { standard: name, pinned: true });
            }
            if pin == GENERAL && self.general_shelf().has(kind, key) {
                return Some(Resolved { standard: GENERAL, pinned: true });
            }
        }
        self.standards.list(kind).into_iter().find(|s| self.shelf(s).is_some_and(|shelf| shelf.has(kind, key))).map(|standard| Resolved { standard, pinned: false })
    }

    /// The item `pick` finds for `key` in the standard the key of `kind` resolves from
    /// ([`Project::resolve`]): the one lookup of every library item.
    pub fn resolve_with<'a, T: ?Sized>(&'a self, kind: &str, key: &str, pick: impl Fn(Shelf<'a>) -> Option<&'a T>) -> Option<&'a T> {
        if self.general_only() {
            return pick(self.general_shelf());
        }
        let pinned = self.standards.pin(kind, key).and_then(|pin| self.shelf(pin)).and_then(&pick);
        pinned.or_else(|| self.standards.list(kind).into_iter().filter_map(|s| self.shelf(s)).find_map(&pick))
    }

    /// The items of `kind` the project resolves, each key once: General's in their order,
    /// each replaced by the item its key resolves to, then the keys only other standards
    /// have, in the order of the list and of their items.
    pub fn resolved_items<'a, T>(&'a self, kind: &str, list: impl Fn(Shelf<'a>) -> &'a [T], key: impl Fn(&T) -> &str) -> Vec<&'a T> {
        let general = list(self.general_shelf());
        if self.general_only() {
            return general.iter().collect();
        }
        // The item of every key: the standards from the end of the list, so that the first wins,
        // then the pinned ones.
        let mut found: HashMap<&str, &'a T> = HashMap::new();
        let mut order: Vec<&str> = general.iter().map(&key).filter(|k| !k.is_empty()).collect();
        let mut seen: HashSet<&str> = order.iter().copied().collect();
        let names = self.standards.list(kind);
        for s in &names {
            for item in self.shelf(s).map(&list).unwrap_or_default() {
                let k = key(item);
                if !k.is_empty() && seen.insert(k) {
                    order.push(k);
                }
            }
        }
        for s in names.iter().rev() {
            for item in self.shelf(s).map(&list).unwrap_or_default() {
                found.insert(key(item), item);
            }
        }
        for (k, pin) in self.standards.pins.get(kind).into_iter().flatten() {
            if let Some(item) = self.shelf(pin).map(&list).unwrap_or_default().iter().find(|x| key(x) == k) {
                found.insert(key(item), item);
            }
        }
        // Items without a key stay where General has them.
        let mut out: Vec<&'a T> = general.iter().filter(|x| key(x).is_empty()).collect();
        out.extend(order.into_iter().filter_map(|k| found.get(k).copied()));
        out
    }

    /// Every key of every kind the project's standards hold, with the standard it resolves
    /// from, by kind ([`KINDS`] order) and key.
    pub fn resolved_keys(&self) -> Vec<(&'static str, Vec<(String, Resolved<'_>)>)> {
        KINDS
            .iter()
            .map(|kind| {
                let mut keys: Vec<&str> = Vec::new();
                for s in self.standards.list(kind) {
                    if let Some(shelf) = self.shelf(s) {
                        let found = shelf.keys().into_iter().find(|(k, _)| k == kind).map(|(_, keys)| keys).unwrap_or_default();
                        keys.extend(found);
                    }
                }
                keys.sort_unstable();
                keys.dedup();
                (*kind, keys.into_iter().filter_map(|k| self.resolve(kind, k).map(|r| (k.to_string(), r))).collect())
            })
            .collect()
    }

    /// The items taken from a standard further down the list of their kind than the first
    /// standard that has the kind (General aside): kind, key, the standard it comes from and
    /// that first one. A pinned item is where it was pinned on purpose and is not listed, so
    /// what General holds decides nothing: the standards alone give the list.
    pub fn lower_standard_items(&self) -> Vec<Lower<'_>> {
        if self.general_only() {
            return Vec::new();
        }
        let mut out = Vec::new();
        for (kind, keys) in self.resolved_keys() {
            let list = self.standards.list(kind);
            let Some(first) = list.iter().position(|s| *s != GENERAL && self.shelf(s).is_some_and(|shelf| shelf.holds(kind))) else { continue };
            for (key, at) in keys {
                let below = list.iter().position(|s| *s == at.standard).is_some_and(|i| i > first);
                if below && self.standards.pin(kind, &key).is_none() && at.standard != GENERAL {
                    out.push(Lower { kind, key, standard: at.standard, first: list[first] });
                }
            }
        }
        out
    }

    /// The part `number` of the project's standards.
    pub fn library_part(&self, number: &str) -> Option<&Part> {
        self.resolve_with("part", number, |s| s.part.iter().find(|p| p.number == number))
    }

    /// The title block `name` of the project's standards.
    pub fn library_title_block(&self, name: &str) -> Option<&Form> {
        self.resolve_with("title_block", name, |s| s.title_block.iter().find(|f| f.name == name))
    }

    /// The plot frame `name` of the project's standards.
    pub fn library_plot_frame(&self, name: &str) -> Option<&PlotFrame> {
        self.resolve_with("plot_frame", name, |s| s.plot_frame.iter().find(|f| f.name == name))
    }

    /// The macro `name` of the project's standards: macros are found by their name.
    pub fn library_macro(&self, name: &str) -> Option<&PanelMacro> {
        self.resolve_with("macro", name, |s| s.macros.iter().find(|m| m.name == name))
    }

    /// The report scheme `name` of the report `kind` of the project's standards.
    pub fn library_report_scheme(&self, kind: ReportId, name: &str) -> Option<&ReportScheme> {
        self.resolve_with("report_scheme", name, |s| s.report_scheme.iter().find(|x| x.kind == kind && x.name == name))
    }

    /// The property arrangement `name` of the project's standards.
    pub fn library_property_scheme(&self, name: &str) -> Option<&Scheme> {
        self.resolve_with("property_scheme", name, |s| s.property_scheme.iter().find(|x| x.name == name))
    }

    /// The function definition `key` of the project's standards.
    pub fn library_function(&self, key: &str) -> Option<&FunctionDef> {
        self.resolve_with("function_definition", key, |s| s.function_definition.iter().find(|d| d.key == key))
    }

    /// The property definition `key` of the project's standards.
    pub fn library_property(&self, key: &str) -> Option<&PropDef> {
        self.resolve_with("property", key, |s| s.property.iter().find(|d| d.key == key))
    }

    /// The replacement table `name` of the project's standards.
    pub fn library_table(&self, name: &str) -> Option<&ReplacementTable> {
        self.resolve_with("table", name, |s| s.table.iter().find(|t| t.name == name))
    }

    /// The page template `name` of the project's standards.
    pub fn library_page_template(&self, name: &str) -> Option<&PageTemplate> {
        self.resolve_with("page_template", name, |s| s.page_template.iter().find(|t| t.name == name))
    }

    /// The layer `name` of the project's standards.
    pub fn library_layer(&self, name: &str) -> Option<&Layer> {
        self.resolve_with("layer", name, |s| s.layer.iter().find(|l| l.name == name))
    }

    /// The form of the report `kind` of the project's standards.
    pub fn library_report_form(&self, kind: ReportId) -> Option<&ReportForm> {
        self.resolve_with("report_form", kind.as_str(), |s| s.report_form.get(&kind))
    }

    /// The rule set `name` of the project's standards.
    pub fn library_rule_set(&self, name: &str) -> Option<&RuleSet> {
        self.resolve_with("rule_set", name, |s| s.rule_set.iter().find(|r| r.name == name))
    }

    /// The plot style table of the project's standards.
    pub fn library_plot_table(&self) -> Option<&PlotTable> {
        self.resolve_with("plot_style_table", ONE, |s| s.plot_style_table)
    }

    /// The dictionary of the project's standards (empty: none).
    pub fn library_dictionary(&self) -> &Dictionary {
        static EMPTY: Dictionary = BTreeMap::new();
        self.resolve_with("dictionary", ONE, |s| Some(s.dictionary).filter(|d| !d.is_empty())).unwrap_or(&EMPTY)
    }

    /// The project's languages with the dictionary of its standards
    /// ([`Project::library_dictionary`]), for the lookups of translations.
    pub fn resolved_languages(&self) -> std::borrow::Cow<'_, super::translation::Languages> {
        let dictionary = self.library_dictionary();
        if std::ptr::eq(dictionary, &self.languages.dictionary) {
            return std::borrow::Cow::Borrowed(&self.languages);
        }
        std::borrow::Cow::Owned(super::translation::Languages { dictionary: dictionary.clone(), ..self.languages.clone() })
    }

    /// The lists of user symbols of the standards the symbols resolve through, in the order
    /// of the list: `None` while General alone has symbols (its list is the project's).
    pub fn symbol_lists(&self) -> Option<Vec<&SymbolList>> {
        if self.standards.libraries.values().all(|l| l.symbol.is_empty()) {
            return None;
        }
        let list = |s: &str| if s == GENERAL { Some(&self.symbols) } else { self.standards.libraries.get(s).map(|l| &l.symbol) };
        Some(self.standards.list("symbol").into_iter().filter_map(list).collect())
    }
}

#[cfg(test)]
mod tests;
