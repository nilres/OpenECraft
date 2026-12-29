//! Filters of navigators kept under a name (F23.5): the schemes a user has in every project, and the file they are
//! passed on in. A filter of the project is one of its view definitions; a scheme is copied into one when it is used.

use openecraft_core::block_format::check_syntax;
use openecraft_core::forms::ReportRoot;
use openecraft_i18n::{tr, tr_fmt};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FilterScheme {
    pub name: String,
    /// The kind of object it filters.
    pub root: ReportRoot,
    /// The filter as [`openecraft_core::forms::ViewDef::filter`] has it.
    pub filter: String,
}

/// The file of schemes.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct File {
    filter_schemes: Vec<FilterScheme>,
}

/// The text of a file with these schemes.
pub fn to_json(schemes: &[FilterScheme]) -> String {
    serde_json::to_string_pretty(&File { filter_schemes: schemes.to_vec() }).unwrap_or_default()
}

/// The schemes of a file; one with a scheme that cannot be used is refused whole.
pub fn read(text: &str) -> Result<Vec<FilterScheme>, String> {
    let file: File = serde_json::from_str(text).map_err(|e| tr_fmt!("Not a file of filter schemes: {}", e))?;
    if file.filter_schemes.is_empty() {
        return Err(tr("The file has no filter scheme").into());
    }
    file.filter_schemes.into_iter().map(checked).collect()
}

fn checked(s: FilterScheme) -> Result<FilterScheme, String> {
    let name = s.name.trim().to_string();
    if name.is_empty() {
        return Err(tr("The scheme needs a name").into());
    }
    check_syntax(&s.filter).map_err(|e| format!("{name}: {e}"))?;
    Ok(FilterScheme { name, ..s })
}

/// The schemes of a user, sorted by name; a name is there once for a kind of object.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct FilterSchemes(Vec<FilterScheme>);

impl FilterSchemes {
    pub fn of<'a>(&'a self, root: &'a ReportRoot) -> impl Iterator<Item = &'a FilterScheme> {
        self.0.iter().filter(move |s| s.root == *root)
    }

    pub fn find(&self, root: &ReportRoot, name: &str) -> Option<&FilterScheme> {
        self.0.iter().find(|s| s.root == *root && s.name == name.trim())
    }

    /// Keeps a scheme, in place of the one of its name.
    pub fn save(&mut self, scheme: FilterScheme) -> Result<(), String> {
        let scheme = checked(scheme)?;
        self.remove(&scheme.root, &scheme.name);
        self.0.push(scheme);
        self.0.sort_by(|a, b| openecraft_core::model::natural_cmp(&a.name, &b.name));
        Ok(())
    }

    pub fn remove(&mut self, root: &ReportRoot, name: &str) {
        self.0.retain(|s| s.root != *root || s.name != name.trim());
    }

    /// Takes the schemes of a file; one whose name is taken by another filter gets a number behind it. Gives the
    /// names of the new ones: a scheme that is there already stays as it is.
    pub fn import(&mut self, text: &str) -> Result<Vec<String>, String> {
        let mut new = Vec::new();
        for s in read(text)? {
            let free = std::iter::once(s.name.clone()).chain((2..).map(|n| format!("{} ({n})", s.name))).find(|n| self.find(&s.root, n).is_none_or(|have| have.filter == s.filter));
            let name = free.unwrap_or_default();
            if self.find(&s.root, &name).is_none() {
                self.save(FilterScheme { name: name.clone(), ..s })?;
                new.push(name);
            }
        }
        Ok(new)
    }
}

#[cfg(test)]
mod tests;
