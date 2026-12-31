//! Enclosure climate (IEC/TR 60890, DIN VDE 0660-507): power loss of the devices in
//! an enclosure, the effective surface by installation type, the temperature rise
//! and the fan, heat exchanger (sealed enclosures) or cooling unit needed to keep the
//! inside temperature, with the air flow corrected for the altitude; the heater keeps
//! the lowest inside temperature and the dew point of the ambient air. Power losses
//! come from the property `device.power_loss`: set at the device, otherwise the sum of
//! its parts (mounting data or tech data `Power loss: 7.5 W`), the one of a terminal
//! part for each terminal. The devices of an enclosure are not all switched on at once: a
//! simultaneity factor of the enclosure or of the single device reduces their loss here, never in
//! the temperature-rise verification ([`rise`]). An open mounting
//! assembly has no walls and no inside air: its devices give off their heat to the
//! room air, so it needs neither cooling nor heating.

use openecraft_i18n::tr_fmt;
use crate::model::Project;
use crate::panel::{part_by_number, Enclosure, ItemKind};
use crate::parts::Part;
use crate::properties::{self, Object, Origin};
use crate::strips;
use std::borrow::Cow;
pub mod rise;
pub use crate::model::climate::{Climate, Installation, Material};

/// Air flow factor of filter fans at sea level (m³·K/(W·h)).
const FAN_FACTOR: f32 = 3.1;
/// Fans and heat exchangers need at least this difference between inside and
/// ambient temperature (K).
const FAN_MIN_DIFFERENCE: f32 = 5.0;

/// Density of the air at an altitude relative to sea level (ISA troposphere).
pub fn air_density(altitude: f32) -> f32 {
    (1.0 - 2.25577e-5 * altitude.max(0.0)).max(0.1).powf(4.2559)
}

/// Dew point of air at a temperature (°C) and relative humidity (%), Magnus formula
/// (17.62, 243.12 °C).
pub fn dew_point(t: f32, humidity: f32) -> f32 {
    let (a, b) = (17.62, 243.12);
    let g = (humidity.clamp(1.0, 100.0) / 100.0).ln() + a * t / (b + t);
    b * g / (a - g)
}

/// What keeps the enclosure below its highest inside temperature.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Cooling {
    /// Natural convection through the walls is enough.
    None,
    /// Filter fan with this air flow (m³/h).
    Fan(f32),
    /// Air/air heat exchanger with this specific output (W/K).
    HeatExchanger(f32),
    /// Cooling unit with this useful cooling output (W).
    CoolingUnit(f32),
}

const POWER_LOSS: &str = "device.power_loss";
const SIMULTANEITY: &str = "device.simultaneity_factor";

/// Result of the climate calculation of an enclosure.
#[derive(Clone, Debug, PartialEq)]
pub struct ClimateResult {
    /// Effective surface (m²).
    pub surface: f32,
    /// Power loss of the devices with their simultaneity factors plus the extra loss (W).
    pub loss: f32,
    /// The same with all devices switched on at once (W).
    pub whole_loss: f32,
    /// Devices whose simultaneity factor is no number from 0 to 1, with that value: they count with their whole loss.
    pub bad_factors: Vec<(String, String)>,
    /// Devices with parts but without power loss data.
    pub without_data: Vec<String>,
    /// Inside temperature without cooling at the highest ambient temperature (°C).
    pub inside: f32,
    pub cooling: Cooling,
    /// Heater output to keep the lowest inside temperature and the dew point, devices
    /// switched off (W).
    pub heating: f32,
    /// Dew point of the ambient air (°C), when the humidity is given.
    pub dew_point: Option<f32>,
    /// Open mounting assembly: no enclosure, the inside is the room air.
    pub open: bool,
}

/// Power loss of a device (W) and where it comes from: set for the device, its parts or a default; `None`
/// without data.
pub fn device_loss(prj: &Project, tag: &str) -> Option<(f32, Origin)> {
    let (value, origin) = properties::get_origin(prj, &Object::Device(tag.into()), POWER_LOSS);
    let loss = value.parse::<f32>().ok().filter(|l| l.is_finite())?;
    Some((loss.max(0.0), origin))
}

