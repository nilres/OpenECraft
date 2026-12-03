//! A running simulation: the states of the devices, the time, and the voltages and
//! currents of the circuit in its present switching state.

use super::circuit::{Circuit, Kind, CLOSED};
use super::devices::{Drive, Follow};
use super::phasor::Phasor;
use super::plc::{self, Controller, Variable, Watch};
use super::solve::System;
use super::st::Value;
use super::Uf;

/// A coil picks up at this part of its rated voltage and holds down to the other.
const PICK_UP: f64 = 0.8;
const DROP_OUT: f64 = 0.5;
/// A load works from this part of its rated voltage: a lamp is lit, a motor runs.
const WORKS: f64 = 0.5;
/// A power supply works from this part of its rated input voltage.
const SUPPLY_ON: f64 = 0.7;
/// Leakage of every node to earth, S: keeps nodes nothing feeds at zero.
const LEAK: f64 = 1e-9;
/// What a power supply takes without load, W.
const STANDBY: f64 = 1.0;
const EPS: f64 = 1e-9;
/// Changes of state one call of [`Run::advance`] follows at most.
const MAX_EVENTS: usize = 10_000;

/// A device changed its state.
#[derive(Clone, Debug, PartialEq)]
pub struct Event {
    pub time: f64,
    pub device: usize,
    pub on: bool,
}

pub struct Run {
    circuit: Circuit,
    time: f64,
    /// Per device.
    on: Vec<bool>,
    /// When each device changed last.
    since: Vec<f64>,
    /// When the coil of a device has moved its contacts.
    due: Vec<Option<f64>>,
    /// Per converter: working, and the conductance of its input.
    supplying: Vec<bool>,
    input: Vec<f64>,
    volts: Vec<Phasor>,
    /// Current through each branch from `a` to `b`.
    amps: Vec<Phasor>,
    /// Current out of the secondary of each transformer.
    secondary: Vec<Phasor>,
    /// Nodes with a connection to a source or a given voltage.
    fed: Vec<bool>,
    ac: Vec<bool>,
    events: Vec<Event>,
    /// Counts the times the circuit was solved anew.
    changes: u64,
    plc: Controller,
}

impl Run {
    /// The circuit at rest, as if it had been on for long: protective devices and
    /// disconnectors closed, nothing operated, the relays that are fed picked up and
    /// their delayed contacts followed.
    pub fn new(circuit: Circuit) -> Run {
        let on: Vec<bool> = circuit.devices.iter().map(|d| d.drive == Drive::Protection).collect();
        let (devices, nodes, branches) = (circuit.devices.len(), circuit.nodes.len(), circuit.branches.len());
        let mut run = Run {
            on,
            since: vec![f64::NEG_INFINITY; devices],
            due: vec![None; devices],
            supplying: vec![false; circuit.converters.len()],
            input: vec![0.0; circuit.converters.len()],
            volts: vec![Phasor::ZERO; nodes],
            amps: vec![Phasor::ZERO; branches],
            secondary: vec![Phasor::ZERO; circuit.transformers.len()],
            fed: vec![false; nodes],
            ac: vec![false; nodes],
            events: Vec::new(),
            changes: 0,
            plc: Controller::new(&circuit.points, &circuit.program, circuit.cycle),
            time: 0.0,
            circuit,
        };
        run.settle();
        run.rest();
        run
    }

    /// Lets the relays move that the circuit at rest feeds; no time passes. A circuit
    /// that never comes to rest (a relay that interrupts itself) goes on in time.
    fn rest(&mut self) {
        for _ in 0..100 {
            let moving: Vec<usize> = (0..self.due.len()).filter(|&d| self.due[d].is_some()).collect();
            if moving.is_empty() {
                break;
            }
            for d in moving {
                self.due[d] = None;
                self.on[d] = !self.on[d];
            }
            self.settle();
        }
    }

    pub fn circuit(&self) -> &Circuit {
        &self.circuit
    }

    /// Seconds since the start.
    pub fn time(&self) -> f64 {
        self.time
    }

    /// The changes of state so far, oldest first.
    pub fn events(&self) -> &[Event] {
        &self.events
    }

