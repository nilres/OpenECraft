//! The alternative cross-section of the cables beside their cross-section (roadmap F09.1). Every
//! calculation takes the cross-section; the alternative one is only said to fit it or not.

use crate::conductors::Size;
use crate::issue::Severity;
use crate::model::*;

/// How much larger one of the two may be: the step from one AWG size to the next. The usual pairs of a
/// metric and an American size (1.5 mm² and 16 AWG, 2.5 mm² and 14 AWG) are closer.
const STEP: f32 = 1.26;

/// Whether two sizes stand for the same conductor; `None`: one of the texts is no single size.
pub fn fits(main: &str, alternative: &str) -> Option<bool> {
    let (a, b) = (Size::parse(main)?.mm2(), Size::parse(alternative)?.mm2());
    (a > 0.0 && b > 0.0).then(|| a.max(b) / a.min(b) <= STEP)
}

/// Tags named in a finding about several cables.
const NAMED: usize = 10;

/// Cables whose two cross-sections do not fit together, and those that could not be compared.
pub fn problems(prj: &Project) -> Vec<crate::issue::Issue> {
    let mut out = Vec::new();
    let mut open: Vec<&str> = Vec::new();
    for c in prj.cables.iter().filter(|c| c.media.is_cable()) {
        let Some(second) = c.own(prj, Cable::ALTERNATIVE_CROSS_SECTION) else { continue };
        let second = second.trim();
        if second.is_empty() {
            continue;
        }
        match fits(&c.cross_section, second) {
            Some(true) => {}
            Some(false) => out.push(crate::issue!(Severity::Warning, None, "{}: alternative cross-section {} does not fit the cross-section {}, which the calculations take", c.tag, second, c.cross_section).about([c.id]).discriminated("")),
            None => open.push(&c.tag),
        }
    }
    if !open.is_empty() {
        let more = open.len() > NAMED;
        open.truncate(NAMED);
        if more {
            open.push("…");
        }
        out.push(crate::issue!(Severity::Info, None, "Alternative cross-section not verified, it or the cross-section of the cable is no single size: {}", open.join(", ")).discriminated("open"));
    }
    out
}
