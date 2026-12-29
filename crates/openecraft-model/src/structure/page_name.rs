//! Why a page name fails (roadmap F02.3, EPLAN's `InvalidPageNameException`): a name set by a
//! command is checked with [`check`], a name looked up with `find_page`; both fail with a
//! [`PageNameError`] that keeps its error kind when it becomes the text of a command's error.
//! Names already in a project are not checked.

use super::{taken_by, Aspect, PAGE_ASPECTS};
use crate::model::Project;
use openecraft_base::error_kind::{coded, ErrorKind};
use openecraft_i18n::{tr, tr_fmt};
use std::fmt;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PageNameError {
    /// No name, or only blanks.
    Empty,
    /// A subpage without its main number (`.a`).
    EmptyCounter(String),
    /// An empty part after a period (`3.`, `3..a`).
    IncorrectSubcounter(String),
    /// A `/`, `,` or `;`, or a structure sign at the start: the full name, a page selection or a
    /// designation would read the name otherwise.
    IncorrectParts(String),
    /// Another page of the same designation has the name: the full name of that page.
    Taken { name: String, page: String },
    /// Several pages have the name (a lookup): their full names.
    Ambiguous { name: String, pages: Vec<String> },
}

impl PageNameError {
    /// The name that failed (empty for [`PageNameError::Empty`]).
    pub fn name(&self) -> &str {
        match self {
            PageNameError::Empty => "",
            PageNameError::EmptyCounter(n) | PageNameError::IncorrectSubcounter(n) | PageNameError::IncorrectParts(n) => n,
            PageNameError::Taken { name, .. } | PageNameError::Ambiguous { name, .. } => name,
        }
    }

    /// No name is no value out of range: [`ErrorKind::Failed`], as before.
    pub fn kind(&self) -> ErrorKind {
        match self {
            PageNameError::Empty => ErrorKind::Failed,
            PageNameError::Taken { .. } | PageNameError::Ambiguous { .. } => ErrorKind::NameConflict,
            _ => ErrorKind::OutOfRange,
        }
    }

    /// The translated text.
    pub fn message(&self) -> String {
        match self {
            PageNameError::Empty => tr("A page needs a name").to_string(),
            PageNameError::EmptyCounter(n) => tr_fmt!("Page name {}: the page number is missing before the subpage", n),
            PageNameError::IncorrectSubcounter(n) => tr_fmt!("Page name {}: a subpage is missing after a period", n),
            PageNameError::IncorrectParts(n) => tr_fmt!("Page name {}: no /, comma or semicolon, and no structure sign at its start", n),
            PageNameError::Taken { name, page } if page == name => tr_fmt!("A page named {} already exists", name),
            PageNameError::Taken { name, page } => tr_fmt!("A page named {} already exists: {}", name, page),
            PageNameError::Ambiguous { name, pages } if pages.iter().all(|p| p == name) => tr_fmt!("Several pages are named {}, rename one of them", name),
            PageNameError::Ambiguous { name, pages } => tr_fmt!("Several pages are named {}, give the full name: {}", name, pages.join(", ")),
        }
    }
}

impl fmt::Display for PageNameError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message())
    }
}

impl std::error::Error for PageNameError {}

/// The error of a command: the text, with its kind kept for `error_kind::kind_of`.
impl From<PageNameError> for String {
    fn from(e: PageNameError) -> String {
        coded(e.kind(), e.message())
    }
}

/// Whether `name` has the form of a page name, whatever the other pages are called; returns it without leading and
/// trailing blanks.
pub fn form(prj: &Project, name: &str) -> Result<String, PageNameError> {
    let name = name.trim();
    if name.is_empty() {
        return Err(PageNameError::Empty);
    }
    let mut signs = Aspect::ALL.iter().map(|a| a.prefix()).chain(PAGE_ASPECTS.iter().map(|k| k.prefix));
    // The project's own separator of section and page number may be `,` or `;` (`C,1`).
    let sep = crate::sections::page_separator(prj);
    if name.chars().any(|c| c == '/' || (matches!(c, ',' | ';') && !sep.starts_with(c))) || signs.any(|s| name.starts_with(s)) {
        return Err(PageNameError::IncorrectParts(name.into()));
    }
    if name.starts_with('.') {
        return Err(PageNameError::EmptyCounter(name.into()));
    }
    if name.ends_with('.') || name.contains("..") {
        return Err(PageNameError::IncorrectSubcounter(name.into()));
    }
    Ok(name.into())
}

/// Whether `name` can be the name of a page of `designation` (`page_designation`), all pages but
/// `except` as they are; returns the name without leading and trailing blanks.
pub fn check(prj: &Project, except: Option<usize>, name: &str, designation: &str) -> Result<String, PageNameError> {
    let name = form(prj, name)?;
    if let Some(i) = taken_by(prj, except, &name, designation) {
        return Err(PageNameError::Taken { name, page: prj.page_full_name(&prj.pages[i]) });
    }
    Ok(name)
}

#[cfg(test)]
mod tests;