    /// Counts up whenever the voltages and currents were solved anew: what was read
    /// before stays true while it stands still.
    pub fn changes(&self) -> u64 {
        self.changes
    }

    pub fn is_on(&self, device: usize) -> bool {
        self.on[device]
    }

    /// Operates a device by hand: presses or releases a button, turns a switch,
    /// actuates a sensor, switches a protective device, trips an overload relay.
    /// False for devices nothing but their coil moves.
    pub fn operate(&mut self, device: usize, on: bool) -> bool {
        if matches!(self.circuit.devices[device].drive, Drive::Coil | Drive::None) {
            return false;
        }
        if self.on[device] != on {
            self.switch(device, on);
            self.settle();
        }
        true
    }

    fn switch(&mut self, device: usize, on: bool) {
        self.on[device] = on;
        self.since[device] = self.time;
        self.events.push(Event { time: self.time, device, on });
    }

    /// Lets the time pass: relays pick up and drop out, timers run down.
    pub fn advance(&mut self, seconds: f64) {
        self.advance_observed(seconds, &mut |_| {});
    }

    /// Lets the time pass and shows `seen` the circuit after every change on the way,
    /// at the time of the change.
    pub fn advance_observed(&mut self, seconds: f64, seen: &mut dyn FnMut(&Run)) {
        let end = self.time + seconds.max(0.0);
        let mut budget = MAX_EVENTS;
        while budget > 0 {
            let event = self.next_event().filter(|t| *t <= end + EPS);
            let cycle = self.plc.next_scan().filter(|t| *t <= end + EPS);
            let Some(next) = [event, cycle].into_iter().flatten().min_by(f64::total_cmp) else { break };
            self.time = next.max(self.time);
            let mut changed = event.is_some_and(|t| t <= self.time + EPS);
            if changed {
                budget -= 1;
                for d in 0..self.due.len() {
                    if self.due[d].is_some_and(|t| t <= self.time + EPS) {
                        self.due[d] = None;
                        self.switch(d, !self.on[d]);
                    }
                }
                self.settle();
            }
            // The PLC reads what the relays just did.
            if cycle.is_some_and(|t| t <= self.time + EPS) && self.scan() {
                self.settle();
                changed = true;
            }
            if changed {
                seen(self);
            }
        }
        self.time = self.time.max(end);
    }

    /// The PLC of the circuit.
    pub fn plc(&self) -> &Controller {
        &self.plc
    }

    /// What an input of the PLC measures at its connection point.
    fn measured(&self, point: usize) -> Value {
        let p = &self.circuit.points[point];
        p.reads(self.volts[p.node].abs(), self.fed[p.node])
    }

    /// One cycle of the PLC. True if an output changed.
    fn scan(&mut self) -> bool {
        let inputs: Vec<Value> = (0..self.circuit.points.len()).map(|i| self.measured(i)).collect();
        self.plc.scan(&self.circuit.points, &inputs, self.time)
    }

    /// The value of an input or output of the PLC now.
    pub fn point_value(&self, point: usize) -> Value {
        if self.circuit.points[point].input {
            self.plc.forced(point).unwrap_or_else(|| self.measured(point))
        } else {
            self.plc.value(point)
        }
    }

    /// Forces an input or output of the PLC to a value, or lets it go.
    pub fn force(&mut self, point: usize, value: Option<Value>) {
        if self.plc.force(&self.circuit.points, point, value) {
            self.settle();
        }
    }

    /// The variable of the PLC with a name or an address.
    pub fn variable(&self, name: &str) -> Option<Variable> {
        self.plc.find(&self.circuit.points, name)
    }

    pub fn variable_value(&self, variable: Variable) -> Value {
        match variable {
            Variable::Point(i) => self.point_value(i),
            Variable::Slot(slot) => self.plc.get(slot).unwrap_or(Value::Bool(false)),
        }
    }

    /// Sets a variable by hand: an input or output is forced, a variable of the
    /// program written.
    pub fn set_variable(&mut self, variable: Variable, value: Value) {
        match variable {
            Variable::Point(i) => self.force(i, Some(value)),
            Variable::Slot(slot) => self.plc.set(slot, value),
        }
    }