/// The power loss set for the device itself (W), not one of its parts or a default.
pub fn own_loss(prj: &Project, tag: &str) -> Option<f32> {
    properties::stored(prj, &Object::Device(tag.into()), POWER_LOSS)?;
    device_loss(prj, tag).filter(|(_, origin)| *origin == Origin::Stored).map(|(l, _)| l)
}

/// Share of its power loss a device in an enclosure gives off while the others do: its own factor, otherwise the one
/// of the enclosure. The value itself when it is no number from 0 to 1.
pub fn simultaneity(prj: &Project, e: &Enclosure, tag: &str) -> Result<f32, String> {
    let value = properties::get(prj, &Object::Device(tag.into()), SIMULTANEITY);
    if value.trim().is_empty() {
        let f = e.climate.simultaneity;
        return Ok(if f > 0.0 && f <= 1.0 { f } else { 1.0 });
    }
    value.trim().parse().ok().filter(|f| (0.0..=1.0).contains(f)).ok_or(value)
}

/// Keeps the symbols of the devices for a list of [`device_loss`] when a function definition has a default, which
/// each device looks for at its symbol.
pub(crate) fn keep_symbols(prj: &Project) -> Option<properties::KeptDeviceSymbols<'_>> {
    prj.property_db.functions.iter().any(|f| f.defaults.contains_key(POWER_LOSS) || f.defaults.contains_key(SIMULTANEITY)).then(|| properties::keep_device_symbols(prj))
}

/// Power loss of a device in one enclosure.
pub(crate) struct PlacedLoss<'a> {
    pub tag: &'a str,
    /// With the device switched on; `None` without data.
    pub loss: Option<(f32, Origin)>,
    /// [`simultaneity`]
    pub simultaneity: Result<f32, String>,
    /// Its parts in the enclosure and how many of each.
    pub parts: Vec<(Cow<'a, Part>, f32)>,
}

impl PlacedLoss<'_> {
    /// The loss it adds to the heat of the enclosure, with its simultaneity factor (whole without a valid one).
    pub fn reduced(&self) -> Option<f32> {
        self.loss.map(|(l, _)| l * self.simultaneity.as_ref().copied().unwrap_or(1.0))
    }
}

/// The devices placed in an enclosure with their power loss there, which every calculation of its heat uses. A device
/// placed several times counts once, a terminal strip with the terminals it has in the enclosure ([`strips::parts_in`]).
pub(crate) fn placed_losses<'a>(prj: &'a Project, e: &'a Enclosure) -> Vec<PlacedLoss<'a>> {
    let _kept = keep_symbols(prj);
    let mut seen = std::collections::BTreeSet::new();
    let mut devices: Vec<PlacedLoss<'a>> = e
        .items
        .iter()
        .filter(|i| i.kind == ItemKind::Device && !i.tag.is_empty() && seen.insert(i.tag.as_str()))
        .map(|i| {
            let tag = i.tag.as_str();
            let refs = prj.devices.get(tag).map_or(&[][..], |d| d.parts.as_slice());
            let parts = refs.iter().filter_map(|r| Some((part_by_number(prj, &r.number)?, r.quantity() as f32))).collect();
            PlacedLoss { tag, loss: device_loss(prj, tag), simultaneity: simultaneity(prj, e, tag), parts }
        })
        .collect();
    // A strip is laid out only for a loss to share: that reads the pages, once for all strips of the enclosure.
    let mut tags = std::collections::BTreeSet::new();
    for d in &devices {
        if d.loss.is_some_and(|(l, _)| l > 0.0) && d.parts.iter().any(|(p, _)| strips::is_terminal_part(p)) {
            tags.insert(d.tag);
        }
    }
    if tags.is_empty() {
        return devices;
    }
    let _strips = strips::keep_strips(prj, &tags);
    for d in &mut devices {
        let Some((l, origin)) = d.loss.filter(|_| tags.contains(d.tag) && strips::counts_terminals(prj, d.tag)) else { continue };
        let (here, share) = strips::parts_in(prj, e, d.tag);
        d.parts = here.iter().filter_map(|(n, q)| Some((part_by_number(prj, n)?, *q))).collect();
        let loss: f32 = if origin == Origin::Part { d.parts.iter().map(|(p, n)| p.power_loss().unwrap_or(0.0) * n).sum() } else { l * share };
        d.loss = Some((loss, origin));
    }
    devices
}

