//! A new page with its properties (roadmap F02.3): taken from a page that exists, cleared or typed, created once or
//! several times in a row (the editor's window New page with properties, `add_page` with `like`).

use crate::model::{Page, PageKind, Project};
use crate::structure::{self, Dt};
use crate::{ops, sections};
use std::collections::BTreeMap;

/// The properties a new page gets.
#[derive(Clone, Debug, PartialEq)]
pub struct NewPage {
    pub kind: PageKind,
    /// The name as typed; none: the next free one ([`NewPage::next_name`]).
    pub name: Option<String>,
    pub description: String,
    /// The section it comes into (0: top level).
    pub section: u64,
    pub structure: Dt,
    /// Codes of the page aspects by their key (`document` → `EFS`).
    pub codes: BTreeMap<String, String>,
    /// Plot frame and title block; empty: the project's.
    pub frame: String,
    pub title_block: String,
    pub scale: f32,
    /// The further page properties.
    pub values: BTreeMap<String, String>,
}

impl Default for NewPage {
    fn default() -> NewPage {
        NewPage {
            kind: PageKind::Schematic,
            name: None,
            description: String::new(),
            section: 0,
            structure: Dt::default(),
            codes: BTreeMap::new(),
            frame: String::new(),
            title_block: String::new(),
            scale: 1.0,
            values: BTreeMap::new(),
        }
    }
}

impl NewPage {
    /// The properties of the page at `page` but its name, its grid size and its content; the file of a document page
    /// is content, a page like it is a schematic page. The defaults where there is no such page.
    pub fn like(prj: &Project, page: usize) -> NewPage {
        let Some(pg) = prj.pages.get(page) else { return NewPage::default() };
        NewPage {
            kind: if pg.kind == PageKind::Document { PageKind::Schematic } else { pg.kind },
            name: None,
            description: pg.description.clone(),
            section: sections::of_page(prj, page),
            structure: Dt::of_page(pg),
            codes: pg.designation.clone(),
            frame: pg.frame.clone(),
            title_block: pg.title_block.clone(),
            scale: pg.scale,
            values: pg.values.iter().map(|(k, v)| (k.to_string(), v.to_string())).chain(prj.row_values(pg.id)).collect(),
        }
    }

    /// Empties the fields; page type, name, section and scale stay.
    pub fn clear(&mut self) {
        *self = NewPage { kind: self.kind, name: self.name.take(), section: self.section, scale: self.scale, ..NewPage::default() };
    }

    /// The structure and codes as a page has them.
    fn sample(&self) -> Page {
        let mut pg = Page::default();
        self.structure.apply_to(&mut pg);
        pg.designation = self.codes.iter().filter(|(_, c)| !c.is_empty()).map(|(k, c)| (k.clone(), c.clone())).collect();
        pg
    }

    /// The next free name in the section and, where page numbers count per designation, the structure.
    pub fn next_name(&self, prj: &Project) -> String {
        sections::next_page_name_like(prj, self.section, &self.sample())
    }

    /// The properties as the page gets them, identifiers without their signs, or the reason it cannot be created: an
    /// identifier or code with characters it may not have, a name that is none or that another page has.
    pub fn checked(&self, prj: &Project) -> Result<NewPage, String> {
        let mut out = self.clone();
        for a in structure::Aspect::ALL {
            let id = structure::check_identifier_in(&prj.structures.notation, a, self.structure.get(a))?;
            *out.structure.get_mut(a) = id;
        }
        for kind in structure::PAGE_ASPECTS {
            if let Some(code) = out.codes.get_mut(kind.key) {
                *code = structure::check_code(kind, code)?;
            }
        }
        if let Some(name) = &self.name {
            out.name = Some(structure::page_name::check(prj, None, name, &prj.page_designation(&out.sample()))?);
        }
        Ok(out)
    }

    /// Creates the page at `at`, in another section after the pages of it. Returns its index; nothing changes when it
    /// is refused.
    pub fn create(&self, prj: &mut Project, at: usize) -> Result<usize, String> {
        let new = self.checked(prj)?;
        let next = new.next_name(prj);
        let i = ops::add_page(prj, new.kind, at);
        let i = sections::place_new_page(prj, i, new.section);
        let sample = new.sample();
        let pg = &mut prj.pages[i];
        new.structure.apply_to(pg);
        pg.designation = sample.designation;
        pg.description = new.description;
        pg.frame = new.frame;
        pg.title_block = new.title_block;
        pg.scale = new.scale;
        pg.values.extend(new.values);
        match new.name {
            // The suggestion left as it is stays a number the program gave.
            Some(name) if name != next => prj.type_page_name(i, name),
            _ => prj.give_page_number(i, next),
        }
        Ok(i)
    }
}

#[cfg(test)]
mod tests;
