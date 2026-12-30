//! What a file holds and its project does not, one sentence each.

use crate::model::Source;
use crate::output;
use openecraft_core::model::Project;
use openecraft_i18n::{lang, translation, Lang};

/// Places a sentence names; more are counted only.
const PLACES: usize = 5;
/// What the writer could not keep as the source has it. Its other counts say how something was drawn.
const NOT_KEPT: [(&str, &str); 15] = [
    ("connection of one place", "connection between two points at one place, without a wire"),
    ("connection with one placed end", "connection with one end that is on no page"),
    ("connection without a placed end", "connection whose ends are on no page"),
    ("connection without a free way", "connection without a free way on its page, not drawn"),
    ("depth of an enclosure", "enclosure whose depth was read but not set, as the routing in 3D would take too long"),
    ("frame without a size", "frame without a size, taken from its drawing"),
    ("jumper left out", "jumper of a terminal strip left out: it would join nets the source keeps apart"),
    ("page moved onto its sheet", "page whose drawing was moved onto its sheet"),
    ("part with an unreadable quantity", "part with an unreadable quantity"),
    ("part without a device", "part without a device"),
    ("part without a quantity", "part without a quantity, counted as one"),
    ("placement without definition", "symbol without a definition, left out"),
    ("points of two nets at one place", "points of two nets at one place"),
    ("representation without its function", "symbol that shows a function that is not there"),
    ("sheet size taken from the drawing", "page without a sheet size, taken from its drawing"),
];

/// The project of what a reader found, and what is not in it.
pub fn imported(src: &Source) -> Result<(Project, Vec<String>), String> {
    let (project, counts) = output::project(src)?;
    let mut found: Vec<(&str, usize, Vec<&str>)> = Vec::new();
    for l in &src.losses {
        let i = found.iter().position(|f| f.0 == l.text).unwrap_or_else(|| {
            found.push((&l.text, 0, Vec::new()));
            found.len() - 1
        });
        found[i].1 += l.count.max(1);
        if !l.place.is_empty() && !found[i].2.contains(&l.place.as_str()) {
            found[i].2.push(&l.place);
        }
    }
    found.extend(NOT_KEPT.iter().filter_map(|(what, text)| Some((*text, *counts.get(what)?, Vec::new()))));
    Ok((project, found.into_iter().map(|(text, count, places)| sentence(text, count, &places)).collect()))
}

/// In the language of the program. A text the catalog does not have may be one with a detail behind a colon.
fn translated(text: &str, lang: Lang) -> String {
    let part = |t: &str| translation(t, lang);
    if let Some(whole) = part(text) {
        return whole.into();
    }
    text.match_indices(": ").find_map(|(i, _)| part(&text[..i]).map(|head| format!("{head}{}", &text[i..]))).unwrap_or_else(|| text.into())
}

fn sentence(text: &str, count: usize, places: &[&str]) -> String {
    let mut out = format!("{}: {count}", translated(text, lang()));
    if !places.is_empty() {
        let more = if places.len() > PLACES { ", …" } else { "" };
        out.push_str(&format!(" ({}{more})", places[..places.len().min(PLACES)].join(", ")));
    }
    out
}

#[cfg(test)]
mod tests;