    /// The watch table: the inputs and outputs, then the variables of the program.
    pub fn watch(&self) -> Vec<Watch> {
        let points = &self.circuit.points;
        let point = |(i, p): (usize, &plc::Point)| Watch {
            variable: Variable::Point(i),
            name: p.name.clone(),
            address: p.address.clone(),
            ty: p.ty,
            type_name: p.ty.name(),
            value: self.point_value(i),
            input: Some(p.input),
            forced: self.plc.forced(i).is_some(),
            block: String::new(),
        };
        let mut rows: Vec<Watch> = points.iter().enumerate().map(point).collect();
        rows.extend(self.plc.variables(points.len()));
        rows
    }

    /// The voltage a branch gives behind its resistance: a source, or an output of
    /// the PLC that is on.
    fn source(&self, branch: usize) -> Option<(Phasor, f64, bool)> {
        match self.circuit.branches[branch].kind {
            Kind::Source { e, r, ac } => Some((e, r, ac)),
            Kind::Output { point } => {
                let u = self.plc.drive(&self.circuit.points, point);
                (u != 0.0).then_some((Phasor::real(u), plc::OUTPUT_R, false))
            }
            _ => None,
        }
    }

    /// When the next relay moves or the next delayed contact follows.
    fn next_event(&self) -> Option<f64> {
        let relays = self.due.iter().flatten().copied();
        let timers = self.circuit.devices.iter().enumerate().filter(|(_, d)| d.delay > 0.0).map(|(i, d)| self.since[i] + d.delay).filter(|t| *t > self.time + EPS);
        relays.chain(timers).min_by(f64::total_cmp)
    }

    /// The function of an element is actuated: its contacts have left their rest
    /// position.
    pub fn actuated(&self, element: usize) -> bool {
        let e = &self.circuit.elements[element];
        let (on, d) = (self.on[e.device], &self.circuit.devices[e.device]);
        let elapsed = self.time + EPS >= self.since[e.device] + d.delay;
        match e.follow {
            Follow::Direct => on,
            Follow::Inverse => !on,
            Follow::OnDelay => on && elapsed,
            Follow::OffDelay => on || !elapsed,
        }
    }

    /// A branch conducts in the present state.
    pub fn conducts(&self, branch: usize) -> bool {
        self.admittance(branch).is_some()
    }

    fn admittance(&self, branch: usize) -> Option<Phasor> {
        let b = &self.circuit.branches[branch];
        match b.kind {
            Kind::Pole { closes } => (self.actuated(b.element) == closes).then_some(Phasor::real(CLOSED)),
            Kind::Link => Some(Phasor::real(CLOSED)),
            Kind::Load { z, .. } => Some(z.recip()),
            Kind::Source { r, .. } => self.converter_of(branch).is_none_or(|c| self.supplying[c]).then_some(Phasor::real(1.0 / r)),
            Kind::Input { .. } => {
                let g = self.circuit.converters.iter().position(|c| c.input == branch).map_or(0.0, |c| self.input[c]);
                (g > 0.0).then_some(Phasor::real(g))
            }
            Kind::Output { .. } => self.source(branch).map(|(_, r, _)| Phasor::real(1.0 / r)),
        }
    }

    fn converter_of(&self, output: usize) -> Option<usize> {
        self.circuit.converters.iter().position(|c| c.output == output)
    }

    /// Solves until the power supplies agree with their inputs, then lets the coils
    /// note what their voltage asks for.
    fn settle(&mut self) {
        self.changes += 1;
        for _ in 0..16 {
            self.solve();
            if !self.update_converters() {
                break;
            }
        }
        for d in 0..self.circuit.devices.len() {
            if self.circuit.devices[d].drive != Drive::Coil {
                continue;
            }
            let wanted = self.energised(d);
            if wanted == self.on[d] {
                self.due[d] = None;
            } else if self.due[d].is_none() {
                let dev = &self.circuit.devices[d];
                self.due[d] = Some(self.time + if wanted { dev.pickup } else { dev.dropout });
            }
        }
    }

