//! Data of `crate::simulation` that the project file holds (see `docs/architecture.md`).

use serde::{Deserialize, Serialize};

/// What the project keeps for its simulation.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Simulation {
    /// Sequences to play and to check.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub scenarios: Vec<Scenario>,
}

impl Simulation {
    pub fn is_empty(&self) -> bool {
        self.scenarios.is_empty()
    }

    pub fn scenario(&self, name: &str) -> Option<&Scenario> {
        self.scenarios.iter().find(|s| s.name == name)
    }
}

/// What is done to the circuit, step by step, and what it is expected to do.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Scenario {
    pub name: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub description: String,
    pub steps: Vec<Step>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Step {
    /// Operates a device by hand: a button pressed or let go, a switch turned, a
    /// sensor actuated, a protective device switched.
    Set { device: String, on: bool },
    /// Lets the time pass, s.
    Wait(f64),
    Expect { device: String, state: Expected },
}

/// What a device is expected to do.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum Expected {
    On,
    Off,
    /// Its loads have the voltage to work: the lamp is lit, the motor runs, the coil
    /// is energised.
    Works,
    Idle,
    Above(Quantity, f64),
    Below(Quantity, f64),
}

/// What is measured at a device: V, A or W.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Quantity {
    Voltage,
    Current,
    Power,
}
