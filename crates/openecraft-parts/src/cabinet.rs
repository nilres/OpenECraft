//! Meter cabinets and their parts in typed form. The catalogs keep the data in the
//! `Name: value` lines of the part data (`Fields: 1`, `Meter places: 2 (eHZ, BKE-I)`,
//! `Room for additional devices: 150 mm`); this module reads it:
//!
//! - the cabinets with a field grid ([`cabinet`]) and the panels that go into its
//!   fields ([`panel`]): meter, distribution, media and blind panels with their meter
//!   places, how the meters are mounted, the connection point zone (APZ) and the room
//!   for additional devices (RfZ);
//! - the module width of a modular device ([`modules`]);
//! - the roles a device takes in a meter cabinet and its distribution (selective main
//!   circuit breaker, miniature circuit breaker, residual current device, surge
//!   arrester, main switch) and the part of a manufacturer that fills a role best
//!   ([`best`]), so that a planning done without a manufacturer finds its parts in any
//!   catalog.

use crate::{FnKind, Part};
use serde::{Deserialize, Serialize};

/// Width of one module of modular devices (DIN 43880), mm.
pub const MODULE: f32 = 17.5;

/// How a meter is mounted on its meter place.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MeterMounting {
    /// Electronic household meter (eHZ) plugged onto a contact adapter (BKE-I).
    #[default]
    Ehz,
    /// Meter screwed on at three points (DIN VDE 0603), wired to its terminal block.
    ThreePoint,
}

impl MeterMounting {
    pub const ALL: [MeterMounting; 2] = [MeterMounting::Ehz, MeterMounting::ThreePoint];

    /// The mounting a text of the part data names (`1 (3-point mounting)`, `eHZ, BKE-I`).
    pub fn from_text(text: &str) -> Option<MeterMounting> {
        let t = text.to_lowercase();
        if t.contains("3-point") || t.contains("three-point") || t.contains("3-punkt") {
            Some(MeterMounting::ThreePoint)
        } else if t.contains("ehz") || t.contains("bke") {
            Some(MeterMounting::Ehz)
        } else {
            None
        }
    }

    /// Stable name (files, command line).
    pub fn key(self) -> &'static str {
        match self {
            MeterMounting::Ehz => "ehz",
            MeterMounting::ThreePoint => "three_point",
        }
    }

    pub fn from_key(key: &str) -> Option<MeterMounting> {
        MeterMounting::ALL.into_iter().find(|m| m.key() == key.trim())
    }
}

/// What a panel of a cabinet's field grid is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PanelRole {
    /// Meter places with the connection rooms above and below them.
    Meter,
    /// Places for control devices of the grid operator only (ripple control receiver).
    Control,
    /// Mounting rails for the modular devices of the distribution.
    Distribution,
    /// Mounting plates for network and media devices.
    Media,
    Blind,
    MountingPlate,
}

/// A panel of a cabinet's field grid.
#[derive(Clone, Debug, PartialEq)]
pub struct PanelData {
    pub role: PanelRole,
    pub fields: u32,
    pub rows: u32,
    pub meter_places: u32,
    pub mounting: Option<MeterMounting>,
    pub reserve_places: u32,
    pub control_places: u32,
    pub module_spaces: u32,
    pub device_rows: u32,
    /// Connection point zone (APZ) of the grid operator in the panel (part data
    /// `Connection point zone: yes`, or `top` / `bottom` where it sits).
    pub apz: bool,
    /// Height of the room for additional devices (RfZ), mm; 0: none.
    pub rfz: f32,
    /// Network systems the panel is made for (`TN-S`, `TT`); empty: not given.
    pub networks: Vec<String>,
    /// Rated current, A; 0: not given.
    pub rated_current: f32,
    /// Cross-section of the meter wiring, mm²; 0: not wired or not given.
    pub meter_wiring: f32,
    /// Comes wired from the manufacturer.
    pub wired: bool,
}

/// A cabinet with a field grid.
#[derive(Clone, Debug, PartialEq)]
pub struct CabinetData {
    pub fields: u32,
    pub rows: u32,
    pub module_spaces: u32,
    pub rated_current: f32,
    /// Can be set into the wall (part data `Mounting type: … flush …`).
    pub flush: bool,
    pub surface: bool,
}

