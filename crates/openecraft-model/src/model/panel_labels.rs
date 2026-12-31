//! Labelling schemes of the mounting layout pages (roadmap F16.9): what the label of each kind of item shows and how it
//! is drawn. Here is only the data; the drawing is `openecraft_core::render::item_labels`.

use super::panel::ItemKind;
use super::properties::ObjectClass;
use crate::geom::P;
use serde::{Deserialize, Serialize};

/// The library kind.
pub const KIND: &str = "panel_label_scheme";

/// The kinds of item that have a label.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Labelled {
    Device,
    Rail,
    Duct,
    Busbar,
    Accessory,
}

impl Labelled {
    pub const ALL: [Labelled; 5] = [Labelled::Device, Labelled::Rail, Labelled::Duct, Labelled::Busbar, Labelled::Accessory];

    pub fn of(kind: ItemKind) -> Option<Labelled> {
        Some(match kind {
            ItemKind::Device => Labelled::Device,
            ItemKind::Rail => Labelled::Rail,
            ItemKind::Duct => Labelled::Duct,
            ItemKind::Busbar => Labelled::Busbar,
            ItemKind::Accessory => Labelled::Accessory,
            _ => return None,
        })
    }

    /// The class of the object its format is read at beside the item: the device, else the part.
    pub fn class(self) -> ObjectClass {
        if self == Labelled::Device { ObjectClass::Device } else { ObjectClass::Part }
    }

    /// As the property `kind` of an item gives it to a format.
    pub fn key(self) -> &'static str {
        match self {
            Labelled::Device => "device",
            Labelled::Rail => "rail",
            Labelled::Duct => "duct",
            Labelled::Busbar => "busbar",
            Labelled::Accessory => "accessory",
        }
    }
}

/// Which way a label reads.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LabelTurn {
    /// As without a scheme: level on a device, along a rail, duct or busbar.
    #[default]
    AsDrawn,
    Horizontal,
    /// Upwards.
    Vertical,
    /// Level where the text fits the item, else upwards where it fits so.
    Fit,
}

impl LabelTurn {
    pub const ALL: [LabelTurn; 4] = [LabelTurn::AsDrawn, LabelTurn::Horizontal, LabelTurn::Vertical, LabelTurn::Fit];
}

/// The corner, edge or middle of the item a label stands at, inside the item.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LabelAnchor {
    TopLeft,
    Top,
    TopRight,
    Left,
    Centre,
    Right,
    BottomLeft,
    Bottom,
    BottomRight,
}

impl LabelAnchor {
    pub const ALL: [LabelAnchor; 9] = [
        LabelAnchor::TopLeft,
        LabelAnchor::Top,
        LabelAnchor::TopRight,
        LabelAnchor::Left,
        LabelAnchor::Centre,
        LabelAnchor::Right,
        LabelAnchor::BottomLeft,
        LabelAnchor::Bottom,
        LabelAnchor::BottomRight,
    ];

    /// From the middle: -1 left or top, 0 the middle, 1 right or bottom.
    pub fn side(self) -> P {
        let i = self as usize;
        P { x: (i % 3) as f32 - 1.0, y: (i / 3) as f32 - 1.0 }
    }
}

/// What a label stands on.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LabelGround {
    /// As without a scheme: a light plate over the drawing of a part, on rails, ducts and busbars.
    #[default]
    AsDrawn,
    None,
    /// Red, green, blue.
    Color([u8; 3]),
}

/// How the labels of one kind of item are drawn. What a rule leaves out the drawing chooses, as without a scheme.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LabelRule {
    pub item: Labelled,
    /// No labels on these items.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub hidden: bool,
    /// The text, in the format language; empty: as without a scheme.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub format: String,
    /// Text height in mm on the page.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size: Option<f32>,
    /// The smallest text height in mm on the page, where the drawing chooses the height.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_size: Option<f32>,
    /// Colour of the text: red, green, blue.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<[u8; 3]>,
    #[serde(default, skip_serializing_if = "is_default")]
    pub ground: LabelGround,
    #[serde(default, skip_serializing_if = "is_default")]
    pub turn: LabelTurn,
    /// None: as without a scheme, in the middle of a device, on the free stretch of a rail, duct or busbar.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub anchor: Option<LabelAnchor>,
    /// Between the label and the edges it stands at, mm on the page.
    #[serde(default, skip_serializing_if = "is_default")]
    pub padding: f32,
    /// Moves the label from there, mm on the page.
    #[serde(default, skip_serializing_if = "is_default")]
    pub offset: P,
    /// Prints the label of a device it does not fit too, instead of a number and a line of the legend.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub no_numbers: bool,
}

fn is_default<T: Default + PartialEq>(v: &T) -> bool {
    *v == T::default()
}

impl LabelRule {
    /// The rule that leaves everything to the drawing.
    pub fn new(item: Labelled) -> LabelRule {
        LabelRule {
            item,
            hidden: false,
            format: String::new(),
            size: None,
            min_size: None,
            color: None,
            ground: LabelGround::AsDrawn,
            turn: LabelTurn::AsDrawn,
            anchor: None,
            padding: 0.0,
            offset: P::default(),
            no_numbers: false,
        }
    }

    /// Changes nothing of the drawing.
    pub fn is_as_drawn(&self) -> bool {
        *self == LabelRule::new(self.item)
    }

    /// The numbers are usable (a file may hold anything).
    pub fn is_valid(&self) -> bool {
        let height = |s: Option<f32>| s.is_none_or(|s| s.is_finite() && (0.1..=1000.0).contains(&s));
        let place = |x: f32| x.is_finite() && x.abs() <= 10_000.0;
        height(self.size) && height(self.min_size) && place(self.padding) && place(self.offset.x) && place(self.offset.y)
    }
}

/// How the labels of a mounting layout page are drawn.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PanelLabelScheme {
    /// Its key as a library item ([`KIND`]).
    pub name: String,
    /// At most one rule per kind of item; the labels of a kind without one are drawn as without a scheme.
    pub rules: Vec<LabelRule>,
}

impl PanelLabelScheme {
    /// The rule of these items, if it changes anything.
    pub fn rule(&self, item: Labelled) -> Option<&LabelRule> {
        self.rules.iter().find(|r| r.item == item).filter(|r| !r.is_as_drawn() && r.is_valid())
    }
}
