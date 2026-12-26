//! Texts whose parts have a look, a link or a column of their own (`style`, `link` and `tab`
//! of the format language): where each part of the lines of a text is drawn, and where its
//! link leads.

use super::*;
use crate::draw::Draw;
use crate::format_lang::{Align, Link, Rich, Run};
use crate::schema::path;
use crate::symbols::Anchor;
use crate::text::{drawn_width, TextStyle};
use crate::text_height::{em, COURIER_NEW_CAP};

/// A property as it is shown, with the parts of its text when it has some.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Shown {
    pub text: String,
    pub parts: Option<Rich>,
    /// The elements its links lead to, with their places ([`target`]).
    pub targets: Vec<(String, (usize, u64))>,
}

impl From<String> for Shown {
    fn from(text: String) -> Shown {
        Shown { text, ..Shown::default() }
    }
}

/// The parts of the property `key` of an object where it is shown as `shown`: what stands
/// before its value (the name) is plain. `None` when it has none, or when what is shown is no
/// longer the text of the format (a translation).
pub fn of(prj: &Project, obj: &properties::Object, key: &str, shown: &str) -> Option<Rich> {
    let rich = crate::block_format::parts(prj, obj, key).filter(|r| !r.is_empty())?;
    let before = shown.strip_suffix(rich.text().as_str())?;
    if before.is_empty() {
        return Some(rich);
    }
    let mut out = Rich::plain(before);
    out.push(rich);
    Some(out)
}

/// A part of a line, placed.
#[derive(Clone, Debug, PartialEq)]
pub struct Piece {
    pub text: String,
    /// Drawn from its start in this style; its angle is that of the text.
    pub style: TextStyle,
    /// From the anchor point of the line to its start, before the text is turned.
    pub at: P,
    pub width: f32,
    pub color: Option<[u8; 3]>,
    pub link: Option<Link>,
}

/// The width of a text as `d` draws it in a style.
pub fn drawn(d: &dyn Draw, text: &str, style: &TextStyle) -> f32 {
    let plain = || d.measure(text, text, style.size);
    let width = if style.font == PropFont::Mono {
        text.chars().count() as f32 * 0.6 * em(style.size, COURIER_NEW_CAP)
    } else if style.bold {
        let usual = drawn_width(text, style.size, false);
        if usual > 0.0 { plain() * drawn_width(text, style.size, true) / usual } else { 0.0 }
    } else {
        plain()
    };
    width * style.width
}

/// The width as the exports draw it, for the area a text takes.
pub fn exported(text: &str, style: &TextStyle) -> f32 {
    struct Paper;
    impl Draw for Paper {
        fn line(&mut self, _: P, _: P, _: f32, _: crate::draw::Ink, _: bool) {}
        fn poly(&mut self, _: &[P], _: bool, _: f32, _: crate::draw::Ink, _: bool) {}
        fn circle(&mut self, _: P, _: f32, _: f32, _: crate::draw::Ink, _: bool) {}
        fn text(&mut self, _: P, _: &str, _: f32, _: Anchor, _: VAnchor, _: crate::draw::Ink) {}
    }
    drawn(&Paper, text, style)
}

