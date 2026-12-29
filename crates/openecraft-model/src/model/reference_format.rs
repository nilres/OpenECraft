//! How a cross reference is written beyond its separators (roadmap F07.4).

use super::*;

/// The settings of the text of cross references; all off writes them as before.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ReferenceFormat {
    /// In parentheses: `(/3.4)`.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub parentheses: bool,
    /// The row before the column where both are shown: `/3.B.4`.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub row_first: bool,
    /// A target on the page of the reference is named by its place alone: `.4`.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub omit_same_page: bool,
    /// Of the designation of another page only the aspects that differ from the page of the reference: `+CAB2/3.4` on a
    /// page of `=A1+CAB1` for one of `=A1+CAB2`.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub differing_aspects: bool,
    /// The prefix of references to pages of a class in place of the usual one, by its key ([`ReferenceFormat::CLASSES`]).
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub prefixes: BTreeMap<String, String>,
}

/// A setting that is on or off: its name in the commands and its field.
pub type ReferenceFlag = (&'static str, fn(&mut ReferenceFormat) -> &mut bool);

impl ReferenceFormat {
    pub const FLAGS: [ReferenceFlag; 4] = [("parentheses", |f| &mut f.parentheses), ("row_first", |f| &mut f.row_first), ("omit_same_page", |f| &mut f.omit_same_page), ("differing_aspects", |f| &mut f.differing_aspects)];

    /// The class of the references of a subproject to its main project ([`super::subproject::ExternalReferences`]).
    pub const EXTERNAL: &'static str = "external";

    /// The classes of target pages that can have a prefix of their own.
    pub const CLASSES: [&'static str; 6] = ["schematic", "overview", "graphic", "report", "panel", Self::EXTERNAL];

    pub fn class_of(kind: PageKind) -> &'static str {
        match kind {
            PageKind::Overview => "overview",
            PageKind::Report(_) => "report",
            PageKind::Mounting(_) | PageKind::Drilling(_) | PageKind::Model(_) | PageKind::InstallationPlan(_) => "panel",
            PageKind::Graphic | PageKind::Cover | PageKind::Document => "graphic",
            _ => "schematic",
        }
    }
}

impl CrossRefs {
    /// The prefix of references to a page of the kind `kind`.
    pub fn prefix_to(&self, kind: PageKind) -> &str {
        self.prefix_of(ReferenceFormat::class_of(kind))
    }

    fn prefix_of(&self, class: &str) -> &str {
        self.format.prefixes.get(class).unwrap_or(&self.prefix)
    }

    /// The prefix of references to a page of the class `class` in the main project of a subproject.
    pub fn external_prefix(&self, class: &str) -> &str {
        self.format.prefixes.get(ReferenceFormat::EXTERNAL).map_or_else(|| self.prefix_of(class), String::as_str)
    }
}