/// The first number of a text (`63 A` → 63, `4.5` → 4.5).
pub fn number(text: &str) -> Option<f32> {
    let start = text.find(|c: char| c.is_ascii_digit())?;
    let num: String = text[start..].chars().take_while(|c| c.is_ascii_digit() || *c == '.' || *c == ',').collect();
    num.replace(',', ".").parse().ok()
}

/// Separators of groups of three digits: blank, apostrophe, no-break, narrow no-break and
/// thin space.
const GROUP: &[char] = &[' ', '\'', '\u{a0}', '\u{202f}', '\u{2009}'];

/// A current in kA: the first number followed by `kA` (`EN 60898-1: 6 kA` → 6), else the
/// first followed by `A` (`6000 A`, `6,000 A`, `4 500 A` → 6, 6, 4.5), else the first number
/// that is not one of a standard and has no unit of its own (`EN 60898-1: 6000` → 6,
/// `Icu 25, Ics 100 %` → 25), in A from 1000.
pub fn kilo_amps(text: &str) -> Option<f32> {
    let decimal = |t: &str| t.replace(',', ".").parse::<f32>().ok();
    let digits = |t: &str| t.chars().take_while(char::is_ascii_digit).count();
    // Where the numbers start: not inside one, nor on a group of three digits after a
    // separator and a first group of one to three (`4 500`; `60898 6` are two numbers).
    let starts: Vec<usize> = text
        .char_indices()
        .filter(|&(i, c)| {
            let mut before = text[..i].chars().rev();
            match before.next() {
                _ if !c.is_ascii_digit() => false,
                Some(p) if p.is_ascii_digit() || p == '.' || p == ',' => false,
                Some(p) if GROUP.contains(&p) => {
                    let group = before.take_while(char::is_ascii_digit).count();
                    !((1..=3).contains(&group) && digits(&text[i..]) == 3)
                }
                _ => true,
            }
        })
        .map(|(i, _)| i)
        .collect();
    let run = |i: usize| -> &str {
        let t = &text[i..];
        let end = t.find(|c: char| !(c.is_ascii_digit() || c == '.' || c == ',')).unwrap_or(t.len());
        t[..end].trim_end_matches(['.', ','])
    };
    // The number from `i` with its groups of three digits; refused where a separator other
    // than a blank is followed by another group (`4'5000`).
    let number = |i: usize| -> Option<&str> {
        let t = &text[i..];
        let mut end = run(i).len();
        while let Some(sep) = t[end..].chars().next().filter(|c| GROUP.contains(c)) {
            let n = digits(&t[end + sep.len_utf8()..]);
            if n == 3 && (1..=3).contains(&digits(t)) {
                end += sep.len_utf8() + 3;
            } else if n > 0 && sep != ' ' {
                return None;
            } else {
                break;
            }
        }
        Some(&t[..end])
    };
    let unit = |i: usize, t: &str| text[i + t.len()..].trim_start().to_string();
    for &i in &starts {
        let t = run(i);
        let u = unit(i, t);
        if u.starts_with(['k', 'K']) && u[1..].starts_with('A') {
            return decimal(t);
        }
    }
    // Groups of three digits after the first: thousands.
    let amount = |t: &str| {
        let groups: Vec<&str> = t.split(|c: char| GROUP.contains(&c) || c == ',' || c == '.').collect();
        if groups.len() > 1 && (1..=3).contains(&groups[0].len()) && groups[1..].iter().all(|g| g.len() == 3) {
            groups.concat().parse::<f32>().ok()
        } else {
            decimal(t)
        }
    };
    for &i in &starts {
        let t = number(i)?;
        if unit(i, t).starts_with('A') {
            return amount(t).map(|a| a / 1000.0);
        }
    }
    // A bare number: the first that is not one of a standard (`EN 60898-1`, `IEC 60898`)
    // and has no unit of its own (`100 %`, `400 V`, `50 Hz`).
    let standard = |i: usize| {
        let before = text[..i].trim_end();
        let word = before.rsplit(|c: char| !c.is_ascii_alphabetic()).next().unwrap_or("");
        let after = &text[i + run(i).len()..];
        ["EN", "IEC", "VDE", "DIN", "UL"].iter().any(|w| word.eq_ignore_ascii_case(w))
            || before.len() == i && before.strip_suffix('-').is_some_and(|b| b.ends_with(|c: char| c.is_ascii_digit()))
            || after.strip_prefix('-').is_some_and(|a| a.starts_with(|c: char| c.is_ascii_digit()))
    };
    let unit_of_its_own = |i: usize| {
        let word: String = unit(i, number(i).unwrap_or_default()).chars().take_while(|c| c.is_alphanumeric() || "%°²".contains(*c)).collect();
        word.starts_with('%') || ["V", "VAC", "VDC", "kV", "Hz", "W", "kW", "VA", "kVA", "mm", "mm²", "ms", "s", "°C"].contains(&word.as_str())
    };
    let n = amount(number(*starts.iter().find(|&&i| !standard(i) && !unit_of_its_own(i))?)?)?;
    Some(if n >= 1000.0 { n / 1000.0 } else { n })
}

