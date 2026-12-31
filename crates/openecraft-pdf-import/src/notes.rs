//! AutoCAD draws the letters of its own fonts as lines and adds a note with the text around each. The text takes the
//! place of the lines.

use crate::page::{dist, union, Page, Path, Rect, Segment, Text};

/// The title of such notes.
pub const TITLE: &str = "AutoCAD SHX Text";
/// The font of the texts.
const FONT: &str = "SHX";
/// Height of a capital letter in parts of the size.
const CAPITAL: f64 = 0.72;
/// How far letters reach below the baseline in parts of a capital.
const BELOW: f64 = 0.3;
/// The longest line of a letter in heights of the text.
const LONGEST: f64 = 1.6;

pub struct Drawn {
    pub text: String,
    pub bounds: Rect,
}

/// Puts the texts where their letters are drawn. A note without letters does nothing.
pub fn letters(page: &mut Page, notes: &[Drawn]) {
    // The place of a path in the frame of a note: how far it stays from the edge.
    let margin = |b: &Rect, r: &Rect| (0..2).map(|k| (b[k] - r[k]).min(r[k + 2] - b[k + 2])).fold(f64::INFINITY, f64::min);
    let mut of: Vec<Vec<usize>> = vec![Vec::new(); notes.len()];
    for (i, p) in page.paths.iter().enumerate() {
        let Some(b) = p.bounds() else { continue };
        let best = notes.iter().enumerate().map(|(n, d)| (n, margin(&b, &d.bounds))).filter(|m| m.1 >= 0.0).max_by(|a, b| a.1.total_cmp(&b.1));
        if let Some((n, _)) = best {
            of[n].push(i);
        }
    }
    let mut gone = vec![false; page.paths.len()];
    for (d, inside) in notes.iter().zip(of) {
        let middle = [(d.bounds[0] + d.bounds[2]) / 2.0, (d.bounds[1] + d.bounds[3]) / 2.0];
        // The lines of a text follow one another in the file.
        let runs = inside.chunk_by(|a, b| b - a == 1);
        let off = |run: &[usize]| run.iter().filter_map(|i| page.paths[*i].bounds()).reduce(union).map_or(f64::INFINITY, |b| dist(middle, [(b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0]));
        let Some(run) = runs.min_by(|a, b| off(a).total_cmp(&off(b))) else { continue };
        let Some(t) = text(&page.paths, run, d) else { continue };
        page.texts.push(t);
        run.iter().for_each(|i| gone[*i] = true);
    }
    let mut gone = gone.into_iter();
    page.paths.retain(|_| gone.next() != Some(true));
}

fn text(paths: &[Path], run: &[usize], d: &Drawn) -> Option<Text> {
    let words = d.text.trim();
    let b = run.iter().filter_map(|i| paths[*i].bounds()).reduce(union)?;
    let (w, h) = (b[2] - b[0], b[3] - b[1]);
    // Two letters are about as wide as high: where the second one stands tells the direction.
    let upright = match words.chars().count() {
        0 | 1 => false,
        2 => {
            let (a, z) = (paths[*run.first()?].bounds()?, paths[*run.last()?].bounds()?);
            (a[1] + a[3] - z[1] - z[3]).abs() > (a[0] + a[2] - z[0] - z[2]).abs()
        }
        _ => d.bounds[3] - d.bounds[1] > d.bounds[2] - d.bounds[0],
    };
    let (long, high) = if upright { (h, w) } else { (w, h) };
    let first = &paths[*run.first()?];
    let longest = run.iter().flat_map(|i| &paths[*i].segments).filter_map(|s| if let Segment::Line(a, b) = s { Some(dist(*a, *b)) } else { None }).fold(0.0, f64::max);
    if words.is_empty() || words.contains(['\n', '\r']) || high <= 0.0 || longest > LONGEST * high {
        return None;
    }
    // The first letter is drawn first.
    let k = usize::from(upright);
    let place = |i: &usize| paths[*i].bounds().map(|b| (b[k] + b[k + 2]) / 2.0);
    let back = words.chars().count() > 1 && place(run.first()?)? > place(run.last()?)?;
    let below = if words.contains(['g', 'j', 'p', 'q', 'y']) { BELOW } else { 0.0 };
    let capital = high / (1.0 + below);
    let low = below * capital;
    let (at, angle) = match (upright, back) {
        (false, false) => ([b[0], b[3] - low], 0.0),
        (false, true) => ([b[2], b[1] + low], 180.0),
        (true, true) => ([b[2] - low, b[3]], 270.0),
        (true, false) => ([b[0] + low, b[1]], 90.0),
    };
    Some(Text {
        text: words.to_string(),
        at,
        size: capital / CAPITAL,
        width: long,
        angle,
        color: first.stroke.as_ref().map(|s| s.color).unwrap_or_default(),
        font: FONT.to_string(),
        sure: true,
        group: first.group.clone(),
        z: first.z,
        ..Text::default()
    })
}

#[cfg(test)]
mod tests;
