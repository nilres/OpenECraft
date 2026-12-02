//! Simulation of the circuits of a project: push buttons and switches are operated,
//! relays pick up and drop out, timers run down, lamps light and motors run, and
//! every net has its voltage and every path its current.
//!
//! [`Circuit::build`] reads the project: the nets of the netlist are the nodes, the
//! paths through the symbols the branches (switching poles, loads, sources), the
//! functions with one tag a device. A [`Run`] holds the states. It works in two
//! layers: the states of the devices (operated, energised, tripped) decide which
//! poles are closed; for that switching state the voltages of the nodes follow from
//! the sum of the currents at every node (complex numbers, so that direct, single- and
//! three-phase circuits are one calculation). The solution is the steady state of the
//! switching state: starting currents, capacitors and electronics are not simulated.
//! The voltages decide what the coils do next, after their pick-up and drop-out times.
//!
//! Values without data in the project (the power of a lamp without a part) are
//! typical ones, listed in [`Circuit::assumptions`].

mod circuit;
mod devices;
mod phasor;
mod ratings;
mod run;
mod solve;

pub use circuit::{Branch, Circuit, Converter, Device, Element, Kind, Node, Transformer, EARTH};
pub use devices::{Drive, Follow};
pub use phasor::Phasor;
pub use ratings::{Assumed, Assumption};
pub use run::{Event, Run};

/// Sets of nodes that are connected.
pub(crate) struct Uf {
    parent: Vec<usize>,
}

impl Uf {
    pub(crate) fn new(n: usize) -> Uf {
        Uf { parent: (0..n).collect() }
    }

    pub(crate) fn find(&mut self, mut x: usize) -> usize {
        while self.parent[x] != x {
            self.parent[x] = self.parent[self.parent[x]];
            x = self.parent[x];
        }
        x
    }

    pub(crate) fn union(&mut self, a: usize, b: usize) {
        let (ra, rb) = (self.find(a), self.find(b));
        if ra != rb {
            self.parent[rb] = ra;
        }
    }
}

#[cfg(test)]
mod tests;
