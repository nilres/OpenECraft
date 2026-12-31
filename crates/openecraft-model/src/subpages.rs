//! The names of sub-pages (roadmap F02.3): what follows the period (`3.a`, `3.A`, `3.1`) by the
//! setting of the project, and its change, which renames the sub-pages there are.

use crate::model::structure::SubpageStyle;
use crate::model::{Page, PageKind, Project};
use crate::sections;
use openecraft_base::error_kind::{coded, ErrorKind};
use openecraft_i18n::{tr, tr_const, tr_fmt};
use std::collections::HashMap;

impl SubpageStyle {
    pub const ALL: [SubpageStyle; 4] = [SubpageStyle::None, SubpageStyle::LowerCase, SubpageStyle::UpperCase, SubpageStyle::Numbers];

    /// The name in commands.
    pub fn key(self) -> &'static str {
        match self {
            SubpageStyle::None => "none",
            SubpageStyle::LowerCase => "lower_case",
            SubpageStyle::UpperCase => "upper_case",
            SubpageStyle::Numbers => "numbers",
        }
    }

    pub fn from_key(key: &str) -> Option<SubpageStyle> {
        SubpageStyle::ALL.into_iter().find(|s| s.key() == key)
    }

    pub fn title(self) -> &'static str {
        tr(match self {
            SubpageStyle::None => tr_const!("No sub-pages"),
            SubpageStyle::LowerCase => tr_const!("Lower-case letters (3.a)"),
            SubpageStyle::UpperCase => tr_const!("Upper-case letters (3.A)"),
            SubpageStyle::Numbers => tr_const!("Numbers (3.1)"),
        })
    }

    /// The suffix of the sub-page `n` (from 1).
    fn suffix(self, n: usize) -> String {
        match self {
            SubpageStyle::Numbers => n.to_string(),
            SubpageStyle::UpperCase => letters(n - 1).to_uppercase(),
            SubpageStyle::LowerCase | SubpageStyle::None => letters(n - 1),
        }
    }
}

/// `a` … `z`, `aa`, `ab` … for 0, 1, 2 …
pub fn letters(n: usize) -> String {
    let mut n = n + 1;
    let mut out = Vec::new();
    while n > 0 {
        n -= 1;
        out.push(b'a' + (n % 26) as u8);
        n /= 26;
    }
    out.reverse();
    String::from_utf8(out).unwrap_or_default()
}

/// The place (from 1) a suffix stands for: `3`, `c` and `C` are the third; none for any other text and
/// for more than four letters, which are a word.
fn place(suffix: &str) -> Option<usize> {
    if suffix.bytes().all(|b| b.is_ascii_digit()) {
        return suffix.parse().ok().filter(|n| *n > 0);
    }
    let same_case = suffix.bytes().all(|b| b.is_ascii_lowercase()) || suffix.bytes().all(|b| b.is_ascii_uppercase());
    (same_case && suffix.len() <= 4).then(|| suffix.bytes().fold(0, |n, b| n * 26 + usize::from(b.to_ascii_lowercase() - b'a') + 1))
}

/// How the project names its sub-pages. Without a setting they are numbered, and lettered once
/// there are sections, so that they cannot be mistaken for the pages of a section.
pub fn style(prj: &Project) -> SubpageStyle {
    prj.structures.subpages.unwrap_or(if prj.sections.is_empty() { SubpageStyle::Numbers } else { SubpageStyle::LowerCase })
}

/// Refuses a new sub-page in a project that has none by its setting.
pub fn allowed(prj: &Project) -> Result<(), String> {
    match style(prj) {
        SubpageStyle::None => Err(coded(ErrorKind::Refused, tr("The project has no sub-pages: change the setting in the structure management first").into())),
        _ => Ok(()),
    }
}

/// The suffix of a new sub-page beside those with the suffixes `used`: numbers go on after the
/// highest, letters take the first free one.
pub fn next(style: SubpageStyle, used: &[String]) -> String {
    if style == SubpageStyle::Numbers {
        return style.suffix(used.iter().filter_map(|u| u.parse::<usize>().ok()).max().unwrap_or(0) + 1);
    }
    (1..).map(|n| style.suffix(n)).find(|s| !used.contains(s)).unwrap_or_default()
}

/// The name of a page of the section with the prefix `prefix` in `style`; none: it is no sub-page, or keeps its name.
fn renamed(prefix: &str, name: &str, style: SubpageStyle) -> Option<String> {
    let (main, suffix) = name.strip_prefix(prefix).unwrap_or(name).split_once('.')?;
    let new = style.suffix(place(suffix).filter(|_| !main.is_empty())?);
    (new != suffix).then(|| format!("{}{new}", &name[..name.len() - suffix.len()]))
}

/// Sets how sub-pages are named and renames those there are (`3.a`, `3.b` become `3.1`, `3.2`): each keeps
/// its place among the pages and its number. Released pages, those of reports and suffixes that are no number and no letters
/// keep their name; [`SubpageStyle::None`] renames none. Refused, with nothing changed, when two pages would get one
/// full name. Returns the number of pages renamed.
pub fn set_style(prj: &mut Project, style: SubpageStyle) -> Result<usize, String> {
    let prefixes: HashMap<u64, String> = std::iter::once(0).chain(prj.sections.iter().map(|s| s.id)).map(|id| (id, sections::prefix(prj, id))).collect();
    let new_name = |section: u64, pg: &Page| {
        let prefix = prefixes.get(&section).map_or("", String::as_str);
        // The pages of a report are named by its generator (`R1.1`).
        if pg.locked || style == SubpageStyle::None || matches!(pg.kind, PageKind::Report(_)) { None } else { renamed(prefix, &pg.name, style) }
    };
    let names: Vec<(usize, String)> = prj.pages.iter().enumerate().filter_map(|(i, pg)| Some((i, new_name(sections::of_page(prj, i), pg)?))).collect();
    let mut held: HashMap<(String, &str), usize> = HashMap::new();
    let new: HashMap<usize, &str> = names.iter().map(|(i, n)| (*i, n.as_str())).collect();
    for (i, pg) in prj.pages.iter().enumerate() {
        let name = new.get(&i).copied().unwrap_or(&pg.name);
        if let Some(other) = held.insert((prj.page_designation(pg), name), i) {
            // Names two pages had before do not count: only a renamed page that meets another.
            if new.contains_key(&i) || new.contains_key(&other) {
                let (a, b) = (prj.page_full_name(&prj.pages[other]), prj.page_full_name(pg));
                return Err(coded(ErrorKind::NameConflict, tr_fmt!("The pages {} and {} would get the same name {}. Rename one of them first", a, b, name)));
            }
        }
    }
    let renamed = names.len();
    for (i, name) in names {
        prj.follow_page_name(i, name);
    }
    // The pages of inactive options take the same form.
    for pg in prj.model_options.switched_off_pages_mut() {
        if let Some(name) = new_name(pg.section, pg) {
            pg.name = name;
        }
    }
    prj.structures.subpages = Some(style);
    Ok(renamed)
}

#[cfg(test)]
mod tests;
