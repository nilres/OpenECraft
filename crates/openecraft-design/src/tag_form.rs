//! The tag of a placed function set by its parts ([`crate::tag_parts`], roadmap F04.6).

use crate::model::Project;
use crate::properties::find_symbol;
use crate::symbols::Func;
use crate::tag_parts::TagForm;
use crate::{ops, placement_ops, strips, structure};
use openecraft_i18n::tr_fmt;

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
/// typed. Gives whether anything changed.
pub fn set(prj: &mut Project, id: u64, form: &TagForm) -> Result<bool, String> {
    let tag = tag_of(prj, id, form)?;
    let page = find_symbol(prj, id).expect("checked").0;
    placement_ops::released(prj, [page])?;
    let mut changed = placement_ops::retag(prj, id, &tag)?;
    // A tag set here is the function's own, also when it is the one adopted from the neighbour.
    if let Some(s) = prj.pages[page].symbols.iter_mut().find(|s| s.id == id && s.adopted) {
        s.adopted = false;
        changed = true;
    }
    Ok(changed)
}

#[cfg(test)]
mod tests;
