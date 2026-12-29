//! The highest protective device of a motor circuit, the current its wires carry and the setting of
//! its overload protection.

use super::*;
use crate::conductors::MotorProtection;

/// Whether the motors behind the protective device `tag` run together, as it is stated: at the device,
/// else that they do for the whole project (`true`: at the device). That they do not is a matter of
/// each device.
pub(super) fn together(prj: &Project, tag: &str) -> Option<(bool, bool)> {
    use crate::properties::{get, Object};
    match get(prj, &Object::Device(tag.into()), "device.motors_together").as_str() {
        "true" => Some((true, true)),
        "false" => Some((false, true)),
        _ => (get(prj, &Object::Project, "project.motors_together") == "true").then_some((true, false)),
    }
}

/// How a circuit breaker trips, as its part states it (`Trip type`).
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Trip {
    Inverse,
    Instantaneous,
    Unknown,
}

/// The kind of a protective device in the table of motor circuits.
pub(super) enum Kind {
    Breaker(Trip),
    /// By the classes its part states (`Fuse class: J time-delay`); empty: not stated.
    Fuse(&'static [&'static str]),
    /// A motor protection switch: its setting protects the motor.
    MotorSwitch,
}

pub(super) fn kind(prj: &Project, symbol: &SymbolInst) -> Kind {
    let parts = named_parts(prj, &symbol.tag, Some(symbol), hand_set(prj, &symbol.tag));
    let class = |p: &Part| {
        let text = p.tech_value("Fuse class")?.to_ascii_uppercase().replace("CLASS", " ");
        let slow = !text.contains("NON") && (text.contains("DELAY") || text.contains("DUAL"));
        let has = |c: &str| text.split(|x: char| !x.is_ascii_alphanumeric()).any(|w| w == c);
        Some(match slow {
            true if has("RK5") || text.contains("RK-5") => &["td_rk5", "td"][..],
            true if has("RK1") || text.contains("RK-1") => &["td_rk1", "td"],
            true if has("J") || has("CF") => &["td_j", "td"],
            true if has("CC") => &["td_cc"],
            false if has("J") || has("CF") => &["ntd_j", "ntd"],
            false if has("CC") => &["ntd_cc", "ntd"],
            false if has("T") => &["ntd_t", "ntd"],
            false if text.contains("RK") || has("R") => &["ntd_r", "ntd"],
            _ => return None,
        })
    };
    match parts.first().map(|p| p.1).or_else(|| kind_of(prj, symbol)) {
        Some(FnKind::MotorProtection) => Kind::MotorSwitch,
        Some(FnKind::Fuse | FnKind::Fuse3) => {
            let link = fuse_link(prj, &symbol.tag);
            Kind::Fuse(link.as_deref().and_then(class).or_else(|| parts.iter().find_map(|p| class(&p.0))).unwrap_or(&[]))
        }
        _ => {
            let stated = parts.iter().find_map(|p| p.0.tech_value("Trip type")).unwrap_or_default().to_ascii_lowercase();
            Kind::Breaker(match () {
                _ if stated.contains("inverse") || stated.contains("thermal") => Trip::Inverse,
                _ if stated.contains("instantaneous") || stated.contains("magnetic") => Trip::Instantaneous,
                _ => Trip::Unknown,
            })
        }
    }
}

/// The highest protective device of a motor circuit.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Limit {
    /// Allowed whatever the project leaves open.
    pub sure: f32,
    /// Allowed for the largest motor alone, if the other loads never run with it.
    pub alone: f32,
    /// Allowed under a condition the project does not state.
    pub most: f32,
    pub doubt: Doubt,
    /// Allowed for an instantaneous trip breaker in a listed combination controller: for every
    /// motor, and for the designs that allow more.
    pub instantaneous: Option<(f32, f32)>,
}

/// What a device above [`Limit::sure`] depends on.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Doubt {
    /// The motor does not start with less.
    Start,
    /// The class of the fuses.
    Class,
}

/// The highest device of kind `kind` for one motor of `current` A.
fn starting_fuse(current: f32, percent: f32) -> f32 {
    // Above 600 A at most 300 % (NFPA 70, 430.52(C)(1)).
    let most = current * percent / 100.0;
    if most > 600.0 { (current * 3.0).max(600.0).min(most) } else { most }
}