/// The breaking capacity a part states, kA (`Breaking capacity`, `Icu`, `Icn`).
pub fn breaking_capacity(p: &Part) -> Option<f32> {
    ["Breaking capacity", "Icu", "Icn"].iter().find_map(|k| p.tech_value(k)).and_then(kilo_amps)
}

fn count(p: &Part, key: &str) -> u32 {
    crate::count_value(p, key).unwrap_or(0)
}

fn value(p: &Part, key: &str) -> f32 {
    p.tech_value(key).and_then(number).unwrap_or(0.0)
}

/// The cabinet data of an enclosure part with fields and rows.
pub fn cabinet(p: &Part) -> Option<CabinetData> {
    if !crate::is_enclosure(p) {
        return None;
    }
    let (fields, rows) = (crate::count_value(p, "Fields")?, crate::count_value(p, "Rows")?);
    let kind = p.tech_value("Mounting type").unwrap_or("surface").to_lowercase();
    Some(CabinetData {
        fields,
        rows,
        module_spaces: count(p, "Module spaces"),
        rated_current: value(p, "Rated current"),
        flush: kind.contains("flush"),
        surface: kind.contains("surface") || !kind.contains("flush"),
    })
}

/// The panel data of a part that goes into the field grid of a cabinet.
pub fn panel(p: &Part) -> Option<PanelData> {
    let (fields, rows) = (crate::count_value(p, "Fields")?, crate::count_value(p, "Rows")?);
    if crate::is_enclosure(p) {
        return None;
    }
    let places = p.tech_value("Meter places");
    let meter_places = count(p, "Meter places");
    let control_places = count(p, "Control device places");
    let desc = p.description.to_lowercase();
    let role = match p.subgroup.as_str() {
        "Meter panel" if meter_places == 0 && control_places > 0 => PanelRole::Control,
        "Meter panel" => PanelRole::Meter,
        "Distribution panel" => PanelRole::Distribution,
        "Media panel" => PanelRole::Media,
        "Blind panel" => PanelRole::Blind,
        "Mounting plate panel" => PanelRole::MountingPlate,
        _ => return None,
    };
    let apz = p.tech_value("Connection point zone").map(|v| ["yes", "top", "bottom"].iter().any(|k| v.trim().eq_ignore_ascii_case(k))).unwrap_or_else(|| desc.contains("(apz)") || desc.contains("with apz"));
    Some(PanelData {
        role,
        fields,
        rows,
        meter_places,
        mounting: places.and_then(MeterMounting::from_text),
        reserve_places: count(p, "Reserve places"),
        control_places,
        module_spaces: count(p, "Module spaces"),
        device_rows: count(p, "Device rows"),
        apz,
        rfz: value(p, "Room for additional devices"),
        networks: p.tech_value("Network").map(|v| v.split(',').map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect()).unwrap_or_default(),
        rated_current: value(p, "Rated current"),
        meter_wiring: value(p, "Meter wiring"),
        wired: desc.contains("wired") && !desc.contains("without wiring"),
    })
}

/// True if the panel is made for network system `network` (`TT`, `TN-C-S`): it names
/// it, or a TN system for a TN network, or names none.
pub fn panel_for_network(d: &PanelData, network: &str) -> bool {
    let tn = network.trim().to_uppercase().starts_with("TN");
    d.networks.is_empty() || d.networks.iter().any(|n| n.eq_ignore_ascii_case(network.trim()) || (tn && n.to_uppercase().starts_with("TN")))
}

