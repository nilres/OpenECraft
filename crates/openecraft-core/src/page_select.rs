//! Page selection for output (print, PDF): page names and ranges in project order,
//! e.g. `1-3, 5, =A1/7`, and designations (`&EFS`, `=A1+CAB1`) for all their pages.

use crate::model::Project;
pub use crate::structure::find_page;
use crate::structure::{page_matches, parse_designation};
use openecraft_i18n::tr_fmt;

/// The indices of the pages a selection names, in project order without duplicates;
/// an empty selection is all pages. A range `a-b` runs from page `a` to page `b` in
/// project order (names that contain `-` themselves are found as a whole first).
pub fn parse(prj: &Project, spec: &str) -> Result<Vec<usize>, String> {
    if spec.trim().is_empty() {
        return Ok((0..prj.pages.len()).collect());
    }
    let mut on = vec![false; prj.pages.len()];
    for item in spec.split([',', ';']).map(str::trim).filter(|s| !s.is_empty()) {
        if let Some(i) = find_page(prj, item)? {
            on[i] = true;
            continue;
        }
        if let Some((dt, codes)) = parse_designation(item) {
            let hits: Vec<usize> = (0..prj.pages.len()).filter(|&i| page_matches(&prj.pages[i], &dt, &codes)).collect();
            if !hits.is_empty() {
                hits.into_iter().for_each(|i| on[i] = true);
                continue;
            }
        }
        let mut ambiguous = None;
        let range = item.match_indices('-').find_map(|(k, _)| match (find_page(prj, &item[..k]), find_page(prj, &item[k + 1..])) {
            (Ok(Some(a)), Ok(Some(b))) => Some((a, b)),
            (Err(e), _) | (_, Err(e)) => {
                ambiguous.get_or_insert(e);
                None
            }
            _ => None,
        });
        match range {
            Some((a, b)) => on[a.min(b)..=a.max(b)].iter_mut().for_each(|x| *x = true),
            None => return Err(ambiguous.map_or_else(|| tr_fmt!("No page named {}", item), String::from)),
        }
    }
    Ok((0..on.len()).filter(|i| on[*i]).collect())
}

#[cfg(test)]
mod tests;