pub(super) fn motor_limit(tables: &Tables, kind: &Kind, current: f32) -> Option<Limit> {
    let (table, ratings) = (tables.motor_protection.as_ref()?, tables.rules().ratings.as_ref()?);
    let up = |percent: f32, fuse: bool| ratings.at_least(current * percent / 100.0, fuse);
    match kind {
        Kind::MotorSwitch => None,
        Kind::Breaker(trip) => {
            let (normal, starting) = table.percent("breaker", current)?;
            let sure = up(normal, false).max(table.breaker_at_least);
            // NFPA 79 leaves the designs with more to NFPA 70.
            let more = || tables.rules().motor_protection.as_ref().and_then(MotorProtection::instantaneous).map(|x| x.1);
            let instantaneous = table.instantaneous().filter(|_| *trip != Trip::Inverse).map(|(all, some)| (current * all / 100.0, current * more().unwrap_or(some) / 100.0));
            let limit = Limit { sure, alone: sure, most: sure.max(current * starting / 100.0), doubt: Doubt::Start, instantaneous };
            // Such a breaker is never allowed without the combination controller.
            Some(if *trip == Trip::Instantaneous { Limit { sure: 0.0, alone: 0.0, most: 0.0, ..limit } } else { limit })
        }
        Kind::Fuse([]) => {
            let all: Vec<(f32, f32)> = table.rows.iter().filter(|r| r.key.starts_with("ntd") || r.key.starts_with("td")).filter_map(|r| table.percent(&r.key, current)).collect();
            let (low, high) = (all.iter().map(|x| x.0).reduce(f32::min)?, all.iter().map(|x| x.1).reduce(f32::max)?);
            let sure = up(low, true);
            Some(Limit { sure, alone: sure, most: sure.max(starting_fuse(current, high)), doubt: Doubt::Class, instantaneous: None })
        }
        Kind::Fuse(keys) => {
            let (normal, starting) = keys.iter().find_map(|k| table.percent(k, current))?;
            let sure = up(normal, true);
            Some(Limit { sure, alone: sure, most: sure.max(starting_fuse(current, starting)), doubt: Doubt::Start, instantaneous: None })
        }
    }
}

/// The highest device `symbol` in front of `loads` (NFPA 70, 430.52, 430.53 and 430.62(A); NFPA 79,
/// 7.2.10): that of the largest motor and the current of the other loads. `None`: a current is
/// missing, a motor is one the table is not read for (DC), or the device is a motor protection switch.
pub(super) fn device_limit(prj: &Project, tables: &Tables, symbol: &SymbolInst, together: Option<bool>, loads: &[Load], fed: &BTreeMap<usize, Way>) -> Option<Limit> {
    let currents: Vec<f32> = fed.keys().map(|&i| loads[i].amps()).collect::<Option<_>>()?;
    if fed.keys().any(|&i| loads[i].kind == Some(FnKind::MotorDc)) {
        return None;
    }
    let total: f32 = currents.iter().sum();
    let each = fed.iter().zip(&currents).filter(|((i, _), _)| loads[**i].motor()).filter_map(|((_, way), current)| {
        let by = way.device.map(|(p, s)| kind(prj, &prj.pages[p].symbols[s])).filter(|k| !matches!(k, Kind::MotorSwitch));
        // Behind a motor protection switch the device in front of it decides.
        let l = motor_limit(tables, &by.unwrap_or_else(|| kind(prj, symbol)), *current)?;
        // Interlocked: the largest motor alone. Not stated: both limits.
        let others = total - current;
        let (others, alone) = match together {
            Some(true) => (others, l.sure + others),
            Some(false) => (0.0, l.sure),
            None => (others, l.sure),
        };
        Some(Limit { sure: l.sure + others, alone, most: l.most + others, instantaneous: l.instantaneous.map(|(a, b)| (a + others, b + others)), ..l })
    });
    let limit = each.max_by(|a, b| a.sure.total_cmp(&b.sure))?;
    let Some((group, stated)) = small_motors(tables, loads, fed) else { return Some(limit) };
    let several = fed.keys().filter(|&&i| loads[i].motor()).count() > 1;
    let relays = fed.iter().all(|(&i, w)| !loads[i].motor() || w.relay.is_some());
    // For one motor and where the horsepower is not stated the rule is only a possibility.
    Some(if several && relays && stated && fed.keys().all(|&i| loads[i].motor()) {
        Limit { sure: limit.sure.max(group), alone: limit.alone.max(group), most: limit.most.max(group), ..limit }
    } else {
        Limit { most: limit.most.max(group), ..limit }
    })
}

/// The device several small motors may share (NFPA 70, 430.53(A)), and whether the project states
/// that they are small enough; `None`: they are not, or the standard has no such rule.
fn small_motors(tables: &Tables, loads: &[Load], fed: &BTreeMap<usize, Way>) -> Option<(f32, bool)> {
    let rule = tables.small_motors.as_ref()?;
    let motors = || fed.keys().map(|&i| &loads[i]).filter(|l| l.motor());
    if !motors().all(|m| m.amps().is_some_and(|i| i <= rule.current) && m.hp.is_none_or(|hp| hp <= rule.hp)) {
        return None;
    }
    let low = motors().all(|m| m.volts <= rule.low_voltage);
    Some((if low { rule.device_low } else { rule.device }, motors().all(|m| m.hp.is_some())))
}

/// The current the wires to `fed` carry at least.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Need {
    /// All loads together.
    pub all: f32,
    /// The largest load alone: enough if the others never run with it.
    pub alone: f32,
    pub motors: bool,
}

