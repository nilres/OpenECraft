//! Update schemes (roadmap F12.5): which placed macros an update takes, kept in the project by a name.

use openecraft_base::format_lang::wildcard;
use crate::macros::{Macro, MacroLibrary};
use crate::model::macro_box::{MacroBox, MacroUpdateScheme, UPDATE_SCHEME};
use crate::model::{Page, Project};
use openecraft_base::error_kind::{coded, ErrorKind};
use openecraft_i18n::{tr, tr_fmt};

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

fn named(patterns: &[String], names: &[&str]) -> bool {
    patterns.is_empty() || patterns.iter().any(|p| names.iter().any(|n| wildcard(&n.to_lowercase(), &p.trim().to_lowercase())))
}

impl Choice<'_> {
    /// Whether the box `b` of `page` is among them.
    pub fn takes(&self, prj: &Project, lib: &MacroLibrary, page: &Page, b: &MacroBox) -> bool {
        self.name.is_none_or(|n| b.name == n)
            && self.scheme.is_none_or(|s| {
                named(&s.macros, &[&b.name])
                    && named(&s.pages, &[&page.name, &prj.page_full_name(page)])
                    && (!s.new_version || crate::macros::find(prj, lib, &b.name).is_some_and(|m| m.data.version != b.data.version))
            })
    }

    /// Whether the project takes the macro `new` of the library in the place of `kept`, which it has, although no box
    /// asks for it. A scheme for some pages speaks of their boxes alone.
    pub fn takes_macro(&self, kept: &Macro, new: &Macro) -> bool {
        self.name.is_none_or(|n| kept.name == n)
            && self.scheme.is_none_or(|s| named(&s.macros, &[&kept.name]) && s.pages.is_empty() && (!s.new_version || kept.data.version != new.data.version))
    }
}

/// The update schemes of the project and its standards, by name.
pub fn schemes(prj: &Project) -> Vec<&MacroUpdateScheme> {
    let mut all = prj.resolved_items(UPDATE_SCHEME, |s| s.macro_update_scheme);
    all.sort_by(|a, b| a.name.cmp(&b.name));
    all
}

/// The update scheme `name` of the project or its standards.
pub fn scheme<'a>(prj: &'a Project, name: &str) -> Result<&'a MacroUpdateScheme, String> {
    prj.library_macro_update_scheme(name).ok_or_else(|| coded(ErrorKind::NotFound, tr_fmt!("No update scheme {}", name)))
}

/// Puts `scheme` in the place of the project's own scheme `name`, or adds it where there is none.
pub fn set_scheme(prj: &mut Project, name: &str, mut scheme: MacroUpdateScheme) -> Result<(), String> {
    scheme.name = scheme.name.trim().to_string();
    if scheme.name.is_empty() {
        return Err(tr("The update scheme needs a name").into());
    }
    for list in [&mut scheme.macros, &mut scheme.pages] {
        list.iter_mut().for_each(|p| *p = p.trim().to_string());
        list.retain(|p| !p.is_empty());
    }
    prj.refuse_shadowed(UPDATE_SCHEME, name)?;
    prj.refuse_shadowed(UPDATE_SCHEME, &scheme.name)?;
    let own = &mut prj.macro_update_schemes;
    let renamed = scheme.name != name;
    if renamed && own.iter().any(|s| s.name == scheme.name) {
        return Err(coded(ErrorKind::NameConflict, tr_fmt!("Update scheme {} exists already", scheme.name)));
    }
    match own.iter_mut().find(|s| s.name == name) {
        Some(s) => *s = scheme,
        None => own.push(scheme),
    }
    if renamed {
        prj.drop_general_pin(UPDATE_SCHEME, name);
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
