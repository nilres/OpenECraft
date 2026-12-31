//! The structure of a project as a file for another one (roadmap F03.6): aspects, separators, schemes of the devices
//! and identifiers ([`Structures::to_json`]). Reading it renames the pages and devices that follow from them.

use crate::device_schemes;
use crate::model::Project;
use crate::structure::{self, Structures};
use openecraft_base::error_kind::{coded, ErrorKind};
use openecraft_i18n::{tr, tr_fmt};

/// What reading a file changed.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Merged {
    /// Identifiers and codes that are new.
    pub added: usize,
    /// Pages with another name.
    pub pages: usize,
    /// Tags that changed, old and new.
    pub devices: Vec<(String, String)>,
    /// Devices that lost an aspect their place does not have ([`device_schemes::Plan::lost`]).
    pub lost: Vec<String>,
}

/// Takes what `file` sets into the project: what [`Structures::merge`] takes, the letter codes, the separator of page
/// numbers, the names of sub-pages and the schemes of the devices. What the file does not set stays. Refused when two pages
/// or two devices would get one name; after an error `prj` can be changed in part: an edit runs it on a copy.
pub fn merge(prj: &mut Project, file: &Structures) -> Result<Merged, String> {
    let alike = prj.pages_named_alike();
    let names: Vec<String> = prj.pages.iter().map(|p| p.name.clone()).collect();
    let mut out = Merged { added: prj.structures.merge(file), ..Default::default() };
    if file.letters.is_some() {
        prj.structures.letters = file.letters.clone();
    }
    if let Some(sep) = &file.page_separator {
        crate::sections::set_page_separator(prj, sep).map_err(tr)?;
    }
    if let Some(style) = file.subpages {
        crate::subpages::set_style(prj, style)?;
    }
    names_stay_apart(prj, &alike)?;
    out.pages = prj.pages.iter().zip(&names).filter(|(p, name)| p.name != **name).count();
    for (kind, scheme) in &file.device_schemes {
        let plan = device_schemes::set(prj, *kind, scheme.clone())?;
        out.devices.extend(plan.renames);
        out.lost.extend(plan.lost);
    }
    Ok(out)
}

/// Refuses a change of the page structure after which two pages have one full name that had not before (`alike`:
/// [`Project::pages_named_alike`] before the change).
pub fn names_stay_apart(prj: &Project, alike: &[(usize, usize)]) -> Result<(), String> {
    const SHOWN: usize = 10;
    let new: Vec<(usize, usize)> = prj.pages_named_alike().into_iter().filter(|pair| !alike.contains(pair)).collect();
    if new.is_empty() {
        return Ok(());
    }
    let mut pages: Vec<String> = new.iter().take(SHOWN).map(|&(i, j)| tr_fmt!("{} and {}", structure::page_full_name(&prj.pages[i]), structure::page_full_name(&prj.pages[j]))).collect();
    if new.len() > SHOWN {
        pages.push("…".into());
    }
    Err(coded(ErrorKind::NameConflict, tr_fmt!("Two pages would have the same full name: {}. Rename or renumber them first", pages.join(", "))))
}

#[cfg(test)]
mod tests;