/// 125 % of the largest motor and of heaters, 100 % of the other loads (NFPA 70, 430.22 and
/// 430.24; NFPA 79, 12.5.3 and 12.5.4). Without a motor the largest load alone, as the others may
/// not run with it. Loads without a current are left out; `None`: there is no other.
pub(super) fn need(tables: &Tables, loads: &[Load], fed: &BTreeMap<usize, Way>) -> Option<Need> {
    let more = tables.motor_conductor.as_ref()?.percent / 100.0;
    let fed = || fed.keys().map(|&i| &loads[i]);
    let factor = |l: &Load| if l.kind == Some(FnKind::Heater) { more } else { 1.0 };
    let plain = fed().filter(|l| l.plain()).filter_map(|l| Some(l.amps()? * factor(l))).reduce(f32::max);
    let Some(largest) = fed().filter(|l| l.motor()).filter_map(Load::amps).reduce(f32::max) else {
        return plain.map(|i| Need { all: i, alone: i, motors: false });
    };
    let all = fed().filter_map(|l| Some(l.amps()? * factor(l))).sum::<f32>() + largest * (more - 1.0);
    Some(Need { all, alone: (largest * more).max(plain.unwrap_or(0.0)), motors: true })
}

/// The setting range of a text in A ("2.5 - 4 A" → 2.5 and 4); `None` for a single value, which is no
/// range but a size.
fn range(text: &str) -> Option<(f32, f32)> {
    let text = text[..text.find('A')?].replace(',', ".");
    let values: Vec<f32> = text.split(|c: char| !c.is_ascii_digit() && c != '.').filter_map(|x| x.parse().ok()).collect();
    match values[..] {
        [a, b] if a < b => Some((a, b)),
        _ => None,
    }
}

/// The overload protection `relay` of motor `motor` against its nameplate current (NFPA 70, 430.32):
/// set too high (`Err`), or what is not known.
pub(super) fn overload(prj: &Project, tables: &Tables, relay: &SymbolInst, motor: &Load) -> Result<Option<IssueText>, IssueText> {
    let Some(rule) = tables.rules().overload.as_ref() else { return Ok(None) };
    let object = crate::properties::Object::Device(relay.tag.clone());
    let set = crate::properties::number_in_unit(prj, &object, "device.current_setting").map(|v| v as f32);
    let range = device_parts(prj, &relay.tag).iter().find_map(|p| range(&p.current));
    if let (Some(set), Some((low, high))) = (set, range) {
        if set + 0.01 < low || set > high + 0.01 {
            let text = tr_const!("{}: current setting {} A is outside the setting range {} to {} A of its part");
            return Err(IssueText::new(text, &[&relay.tag, &amps(set), &amps(low), &amps(high)]));
        }
    }
    // A motor without a current is told by its circuit.
    let Some(current) = motor.nameplate.or(motor.amps()) else { return Ok(None) };
    let Some(setting) = set.or(range.map(|r| r.0)) else {
        return Ok(Some(IssueText::new(tr_const!("{}: not verified, setting range or current setting missing: the overload protection of {}"), &[&relay.tag, &motor.tag])));
    };
    let [sure, factor, most] = [rule.other, rule.service_factor, rule.starting].map(|percent| current * percent / 100.0);
    let source = format!("{}, {}", tables.rules().title(), rule.table);
    if setting > most + 0.01 {
        let text = tr_const!("{}: set to {} A or more, above the {} A for the overload protection of {} with {} A ({})");
        Err(IssueText::new(text, &[&relay.tag, &amps(setting), &amps(most), &motor.tag, &amps(current), &source]))
    } else if setting > factor + 0.01 {
        let text = tr_const!("{}: not verified, set to {} A or more: above {} A only if {} does not start otherwise ({})");
        Ok(Some(IssueText::new(text, &[&relay.tag, &amps(setting), &amps(factor), &motor.tag, &source])))
    } else if setting > sure + 0.01 {
        let text = tr_const!("{}: not verified, set to {} A or more: above {} A only for {} with a service factor of 1.15 or a temperature rise of 40 °C at most ({})");
        Ok(Some(IssueText::new(text, &[&relay.tag, &amps(setting), &amps(sure), &motor.tag, &source])))
    } else {
        Ok(None)
    }
}

/// The overload class of a relay (10, 10A, 20): that of the device, else of its part.
pub(super) fn trip_class(prj: &Project, relay: &SymbolInst) -> Option<u32> {
    let own = crate::properties::get(prj, &crate::properties::Object::Device(relay.tag.clone()), "device.trip_class");
    let of_part = || device_parts(prj, &relay.tag).iter().find_map(|p| p.tech_value("Trip class").map(String::from));
    let text = Some(own).filter(|c| !c.is_empty()).or_else(of_part)?;
    let digits: String = text.chars().skip_while(|c| !c.is_ascii_digit()).take_while(char::is_ascii_digit).collect();
    digits.parse().ok()
}
