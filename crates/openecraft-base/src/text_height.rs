//! Text sizes as ISO 3098 defines them: the size of a text is its nominal height h, the
//! height of its capitals in mm on paper. A font is drawn at the em size that gives its
//! capitals that height ([`em`]), so every output (canvas, SVG, PDF, DXF) draws the same
//! capitals for the same size whatever font it uses.

/// Height of the capitals of Helvetica per em (Adobe AFM, CapHeight 718): the standard font of
/// the PDF export and the reference of the width estimates of the texts.
pub const HELVETICA_CAP: f32 = 0.718;
/// Arial (OS/2 sCapHeight 1467 of 2048 units), the font the SVG export names first.
pub const ARIAL_CAP: f32 = 1467.0 / 2048.0;
/// Courier (Adobe AFM, CapHeight 562), the mono font of the PDF export.
pub const COURIER_CAP: f32 = 0.562;
/// Courier New (OS/2 sCapHeight 1170 of 2048 units), the mono font the SVG export names first.
pub const COURIER_NEW_CAP: f32 = 1170.0 / 2048.0;
/// Ubuntu Light (OS/2 sCapHeight 693 of 1000 units), egui's proportional font: the canvas and
/// the font the PDF export embeds.
pub const UBUNTU_LIGHT_CAP: f32 = 0.693;
/// Hack (OS/2 sCapHeight 1493 of 2048 units), egui's monospace font.
pub const HACK_CAP: f32 = 1493.0 / 2048.0;

/// Em size of the reference font (Helvetica) per text size.
pub const EM: f32 = 1.0 / HELVETICA_CAP;

/// The em size (font size) that draws capitals `h` high in a font whose capitals are `cap`
/// of its em.
pub fn em(h: f32, cap: f32) -> f32 {
    h / cap
}

#[cfg(test)]
mod tests;
