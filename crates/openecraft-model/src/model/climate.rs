//! Data of `crate::climate` that the project file holds (see `docs/architecture.md`).

use serde::{Deserialize, Serialize};
use openecraft_i18n::tr;

/// Climate settings of an enclosure.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Climate {
    pub installation: Installation,
    pub material: Material,
    /// Highest and lowest ambient temperature (°C).
    pub ambient_max: f32,
    pub ambient_min: f32,
    /// Allowed inside temperature range (°C).
    pub inside_max: f32,
    pub inside_min: f32,
    /// Power loss not covered by the parts (W), e.g. devices without data.
    pub extra_loss: f32,
    /// Share of the power loss of the devices given off at the same time, above 0 to 1, of those without the property
    /// `device.simultaneity_factor`.
    #[serde(skip_serializing_if = "is_one")]
    pub simultaneity: f32,
    /// Altitude of the site (m): thinner air needs more air flow.
    pub altitude: f32,
    /// The degree of protection must be kept: no filter fans, an air/air heat
    /// exchanger or a cooling unit instead.
    pub sealed: bool,
    /// Relative humidity of the ambient air at the highest ambient temperature (%);
    /// 0: condensation is not considered.
    pub humidity: f32,
    /// Horizontal partitions inside the enclosure (IEC/TR 60890 factor d), 0 to 3.
    #[serde(skip_serializing_if = "is_zero_u8")]
    pub partitions: u8,
    /// Ventilation openings of natural convection: air inlet and outlet area (cm²);
    /// 0: none (IEC/TR 60890).
    #[serde(skip_serializing_if = "is_zero")]
    pub inlet: f32,
    #[serde(skip_serializing_if = "is_zero")]
    pub outlet: f32,
}

fn is_one(v: &f32) -> bool {
    *v == 1.0
}

fn is_zero(v: &f32) -> bool {
    *v == 0.0
}

fn is_zero_u8(v: &u8) -> bool {
    *v == 0
}

/// How the enclosure is installed: decides which of its faces give off heat.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum Installation {
    /// Single enclosure, free-standing on all sides.
    FreeStanding,
    /// Single enclosure for wall mounting.
    #[default]
    WallMounted,
    /// First or last enclosure of a suite, free-standing.
    EndFreeStanding,
    /// First or last enclosure of a suite, wall mounted.
    EndWallMounted,
    /// Enclosure within a suite, free-standing.
    MiddleFreeStanding,
    /// Enclosure within a suite, wall mounted.
    MiddleWallMounted,
    /// Enclosure within a suite, wall mounted, roof covered.
    MiddleWallMountedCovered,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum Material {
    #[default]
    SheetSteel,
    StainlessSteel,
    Aluminium,
    Plastic,
}

impl Default for Climate {
    fn default() -> Self {
        Climate {
            installation: Installation::default(),
            material: Material::default(),
            ambient_max: 25.0,
            ambient_min: 10.0,
            inside_max: 35.0,
            inside_min: 5.0,
            extra_loss: 0.0,
            simultaneity: 1.0,
            altitude: 0.0,
            sealed: false,
            humidity: 0.0,
            partitions: 0,
            inlet: 0.0,
            outlet: 0.0,
        }
    }
}

impl Climate {
    pub fn is_default(&self) -> bool {
        *self == Climate::default()
    }
}

impl Material {
    pub const ALL: [Material; 4] = [Material::SheetSteel, Material::StainlessSteel, Material::Aluminium, Material::Plastic];

    pub fn title(self) -> &'static str {
        match self {
            Material::SheetSteel => tr("Sheet steel"),
            Material::StainlessSteel => tr("Stainless steel"),
            Material::Aluminium => tr("Aluminium"),
            Material::Plastic => tr("Plastic"),
        }
    }

    /// Heat transfer coefficient k in W/(m²·K).
    pub fn k(self) -> f32 {
        match self {
            Material::SheetSteel => 5.5,
            Material::StainlessSteel => 4.5,
            Material::Aluminium => 12.0,
            Material::Plastic => 3.5,
        }
    }
}

impl Installation {
    pub const ALL: [Installation; 7] = [
        Installation::FreeStanding,
        Installation::WallMounted,
        Installation::EndFreeStanding,
        Installation::EndWallMounted,
        Installation::MiddleFreeStanding,
        Installation::MiddleWallMounted,
        Installation::MiddleWallMountedCovered,
    ];

    pub fn title(self) -> &'static str {
        match self {
            Installation::FreeStanding => tr("Single, free-standing"),
            Installation::WallMounted => tr("Single, wall mounted"),
            Installation::EndFreeStanding => tr("End of a suite, free-standing"),
            Installation::EndWallMounted => tr("End of a suite, wall mounted"),
            Installation::MiddleFreeStanding => tr("Within a suite, free-standing"),
            Installation::MiddleWallMounted => tr("Within a suite, wall mounted"),
            Installation::MiddleWallMountedCovered => tr("Within a suite, wall mounted, roof covered"),
        }
    }

    /// Effective surface in m² (IEC/TR 60890) of an enclosure of width, height and
    /// depth in m.
    pub fn surface(self, w: f32, h: f32, d: f32) -> f32 {
        match self {
            Installation::FreeStanding => 1.8 * h * (w + d) + 1.4 * w * d,
            Installation::WallMounted => 1.4 * w * (h + d) + 1.8 * d * h,
            Installation::EndFreeStanding => 1.4 * d * (h + w) + 1.8 * w * h,
            Installation::EndWallMounted => 1.4 * h * (w + d) + 1.4 * w * d,
            Installation::MiddleFreeStanding => 1.8 * w * h + 1.4 * w * d + d * h,
            Installation::MiddleWallMounted => 1.4 * w * (h + d) + d * h,
            Installation::MiddleWallMountedCovered => 1.4 * w * h + 0.7 * w * d + d * h,
        }
    }
}
