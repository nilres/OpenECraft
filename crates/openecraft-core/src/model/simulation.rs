//! Data of `crate::simulation` that the project file holds (see `docs/architecture.md`).

use serde::{Deserialize, Serialize};

/// What the project keeps for its simulation.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Simulation {
    /// Sequences to play and to check.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub scenarios: Vec<Scenario>,
    /// The program of the PLC: Structured Text (`crate::simulation::st`).
    #[serde(skip_serializing_if = "String::is_empty")]
    pub program: String,
    /// Cycle time of the PLC, ms; 0: the usual 10 ms.
    #[serde(skip_serializing_if = "is_zero")]
    pub cycle_ms: u32,
}

fn is_zero(v: &u32) -> bool {
    *v == 0
}

impl Simulation {
    pub fn is_empty(&self) -> bool {
        self.scenarios.is_empty() && self.program.is_empty() && self.cycle_ms == 0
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
    /// Forces a variable of the PLC to a number.
    Value { variable: String, value: f64 },
    /// Lets a forced input or output of the PLC go.
    Free(String),
    /// Puts a fault into a device, or repairs it.
    Fault { device: String, fault: Option<Fault> },
}

/// What is wrong with a device.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Fault {
    /// Short circuit: its loads have no resistance, its contacts stay closed.
    Short,
    /// Interruption: nothing passes the device.
    Open,
    /// Its first connection touches earth.
    Earth,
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
    /// The motor turns forward: the phases in their order at its connections, or
    /// the positive pole at its first one.
    Forward,
    Reverse,
    /// A variable of the PLC has this value, more or less.
    Is(f64),
    More(f64),
    Less(f64),
}

/// What is measured at a device: V, A or W.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Quantity {
    Voltage,
    Current,
    Power,
}
