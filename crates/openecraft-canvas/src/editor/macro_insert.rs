//! The window macro on the cursor: it stays for further placements until the tool ends, and its variant is
//! changed in the preview.

use super::{Editor, Tool};
use openecraft_core::geom::P;
use openecraft_core::macro_boxes;
use openecraft_core::macro_class::{MacroClassExt, VARIANT};
use openecraft_core::macros::{self, Macro};
use openecraft_core::model::Project;
use openecraft_core::ops::{self, Clip, PasteRule, PasteTags};
use std::collections::{BTreeMap, BTreeSet};

/// The window macro `Tool::Insert` places.
#[derive(Clone, Debug)]
pub struct MacroInsert {
    /// With all its variants.
    whole: Macro,
    /// As it is placed on a page of `representation`.
    placing: Macro,
    representation: &'static str,
    /// The variant drawn.
    variant: String,
    values: BTreeMap<String, String>,
    tags: PasteRule,
    /// The items placed last, selected when the tool ends.
    pub(super) placed: BTreeSet<u64>,
}

impl MacroInsert {
    /// The macro `whole` in its variant `variant` (empty: its own), and its items for page `page_i`.
    /// Refused for values the macro does not take.
    fn new(prj: &Project, page_i: usize, whole: Macro, variant: &str, values: BTreeMap<String, String>) -> Result<(MacroInsert, Clip), String> {
        let page = &prj.pages[page_i];
        let placing = whole.with_variant(variant).unwrap_or_else(|| whole.clone()).for_page(page);
        let placed = placing.placed(prj, &values)?;
        let insert = MacroInsert { placing, representation: macros::page_representation(page), variant: placed.variant, values, tags: PasteTags::New.into(), placed: BTreeSet::new(), whole };
        Ok((insert, placed.clip))
    }

    /// The variants to choose from: none when it has one or when its other values choose it.
    fn choices(&self) -> Vec<String> {
        let chosen = self.whole.is_class() && !self.whole.parameter_list().iter().any(|p| p.name == VARIANT);
        if chosen || self.whole.variants.is_empty() { Vec::new() } else { self.whole.variant_names() }
    }

    pub fn placing(&self) -> &Macro {
        &self.placing
    }

    pub fn values(&self) -> &BTreeMap<String, String> {
        &self.values
    }

    pub fn name(&self) -> &str {
        &self.whole.name
    }

    /// The devices the project has already keep their tags: the functions of the macro join them.
    pub fn keeps_tags(&self) -> bool {
        self.tags.tags == PasteTags::Keep
    }

    /// The variant drawn, of a macro with several to choose from.
    pub fn variant(&self) -> Option<&str> {
        (!self.choices().is_empty()).then_some(self.variant.as_str())
    }
}

impl Editor {
    /// Hangs the window macro `whole` at the pointer in its variant `variant` (empty: its own) until the tool
    /// ends; every click places it once more, with the tags of the devices there already as `tags` says. Refused
    /// for values the macro does not take.
    pub fn start_macro(&mut self, prj: &Project, page_i: usize, whole: Macro, variant: &str, values: BTreeMap<String, String>, tags: PasteRule) -> Result<(), String> {
        let (insert, clip) = MacroInsert::new(prj, page_i, whole, variant, values)?;
        self.set_tool(Tool::Insert);
        self.insert = Some(clip);
        self.insert_macro = Some(MacroInsert { tags, ..insert });
        Ok(())
    }

    /// The macro on the cursor goes on to its next variant that takes the values given, after the last one to
    /// the first.
    pub fn next_variant(&mut self, prj: &Project, page_i: usize) {
        let Some(m) = self.insert_macro.as_ref().filter(|_| self.tool == Tool::Insert) else { return };
        let choices = m.choices();
        let at = choices.iter().position(|v| *v == m.variant).unwrap_or(0);
        let mut values = m.values.clone();
        if m.whole.is_class() {
            values.remove(VARIANT);
        }
        let next = (1..choices.len()).find_map(|step| MacroInsert::new(prj, page_i, m.whole.clone(), &choices[(at + step) % choices.len()], values.clone()).ok());
        if let Some((next, clip)) = next {
            self.show_macro(next, clip);
        }
    }

    /// The macro on the cursor over a page of another kind takes the items of that representation type.
    pub(super) fn follow_page_kind(&mut self, prj: &Project, page_i: usize) {
        let Some(m) = self.insert_macro.as_ref().filter(|m| m.representation != macros::page_representation(&prj.pages[page_i])) else { return };
        if let Ok((next, clip)) = MacroInsert::new(prj, page_i, m.whole.clone(), &m.variant, m.values.clone()) {
            self.show_macro(next, clip);
        }
    }

    fn show_macro(&mut self, next: MacroInsert, clip: Clip) {
        let (placed, tags) = self.insert_macro.take().map(|m| (m.placed, m.tags)).unwrap_or_default();
        self.insert_macro = Some(MacroInsert { placed, tags, ..next });
        self.insert = Some(clip);
    }

    /// Places what hangs at the pointer at `at`: a macro as a macro box, and it stays for the next one;
    /// anything else once.
    pub(super) fn place_insert(&mut self, prj: &mut Project, page_i: usize, at: P) {
        let Some(clip) = &self.insert else { return };
        let tags = self.insert_macro.as_ref().map_or(PasteTags::New.into(), |m| m.tags);
        let ids = ops::paste_as(prj, page_i, clip, at, tags).items;
        let Some(m) = &mut self.insert_macro else {
            self.insert = None;
            self.set_tool(Tool::Select);
            self.selection = ids;
            return;
        };
        let id = macro_boxes::record(prj, page_i, &m.placing, &m.values, &ids);
        macro_boxes::connect(prj, page_i, id, &m.placing, &ids, self.autoconnect);
        // Not selected before the tool ends: the keys must not change it while the next one is placed.
        m.placed = ids;
    }
}

#[cfg(test)]
mod tests;
