//! Data of `crate::plc_hw` that the project file holds (see `docs/architecture.md`).

use super::devdesc::{BusKind, DeviceDescription};

use serde::{Deserialize, Serialize};
use openecraft_i18n::{tr, tr_fmt};

/// A channel identity shared by representations with the same full device tag.
#[derive(Clone,Debug,Default,PartialEq,Eq,Serialize,Deserialize)]
#[serde(default)]
pub struct ChannelBinding {
    pub group:String,
    /// Prefer the electrical representation for physical targets and navigation.
    pub primary:bool,
    /// Card-relative hardware channel number, independent of the drawn view's order.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub index:Option<u16>,
}

pub mod bindings;

fn is_zero(n: &u64) -> bool {
    *n == 0
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Hardware {
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub stations: Vec<Station>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub networks: Vec<BusSystem>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub connections: Vec<BusConnection>,
    /// Imported device descriptions (GSDML, ESI, AutomationML).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub descriptions: Vec<DeviceDescription>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct BusSystem {
    /// Hidden ID, which stations and connections refer to (roadmap 2.30 PR 1).
    #[serde(skip_serializing_if = "is_zero")]
    pub id: u64,
    pub name: String,
    pub kind: BusKind,
    /// First address of the subnet, e.g. 192.168.0.0.
    pub subnet: String,
}

/// A PLC, remote I/O station or other device on a bus. Its modules are the PLC cards
/// whose `station` is the station's name.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Station {
    pub name: String,
    pub kind: StationKind,
    /// Device tag of the CPU / bus coupler / drive.
    pub tag: super::device_ref::DeviceText,
    /// Device description of the head (CPU, coupler).
    pub device: String,
    pub scheme: Scheme,
    /// Hidden ID of the bus system the station is connected to (0: none).
    #[serde(skip_serializing_if = "is_zero")]
    pub bus: u64,
    /// The bus system by name, as older files hold it: resolved to `bus` on load, kept
    /// only when no bus system has that name.
    #[serde(rename = "network", skip_serializing_if = "String::is_empty")]
    pub network_name: String,
    /// IP address or bus address.
    pub address: String,
    pub device_number: u32,
    /// Remote I/O: name of the controlling station.
    pub controller: String,
    pub comment: String,
}

/// Address format of a PLC type.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Scheme {
    /// `I0.0` / `Q0.0` (STEP 7, TIA Portal).
    #[default]
    Siemens,
    /// `%IX0.0` / `%QX0.0` (IEC 61131-3: CODESYS, TwinCAT).
    Iec,
    /// `Local:1:I.Data.0` (Studio 5000, per slot).
    Rockwell,
}

/// A bit address in any scheme. Rockwell addresses count from the module (`slot`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Address {
    pub input: bool,
    pub byte: u32,
    pub bit: u32,
    pub slot: Option<u32>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum StationKind {
    /// PLC with CPU: owns an address space.
    #[default]
    Controller,
    /// Remote I/O: its addresses are in the address space of its controller.
    IoDevice,
    Drive,
    Hmi,
    Other,
}

/// Network cable between two ports.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct BusConnection {
    /// Hidden ID of the bus system (0: none).
    #[serde(skip_serializing_if = "is_zero")]
    pub bus: u64,
    /// The bus system by name, as older files hold it (see [`Station::network_name`]).
    #[serde(rename = "network", skip_serializing_if = "String::is_empty")]
    pub network_name: String,
    pub a: PortRef,
    pub b: PortRef,
    /// Cable tag (cables of the project), bound to the cable by id.
    pub cable: super::device_ref::CableText,
}

/// One end of a bus connection: a port of a station.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(default)]
pub struct PortRef {
    pub station: String,
    pub port: String,
}

impl Scheme {
    /// Address of channel `n` (counted from the start byte; Rockwell: from 0 in the slot).
    pub fn format(self, input: bool, start_byte: u32, n: u32, slot: u32) -> String {
        let (byte, bit) = (start_byte + n / 8, n % 8);
        match (self, input) {
            (Scheme::Siemens, true) => format!("I{byte}.{bit}"),
            (Scheme::Siemens, false) => format!("Q{byte}.{bit}"),
            (Scheme::Iec, true) => format!("%IX{byte}.{bit}"),
            (Scheme::Iec, false) => format!("%QX{byte}.{bit}"),
            (Scheme::Rockwell, true) => format!("Local:{slot}:I.Data.{n}"),
            (Scheme::Rockwell, false) => format!("Local:{slot}:O.Data.{n}"),
        }
    }

    /// Word address of analog channel `n` at `byte` (Rockwell: channel `n` of the slot).
    pub fn format_word(self, input: bool, byte: u32, n: u32, slot: u32) -> String {
        match (self, input) {
            (Scheme::Siemens, true) => format!("IW{byte}"),
            (Scheme::Siemens, false) => format!("QW{byte}"),
            (Scheme::Iec, true) => format!("%IW{byte}"),
            (Scheme::Iec, false) => format!("%QW{byte}"),
            (Scheme::Rockwell, true) => format!("Local:{slot}:I.Ch{n}Data"),
            (Scheme::Rockwell, false) => format!("Local:{slot}:O.Ch{n}Data"),
        }
    }
}

