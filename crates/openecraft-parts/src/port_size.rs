//! Sizes of fluid ports as they are written on drawings: threads (`G1/4`, `M16x1.5`, `NPT1/2`) and outside
//! diameters of tubes (`8 mm`), with the wall thickness for pipes (`20x2`), and whether two of them fit each other.

/// The outside diameter `size` stands for, mm (`8 mm`, `8`, `Ø 8`, `20x2`); none for a thread or a nominal width (`DN25`).
pub fn diameter(size: &str) -> Option<f32> {
    pipe(size).map(|(outside, _)| outside).or_else(|| millimetres(size))
}

/// The outside diameter and the wall thickness of a pipe, mm (`20x2`, `Ø 20 x 2 mm`); none without a wall thickness
/// or with one that leaves no bore.
pub fn pipe(size: &str) -> Option<(f32, f32)> {
    let (outside, wall) = size.split_once(['x', 'X', '×'])?;
    let (outside, wall) = (millimetres(outside)?, millimetres(wall)?);
    (2.0 * wall < outside).then_some((outside, wall))
}

/// A size as a drawing names it: `Ø20x2` for a pipe, `Ø8` for a diameter, all others as they are written.
pub fn designation(size: &str) -> String {
    match (pipe(size), diameter(size)) {
        (Some((outside, wall)), _) => format!("Ø{outside}x{wall}"),
        (None, Some(d)) => format!("Ø{d}"),
        (None, None) => size.trim().to_string(),
    }
}

fn millimetres(size: &str) -> Option<f32> {
    let text = size.trim().trim_start_matches(['Ø', 'ø']);
    let text = text.strip_suffix("mm").unwrap_or(text).trim().replace(',', ".");
    if !text.chars().all(|c| c.is_ascii_digit() || c == '.') {
        return None;
    }
    text.parse().ok().filter(|d| *d > 0.0)
}

/// `size` without its blanks: `G 3/4` is `G3/4`. The blank before a fraction after a whole number stays as a
/// hyphen (`G 1 1/4` is `G1-1/4`, not 11/4). Letters count as they are written.
fn plain(size: &str) -> String {
    let mut out = String::new();
    for word in size.replace(',', ".").split_whitespace() {
        let fraction = word.contains('/') && word.starts_with(|c: char| c.is_ascii_digit());
        if fraction && out.ends_with(|c: char| c.is_ascii_digit()) {
            out.push('-');
        }
        out.push_str(word);
    }
    out
}

/// Whether two sizes are the same: diameters by their value, all others as they are written but for the blanks.
pub fn fits(a: &str, b: &str) -> bool {
    match (diameter(a), diameter(b)) {
        (Some(a), Some(b)) => (a - b).abs() < 0.01,
        _ => plain(a) == plain(b),
    }
}

#[cfg(test)]
mod tests;
