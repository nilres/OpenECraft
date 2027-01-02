//! A file per page in a ZIP archive, named after the pages: what the exports of pages as
//! pictures and as drawings share.

use openecraft_core::model::Project;
use openecraft_core::page_tree::{self, Group, Level};
use openecraft_core::{collected_files, forms, frame, projects, properties, structure, zip};
use openecraft_i18n::tr_fmt;
use std::collections::{HashMap, HashSet};

/// How the files are named.
#[derive(Clone, Copy, Debug, Default)]
pub struct Naming<'a> {
    /// In a folder per structure identifier of the page tree.
    pub folders: bool,
    /// A text with the placeholders of title blocks (`{page.name} {page.description}`), `/` between folders; empty: the
    /// name of the page.
    pub pattern: &'a str,
}

impl Naming<'_> {
    /// The folder and the name the pattern gives a page; a part without a value is left out.
    fn fill(&self, prj: &Project, page: usize) -> (String, Option<String>) {
        // Split before it is filled: a slash in a value makes no folder.
        let mut parts: Vec<String> = self.pattern.split('/').map(|part| forms::fill(part, prj, page)).collect();
        let is_name = |part: &String| !part.trim_matches(|c: char| c == '.' || c.is_whitespace()).is_empty();
        let name = parts.pop().filter(is_name).map(|name| projects::file_stem(&name));
        (parts.iter().filter(|part| is_name(part)).map(|part| format!("{}/", projects::file_stem(part))).collect(), name)
    }
}

/// The first placeholder of `pattern` there is not, in its braces: left in the text it would stand on every page.
pub fn unknown_placeholder(prj: &Project, pattern: &str) -> Option<String> {
    let known = |name: &str| match name.strip_prefix("prop:") {
        Some(key) => properties::def(prj, key).is_some() || prj.info.properties.contains_key(key),
        None => prj.pages.is_empty() || forms::placeholder(prj, 0, name).is_some(),
    };
    forms::placeholder_names(pattern).into_iter().find(|name| !known(name)).map(|name| format!("{{{name}}}"))
}

/// The files `content` makes of `pages` (indices) in a ZIP archive.
pub fn zip(prj: &Project, pages: &[usize], ext: &str, naming: Naming, content: impl Fn(usize) -> Result<Vec<u8>, String>) -> Result<Vec<u8>, String> {
    if let Some(name) = unknown_placeholder(prj, naming.pattern) {
        return Err(tr_fmt!("Unknown placeholder {} in the file name", name));
    }
    // A pattern and every drawing name columns: counted once for all pages.
    frame::with_column_offsets(prj, || {
        let mut archive = zip::ZipWriter::new(&prj.info.date);
        for (name, &page) in names(prj, pages, ext, naming).iter().zip(pages) {
            archive.add(name, &content(page)?);
        }
        Ok(archive.finish())
    })
}

/// The collected files a link of the project names: name and path in an archive beside a document (`documents/plan.pdf`).
/// None twice, and none outside the folder, whatever the project calls them.
pub fn documents(prj: &Project) -> Vec<(String, String)> {
    let mut taken = HashSet::new();
    let mut out = Vec::new();
    let linked = collected_files::linked(prj);
    for doc in prj.collected_files.iter().filter(|d| linked.contains(d.name.as_str())) {
        let (stem, ext) = doc.name.rsplit_once('.').filter(|(stem, _)| !stem.is_empty()).unwrap_or((&doc.name, ""));
        let ext: String = ext.chars().filter(|c| c.is_ascii_alphanumeric()).collect();
        let named = |stem: &str| if ext.is_empty() { projects::file_stem(stem) } else { projects::file_name(stem, &ext) };
        let mut name = named(stem);
        let mut n = 2;
        while !taken.insert(name.to_lowercase()) {
            name = named(&format!("{stem} ({n})"));
            n += 1;
        }
        out.push((doc.name.clone(), format!("documents/{name}")));
    }
    out
}

/// The document `pdf` of the project with the collected files `documents` beside it.
pub fn with_documents(prj: &Project, pdf: &[u8], documents: &[(String, String)]) -> Result<Vec<u8>, String> {
    let mut archive = zip::ZipWriter::new(&prj.info.date);
    archive.add(&projects::file_name(&prj.info.name, "pdf"), pdf);
    for (name, path) in documents {
        let doc = prj.collected_files.iter().find(|d| &d.name == name).ok_or_else(|| tr_fmt!("The project has no collected file {}", name))?;
        archive.add(path, &doc.bytes()?);
    }
    Ok(archive.finish())
}

/// A file name per page from its full name (`=A1+CAB1/3` → `=A1+CAB1_3.dxf`) or the pattern, with folders below the
/// groups of the page tree (`=A1/+CAB1/3.dxf`); none twice, also where the case of letters does not count.
fn names(prj: &Project, pages: &[usize], ext: &str, naming: Naming) -> Vec<String> {
    let mut placed = HashMap::new();
    if naming.folders {
        place(prj, &page_tree::levels(&prj.structures), &page_tree::tree(prj, pages), "", &mut placed);
    }
    let (mut used, mut next) = (HashSet::new(), HashMap::new());
    pages
        .iter()
        .map(|&page| {
            let (mut folder, mut stem) = placed.get(&page).cloned().unwrap_or_else(|| (String::new(), structure::page_full_name(&prj.pages[page])));
            if !naming.pattern.trim().is_empty() {
                let (own, name) = naming.fill(prj, page);
                folder.push_str(&own);
                stem = name.unwrap_or(stem);
            }
            let mut name = format!("{folder}{}", projects::file_name(&stem, ext));
            // The pages before with this name took the numbers up to here.
            let n = next.entry(name.to_lowercase()).or_insert(2);
            while !used.insert(name.to_lowercase()) {
                name = format!("{folder}{}", projects::file_name(&format!("{stem} ({n})"), ext));
                *n += 1;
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