/// Places the parts of the lines of one text drawn in `style`. The columns are common to all
/// lines: the n-th `tab` of every line ends at one position, after the widest text before it.
pub fn place(lines: &[Vec<Run>], style: &TextStyle, width: &dyn Fn(&str, &TextStyle) -> f32) -> Vec<Vec<Piece>> {
    // The cells of every line: the end of the column before it (none for the first), its pieces and its width.
    let cells: Vec<Vec<_>> = lines
        .iter()
        .map(|runs| {
            let mut cells = vec![(None, Vec::new(), 0.0f32)];
            for run in runs {
                if run.tab.is_some() {
                    cells.push((run.tab, Vec::new(), 0.0));
                    continue;
                }
                let (_, pieces, end) = cells.last_mut().expect("a cell");
                let look = &run.look;
                let own = TextStyle {
                    size: look.size(style.size),
                    h: Anchor::Left,
                    bold: look.bold.unwrap_or(style.bold),
                    italic: look.italic.unwrap_or(style.italic),
                    underline: look.underline.unwrap_or(style.underline),
                    ..*style
                };
                // Back ends leave out blanks a text starts with.
                let text = run.text.trim_start_matches(' ');
                *end += width(&run.text[..run.text.len() - text.len()], &own);
                let wide = width(text, &own);
                if !text.is_empty() {
                    // All parts stand on one base line.
                    let y = crate::draw::baseline(style.v) * (style.size - own.size);
                    pieces.push(Piece { text: text.to_string(), style: own, at: p(*end, y), width: wide, color: look.color, link: run.link.clone() });
                }
                *end += wide;
            }
            cells
        })
        .collect();
    let columns = cells.iter().map(Vec::len).max().unwrap_or(0);
    let mut starts = vec![vec![0.0f32]; lines.len()];
    for k in 1..columns {
        let widest = cells.iter().filter_map(|c| c.get(k)).map(|c| c.2).fold(0.0, f32::max);
        let stops: Vec<Option<(f32, crate::format_lang::Tab)>> = cells
            .iter()
            .enumerate()
            .map(|(i, line)| {
                let tab = line.get(k)?.0?;
                let gap = tab.gap as f32 * width(" ", style);
                Some((starts[i][k - 1] + line[k - 1].2 + gap, tab))
            })
            .collect();
        let after = stops.iter().flatten().map(|(x, _)| *x).fold(0.0, f32::max);
        for (i, stop) in stops.iter().enumerate() {
            let Some((_, tab)) = stop else { continue };
            let own = cells[i][k].2;
            let share = match tab.align {
                Align::Left => 0.0,
                Align::Center => 0.5,
                Align::Right => 1.0,
            };
            let x = match tab.at {
                // The position is that of the start, the middle or the end of the texts, unless the texts before reach it.
                Some(at) => (at as f32 - share * own).max(if at as f32 - share * widest < after { after + share * (widest - own) } else { 0.0 }),
                None => after + share * (widest - own),
            };
            starts[i].push(x);
        }
    }
    let ends: Vec<f32> = cells.iter().zip(&starts).map(|(c, s)| s[c.len() - 1] + c[c.len() - 1].2).collect();
    let whole = ends.iter().copied().fold(0.0, f32::max);
    cells
        .into_iter()
        .zip(starts)
        .zip(ends)
        .map(|((line, starts), end)| {
            // Lines with columns keep them below each other: they are anchored together.
            let end = if columns > 1 { whole } else { end };
            let from = match style.h {
                Anchor::Left => 0.0,
                Anchor::Center => -end / 2.0,
                Anchor::Right => -end,
            };
            line.into_iter()
                .zip(starts)
                .flat_map(|((_, pieces, _), x)| pieces.into_iter().map(move |piece| Piece { at: p(from + x + piece.at.x, piece.at.y), ..piece }))
                .collect()
        })
        .collect()
}

/// The elements the links of a text lead to that have a place.
pub fn targets(prj: &Project, rich: &Rich) -> Vec<(String, (usize, u64))> {
    let mut out: Vec<(String, (usize, u64))> = Vec::new();
    for run in &rich.runs {
        if let Some(Link::Element(e)) = &run.link {
            if !out.iter().any(|(known, _)| known == e) {
                out.extend(target(prj, e).map(|place| (e.clone(), place)));
            }
        }
    }
    out
}

/// The page a link to an element leads to, with the symbol there (0: only the page is known).
pub fn target(prj: &Project, element: &str) -> Option<(usize, u64)> {
    let (kind, key) = element.split_once(':')?;
    let symbol = |id: u64| properties::find_symbol(prj, id).map(|(page, _)| (page, id));
    match kind {
        "page" => prj.pages.iter().position(|pg| Some(pg.id) == key.parse().ok()).map(|i| (i, 0)),
        "function" => symbol(key.parse().ok()?),
        "device" => {
            let placed = properties::placed_symbols(prj, key);
            placed.iter().find(|s| crate::placements::draws_main(prj, s)).or(placed.first()).and_then(|s| symbol(s.id))
        }
        _ => None,
    }
}

/// An element of a format as [`target`] reads it; `None`: it has no place on a page.
pub fn element(node: &path::Node) -> Option<String> {
    use properties::Object;
    match node {
        path::Node::Object(Object::Page(id)) => Some(format!("page:{id}")),
        path::Node::Object(Object::Function(id)) | path::Node::Pin { symbol: id, .. } | path::Node::Channel { symbol: id, .. } => Some(format!("function:{id}")),
        path::Node::Object(Object::Device(tag)) | path::Node::PartReference { device: tag, .. } => Some(format!("device:{tag}")),
        path::Node::Object(_) => None,
    }
}

#[cfg(test)]
mod tests;
