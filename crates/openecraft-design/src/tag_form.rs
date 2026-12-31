//! The tag of a placed function set by its parts ([`crate::tag_parts`], roadmap F04.6).

use crate::model::Project;
use crate::properties::{self, find_symbol, Object, TableCell};
use crate::structure::Aspect;
use crate::symbols::Func;
use crate::tag_parts::{Level, TagForm};
use crate::{ops, placement_ops, strips, structure};
use openecraft_i18n::{tr, tr_fmt};

/// What the key of a table column begins with that shows a part of the tag (`tag.letters`).
pub const COLUMN: &str = "tag.";

/// A part of a tag by its name in the commands and the columns of a table.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    Identifier(Aspect),
    /// The devices above, joined by `-`.
    Above,
    Digits,
    Letters,
    Counter,
    Subcounter,
}

impl Part {
    pub const ALL: [Part; 10] = [
        Part::Identifier(Aspect::Assignment),
        Part::Identifier(Aspect::Function),
        Part::Identifier(Aspect::Installation),
        Part::Identifier(Aspect::Location),
        Part::Identifier(Aspect::Other),
        Part::Above,
        Part::Digits,
        Part::Letters,
        Part::Counter,
        Part::Subcounter,
    ];

    pub fn key(self) -> &'static str {
        match self {
            Part::Identifier(a) => a.key(),
            Part::Above => "above",
            Part::Digits => "digits",
            Part::Letters => "letters",
            Part::Counter => "counter",
            Part::Subcounter => "subcounter",
        }
    }

    pub fn from_key(key: &str) -> Option<Part> {
        Part::ALL.into_iter().find(|p| p.key() == key)
    }

    /// The part a column of a table shows; none for a column of a property.
    pub fn of_column(key: &str) -> Option<Part> {
        Part::from_key(key.strip_prefix(COLUMN)?)
    }

    pub fn column(self) -> String {
        format!("{COLUMN}{}", self.key())
    }

    pub fn title(self) -> &'static str {
        match self {
            Part::Identifier(a) => a.title(),
            Part::Above => tr("Device above"),
            Part::Digits => tr("Digits before the letters"),
            Part::Letters => tr("Letters"),
            Part::Counter => tr("Counter"),
            Part::Subcounter => tr("Subcounter"),
        }
    }

    pub fn get(self, form: &TagForm) -> String {
        let (device, above) = form.levels.split_last().map_or((Level::default(), &[][..]), |(d, a)| (d.clone(), a));
        match self {
            Part::Identifier(a) => form.structure.get(a).to_string(),
            Part::Above => above.iter().map(Level::text).collect::<Vec<_>>().join("-"),
            Part::Digits => device.digits,
            Part::Letters => device.letters,
            Part::Counter => device.counter,
            Part::Subcounter => device.subcounter,
        }
    }

    pub fn set(self, form: &mut TagForm, value: &str) {
        let value = value.trim();
        let device = match self {
            Part::Identifier(a) => return *form.structure.get_mut(a) = value.to_string(),
            Part::Above => {
                let device = form.device_mut().clone();
                form.levels = value.split('-').map(str::trim).filter(|d| !d.is_empty()).map(Level::parse).chain([device]).collect();
                return;
            }
            _ => form.device_mut(),
        };
        *match self {
            Part::Digits => &mut device.digits,
            Part::Letters => &mut device.letters,
            Part::Counter => &mut device.counter,
            _ => &mut device.subcounter,
        } = value.to_string();
    }
}

/// The tag of an object that has one.
fn tag_text<'a>(prj: &'a Project, object: &'a Object) -> Option<&'a str> {
    match object {
        Object::Device(tag) | Object::Cable(tag) => Some(tag.as_str()),
        Object::Function(id) => find_symbol(prj, *id).map(|(_, s)| s.tag.as_str()),
        _ => None,
    }
    .filter(|t| !t.is_empty())
}

