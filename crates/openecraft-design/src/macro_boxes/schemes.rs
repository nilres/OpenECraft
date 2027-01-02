//! Update schemes (roadmap F12.5): which placed macros an update takes, kept in the project by a name.

use super::{all, library_macro, origin, source, MacroBox};
use crate::macros::{Macro, MacroData, MacroLibrary};
use crate::model::macro_box::{MacroUpdateScheme, UPDATE_SCHEME};
use crate::model::{Page, Project};
use openecraft_base::error_kind::{coded, ErrorKind};
use openecraft_base::format_lang::wildcard;
use openecraft_i18n::{tr, tr_fmt};
use std::collections::BTreeSet;

/// The boxes an update is asked for: those of the macro `name` and of the scheme, of all without either.
#[derive(Clone, Copy, Debug, Default)]
pub struct Choice<'a> {
    pub name: Option<&'a str>,
    pub scheme: Option<&'a MacroUpdateScheme>,
}

impl<'a> From<Option<&'a str>> for Choice<'a> {
    fn from(name: Option<&'a str>) -> Self {
        Choice { name, scheme: None }
    }
}

fn fits(pattern: &str, name: &str) -> bool {
    wildcard(&name.to_lowercase(), &pattern.trim().to_lowercase())
}

/// By its number, its full name in the project or that with every aspect.
fn on_page(pattern: &str, prj: &Project, page: &Page) -> bool {
    fits(pattern, &page.name) || fits(pattern, &prj.page_full_name(page)) || fits(pattern, &page.full_name())
}

/// Whether `new` states a version and `had` not the same one: also a macro that got its first version has another one.
fn new_version(new: &MacroData, had: &MacroData) -> bool {
    !new.version.trim().is_empty() && new.version.trim() != had.version.trim()
}

/// Whether the names of `s` fit the box `b` of `page`, whatever its version is.
pub fn names_fit(s: &MacroUpdateScheme, prj: &Project, page: &Page, b: &MacroBox) -> bool {
    (s.macros.is_empty() || s.macros.iter().any(|m| fits(m, &b.name))) && (s.pages.is_empty() || s.pages.iter().any(|p| on_page(p, prj, page)))
}

/// The names of `s` nothing in the project has: of a macro no box was placed from, of a page that is gone or was renamed.
pub fn unmatched<'a>(prj: &Project, s: &'a MacroUpdateScheme) -> Vec<&'a str> {
    let macros = s.macros.iter().filter(|m| !all(prj).iter().any(|(_, b)| fits(m, &b.name)));
    macros.chain(s.pages.iter().filter(|p| !prj.pages.iter().any(|page| on_page(p, prj, page)))).map(String::as_str).collect()
}

impl Choice<'_> {
    /// Whether the box `b` of `page` is among them.
    pub fn takes(&self, prj: &Project, lib: &MacroLibrary, page: &Page, b: &MacroBox) -> bool {
        self.name.is_none_or(|n| b.name == n)
            && self.scheme.is_none_or(|s| names_fit(s, prj, page, b) && (!s.new_version || crate::macros::find(prj, lib, &b.name).is_some_and(|m| new_version(&m.data, &b.data))))
    }

    /// Whether the project takes the macro `new` of the library in the place of `kept`, which it has, although no box
    /// asks for it. A scheme for some pages speaks of their boxes alone.
    pub fn takes_macro(&self, kept: &Macro, new: &Macro) -> bool {
        self.name.is_none_or(|n| kept.name == n)
            && self.scheme.is_none_or(|s| (s.macros.is_empty() || s.macros.iter().any(|m| fits(m, &kept.name))) && s.pages.is_empty() && (!s.new_version || new_version(&new.data, &kept.data)))
    }

    /// The macros whose boxes a scheme would part: the project keeps one macro of a name, and a box left out was placed
    /// from that. With a newer one in its place, the next update of that box could not tell any more what was changed
    /// by hand, and would draw it anew. A box on a released page does not count, as no update asks for it.
    pub fn parted(&self, prj: &Project, lib: &MacroLibrary) -> BTreeSet<String> {
        if self.scheme.is_none() {
            return BTreeSet::new();
        }
        let left = all(prj).into_iter().filter(|(page, b)| {
            let page = &prj.pages[*page];
            self.name.is_none_or(|n| b.name == n)
                && crate::macros::kept(prj, &b.name).is_some_and(|kept| origin(prj, b).is_some_and(|m| std::ptr::eq(m, kept)))
                && !self.takes(prj, lib, page, b)
                && prj.page_editable(page)
                && crate::macros::of_standards(prj, &b.name).is_none()
                && library_macro(prj, lib, b).is_some_and(|m| source(&m) != b.source)
        });
        left.map(|(_, b)| b.name.clone()).collect()
    }
}

/// The update schemes of the project and its standards, by name.
pub fn schemes(prj: &Project) -> Vec<&MacroUpdateScheme> {
    let mut all = prj.resolved_items(UPDATE_SCHEME, |s| s.macro_update_scheme);
    all.sort_by(|a, b| crate::model::natural_cmp(&a.name, &b.name));
    all
}

/// The update scheme `name` of the project or its standards.
pub fn scheme<'a>(prj: &'a Project, name: &str) -> Result<&'a MacroUpdateScheme, String> {
    prj.library_macro_update_scheme(name).ok_or_else(|| coded(ErrorKind::NotFound, tr_fmt!("No update scheme {}", name)))
}

/// Puts `scheme` into the project, in the place of its own one of the name.
pub fn set_scheme(prj: &mut Project, mut scheme: MacroUpdateScheme) -> Result<(), String> {
    scheme.name = scheme.name.trim().to_string();
    if scheme.name.is_empty() {
        return Err(tr("The update scheme needs a name").into());
    }
    for list in [&mut scheme.macros, &mut scheme.pages] {
        list.iter_mut().for_each(|p| *p = p.trim().to_string());
        list.retain(|p| !p.is_empty());
    }
    prj.refuse_shadowed(UPDATE_SCHEME, &scheme.name)?;
    match prj.macro_update_schemes.iter_mut().find(|s| s.name == scheme.name) {
        Some(s) => *s = scheme,
        None => prj.macro_update_schemes.push(scheme),
    }
    Ok(())
}

/// Removes the project's own update scheme `name`.
pub fn remove_scheme(prj: &mut Project, name: &str) -> Result<(), String> {
    prj.refuse_shadowed(UPDATE_SCHEME, name)?;
    let at = prj.macro_update_schemes.iter().position(|s| s.name == name).ok_or_else(|| coded(ErrorKind::NotFound, tr_fmt!("No update scheme {}", name)))?;
    prj.macro_update_schemes.remove(at);
    prj.drop_general_pin(UPDATE_SCHEME, name);
    Ok(())
}