/// Module width of a modular device: its part data `Modules`, else its width on a
/// mounting rail in modules of 17.5 mm (to half modules).
pub fn modules(p: &Part) -> Option<f32> {
    if let Some(m) = p.tech_value("Modules").and_then(number).filter(|m| *m > 0.0) {
        return Some(m);
    }
    (p.mounting.starts_with("Mounting rail") && p.width > 0.0).then(|| ((p.width / MODULE) * 2.0).round().max(1.0) / 2.0)
}

/// A role a device takes in a meter cabinet and its distribution.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Role {
    /// Selective main circuit breaker (characteristic E) before a meter.
    MainBreaker,
    /// Miniature circuit breaker of a final circuit.
    Breaker,
    ResidualCurrent,
    /// Surge arrester of the main supply.
    Surge,
    /// Main switch after a meter.
    MainSwitch,
}

impl Role {
    pub const ALL: [Role; 5] = [Role::MainBreaker, Role::Breaker, Role::ResidualCurrent, Role::Surge, Role::MainSwitch];

    pub fn key(self) -> &'static str {
        match self {
            Role::MainBreaker => "main_breaker",
            Role::Breaker => "breaker",
            Role::ResidualCurrent => "residual_current",
            Role::Surge => "surge",
            Role::MainSwitch => "main_switch",
        }
    }

    pub fn from_key(key: &str) -> Option<Role> {
        Role::ALL.into_iter().find(|r| r.key() == key.trim())
    }
}

/// What a device of a role must be.
#[derive(Clone, Debug, PartialEq)]
pub struct Need {
    pub role: Role,
    pub poles: u32,
    /// Rated current, A (the least for residual current devices and main switches).
    pub current: f32,
    /// Tripping characteristics in the order of preference (`B`, `C`); empty: any.
    pub characteristics: Vec<char>,
    /// Rated residual current, mA.
    pub residual: f32,
    /// Type of a residual current device (`A`, `B`).
    pub kind: char,
    /// A surge arrester of type 1 (lightning current) is needed.
    pub lightning: bool,
    /// Short-circuit current a circuit breaker has to break, kA; 0: any.
    pub ik: f32,
}

impl Need {
    pub fn new(role: Role, poles: u32, current: f32) -> Need {
        Need { role, poles, current, characteristics: Vec::new(), residual: 30.0, kind: 'A', lightning: false, ik: 0.0 }
    }

    pub fn characteristics(mut self, c: &str) -> Need {
        self.characteristics = c.chars().filter(|c| c.is_ascii_alphabetic()).collect();
        self
    }
}

/// Tripping characteristic of a circuit breaker (part data `Characteristic: B`).
pub fn characteristic(p: &Part) -> Option<char> {
    p.tech_value("Characteristic")?.trim().chars().next().map(|c| c.to_ascii_uppercase())
}

/// True if the part is a selective main circuit breaker.
pub fn is_selective(p: &Part) -> bool {
    p.subgroup == "Selective main circuit breaker" || characteristic(p) == Some('E')
}

fn kinds(p: &Part, k: &[FnKind]) -> usize {
    p.functions.iter().filter(|f| k.contains(&f.kind)).count()
}

/// Number of poles: part data `Poles`, else the functions of a circuit breaker.
pub fn poles(p: &Part) -> u32 {
    if let Some(n) = crate::count_value(p, "Poles") {
        return n;
    }
    for (k, n) in [(FnKind::Breaker1, 1), (FnKind::Breaker2, 2), (FnKind::Breaker3, 3), (FnKind::Breaker4, 4), (FnKind::Disconnector3, 3)] {
        if kinds(p, &[k]) > 0 {
            return n;
        }
    }
    if kinds(p, &[FnKind::ResidualCurrent]) > 0 {
        return 4;
    }
    kinds(p, &[FnKind::SurgeProtection]) as u32
}

/// Rated current of a part, A.
pub fn current(p: &Part) -> f32 {
    number(&p.current).unwrap_or(0.0)
}

