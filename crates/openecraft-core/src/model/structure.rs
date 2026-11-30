//! Data of `crate::structure` that the project file holds (see `docs/architecture.md`).


use serde::{Deserialize, Serialize};

/// Structure management of the project.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Structures {
    /// Aspects the pages use; empty = function and location.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub aspects: Vec<Aspect>,
    /// Defined identifiers with their descriptions.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub entries: Vec<Entry>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub work_areas: Vec<WorkArea>,
    /// Page aspects the pages use (document kind `&` …) with their codes, in the
    /// order of `crate::structure::PAGE_ASPECTS`; devices do not inherit them.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub page_aspects: Vec<PageAspect>,
    /// Levels of the page tree by structure: keys of aspects and page aspects
    /// (`function`, `location`, `document` …); empty = one level per page designation.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub page_tree: Vec<String>,
    /// What new page numbers count in.
    #[serde(skip_serializing_if = "PageNumbers::is_default")]
    pub page_numbers: PageNumbers,
}

/// An aspect of the page designation that devices do not inherit, with the codes of
/// its classification (DCC of IEC 61355-1, ICC of IEC/ISO 81355-1, a customer list).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PageAspect {
    /// `document`; see `crate::structure::PAGE_ASPECTS`.
    pub key: String,
    /// Name of the classification, e.g. `IEC 61355-1 (DCC)`.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub scheme: String,
    /// Defined codes; their order is the order of the pages.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub entries: Vec<Code>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Code {
    pub id: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub description: String,
}

/// What a new page number counts in.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PageNumbers {
    /// The pages of the section with the same designation: `&EFS/1` and `&EMA/1`.
    PerDesignation,
    /// The pages of the section (`3` exists once per section); also for values of
    /// newer versions.
    #[default]
    #[serde(other)]
    PerSection,
}

impl PageNumbers {
    pub fn is_default(&self) -> bool {
        *self == PageNumbers::PerSection
    }
}

/// Aspect of a structure identifier.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Aspect {
    /// `=` what the system does.
    Function,
    /// `++` the plant, building or area.
    Installation,
    /// `+` where it is mounted (enclosure, field).
    Location,
    /// `-` the higher-level product (assembly) the device belongs to.
    Product,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Entry {
    pub aspect: Aspect,
    pub id: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub description: String,
}

/// A defined part of the project: only the pages and devices whose structure
/// matches the filter are shown.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct WorkArea {
    pub name: String,
    /// Pattern per aspect: empty = any, `*` = any characters; without `*` the
    /// identifier and its sub-levels (`A1.2`, `U1-A3`) match.
    pub filter: Dt,
}

/// A structure box drawn on a schematic page: the devices whose insertion point lies
/// in the rectangle `a`..`b` take the aspects set in `structure` instead of the
/// page's (empty aspects are inherited from the page or an enclosing box).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct StructureBox {
    pub id: u64,
    /// Corners: `a` top left, `b` bottom right.
    pub a: crate::geom::P,
    pub b: crate::geom::P,
    /// Aspects the box sets (without prefix signs); `name` is not used.
    pub structure: Dt,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub description: String,
    /// Corner of the box where its identifiers are written.
    #[serde(skip_serializing_if = "is_top_left")]
    pub label: BoxCorner,
    /// Shift of the identifiers from their corner.
    #[serde(skip_serializing_if = "is_origin")]
    pub label_offset: crate::geom::P,
    #[serde(skip_serializing_if = "is_dash_dot")]
    pub line: BoxLine,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub color: Option<[u8; 3]>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum BoxCorner {
    #[default]
    TopLeft,
    TopRight,
    BottomLeft,
    BottomRight,
}

/// Outline of a structure box.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum BoxLine {
    #[default]
    DashDot,
    Dashed,
    Solid,
}

fn is_top_left(c: &BoxCorner) -> bool {
    *c == BoxCorner::TopLeft
}

fn is_origin(q: &crate::geom::P) -> bool {
    q.x == 0.0 && q.y == 0.0
}

fn is_dash_dot(l: &BoxLine) -> bool {
    *l == BoxLine::DashDot
}

/// A device tag split into its aspects (stored without the prefix signs, except
/// the device name which keeps its `-`). Product levels are separated by `-`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Dt {
    #[serde(skip_serializing_if = "String::is_empty")]
    pub function: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub installation: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub location: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub product: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub name: String,
}
