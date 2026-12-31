//! The labelling schemes of the mounting layout pages (roadmap F16.9): the ones a project can use, their check and
//! their changes. The drawing is `render::item_labels`.

use crate::block_format;
use crate::model::panel_labels::{PanelLabelScheme, KIND};
use crate::model::Project;
use crate::model::properties::ObjectClass;
use crate::properties::{self, DerivedKind};
use openecraft_i18n::{tr, tr_fmt};

/// The schemes of the project and its standards, by name.
pub fn schemes(prj: &Project) -> Vec<&PanelLabelScheme> {
    let mut all = prj.resolved_items(KIND, |s| s.panel_label_scheme);
    all.sort_by(|a, b| a.name.cmp(&b.name));
    all
}

/// The scheme `name` can be used: it has a name, one rule per kind of item, numbers that can be drawn and formats that
/// read what the project knows.
pub fn check(prj: &Project, scheme: &PanelLabelScheme) -> Result<(), String> {
    if scheme.name.trim().is_empty() {
        return Err(tr("A label scheme needs a name").to_string());
    }
    for (i, rule) in scheme.rules.iter().enumerate() {
        let item = rule.item.key();
        if scheme.rules[..i].iter().any(|r| r.item == rule.item) {
            return Err(tr_fmt!("The label scheme has two rules for {}", item));
        }
        if !rule.is_valid() {
            return Err(tr_fmt!("The label of {}: a text height is 0.1 to 1000 mm, a distance at most 10000 mm", item));
        }
        if !rule.format.trim().is_empty() {
            let found = block_format::check_beside(prj, rule.item.class(), DerivedKind::Item, &rule.format);
            if let Some(e) = found.errors.first() {
                return Err(tr_fmt!("The label of {}: {}", item, e));
            }
            // The check of a format knows the relation to a device, whatever the object: no part leads to one.
            let readable = |key: &String| properties::def(prj, key).is_none_or(|d| matches!(d.class, ObjectClass::Part | ObjectClass::Project));
            if let Some(key) = found.reads.iter().find(|key| rule.item.class() == ObjectClass::Part && !readable(key)) {
                return Err(tr_fmt!("The label of {}: {}", item, tr_fmt!("Unknown property {} in the format", key)));
            }
        }
    }
    Ok(())
}

/// Adds the scheme to the project's own or replaces the one of its name.
pub fn set(prj: &mut Project, scheme: PanelLabelScheme) -> Result<(), String> {
    check(prj, &scheme)?;
    prj.refuse_shadowed(KIND, &scheme.name)?;
    match prj.panel_label_schemes.iter_mut().find(|s| s.name == scheme.name) {
        Some(own) => *own = scheme,
        None => prj.panel_label_schemes.push(scheme),
    }
    Ok(())
}

/// Removes the project's own scheme `name`, which no page uses.
pub fn remove(prj: &mut Project, name: &str) -> Result<(), String> {
    prj.refuse_shadowed(KIND, name)?;
    let at = prj.panel_label_schemes.iter().position(|s| s.name == name).ok_or_else(|| tr_fmt!("The project has no label scheme {}", name))?;
    let pages = pages_with(prj, name);
    if !pages.is_empty() {
        return Err(tr_fmt!("The label scheme {} is used by the pages {}: choose another one there first", name, pages.join(", ")));
    }
    prj.panel_label_schemes.remove(at);
    prj.drop_general_pin(KIND, name);
    Ok(())
}

/// The names of the pages that use the scheme `name`.
pub fn pages_with(prj: &Project, name: &str) -> Vec<String> {
    prj.pages.iter().filter(|p| p.label_scheme == name).map(|p| p.name.clone()).collect()
}

#[cfg(test)]
mod tests;