/// Word address of an analog point: prefix (`IW`, `%QW`, `AIW`, `AID`, `PIW`) and byte.
pub fn parse_word_address(addr: &str) -> Option<(String, u32)> {
    let a = addr.trim();
    let body = a.strip_prefix('%').unwrap_or(a);
    let letters = body.chars().take_while(char::is_ascii_alphabetic).count();
    let digits = &body[letters..];
    let size = body[..letters].chars().last()?.to_ascii_uppercase();
    if letters < 2 || !matches!(size, 'B' | 'W' | 'D' | 'L') || digits.is_empty() || !digits.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    Some((a[..a.len() - digits.len()].to_string(), digits.parse().ok()?))
}

/// Bytes of a word address by the size letter of its prefix (`IB` 1, `IW` 2, `ID` 4,
/// `IL` 8).
pub fn word_width(prefix: &str) -> u32 {
    match prefix.chars().last().map(|c| c.to_ascii_uppercase()) {
        Some('B') => 1,
        Some('D') => 4,
        Some('L') => 8,
        _ => 2,
    }
}

pub fn card_address(prj: &super::Project, card: &str, input: bool, n: u32) -> String {
    let data = prj.plc_cards.get(card).cloned().unwrap_or_default();
    let start = if input { data.start_byte } else { data.output_byte.unwrap_or(data.start_byte) };
    prj.plc.stations.iter().find(|s| s.name == data.station).map(|s| s.scheme).unwrap_or_default().format(
        input,
        start,
        n,
        data.slot.trim().parse().unwrap_or(0),
    )
}

/// Address of analog channel `n` of a card: words from its start byte, or with the
/// prefix of addresses the card already has (`AIW0`, `AIW2`; `AID0`, `AID4`).
pub fn card_word_address(prj: &super::Project, card: &str, input: bool, n: u32, prefix: Option<&str>) -> String {
    let data = prj.plc_cards.get(card).cloned().unwrap_or_default();
    let start = if input { data.start_byte } else { data.output_byte.unwrap_or(data.start_byte) };
    let scheme = prj.plc.stations.iter().find(|s| s.name == data.station).map(|s| s.scheme).unwrap_or_default();
    match prefix.filter(|_| scheme != Scheme::Rockwell) {
        Some(prefix) => format!("{prefix}{}", start + n * word_width(prefix)),
        None => scheme.format_word(input, start + 2 * n, n, data.slot.trim().parse().unwrap_or(0)),
    }
}

impl crate::symbols::PlcChannel {
    pub fn address_for(&self, prj: &super::Project, card: &str) -> String {
        if self.address.is_empty() && self.analog.is_some() {
            card_word_address(prj, card, self.input, u32::from(self.index), None)
        } else if self.address.is_empty() {
            card_address(prj, card, self.input, u32::from(self.index))
        } else {
            self.address.clone()
        }
    }
}

impl Hardware {
    pub fn is_empty(&self) -> bool {
        self == &Hardware::default()
    }

    pub fn station(&self, name: &str) -> Option<&Station> {
        self.stations.iter().find(|s| s.name == name)
    }

    pub fn network(&self, name: &str) -> Option<&BusSystem> {
        self.networks.iter().find(|n| n.name == name)
    }

    /// The bus system of a hidden ID (0: none).
    pub fn bus(&self, id: u64) -> Option<&BusSystem> {
        self.networks.iter().find(|n| id != 0 && n.id == id)
    }

    /// The name of a bus system by its ID, empty for none.
    pub fn bus_name(&self, id: u64) -> &str {
        self.bus(id).map_or("", |n| n.name.as_str())
    }

    /// The ID of the bus system `name`, 0 for none.
    pub fn bus_id(&self, name: &str) -> u64 {
        self.network(name).map_or(0, |n| n.id)
    }

    /// Resolves the bus systems that older files name to their IDs ([`Station::network_name`]);
    /// `id` gives the ID of a name, a name without one stays.
    pub fn resolve_bus_names(&mut self, id: impl Fn(&str) -> Option<u64>) {
        let refs = self.stations.iter_mut().map(|s| (&mut s.bus, &mut s.network_name));
        for (bus, name) in refs.chain(self.connections.iter_mut().map(|c| (&mut c.bus, &mut c.network_name))) {
            if let Some(i) = (!name.is_empty()).then(|| id(name)).flatten() {
                *bus = i;
                name.clear();
            }
        }
    }

    /// Resolves the names of [`Station::network_name`] to the bus systems of this hardware that
    /// have them now (one made or renamed after the name was read).
    pub fn resolve_own_names(&mut self) {
        let ids: std::collections::BTreeMap<String, u64> = self.networks.iter().filter(|n| n.id != 0).map(|n| (n.name.clone(), n.id)).collect();
        self.resolve_bus_names(|name| ids.get(name).copied());
    }

