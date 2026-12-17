//! Data of `crate::graphics` that the project file holds (see `docs/architecture.md`).


use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Layer {
    pub name: String,
    pub visible: bool,
    /// Items on a locked layer cannot be selected.
    pub locked: bool,
    /// Items are printed / exported.
    pub print: bool,
    /// Colour of items that have none of their own.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub color: Option<[u8; 3]>,
    /// Line type of shapes and dimensions that are not dashed themselves.
    #[serde(skip_serializing_if = "LineType::is_solid")]
    pub line_type: LineType,
    /// Line weight in mm of shapes that have none of their own; 0 = the normal one.
    #[serde(skip_serializing_if = "is_zero")]
    pub weight: f32,
    /// Height in mm of the texts of the layer; 0 = the height of the text; above 0 it replaces the own height of every text.
    #[serde(skip_serializing_if = "is_zero")]
    pub text_size: f32,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub text_bold: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub text_italic: bool,
    /// Per cent of the paper showing through (0 = opaque); see `graphics::MAX_TRANSPARENCY`.
    #[serde(skip_serializing_if = "is_zero_u8")]
    pub transparency: u8,
    /// Name of the plot style of the layer (a plot style table comes later).
    #[serde(skip_serializing_if = "String::is_empty")]
    pub plot_style: String,
}

fn is_zero(v: &f32) -> bool {
    *v == 0.0
}

fn is_zero_u8(v: &u8) -> bool {
    *v == 0
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LineType {
    #[default]
    Solid,
    Dashed,
    DashDot,
}

impl LineType {
    pub const ALL: [LineType; 3] = [LineType::Solid, LineType::Dashed, LineType::DashDot];

    pub fn is_solid(&self) -> bool {
        *self == LineType::Solid
    }
}

/// Layer that new items of each kind land on (empty = the default layer); the editor's
/// active layer, when one is chosen, wins.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct DefaultLayers {
    pub shape: String,
    pub text: String,
    pub dimension: String,
    pub image: String,
}

impl DefaultLayers {
    pub fn is_default(&self) -> bool {
        *self == DefaultLayers::default()
    }
}

/// One plot style: what a colour (`.ctb`) or a name (`.stb`) is printed as.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct PlotStyle {
    pub name: String,
    /// Printed colour; None = the colour of the object.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub color: Option<[u8; 3]>,
    /// Line weight in mm; None = the weight of the object.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub weight: Option<f32>,
    /// Ink in per cent (100 = full colour, less blends toward the paper).
    pub screen: u8,
}

/// A plot style table of a project.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct PlotTable {
    /// Colour-dependent: style `n` is for the AutoCAD colour index `n + 1`; otherwise the
    /// styles are named and layers choose them (`Layer::plot_style`).
    pub color_dependent: bool,
    pub styles: Vec<PlotStyle>,
}