    /// The coil of a device has the voltage to pick up, or to hold once it is on.
    fn energised(&self, device: usize) -> bool {
        let limit = if self.on[device] { DROP_OUT } else { PICK_UP };
        let c = &self.circuit;
        c.devices[device].elements.iter().filter(|&&e| c.elements[e].drive == Drive::Coil).flat_map(|&e| c.elements[e].branches.clone()).any(|i| match c.branches[i].kind {
            Kind::Load { rated, .. } => rated > 0.0 && self.across(i).abs() >= limit * rated,
            _ => false,
        })
    }

    /// Switches the power supplies with their input voltage and lets their inputs take
    /// what the outputs deliver. True if something changed.
    fn update_converters(&mut self) -> bool {
        let mut changed = false;
        for (i, c) in self.circuit.converters.iter().enumerate() {
            let Kind::Input { rated } = self.circuit.branches[c.input].kind else { continue };
            let u = self.across(c.input).abs();
            let works = u >= SUPPLY_ON * rated && u > 1.0;
            // Power into the circuit: the voltage across the output times the current out of it.
            let delivered = if self.supplying[i] { -(self.across(c.output) * self.amps[c.output].conj()).re } else { 0.0 };
            let g = if works { (delivered.max(0.0) / c.efficiency + STANDBY) / (u * u) } else { STANDBY / (rated * rated).max(1.0) };
            if works != self.supplying[i] || (g - self.input[i]).abs() > 0.01 * g {
                changed = true;
            }
            self.supplying[i] = works;
            self.input[i] = g;
        }
        changed
    }

    /// Voltage of a node against earth, or against the reference of its circuit.
    pub fn voltage(&self, node: usize) -> Phasor {
        self.volts[node]
    }

    /// Voltage across a branch, from `a` to `b`.
    pub fn across(&self, branch: usize) -> Phasor {
        let b = &self.circuit.branches[branch];
        self.volts[b.a] - self.volts[b.b]
    }

    /// Current through a branch, from `a` to `b`.
    pub fn current(&self, branch: usize) -> Phasor {
        self.amps[branch]
    }

    /// Current out of the secondary of a transformer.
    pub fn secondary_current(&self, transformer: usize) -> Phasor {
        self.secondary[transformer]
    }

    /// A node is connected to a source or a given voltage, through whatever conducts.
    pub fn fed(&self, node: usize) -> bool {
        self.fed[node]
    }

    /// The voltage of a node alternates.
    pub fn alternating(&self, node: usize) -> bool {
        self.ac[node]
    }

    /// Active power taken by the loads of an element, W.
    pub fn power(&self, element: usize) -> f64 {
        self.circuit.elements[element].branches.clone().filter(|&i| matches!(self.circuit.branches[i].kind, Kind::Load { .. } | Kind::Input { .. })).map(|i| (self.across(i) * self.amps[i].conj()).re).sum()
    }

    /// The loads of an element have the voltage to work: the lamp is lit, the motor
    /// runs, the coil is energised.
    pub fn works(&self, element: usize) -> bool {
        let c = &self.circuit;
        let mut loads = c.elements[element].branches.clone().filter_map(|i| match c.branches[i].kind {
            Kind::Load { rated, .. } => Some((i, rated)),
            _ => None,
        });
        let mut any = false;
        loads.all(|(i, rated)| {
            any = true;
            rated > 0.0 && self.across(i).abs() >= WORKS * rated
        }) && any
    }

    /// The largest current through the branches of an element, A.
    pub fn element_current(&self, element: usize) -> f64 {
        self.circuit.elements[element].branches.clone().map(|i| self.amps[i].abs()).fold(0.0, f64::max)
    }

    /// The largest voltage across the branches of an element, V.
    pub fn element_voltage(&self, element: usize) -> f64 {
        self.circuit.elements[element].branches.clone().map(|i| self.across(i).abs()).fold(0.0, f64::max)
    }