/// [`properties::table`] with columns for parts of the tag among `keys` ([`Part::column`]).
pub fn table(prj: &Project, objects: &[Object], keys: &[String]) -> Vec<Vec<Option<TableCell>>> {
    let mut rows = properties::table(prj, objects, keys);
    let parts: Vec<(usize, Part)> = keys.iter().enumerate().filter_map(|(c, k)| Some((c, Part::of_column(k)?))).collect();
    if parts.is_empty() {
        return rows;
    }
    for (object, row) in objects.iter().zip(&mut rows) {
        let Some(form) = tag_text(prj, object).map(TagForm::of) else { continue };
        for (c, part) in &parts {
            row[*c] = Some(TableCell { value: part.get(&form), editable: true });
        }
    }
    rows
}

/// Gives the tag of each of `objects` the part `value`, all or none: a device and a cable are renamed, a function moves
/// to the device of its new tag. A device never joins another one by it. Gives how many tags changed; the caller
/// aligns the routes then (`netlist::ends::align_routes`).
pub fn set_part(prj: &mut Project, objects: &[Object], part: Part, value: &str) -> Result<usize, String> {
    let value = value.trim();
    // A function whose device is renamed here has the new tag then.
    let (functions, others): (Vec<&Object>, Vec<&Object>) = objects.iter().partition(|o| matches!(o, Object::Function(_)));
    let mut changed = 0;
    let mut done: Vec<&Object> = Vec::new();
    for object in others.into_iter().chain(functions) {
        // Named twice, it has its new tag already.
        if done.contains(&object) {
            continue;
        }
        done.push(object);
        let old = tag_text(prj, object).ok_or_else(|| tr_fmt!("{} has no device tag", object.title(prj)))?.to_string();
        let mut form = TagForm::of(&old);
        if part.get(&form) == value {
            continue;
        }
        part.set(&mut form, value);
        match object {
            Object::Function(id) => changed += usize::from(set(prj, *id, &form)?),
            Object::Cable(_) => {
                let new = form.tag(&prj.structures.notation)?;
                let id = prj.cable(&old).map(|c| c.id).ok_or_else(|| tr_fmt!("No cable {}", old))?;
                changed += usize::from(ops::rename_project_cable(prj, id, &new)?);
            }
            _ => {
                let new = form.tag(&prj.structures.notation)?;
                if new == old {
                    continue;
                }
                if placement_ops::meets_device(prj, &old, &new) || prj.devices.contains_key(&new) {
                    return Err(tr_fmt!("Device {} already exists", new));
                }
                if let Some(problem) = ops::rename_problem_typed(prj, &old, &new) {
                    return Err(problem);
                }
                ops::rename_device(prj, &old, &new);
                changed += 1;
            }
        }
    }
    Ok(changed)
}

/// The complete tag the function `id` gets with the parts `form`: a structure identifier left empty comes from
/// the structure where the function lies. The error is why it cannot have it.
pub fn tag_of(prj: &Project, id: u64, form: &TagForm) -> Result<String, String> {
    let (page, s) = find_symbol(prj, id).ok_or_else(|| tr_fmt!("No symbol with id {}", id))?;
    let def = prj.symbol(&s.sym).filter(|d| d.func.has_tag() && !s.is_cable_symbol()).ok_or_else(|| tr_fmt!("Symbol {} has no device tag", id))?;
    let tag = form.tag(&prj.structures.notation)?;
    ops::check_tag_in(&prj.structures.notation, &tag)?;
    let tag = structure::complete_at(&prj.pages[page], s.pos, &tag);
    if tag != s.tag && def.func == Func::Terminal && !s.is_placement() {
        let at = prj.pages[page].symbols.iter().position(|o| o.id == id).expect("found");
        strips::check_strip_change(prj, page, at, &tag)?;
    }
    Ok(tag)
}

/// Gives the function `id` the tag of the parts `form`: it moves to the device of that tag, as when the tag is
/// typed, and does not adopt one any more. Gives whether anything changed.
pub fn set(prj: &mut Project, id: u64, form: &TagForm) -> Result<bool, String> {
    let tag = tag_of(prj, id, form)?;
    let page = find_symbol(prj, id).expect("checked").0;
    placement_ops::released(prj, [page])?;
    let mut changed = placement_ops::retag(prj, id, &tag)?;
    if let Some(s) = prj.pages[page].symbols.iter_mut().find(|s| s.id == id && s.adopted) {
        s.adopted = false;
        changed = true;
    }
    Ok(changed)
}

#[cfg(test)]
mod tests;
