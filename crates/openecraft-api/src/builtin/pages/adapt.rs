//! The changes of copied pages as parameters (roadmap F02.4): of `duplicate_pages` here and of
//! `copy_pages_from_project` of the command line.

use super::*;
use crate::params::Param;
use openecraft_core::structure::PAGE_ASPECTS;
use openecraft_core::transfer::{Adapt, PageAdapt};

pub const ASSIGNMENT: Param = optional("assignment", Kind::Str, NEW_IDENTIFIER);
pub const FUNCTION: Param = optional("function", Kind::Str, NEW_IDENTIFIER);
pub const INSTALLATION: Param = optional("installation", Kind::Str, NEW_IDENTIFIER);
pub const LOCATION: Param = optional("location", Kind::Str, NEW_IDENTIFIER);
pub const OTHER: Param = optional("other", Kind::Str, NEW_IDENTIFIER);
pub const PRODUCT: Param = optional("product", Kind::Str, NEW_IDENTIFIER);
pub const DOCUMENT: Param = optional("document", Kind::Str, tr_const!("Document kind (&) of all copies; empty: none; left out: it stays")).no_file();
pub const ADAPT: Param = optional("adapt", Kind::List, tr_const!("Changes of single copies: [{page, name, description, function, location, …, document}]; page is the page in the source. The devices of a page move along with its structure"));
pub const TAGS: Param = optional("tags", Kind::Object, tr_const!("Device tags of the copies: {\"tag in the source\": \"tag of the copy\"}, complete with their structure"));
pub const OVERWRITE: Param = optional("overwrite", Kind::Bool, tr_const!("A copy replaces the page of the same name in its place; the devices drawn on that page keep their tags"));
pub const AUTOMATIC_NAMES: Param = optional("automatic_names", Kind::Bool, tr_const!("The copies get the next number after the highest one of their structure or section"));

/// The changes the arguments ask for on the way of the pages `chosen` of `from`, on top of `start`. The copy
/// checks the identifiers, names and tags.
pub fn adapt_of(from: &Project, chosen: &[usize], a: &Args, start: Adapt) -> Result<Adapt, String> {
    let mut adapt = Adapt { overwrite: a.flag("overwrite"), automatic_names: a.flag("automatic_names"), ..start };
    adapt.pages.resize(chosen.len(), PageAdapt::default());
    for (change, &i) in adapt.pages.iter_mut().zip(chosen) {
        structure_of(change, &from.pages[i], a);
    }
    for row in a.value("adapt").and_then(Value::as_array).into_iter().flatten() {
        let row = Args(row.as_object().ok_or_else(|| tr_fmt!("{} must be a list of objects", "adapt"))?);
        let named = row.req("page").trim();
        let found = structure::find_page(from, named)?.and_then(|i| Some((i, chosen.iter().position(|c| *c == i)?)));
        let (i, n) = found.ok_or_else(|| crate::coded(crate::ErrorKind::NotFound, tr_fmt!("Page {} is not among the pages to copy", named)))?;
        let change = &mut adapt.pages[n];
        structure_of(change, &from.pages[i], &row);
        if let Some(name) = row.str("name") {
            change.name = Some(name.into());
        }
        if let Some(description) = row.str("description") {
            change.description = Some(description.into());
        }
    }
    for (old, new) in a.value("tags").and_then(Value::as_object).into_iter().flatten() {
        adapt.tags.insert(old.trim().into(), new.as_str().unwrap_or_default().into());
    }
    Ok(adapt)
}

/// Takes the structure aspects and the document kind the arguments give into the change of `page`.
fn structure_of(change: &mut PageAdapt, page: &Page, a: &Args) {
    for aspect in Aspect::ALL {
        if let Some(id) = a.str(aspect.key()) {
            *change.structure.get_or_insert_with(|| Dt::of_page(page)).get_mut(aspect) = id.trim().into();
        }
    }
    for kind in PAGE_ASPECTS {
        if let Some(code) = a.str(kind.key) {
            change.designation.get_or_insert_with(|| page.designation.clone()).insert(kind.key.into(), code.trim().into());
        }
    }
}