    /// The largest voltage across the loads of a device, V; of a device without
    /// loads, across its contacts.
    pub fn device_voltage(&self, device: usize) -> f64 {
        let c = &self.circuit;
        let branches = || c.devices[device].elements.iter().flat_map(|&e| c.elements[e].branches.clone());
        let mut loads = branches().filter(|&i| matches!(c.branches[i].kind, Kind::Load { .. } | Kind::Input { .. })).peekable();
        if loads.peek().is_some() {
            loads.map(|i| self.across(i).abs()).fold(0.0, f64::max)
        } else {
            branches().map(|i| self.across(i).abs()).fold(0.0, f64::max)
        }
    }

    /// The largest current through a device, A.
    pub fn device_current(&self, device: usize) -> f64 {
        self.circuit.devices[device].elements.iter().map(|&e| self.element_current(e)).fold(0.0, f64::max)
    }

    /// Active power taken by the loads of a device, W.
    pub fn device_power(&self, device: usize) -> f64 {
        self.circuit.devices[device].elements.iter().map(|&e| self.power(e)).sum()
    }

    /// A load of the device has the voltage to work.
    pub fn device_works(&self, device: usize) -> bool {
        self.circuit.devices[device].elements.iter().any(|&e| self.works(e))
    }

    fn solve(&mut self) {
        let c = &self.circuit;
        let n = c.nodes.len();
        let y: Vec<Option<Phasor>> = (0..c.branches.len()).map(|i| self.admittance(i)).collect();
        let free: Vec<bool> = c.nodes.iter().map(|node| node.fixed.is_none()).collect();
        let mut volts: Vec<Phasor> = c.nodes.iter().map(|node| node.fixed.unwrap_or(Phasor::ZERO)).collect();
        // Nodes that conduct to each other are solved together.
        let mut uf = Uf::new(n);
        for (i, b) in c.branches.iter().enumerate() {
            if y[i].is_some() && free[b.a] && free[b.b] {
                uf.union(b.a, b.b);
            }
        }
        for t in &c.transformers {
            let nodes = [t.primary.0, t.primary.1, t.secondary.0, t.secondary.1];
            let mut first = None;
            for node in nodes.into_iter().filter(|&m| free[m]) {
                match first {
                    Some(f) => uf.union(f, node),
                    None => first = Some(node),
                }
            }
        }
        let mut groups = Groups::new(&mut uf, &free);
        let mut fed = vec![false; groups.sizes.len()];
        let mut ac = vec![false; groups.sizes.len()];
        for (i, b) in c.branches.iter().enumerate() {
            let Some(g) = y[i] else { continue };
            groups.conductance(&volts, b.a, b.b, g);
            for (m, other) in [(b.a, b.b), (b.b, b.a)] {
                if free[m] && !free[other] {
                    fed[groups.group[m]] = true;
                    ac[groups.group[m]] |= c.nodes[other].ac;
                }
            }
            if let Some((e, r, alternating)) = self.source(i) {
                groups.feed(b.a, e * (1.0 / r));
                groups.feed(b.b, -(e * (1.0 / r)));
                for m in [b.a, b.b].into_iter().filter(|&m| free[m]) {
                    fed[groups.group[m]] = true;
                    ac[groups.group[m]] |= alternating;
                }
            }
        }
        for t in &c.transformers {
            groups.transformer(&volts, t.primary, t.secondary, t.ratio, 1.0 / t.r);
            // The secondary is fed and alternates as the primary does.
            let of = |m: usize, flags: &[bool], given: bool| if free[m] { flags[groups.group[m]] } else { given };
            let primary_fed = [t.primary.0, t.primary.1].into_iter().any(|m| of(m, &fed, true));
            let primary_ac = [t.primary.0, t.primary.1].into_iter().any(|m| of(m, &ac, c.nodes[m].ac));
            for m in [t.secondary.0, t.secondary.1].into_iter().filter(|&m| free[m]) {
                fed[groups.group[m]] |= primary_fed;
                ac[groups.group[m]] |= primary_ac;
            }
        }
        for (m, is_free) in free.iter().enumerate() {
            if *is_free {
                groups.systems[groups.group[m]].add(groups.local[m], groups.local[m], Phasor::real(LEAK));
            }
        }
        let solved: Vec<Vec<Phasor>> = groups.systems.drain(..).map(System::solve).collect();
        for m in 0..n {
            if free[m] {
                volts[m] = solved[groups.group[m]][groups.local[m]];
            }
        }
        self.fed = (0..n).map(|m| !free[m] || fed[groups.group[m]]).collect();
        self.ac = (0..n).map(|m| if free[m] { ac[groups.group[m]] } else { c.nodes[m].ac }).collect();
        self.amps = c.branches.iter().enumerate().map(|(i, b)| match (y[i], self.source(i)) {
            (Some(g), Some((e, ..))) => (volts[b.a] - volts[b.b] - e) * g,
            (Some(g), None) => (volts[b.a] - volts[b.b]) * g,
            (None, _) => Phasor::ZERO,
        }).collect();
        self.secondary = c.transformers.iter().map(|t| ((volts[t.primary.0] - volts[t.primary.1]) * t.ratio - (volts[t.secondary.0] - volts[t.secondary.1])) * (1.0 / t.r)).collect();
        self.volts = volts;
    }
}

