//! A file per page in a ZIP archive, named after the pages: what the exports of pages as
//! pictures and as drawings share.

use openecraft_core::model::Project;
use openecraft_core::page_tree::{self, Group, Level};
use openecraft_core::{projects, structure, zip};
use std::collections::{HashMap, HashSet};

/// The files `content` makes of `pages` (indices) in a ZIP archive; `folders`: in a folder per
/// structure identifier of the page tree.
pub fn zip(prj: &Project, pages: &[usize], ext: &str, folders: bool, content: impl Fn(usize) -> Result<Vec<u8>, String>) -> Result<Vec<u8>, String> {
    let mut archive = zip::ZipWriter::new(&prj.info.date);
    for (name, &page) in names(prj, pages, ext, folders).iter().zip(pages) {
        archive.add(name, &content(page)?);
    }
    Ok(archive.finish())
}

/// A file name per page from its full name (`=A1+CAB1/3` → `=A1+CAB1_3.dxf`), with `folders`
/// below the groups of the page tree (`=A1/+CAB1/3.dxf`); none twice, also where the case of
/// letters does not count.
fn names(prj: &Project, pages: &[usize], ext: &str, folders: bool) -> Vec<String> {
    let mut placed = HashMap::new();
    if folders {
        place(prj, &page_tree::levels(&prj.structures), &page_tree::tree(prj, pages), "", &mut placed);
    }
    let mut used = HashSet::new();
    pages
        .iter()
        .map(|&page| {
            let (folder, stem) = placed.get(&page).cloned().unwrap_or_else(|| (String::new(), structure::page_full_name(&prj.pages[page])));
            let mut name = format!("{folder}{}", projects::file_name(&stem, ext));
            let mut n = 2;
            while !used.insert(name.to_lowercase()) {
                name = format!("{folder}{}", projects::file_name(&format!("{stem} ({n})"), ext));
                n += 1;
            }
            name
        })
        .collect()
}

/// The folder of every page of `groups` and its name there: the page number where the folders
/// say the whole designation, else the full name.
fn place(prj: &Project, levels: &[Level], groups: &[Group], above: &str, placed: &mut HashMap<usize, (String, String)>) {
    for group in groups {
        let own = group.level.map_or_else(|| group.id.clone(), |level| level.format(&group.id));
        let folder = if own.is_empty() { above.to_string() } else { format!("{above}{}/", projects::file_stem(&own)) };
        for &page in &group.pages {
            let page_of = &prj.pages[page];
            // Whatever the order of the levels; without levels a group is a whole designation.
            let whole = levels.is_empty() || Level::all().into_iter().all(|l| levels.contains(&l) || l.of(page_of).is_empty());
            let stem = if whole { page_of.name.clone() } else { structure::page_full_name(page_of) };
            placed.insert(page, (folder.clone(), stem));
        }
        place(prj, levels, &group.children, &folder, placed);
    }
}

#[cfg(test)]
mod tests;
