//! Ratings that the project has a property for: the same meaning, the unit converted.

use crate::file::Object;
use std::collections::BTreeMap;

type Units = &'static [(&'static str, f64)];
const BAR: Units = &[("bar", 1.0), ("mpa", 10.0), ("kpa", 0.01), ("pa", 1e-5), ("psi", 0.068_947_6)];
const MM: Units = &[("mm", 1.0), ("cm", 10.0), ("m", 1000.0)];
const MS: Units = &[("ms", 1.0), ("s", 1000.0)];
const SECONDS: Units = &[("s", 1.0), ("ms", 0.001)];
const LITRES: Units = &[("l/min", 1.0)];
const RPM: Units = &[("1/min", 1.0), ("rpm", 1.0), ("1/s", 60.0)];
const VOLTS: Units = &[("v", 1.0), ("mv", 0.001), ("kv", 1000.0)];

/// Six digits.
pub(crate) fn plain(v: f64) -> String {
    let digits = if v == 0.0 { 0 } else { (5 - v.abs().log10().floor() as i32).max(0) as usize };
    let s = format!("{v:.digits$}");
    if s.contains('.') { s.trim_end_matches('0').trim_end_matches('.').into() } else { s }
}

pub(crate) fn number(o: Object, name: &str) -> Option<f64> {
    o.value(name).replace(',', ".").parse().ok().filter(|v: &f64| v.is_finite())
}

#[derive(Default)]
pub(crate) struct Ratings {
    pub values: BTreeMap<&'static str, String>,
    /// How many values of the file they are from.
    pub used: usize,
    /// Values in a unit not known, with it.
    pub unknown: Vec<String>,
}

impl Ratings {
    fn read(&mut self, o: Object, name: &str, units: Units) -> Option<f64> {
        let v = number(o, name)?;
        let unit = o.values().filter(|e| e.attr("ident") == Some(name)).last().and_then(|e| e.attr("unit")).unwrap_or("").trim();
        let Some((_, factor)) = units.iter().find(|u| u.0 == unit.to_lowercase()) else {
            self.unknown.push(format!("{name} [{unit}]"));
            return None;
        };
        self.used += 1;
        Some(v * factor)
    }

    fn set(&mut self, o: Object, name: &str, units: Units, to: &'static str) -> bool {
        let v = number(o, name).filter(|v| *v != 0.0).and_then(|_| self.read(o, name, units));
        v.map(|v| self.values.insert(to, plain(v))).is_some()
    }

    fn delay(&mut self, o: Object, name: &str, function: &str) {
        if let Some(v) = self.read(o, name, SECONDS) {
            self.values.insert("device.time_setting", plain(v));
            self.values.insert("device.time_function", function.into());
        }
    }

    pub fn of(o: Object) -> Ratings {
        let mut r = Ratings::default();
        let reference = o.reference();
        let mut parts = reference.split('.');
        let (area, group, name) = (parts.next().unwrap_or(""), parts.next().unwrap_or(""), reference.rsplit('.').next().unwrap_or(""));
        let given = |name: &str| number(o, name).is_some_and(|v| v != 0.0);
        if group == "Actuator" && matches!(area, "Pneu" | "Hyd") {
            for (name, to) in [("d_piston", "device.piston_diameter"), ("d_rod", "device.rod_diameter"), ("xMax", "device.stroke")] {
                r.set(o, name, MM, to);
            }
        } else if group == "Supply" {
            if reference.contains("Pump") {
                r.set(o, "rpm", RPM, "device.speed");
            }
            if let Some(name) = ["pNom", "p0"].into_iter().find(|n| given(n)) {
                r.set(o, name, BAR, "device.operating_pressure");
            }
        } else if group == "FlowValve" {
            if given("qNN_n") {
                r.set(o, "qNN_n", LITRES, "device.flow_rate");
            } else if given("tq") && given("tp") {
                // The flow grows with the root of the pressure drop: that at 1 bar.
                if let (Some(q), Some(p)) = (r.read(o, "tq", LITRES), r.read(o, "tp", BAR).filter(|p| *p > 0.0)) {
                    r.values.insert("device.flow_rate", plain(q / p.sqrt()));
                }
            }
        } else if reference.starts_with("ET.Relay.") {
            if name.contains("DelayOn") {
                r.delay(o, "onDelayTime", "On-delay");
            } else if name.contains("DelayOff") {
                r.delay(o, "offDelayTime", "Off-delay");
            } else {
                r.set(o, "onDelayTime", MS, "device.pickup_time");
                r.set(o, "offDelayTime", MS, "device.dropout_time");
            }
        } else if group == "DirectionalValve" {
            let ports = [("TwoPins", 2), ("ThreePins", 3), ("FourPins", 4), ("FivePins", 5)].into_iter().find(|p| name.starts_with(p.0)).map(|p| p.1);
            if let Some((ports, positions)) = ports.zip(number(o, "posNoMax").filter(|p| *p >= 2.0 && p.fract() == 0.0)) {
                r.used += 1;
                r.values.insert("device.positions", plain(positions));
                let function = format!("{ports}/{positions}");
                if ["2/2", "3/2", "4/2", "4/3", "5/2", "5/3"].contains(&function.as_str()) {
                    r.values.insert("device.valve_function", function);
                }
            }
            if ports.is_some() {
                r.set(o, "qNN", LITRES, "device.flow_rate");
            }
        } else if reference.starts_with("Digital.SwitchOnDelay") {
            r.delay(o, "delay", "On-delay");
        } else if reference.starts_with("Digital.SwitchOffDelay") {
            r.delay(o, "delay", "Off-delay");
        } else if reference.starts_with("ET.Source.") && !reference.contains("Waveform") {
            r.set(o, "v", VOLTS, "device.rated_voltage");
        }
        r
    }
}