/// Power loss of the devices placed in an enclosure with their simultaneity factors and the devices that have parts
/// without power loss data.
pub fn enclosure_loss(prj: &Project, e: &Enclosure) -> (f32, Vec<String>) {
    let devices = placed_losses(prj, e);
    (reduced_loss(&devices), without_loss(prj, &devices))
}

fn reduced_loss(devices: &[PlacedLoss]) -> f32 {
    devices.iter().filter_map(PlacedLoss::reduced).sum()
}

fn without_loss(prj: &Project, devices: &[PlacedLoss]) -> Vec<String> {
    let has_parts = |tag: &str| prj.devices.get(tag).is_some_and(|d| !d.parts.is_empty());
    devices.iter().filter(|d| d.loss.is_none() && has_parts(d.tag)).map(|d| d.tag.to_string()).collect()
}

/// Effective surface of an enclosure (m²).
fn surface(e: &Enclosure) -> f32 {
    e.climate.installation.surface(e.width / 1000.0, e.height / 1000.0, e.depth / 1000.0).max(0.01)
}

/// How much a power loss (W) warms the inside of an enclosure through its walls alone, K.
pub(crate) fn rise_without_cooling(e: &Enclosure, loss: f32) -> f32 {
    loss / (e.climate.material.k() * surface(e))
}

/// Climate calculation of an enclosure.
pub fn calculate(prj: &Project, e: &Enclosure) -> ClimateResult {
    let c = &e.climate;
    let devices = placed_losses(prj, e);
    let extra = c.extra_loss.max(0.0);
    let loss = reduced_loss(&devices) + extra;
    let whole_loss = devices.iter().filter_map(|d| d.loss).map(|(l, _)| l).sum::<f32>() + extra;
    let bad_factors = devices.iter().filter_map(|d| Some((d.tag.to_string(), d.simultaneity.clone().err()?))).collect();
    let without_data = without_loss(prj, &devices);
    let dew_point = (c.humidity > 0.0).then(|| dew_point(c.ambient_max, c.humidity));
    if e.is_assembly() {
        return ClimateResult { surface: 0.0, loss, whole_loss, bad_factors, without_data, inside: c.ambient_max, cooling: Cooling::None, heating: 0.0, dew_point, open: true };
    }
    let surface = surface(e);
    let ka = c.material.k() * surface;
    let inside = c.ambient_max + rise_without_cooling(e, loss);
    // Heat that the walls cannot give off at the highest inside temperature.
    let excess = loss - ka * (c.inside_max - c.ambient_max);
    let difference = c.inside_max - c.ambient_max;
    let cooling = if excess <= 0.0 {
        Cooling::None
    } else if difference >= FAN_MIN_DIFFERENCE && c.sealed {
        Cooling::HeatExchanger(excess / difference)
    } else if difference >= FAN_MIN_DIFFERENCE {
        Cooling::Fan(FAN_FACTOR / air_density(c.altitude) * excess / difference)
    } else {
        Cooling::CoolingUnit(excess)
    };
    // Moist air must not condense when the devices are off at the lowest ambient
    // temperature: the heater keeps the inside above its dew point.
    let lowest = dew_point.map_or(c.inside_min, |d| d.max(c.inside_min));
    let heating = (ka * (lowest - c.ambient_min)).max(0.0);
    ClimateResult { surface, loss, whole_loss, bad_factors, without_data, inside, cooling, heating, dew_point, open: false }
}

impl Cooling {
    /// "–", "filter fan 120 m³/h", "heat exchanger 25 W/K", "cooling unit 450 W".
    pub fn text(self) -> String {
        match self {
            Cooling::None => "–".into(),
            Cooling::Fan(v) => tr_fmt!("filter fan {} m³/h", format!("{v:.0}")),
            Cooling::HeatExchanger(q) => tr_fmt!("heat exchanger {} W/K", format!("{q:.1}")),
            Cooling::CoolingUnit(q) => tr_fmt!("cooling unit {} W", format!("{q:.0}")),
        }
    }
}