/// How well a part fills a need: `None` if it does not, else a rank (lower is better).
pub fn fills(p: &Part, need: &Need) -> Option<u32> {
    let on_rail = p.mounting.starts_with("Mounting rail") || p.mounting.starts_with("Busbar 40");
    let close = |a: f32, b: f32| (a - b).abs() < 0.01;
    match need.role {
        Role::MainBreaker => {
            // Those for the busbar of the connection room first, then those for rails.
            let ok = is_selective(p) && poles(p) == need.poles && close(current(p), need.current);
            ok.then_some(u32::from(!p.mounting.starts_with("Busbar 40")))
        }
        Role::Breaker => {
            let breaker = kinds(p, &[FnKind::Breaker1, FnKind::Breaker2, FnKind::Breaker3, FnKind::Breaker4]) > 0;
            if !breaker || is_selective(p) || !on_rail || poles(p) != need.poles || !close(current(p), need.current) {
                return None;
            }
            // A stated breaking capacity below the short-circuit current; none stated: not checked.
            let breaking = breaking_capacity(p);
            if breaking.is_some_and(|b| b + 1e-3 < need.ik) {
                return None;
            }
            match (characteristic(p), need.characteristics.is_empty()) {
                (_, true) => Some(0),
                (Some(c), false) => need.characteristics.iter().position(|x| *x == c).map(|i| i as u32),
                (None, false) => None,
            }
        }
        Role::ResidualCurrent => {
            if kinds(p, &[FnKind::ResidualCurrent]) == 0 || poles(p) != need.poles || current(p) + 0.01 < need.current {
                return None;
            }
            let residual = p.tech_value("Rated residual current").and_then(number).unwrap_or(0.0);
            let kind = p.tech_value("Type").and_then(|t| t.trim().chars().next()).map(|c| c.to_ascii_uppercase()).unwrap_or('A');
            if !close(residual, need.residual) || (kind != need.kind && !(need.kind == 'A' && kind == 'B')) {
                return None;
            }
            // The smallest rating, a type B only where no type A is.
            Some((current(p) - need.current).round() as u32 + if kind == need.kind { 0 } else { 1000 })
        }
        Role::Surge => {
            let n = kinds(p, &[FnKind::SurgeProtection]) as u32;
            let kind = p.tech_value("Type").unwrap_or_default();
            let lightning = kind.contains('1');
            let pv = p.tech_value("Max. PV voltage").is_some();
            if n < need.poles || pv || (need.lightning && !lightning) {
                return None;
            }
            // Fewest poles; an arrester of type 3 too is fine.
            Some((n - need.poles) * 10 + u32::from(lightning && !need.lightning))
        }
        Role::MainSwitch => {
            let ok = kinds(p, &[FnKind::Disconnector3]) > 0 && on_rail && poles(p) == need.poles && current(p) + 0.01 >= need.current;
            ok.then(|| (current(p) - need.current).round() as u32)
        }
    }
}

/// The part of manufacturer `manufacturer` (any for an empty one) that fills a need
/// best: the lowest rank, then the lowest price, then the number.
pub fn best<'a>(parts: impl IntoIterator<Item = &'a Part>, manufacturer: &str, need: &Need) -> Option<&'a Part> {
    parts
        .into_iter()
        .filter(|p| manufacturer.is_empty() || p.manufacturer.eq_ignore_ascii_case(manufacturer))
        .filter(|p| !p.accessory)
        .filter_map(|p| fills(p, need).map(|r| (r, p)))
        .min_by(|(ra, a), (rb, b)| ra.cmp(rb).then(a.price.total_cmp(&b.price)).then_with(|| crate::natural_cmp(&a.number, &b.number)))
        .map(|(_, p)| p)
}

/// The manufacturers with at least one part for the role.
pub fn manufacturers_for<'a>(parts: impl IntoIterator<Item = &'a Part>, role: Role) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for p in parts {
        let fits = match role {
            Role::MainBreaker => is_selective(p),
            Role::Breaker => kinds(p, &[FnKind::Breaker1, FnKind::Breaker3]) > 0 && !is_selective(p),
            Role::ResidualCurrent => kinds(p, &[FnKind::ResidualCurrent]) > 0,
            Role::Surge => kinds(p, &[FnKind::SurgeProtection]) >= 3 && p.tech_value("Max. PV voltage").is_none(),
            Role::MainSwitch => kinds(p, &[FnKind::Disconnector3]) > 0,
        };
        if fits && !p.manufacturer.is_empty() && !out.iter().any(|m| m.eq_ignore_ascii_case(&p.manufacturer)) {
            out.push(p.manufacturer.clone());
        }
    }
    out.sort_by(|a, b| crate::natural_cmp(a, b));
    out
}

#[cfg(test)]
mod tests;
