//! Data of `crate::climate` that the project file holds (see `docs/architecture.md`).

use serde::{Deserialize, Serialize};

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
