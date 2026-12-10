//! Data of `crate::lighting` that the project file holds (see `docs/architecture.md`).

use serde::{Deserialize, Serialize};

/// What the lighting calculation knows of a room beside its shape and its luminaires.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct RoomLighting {
    /// What the room is used for: the key of a row of the requirements
    /// (`crate::lighting::USES`); empty: not said.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub usage: String,
    /// Required maintained illuminance, lx; 0: that of the use.
    #[serde(skip_serializing_if = "is_zero")]
    pub required: f32,
    /// Required uniformity (smallest over average illuminance); 0: that of the use.
    #[serde(skip_serializing_if = "is_zero")]
    pub uniformity: f32,
    /// Height of the working plane above the floor, mm.
    pub plane: f32,
    /// Strip along the walls that is no part of the working plane, mm.
    pub wall_zone: f32,
    /// Reflectances of the ceiling, the walls and the floor, 0 to 1.
    pub ceiling: f32,
    pub walls: f32,
    pub floor: f32,
    /// Maintenance factor: the share of the light of the new installation that is left
    /// when lamps have aged and surfaces are dirty, 0 to 1.
    pub maintenance: f32,
    /// Distance of the points of the calculation, mm; 0: by the size of the room.
    #[serde(skip_serializing_if = "is_zero")]
    pub grid: f32,
}

fn is_zero(v: &f32) -> bool {
    *v == 0.0
}

impl Default for RoomLighting {
    fn default() -> Self {
        RoomLighting { usage: String::new(), required: 0.0, uniformity: 0.0, plane: 750.0, wall_zone: 500.0, ceiling: 0.7, walls: 0.5, floor: 0.2, maintenance: 0.8, grid: 0.0 }
    }
}

impl RoomLighting {
    pub fn is_default(&self) -> bool {
        *self == RoomLighting::default()
    }
}