    /// This hardware with its bus systems referred to by name and without IDs, as another project
    /// takes it: what [`Hardware::resolve_own_names`] turns back into IDs.
    pub fn by_name(&self) -> Hardware {
        let mut hw = self.clone();
        let names: std::collections::BTreeMap<u64, String> = hw.networks.iter().filter(|n| n.id != 0).map(|n| (n.id, n.name.clone())).collect();
        let refs = hw.stations.iter_mut().map(|s| (&mut s.bus, &mut s.network_name));
        for (bus, name) in refs.chain(hw.connections.iter_mut().map(|c| (&mut c.bus, &mut c.network_name))) {
            if let Some(n) = names.get(bus) {
                *name = n.clone();
            }
            *bus = 0;
        }
        hw.networks.iter_mut().for_each(|n| n.id = 0);
        hw
    }

    /// Adds or replaces descriptions by id. Returns the number of new ones.
    pub fn add_descriptions(&mut self, list: Vec<DeviceDescription>) -> usize {
        let mut n = 0;
        for d in list {
            match self.descriptions.iter_mut().find(|x| x.id == d.id) {
                Some(x) => *x = d,
                None => {
                    self.descriptions.push(d);
                    n += 1;
                }
            }
        }
        n
    }
}

impl Hardware {
    /// Removes a bus system with its connections.
    pub fn remove_network(&mut self, name: &str) {
        let id = self.bus_id(name);
        self.networks.retain(|n| n.name != name);
        if id == 0 {
            return;
        }
        self.connections.retain(|c| c.bus != id);
        for st in self.stations.iter_mut().filter(|s| s.bus == id) {
            st.bus = 0;
        }
    }

    /// Connects two ports; replaces connections already on them.
    pub fn connect(&mut self, a: PortRef, b: PortRef, cable: &str) -> Result<(), String> {
        for p in [&a, &b] {
            if self.station(&p.station).is_none() {
                return Err(tr_fmt!("No station {}", p.station));
            }
        }
        if a == b {
            return Err(tr("A port cannot be connected to itself").into());
        }
        let net = |name: &str| self.station(name).map_or(0, |s| s.bus);
        let bus = if net(&a.station) == 0 { net(&b.station) } else { net(&a.station) };
        self.connections.retain(|c| !((c.a == a && c.b == b) || (c.a == b && c.b == a)));
        // A full port gives up its oldest cable.
        let limit = self.bus(bus).map(|n| n.kind.cables_per_port()).unwrap_or(1);
        for p in [&a, &b] {
            while self.connections.iter().filter(|c| c.a == *p || c.b == *p).count() >= limit {
                let i = self.connections.iter().position(|c| c.a == *p || c.b == *p).unwrap();
                self.connections.remove(i);
            }
        }
        self.connections.push(BusConnection { bus, a, b, cable: cable.into(), ..Default::default() });
        Ok(())
    }
}

impl std::fmt::Display for PortRef {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}:{}", self.station, self.port)
    }
}

impl PortRef {
    pub fn new(station: &str, port: &str) -> PortRef {
        PortRef { station: station.into(), port: port.into() }
    }
}

impl StationKind {
    pub const ALL: [StationKind; 5] = [StationKind::Controller, StationKind::IoDevice, StationKind::Drive, StationKind::Hmi, StationKind::Other];

    pub fn title(self) -> &'static str {
        match self {
            StationKind::Controller => tr("Controller"),
            StationKind::IoDevice => tr("Remote I/O"),
            StationKind::Drive => tr("Drive"),
            StationKind::Hmi => tr("HMI"),
            StationKind::Other => tr("Other bus device"),
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            StationKind::Controller => "controller",
            StationKind::IoDevice => "io_device",
            StationKind::Drive => "drive",
            StationKind::Hmi => "hmi",
            StationKind::Other => "other",
        }
    }

    pub fn parse(s: &str) -> Option<StationKind> {
        StationKind::ALL.into_iter().find(|k| k.key().eq_ignore_ascii_case(s.trim()))
    }
}

impl Scheme {
    pub const ALL: [Scheme; 3] = [Scheme::Siemens, Scheme::Iec, Scheme::Rockwell];

    pub fn title(self) -> &'static str {
        match self {
            Scheme::Siemens => tr("Siemens (I0.0 / Q0.0)"),
            Scheme::Iec => tr("IEC 61131-3 (%IX0.0 / %QX0.0)"),
            Scheme::Rockwell => tr("Rockwell (Local:1:I.Data.0)"),
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            Scheme::Siemens => "siemens",
            Scheme::Iec => "iec",
            Scheme::Rockwell => "rockwell",
        }
    }

    pub fn parse(s: &str) -> Option<Scheme> {
        Scheme::ALL.into_iter().find(|k| k.key().eq_ignore_ascii_case(s.trim()))
    }
}
