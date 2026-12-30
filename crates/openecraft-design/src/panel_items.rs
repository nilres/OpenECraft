//! Choosing the items of the panel layout by what they are: their kind, tag, part, face, assembly,
//! what they are mounted on and a property of their device or part. Every criterion given has to hold.

use crate::model::properties::ObjectClass;
use crate::model::Project;
use crate::panel::{mounting, types, Enclosure, Face, ItemKind, PanelItem};
use crate::properties::Object;
use crate::schema::path::{self, Comparison, Path};
use openecraft_i18n::tr_fmt;
use openecraft_parts::wildcard;
use std::collections::BTreeSet;

/// The criteria; one left empty chooses every item.
#[derive(Clone, Debug, Default)]
pub struct ItemFilter {
    pub kinds: Vec<ItemKind>,
    /// Device tag, with `*` and `?`, whatever the case.
    pub tag: Option<String>,
    /// Part number, with `*` and `?`, whatever the case.
    pub part: Option<String>,
    pub group: Option<u64>,
    pub mounted_on: Option<Support>,
    pub property: Option<PropertyFilter>,
}

/// What the items are mounted on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Support {
    /// Id of the item that carries them, 0 for the face itself.
    pub item: u64,
    /// Also what is mounted on those, down to the last one.
    pub nested: bool,
}

/// `part.weight > 0.5 kg` or `rated_power > 2 kW`: a property of the part of the item where the path
/// begins with `part.`, else of its device.
#[derive(Clone, Debug)]
pub struct PropertyFilter {
    class: ObjectClass,
    path: Path,
    compare: Comparison,
}

impl PropertyFilter {
    pub fn parse(prj: &Project, text: &str) -> Result<PropertyFilter, String> {
        let (name, compare) = path::split_comparison(text.trim()).ok_or_else(|| tr_fmt!("Not a comparison: {}", text.trim()))?;
        let (path, compare) = (Path::parse(name)?, Comparison::parse(compare)?);
        let class = if path.kind() == Some(ObjectClass::Part) { ObjectClass::Part } else { ObjectClass::Device };
        if !path::defined_for(prj, class, &path)? {
            return Err(tr_fmt!("Unknown property: {}", path));
        }
        Ok(PropertyFilter { class, path, compare })
    }

    /// An item without a device or part, or whose property has no value, does not satisfy it.
    fn matches(&self, prj: &Project, it: &PanelItem) -> Result<bool, String> {
        let (name, obj) = match self.class {
            ObjectClass::Part => (&it.part, Object::Part(it.part.clone())),
            _ => (&it.tag, Object::Device(it.tag.clone())),
        };
        if name.is_empty() {
            return Ok(false);
        }
        let (value, unit) = path::resolve_with_unit(prj, &obj, &self.path)?;
        self.compare.matches(&value, unit)
    }
}

/// The kinds a list of keys separated by commas names (`rail, duct`).
pub fn kinds(text: &str) -> Result<Vec<ItemKind>, String> {
    let kind = |key: &str| types::ITEM_TYPES.iter().find(|t| t.key == key).map(|t| t.kind).ok_or_else(|| tr_fmt!("Unknown kind of item: {}", key));
    text.split(',').map(str::trim).filter(|k| !k.is_empty()).map(kind).collect()
}

impl ItemFilter {
    /// The items of the enclosure that satisfy it, on `face` where one is given, in the order they are stored.
    pub fn items<'a>(&self, prj: &Project, e: &'a Enclosure, face: Option<Face>) -> Result<Vec<&'a PanelItem>, String> {
        let like = |pattern: &Option<String>, text: &str| pattern.as_ref().is_none_or(|p| wildcard(&p.trim().to_lowercase(), &text.to_lowercase()));
        let nested: Option<BTreeSet<u64>> = self.mounted_on.filter(|s| s.nested && s.item != 0).map(|s| mounting::mounted_items(e, &[s.item]).into_iter().filter(|id| *id != s.item).collect());
        let carried = |it: &PanelItem| match (self.mounted_on, &nested) {
            (None, _) => true,
            (Some(_), Some(nested)) => nested.contains(&it.id),
            // Everything of an enclosure is on its faces in the end.
            (Some(s), None) if s.nested => true,
            (Some(s), None) => mounting::support(e, it).map_or(0, |p| p.id) == s.item,
        };
        let mut out = Vec::new();
        for it in &e.items {
            let fits = (self.kinds.is_empty() || self.kinds.contains(&it.kind))
                && face.is_none_or(|f| it.face == f)
                && self.group.is_none_or(|g| it.group == g)
                && like(&self.tag, &it.tag)
                && like(&self.part, &it.part)
                && carried(it);
            if fits && self.property.as_ref().map_or(Ok(true), |p| p.matches(prj, it))? {
                out.push(it);
            }
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests;
