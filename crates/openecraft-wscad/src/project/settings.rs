//! The settings of a project, `Settings/Project.wsCFG`: the font of its texts and how it draws its potentials.

use super::{decode, Reader};
use openecraft_base::xml;
use serde::Serialize;
use std::collections::BTreeMap;

/// The size of the letters (their em) to the size of a text.
const EM: f64 = 0.933;
/// Height of the capitals to the em of the fonts.
const CAPITALS: [(&str, f64); 2] = [("roboto mono", 1456.0 / 2048.0), ("arial", 1466.0 / 2048.0)];

/// How the lines of a potential look, as the source writes it.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Presentation {
    pub pattern: String,
    pub color_code: String,
    pub cross_section: String,
    #[serde(rename = "type")]
    pub kind: String,
}

impl Reader<'_> {
    pub(super) fn settings(&mut self) {
        let Some(root) = self.files.get("Settings/Project.wsCFG").and_then(|b| xml::parse(decode(b).trim_start_matches('\u{feff}')).ok()) else { return };
        let mut fonts: BTreeMap<String, usize> = BTreeMap::new();
        for font in root.descendants("Text").into_iter().filter_map(|t| t.attr("fontnameid")).map(|f| f.trim().to_lowercase()).filter(|f| !f.is_empty()) {
            *fonts.entry(font).or_default() += 1;
        }
        let most = fonts.iter().max_by_key(|f| f.1);
        self.p.capitals = most.and_then(|(font, _)| CAPITALS.iter().find(|c| c.0 == font)).map(|c| c.1 * EM);
        for section in root.descendants("Section").into_iter().filter(|s| s.attr("name") == Some("Potential")) {
            for item in section.descendants("P").into_iter().filter(|p| p.attr("id") == Some("PotentialPresentation")).flat_map(|p| p.descendants("Item")) {
                let of = |k: &str| item.attr(k).unwrap_or("").trim().to_owned();
                if !of("name").is_empty() {
                    let pattern = Some(of("pattern")).filter(|p| !p.is_empty()).unwrap_or_else(|| "0".into());
                    self.p.presentations.insert(of("name"), Presentation { pattern, color_code: of("colorCode"), cross_section: of("crossSection"), kind: of("type") });
                }
            }
        }
    }
}
