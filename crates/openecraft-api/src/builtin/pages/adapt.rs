//! The changes of copied pages as parameters (roadmap F02.4): of `duplicate_pages` here and of
//! `copy_pages_from_project` of the command line.

use super::*;
use crate::params::Param;
use openecraft_core::numbering::PageNumbering;
use openecraft_core::structure::{PageAspectKind, PAGE_ASPECTS};
use openecraft_core::transfer::{Adapt, PageAdapt};
use std::collections::BTreeMap;

pub const ASSIGNMENT: Param = optional("assignment", Kind::Str, tr_const!("Functional assignment aspect (==) of all copies; their devices move along"));
pub const FUNCTION: Param = optional("function", Kind::Str, tr_const!("Function aspect (=) of all copies; their devices move along"));
pub const INSTALLATION: Param = optional("installation", Kind::Str, tr_const!("Installation site aspect (++) of all copies; their devices move along"));
pub const LOCATION: Param = optional("location", Kind::Str, tr_const!("Location aspect (+) of all copies; their devices move along"));
pub const OTHER: Param = optional("other", Kind::Str, tr_const!("Other aspect (#) of all copies; their devices move along"));
pub const DOCUMENT: Param = optional("document", Kind::Str, tr_const!("Document kind (&) of all copies"));
pub const ADAPT: Param = optional("adapt", Kind::List, tr_const!("Changes of single copies: [{page, name, description, function, location, …, document}], page is the full name of the source page"));
pub const TAGS: Param = optional("tags", Kind::Object, tr_const!("Device tags of the copies: {\"tag in the source\": \"tag of the copy\"}, complete with their structure"));
pub const OVERWRITE: Param = optional("overwrite", Kind::Bool, tr_const!("A copy replaces the page of the same name in its place; the devices drawn on that page keep their tags"));
pub const AUTOMATIC_NAMES: Param = optional("automatic_names", Kind::Bool, tr_const!("The copies get the next number after the highest one of their structure or section"));
pub const NUMBER: Param = optional("number", Kind::Object, tr_const!("Numbers the copies: {start, step, per_structure, subpages, count_subpages, keep_interval, keep_text} as in renumber_pages, without a start from the next free number; names given in adapt stay"));

/// What `number` takes.
const NUMBER_KEYS: [(&str, Kind); 7] = [("start", Kind::Int), ("step", Kind::Int), ("per_structure", Kind::Bool), ("subpages", Kind::Bool), ("count_subpages", Kind::Bool), ("keep_interval", Kind::Bool), ("keep_text", Kind::Bool)];

/// Gives the copies the names of the numbering `number`, where none is given; `at` is their place in `to`.
pub fn number(adapt: &mut Adapt, from: &Project, chosen: &[usize], to: &Project, at: usize, a: &Args) -> Result<(), String> {
    let Some(value) = a.value("number").filter(|v| !v.is_null()) else { return Ok(()) };
    let fields = settings_in(value, "number", &NUMBER_KEYS)?;
    let opts = numbering_of(&Args(fields), adapt.next_number(from, chosen, to, at))?;
    let names = numbering::page_names(&adapt.copies_alone(from, chosen, to, at), &opts);
    for (page, name) in adapt.pages.iter_mut().zip(names).filter(|(p, _)| p.name.as_deref().is_none_or(|n| n.trim().is_empty())) {
        page.name = Some(name);
    }
    Ok(())
}

/// The settings of a page numbering among the arguments, without the pages it covers.
pub(super) fn numbering_of(a: &Args, start: u32) -> Result<PageNumbering, String> {
    let defaults = PageNumbering::default();
    let start = a.int("start").unwrap_or(start.into());
    let step = a.int("step").unwrap_or(defaults.step.into());
    if !(0..=u32::MAX as i64).contains(&start) {
        return Err(crate::coded(crate::ErrorKind::OutOfRange, tr("The first page number must not be negative").to_string()));
    }
    if !(1..=u32::MAX as i64).contains(&step) {
        return Err(crate::coded(crate::ErrorKind::OutOfRange, tr("The counting step must be at least 1").to_string()));
    }
    Ok(PageNumbering {
        start: start as u32,
        step: step as u32,
        per_structure: a.flag("per_structure"),
        subpages: a.value("subpages").and_then(Value::as_bool).unwrap_or(defaults.subpages),
        count_subpages: a.flag("count_subpages"),
        keep_interval: a.flag("keep_interval"),
        keep_text: a.flag("keep_text"),
        ..defaults
    })
}

/// The changes the arguments ask for on the way of the pages `chosen` of `from`, on top of `start`.
pub fn adapt_of(from: &Project, chosen: &[usize], a: &Args, start: Adapt) -> Result<Adapt, String> {
    let mut adapt = Adapt { overwrite: a.flag("overwrite"), automatic_names: a.flag("automatic_names"), ..start };
    adapt.pages.resize(chosen.len(), PageAdapt::default());
    for (n, &i) in chosen.iter().enumerate() {
        change(&mut adapt.pages[n], &from.pages[i], a)?;
    }
    let known: Vec<(&str, Kind)> = ["page", "name", "description"].into_iter().chain(Aspect::ALL.iter().map(|asp| asp.key())).chain(PAGE_ASPECTS.iter().map(|k| k.key)).map(|key| (key, Kind::Str)).collect();
    for row in a.value("adapt").and_then(Value::as_array).into_iter().flatten() {
        let fields = row.as_object().ok_or_else(|| tr_fmt!("{} must be a list of objects", "adapt"))?;
        settings_in(row, "adapt", &known)?;
        let row = Args(fields);
        let named = row.str("page").map(str::trim).unwrap_or_default();
        let i = structure::find_page(from, named)?.filter(|i| chosen.contains(i));
        let i = i.ok_or_else(|| crate::coded(crate::ErrorKind::NotFound, tr_fmt!("Page {} is not among the pages to copy", named)))?;
        for (page, _) in adapt.pages.iter_mut().zip(chosen).filter(|(_, c)| **c == i) {
            change(page, &from.pages[i], &row)?;
            page.name = row.str("name").map(String::from).or(page.name.take());
            page.description = row.str("description").map(String::from).or(page.description.take());
        }
    }
    if let Some(tags) = a.value("tags") {
        let tags = tags.as_object().ok_or_else(|| tr_fmt!("{} must be an object", "tags"))?;
        for (old, new) in tags {
            let new = new.as_str().ok_or_else(|| tr_fmt!("The tag of {} must be a text", old))?;
            adapt.tags.insert(old.clone(), new.to_string());
        }
    }
    Ok(adapt)
}

fn change(adapt: &mut PageAdapt, page: &Page, a: &Args) -> Result<(), String> {
    if Aspect::ALL.iter().any(|asp| a.str(asp.key()).is_some()) {
        let dt = adapt.structure.get_or_insert_with(|| Dt::of_page(page));
        for asp in Aspect::ALL {
            if let Some(v) = a.str(asp.key()) {
                *dt.get_mut(asp) = if v.trim().is_empty() { String::new() } else { structure::check_identifier(asp, v)? };
            }
        }
    }
    let given: Vec<(&PageAspectKind, &str)> = PAGE_ASPECTS.iter().filter_map(|k| Some((k, a.str(k.key)?))).collect();
    if !given.is_empty() {
        let codes: &mut BTreeMap<String, String> = adapt.designation.get_or_insert_with(|| page.designation.clone());
        for (kind, code) in given {
            codes.insert(kind.key.into(), code.trim().trim_start_matches(kind.prefix).into());
        }
    }
    Ok(())
}