/// The free nodes in groups that conduct to each other, each with its equations.
struct Groups {
    /// Group and index inside it of every free node.
    group: Vec<usize>,
    local: Vec<usize>,
    sizes: Vec<usize>,
    systems: Vec<System>,
    free: Vec<bool>,
}

impl Groups {
    fn new(uf: &mut Uf, free: &[bool]) -> Groups {
        let n = free.len();
        let mut of_root = vec![usize::MAX; n];
        let (mut group, mut local, mut sizes) = (vec![usize::MAX; n], vec![usize::MAX; n], Vec::new());
        for m in (0..n).filter(|&m| free[m]) {
            let root = uf.find(m);
            if of_root[root] == usize::MAX {
                of_root[root] = sizes.len();
                sizes.push(0);
            }
            group[m] = of_root[root];
            local[m] = sizes[group[m]];
            sizes[group[m]] += 1;
        }
        let systems = sizes.iter().map(|&s| System::new(s)).collect();
        Groups { group, local, sizes, systems, free: free.to_vec() }
    }

    /// Adds `y · V(col)` to the currents leaving node `row`.
    fn stamp(&mut self, volts: &[Phasor], row: usize, col: usize, y: Phasor) {
        if !self.free[row] {
            return;
        }
        let system = &mut self.systems[self.group[row]];
        if self.free[col] {
            system.add(self.local[row], self.local[col], y);
        } else {
            system.feed(self.local[row], -(y * volts[col]));
        }
    }

    fn conductance(&mut self, volts: &[Phasor], a: usize, b: usize, y: Phasor) {
        self.stamp(volts, a, a, y);
        self.stamp(volts, a, b, -y);
        self.stamp(volts, b, b, y);
        self.stamp(volts, b, a, -y);
    }

    fn feed(&mut self, node: usize, i: Phasor) {
        if self.free[node] {
            self.systems[self.group[node]].feed(self.local[node], i);
        }
    }

    /// An ideal transformer with the resistance of its windings in the secondary: the
    /// secondary is a source of `ratio` times the primary voltage, the primary takes
    /// `ratio` times the secondary current.
    fn transformer(&mut self, volts: &[Phasor], p: (usize, usize), s: (usize, usize), ratio: f64, g: f64) {
        let (kg, kkg, g) = (Phasor::real(ratio * g), Phasor::real(ratio * ratio * g), Phasor::real(g));
        for (row, sign) in [(s.0, 1.0), (s.1, -1.0)] {
            self.stamp(volts, row, p.0, -kg * sign);
            self.stamp(volts, row, p.1, kg * sign);
            self.stamp(volts, row, s.0, g * sign);
            self.stamp(volts, row, s.1, -g * sign);
        }
        for (row, sign) in [(p.0, 1.0), (p.1, -1.0)] {
            self.stamp(volts, row, p.0, kkg * sign);
            self.stamp(volts, row, p.1, -kkg * sign);
            self.stamp(volts, row, s.0, -kg * sign);
            self.stamp(volts, row, s.1, kg * sign);
        }
    }
}
