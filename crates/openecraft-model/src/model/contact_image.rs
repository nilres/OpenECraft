//! How a contact image is drawn (roadmap F07.6): its form and its options, set for the project
//! ([`CrossRefs`]) and for one device in its place ([`super::SymbolInst::contact_image_style`]).

use super::*;

/// The options of a contact image; all off draws it as it always was.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct ContactImageOptions {
    /// The cross references stand left of the contacts.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub references_left: bool,
    /// The contacts stand upright side by side instead of in rows; a table is turned.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub upright: bool,
    /// The cross references of normally closed and changeover contacts are underlined.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub underline_nc: bool,
    /// Texts at [`ContactImageOptions::SMALL`] of their height.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub small_texts: bool,
    /// The first connection point designation of each contact is left out.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub hide_first_pin: bool,
    /// The second connection point designation of each contact is left out.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub hide_second_pin: bool,
    /// The contacts of the parts that are not placed are left out.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub placed_only: bool,
    /// The place of the device's own symbol stands above the image.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub own_reference: bool,
    /// Where the numbers and types of the first two parts of the device stand.
    #[serde(skip_serializing_if = "is_zero")]
    pub first_part: ContactImageLine,
    #[serde(skip_serializing_if = "is_zero")]
    pub second_part: ContactImageLine,
    #[serde(skip_serializing_if = "is_zero")]
    pub first_type: ContactImageLine,
    #[serde(skip_serializing_if = "is_zero")]
    pub second_type: ContactImageLine,
    /// Degrees the image is turned by, counter-clockwise: 0, 90, 180 or 270.
    #[serde(skip_serializing_if = "is_zero")]
    pub rotation: u16,
    /// Width and height a cross or table has at least, in mm; 0: as its entries need.
    #[serde(skip_serializing_if = "is_zero")]
    pub table_width: f32,
    #[serde(skip_serializing_if = "is_zero")]
    pub table_height: f32,
    /// Headings of the columns of a table; an empty one shows the contact itself.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub main_heading: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub no_heading: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub nc_heading: String,
}

/// Where a line about a part stands at a contact image.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum ContactImageLine {
    #[default]
    Hidden,
    Above,
    Below,
}

impl ContactImageLine {
    pub const ALL: [ContactImageLine; 3] = [ContactImageLine::Hidden, ContactImageLine::Above, ContactImageLine::Below];
    /// The names in the commands, in the order of [`Self::ALL`].
    pub const KEYS: [&'static str; 3] = ["hidden", "above", "below"];

    pub fn code(self) -> &'static str {
        Self::KEYS[self as usize]
    }

    pub fn from_code(code: &str) -> Option<ContactImageLine> {
        Self::ALL.into_iter().find(|l| l.code() == code.trim())
    }
}

/// A line about a part: its name in the commands and its field.
pub type ContactImageLineField = (&'static str, fn(&mut ContactImageOptions) -> &mut ContactImageLine);
/// An option that is on or off: its name in the commands and its field.
pub type ContactImageFlag = (&'static str, fn(&mut ContactImageOptions) -> &mut bool);
/// A heading of the table: its name in the commands and its field.
pub type ContactImageHeading = (&'static str, fn(&mut ContactImageOptions) -> &mut String);

impl ContactImageOptions {
    /// Height of small texts in proportion to the usual ones.
    pub const SMALL: f32 = 0.75;

    pub const FLAGS: [ContactImageFlag; 8] = [
        ("references_left", |o| &mut o.references_left),
        ("upright", |o| &mut o.upright),
        ("underline_nc", |o| &mut o.underline_nc),
        ("small_texts", |o| &mut o.small_texts),
        ("hide_first_pin", |o| &mut o.hide_first_pin),
        ("hide_second_pin", |o| &mut o.hide_second_pin),
        ("placed_only", |o| &mut o.placed_only),
        ("own_reference", |o| &mut o.own_reference),
    ];

    pub const LINES: [ContactImageLineField; 4] = [
        ("first_part", |o| &mut o.first_part),
        ("second_part", |o| &mut o.second_part),
        ("first_type", |o| &mut o.first_type),
        ("second_type", |o| &mut o.second_type),
    ];

    pub const HEADINGS: [ContactImageHeading; 3] =
        [("main_heading", |o| &mut o.main_heading), ("no_heading", |o| &mut o.no_heading), ("nc_heading", |o| &mut o.nc_heading)];

    pub const ROTATIONS: [u16; 4] = [0, 90, 180, 270];
    /// The largest width and height of a table.
    pub const MAX_TABLE: f32 = 500.0;

    /// Quarter turns of the image, counter-clockwise.
    pub fn quarters(&self) -> u8 {
        (self.rotation / 90 % 4) as u8
    }

    /// Factor of the height of the texts.
    pub fn text_factor(&self) -> f32 {
        if self.small_texts { Self::SMALL } else { 1.0 }
    }
}

/// Form and options of the contact image of one device, in place of those of the project.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct ContactImageStyle {
    #[serde(skip_serializing_if = "is_zero")]
    pub form: ContactImageForm,
    #[serde(skip_serializing_if = "is_zero")]
    pub options: ContactImageOptions,
}

impl CrossRefs {
    /// Form and options of the project.
    pub fn contact_image_style(&self) -> ContactImageStyle {
        ContactImageStyle { form: self.contact_image_form, options: self.contact_image_options.clone() }
    }
}

impl SymbolInst {
    /// Form and options of the contact image of this symbol: its own, else those of the project.
    pub fn contact_image_style(&self, prj: &Project) -> ContactImageStyle {
        self.contact_image_style.clone().unwrap_or_else(|| prj.xref.contact_image_style())
    }

    /// Form of the contact image of this symbol.
    pub fn contact_image_form(&self, prj: &Project) -> ContactImageForm {
        self.contact_image_style.as_ref().map_or(prj.xref.contact_image_form, |s| s.form)
    }
}
