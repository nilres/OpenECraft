//! AutomationML (CAEX 2.15) exchange of the PLC hardware configuration with PLC
//! programming systems (TIA Portal, …), structured after the AutomationML application
//! recommendation "Automation Project Configuration" (AR APC): devices with racks and
//! device items (position number, order number, I/O addresses), subnets with the
//! node and port links, and tag tables.

use crate::model::*;
use crate::netlist::Netlist;
use crate::plc::marks;
use crate::plc_hw::{self, BusKind, BusPort, BusSystem, DescPort, DeviceDescription, ModuleKind, PortNet, PortRef, Scheme, Station, StationKind};
use crate::xml::{self, Element, Writer};
use crate::translation::{normalize_code, Languages};
use openecraft_core::issue::{Issue, Severity};
use openecraft_core::interchange::{Action, FieldChange, Kind, Matched, Proposal, Row};
use openecraft_i18n::tr_fmt;
use std::collections::{BTreeMap, BTreeSet, HashMap};

/// The system of the foreign keys of AutomationML: the IDs of the elements of the file.
pub const SYSTEM: &str = "automationml";

const ROLES: &str = "AutomationProjectConfigurationRoleClassLib";
const INTERFACES: &str = "AutomationProjectConfigurationInterfaceClassLib";

/// The `DeviceKind` of a device that has bus ports and is no station.
const BUS_DEVICE: &str = "BusDevice";
/// The name of the port interface in the element of such a bus port.
const PORT: &str = "Port";

/// The object an ID of this project's own export names ([`Project::guid`]).
fn own(prj: &Project, id: &str) -> Option<u64> {
    openecraft_core::objectid::object_of_guid(&prj.info.id, id)
}

/// Deterministic GUID formatted id from a path.
fn guid(path: &str) -> String {
    let hash = |seed: u64| path.bytes().fold(seed, |h, b| (h ^ b as u64).wrapping_mul(0x100000001b3));
    let (a, b) = (hash(0xcbf29ce484222325), hash(0x84222325cbf29ce4));
    format!("{:08x}-{:04x}-{:04x}-{:04x}-{:012x}", a >> 32, (a >> 16) & 0xffff, a & 0xffff, b >> 48, b & 0xffff_ffff_ffff)
}

fn attribute(w: &mut Writer, name: &str, ty: &str, value: &str) {
    w.open("Attribute", &[("Name", name), ("AttributeDataType", ty)]);
    w.text("Value", &[], value);
    w.close("Attribute");
}

fn role(w: &mut Writer, class: &str) {
    w.empty("RoleRequirements", &[("RefBaseRoleClassPath", &format!("{ROLES}/{class}"))]);
}

/// The name of the child attribute with a text in one language is this and the code (AutomationML best practice
/// "Multilingual expressions").
const LANGUAGE: &str = "aml-lang=";

/// A language code as a file has it: the region in upper case (`de-DE`).
fn language_tag(code: &str) -> String {
    let part = |(i, p): (usize, &str)| if i > 0 && p.len() == 2 { p.to_ascii_uppercase() } else { p.to_string() };
    code.split('-').enumerate().map(part).collect::<Vec<_>>().join("-")
}

/// A text of the project as an attribute: in the language `main`, and in each language there is a translation for as
/// a child attribute. `prefix` stands before it in all of them.
fn text_attribute(w: &mut Writer, name: &str, languages: &Languages, main: &str, prefix: &str, text: &str) {
    let full = |t: &str| format!("{prefix} {t}").trim().to_string();
    let translated: Vec<(&String, String)> = languages.targets.iter().map(|l| (l, languages.translate(text, l))).filter(|(_, t)| t != text).collect();
    w.open("Attribute", &[("Name", name), ("AttributeDataType", "xs:string")]);
    w.text("Value", &[], &full(&languages.translate(text, main)));
    if !translated.is_empty() {
        for (code, t) in std::iter::once((&languages.source, text.to_string())).chain(translated) {
            attribute(w, &format!("{LANGUAGE}{}", language_tag(code)), "xs:string", &full(&t));
        }
    }
    w.close("Attribute");
}

fn export_tag(w: &mut Writer, station: &str, name: &str, point: &crate::plc::Point, languages: &Languages, main: &str) {
    w.open("InternalElement", &[("ID", &guid(&format!("{station}/tag/{name}"))), ("Name", name)]);
    let ty = point.analog_type.as_deref().unwrap_or("Bool");
    if !ty.is_empty() {
        attribute(w, "DataType", "xs:string", ty);
    }
    if point.analog_type.is_some() {
        attribute(w, "LocalChannel", "xs:string", &point.address);
    } else {
        attribute(w, "LogicalAddress", "xs:string", &format!("%{}", point.address.trim_start_matches('%')));
    }
    text_attribute(w, "Comment", languages, main, &point.card, &point.function_text);
    role(w, "Tag");
    w.close("InternalElement");
}

fn type_identifier(d: Option<&DeviceDescription>) -> Option<String> {
    d.map(|d| if d.order_number.is_empty() { &d.id } else { &d.order_number }).map(|o| format!("OrderNumber:{o}"))
}

fn subnet_type(kind: BusKind) -> &'static str {
    match kind {
        BusKind::ProfibusDp => "PROFIBUS",
        BusKind::EtherCat => "EtherCAT",
        BusKind::CanOpen => "CANopen",
        k if k.ethernet() => "Ethernet",
        k => k.title(),
    }
}

/// The network data of a station or bus port, what is set of it; the attributes are OpenECraft's own.
fn net_attributes(w: &mut Writer, net: &PortNet) {
    for (name, text) in [("SubnetMask", &net.subnet_mask), ("InterfaceName", &net.interface), ("LogicalNetwork", &net.logical_network)] {
        if !text.is_empty() {
            attribute(w, name, "xs:string", text);
        }
    }
    if !net.is_empty() {
        attribute(w, "Master", "xs:boolean", if net.master { "true" } else { "false" });
    }
}

/// The ID of the element of a bus port of the device `tag`, which is no station.
fn bus_port_id(tag: &str, port: &str) -> String {
    guid(&format!("device/{tag}/{port}"))
}

/// The devices on a bus that are no stations, with their bus ports.
fn export_bus_devices(w: &mut Writer, ports: &[BusPort]) {
    let devices: BTreeSet<&str> = ports.iter().map(|p| p.device.as_str()).collect();
    for tag in devices {
        w.open("InternalElement", &[("ID", &guid(&format!("device/{tag}"))), ("Name", tag)]);
        attribute(w, "DeviceKind", "xs:string", BUS_DEVICE);
        attribute(w, "DeviceTag", "xs:string", tag);
        for p in ports.iter().filter(|p| p.device == tag) {
            let id = bus_port_id(tag, &p.name);
            w.open("InternalElement", &[("ID", &id), ("Name", &p.name)]);
            attribute(w, "BusSystem", "xs:string", p.kind.key());
            if !p.address.is_empty() {
                attribute(w, "NetworkAddress", "xs:string", &p.address);
            }
            net_attributes(w, &p.net);
            w.empty("ExternalInterface", &[("ID", &guid(&format!("{id}/node"))), ("Name", "Node"), ("RefBaseClassPath", &format!("{INTERFACES}/LogicalEndPoint"))]);
            w.empty("ExternalInterface", &[("ID", &guid(&format!("{id}/port"))), ("Name", PORT), ("RefBaseClassPath", &format!("{INTERFACES}/CommunicationPortInterface"))]);
            role(w, "DeviceItem");
            w.close("InternalElement");
        }
        role(w, "Device");
        w.close("InternalElement");
    }
}

/// Exports a bus system: the nodes on it and the connections between their ports.
fn export_subnet(w: &mut Writer, hw: &plc_hw::Hardware, net: &BusSystem) {
    w.open("InternalElement", &[("ID", &guid(&format!("subnet/{}", net.name))), ("Name", &net.name)]);
    attribute(w, "Type", "xs:string", subnet_type(net.kind));
    attribute(w, "BusSystem", "xs:string", net.kind.key());
    if !net.subnet.is_empty() {
        attribute(w, "SubnetAddress", "xs:string", &net.subnet);
    }
    w.empty("ExternalInterface", &[("ID", &guid(&format!("subnet/{}/node", net.name))), ("Name", "Node"), ("RefBaseClassPath", &format!("{INTERFACES}/LogicalEndPoint"))]);
    let subnet_node = format!("{}:Node", guid(&format!("subnet/{}", net.name)));
    let stations = hw.stations.iter().filter(|s| s.bus == net.id).map(|s| (s.name.clone(), interface_id(s)));
    let ports = hw.ports.iter().filter(|p| p.bus == net.id).map(|p| (p.text(), bus_port_id(&p.device, &p.name)));
    for (name, id) in stations.chain(ports) {
        w.empty("InternalLink", &[("Name", &format!("{} - {}", name, net.name)), ("RefPartnerSideA", &format!("{id}:Node")), ("RefPartnerSideB", &subnet_node)]);
    }
    let side = |p: &PortRef| match hw.device_port(p) {
        Some(d) => format!("{}:{PORT}", bus_port_id(&d.device, &d.name)),
        None => hw.station_by_id(p.station).map(|s| format!("{}:{}", interface_id(s), p.port)).unwrap_or_default(),
    };
    for (i, c) in hw.connections.iter().filter(|c| c.bus == net.id).enumerate() {
        let name = if c.cable.is_empty() { format!("Link_{}", i + 1) } else { c.cable.to_string() };
        w.empty("InternalLink", &[("Name", &name), ("RefPartnerSideA", &side(&c.a)), ("RefPartnerSideB", &side(&c.b))]);
    }
    role(w, "Subnet");
    w.close("InternalElement");
}

/// The ID of the element of the bus interface of a station.
fn interface_id(st: &Station) -> String {
    guid(&format!("{}/interface", st.name))
}

/// The versions of the application recommendation a file can name. What is written is part of each of them.
pub const VERSIONS: [&str; 4] = ["1.0.0", "1.1.0", "1.2.0", "1.3.0"];

/// What an export holds (roadmap F10.8).
#[derive(Clone, Debug, PartialEq)]
pub struct Options {
    /// Only the stations of this configuration project, with what is on their bus systems; empty: all.
    pub configuration: String,
    /// The version of the application recommendation the file names ([`VERSIONS`]).
    pub version: &'static str,
    /// The connections from port to port, not only which devices are on a bus system.
    pub port_links: bool,
    /// The language of the project the values of the function texts are in, beside those in all languages; empty: the
    /// source language.
    pub language: String,
}

impl Default for Options {
    fn default() -> Options {
        Options { configuration: String::new(), version: "1.2.0", port_links: true, language: String::new() }
    }
}

impl Options {
    /// The hardware the export holds.
    fn hardware(&self, prj: &Project) -> Result<plc_hw::Hardware, String> {
        let mut hw = prj.plc.clone();
        if !self.configuration.is_empty() {
            if !hw.configurations.iter().any(|c| c.name == self.configuration) {
                return Err(tr_fmt!("No configuration project {}", self.configuration));
            }
            hw.stations.retain(|s| prj.plc.station_configuration(s) == self.configuration);
            let used: BTreeSet<u64> = hw.stations.iter().map(|s| s.bus).collect();
            hw.networks.retain(|n| used.contains(&n.id));
            hw.ports.retain(|p| p.bus != 0 && used.contains(&p.bus));
            let ends: BTreeSet<(u64, u64)> = hw.stations.iter().map(|s| (s.id, 0)).chain(hw.ports.iter().map(|p| (0, p.id))).collect();
            let there = |p: &PortRef| ends.contains(&(if p.device_port == 0 { p.station } else { 0 }, p.device_port));
            hw.connections.retain(|c| there(&c.a) && there(&c.b));
        }
        if !self.port_links {
            hw.connections.clear();
        }
        Ok(hw)
    }
}

/// The language `code` of the project; empty: its source language.
fn project_language<'a>(languages: &'a Languages, code: &str) -> Result<&'a str, String> {
    if code.trim().is_empty() {
        return Ok(&languages.source);
    }
    same_language(languages, code).ok_or_else(|| tr_fmt!("The project has no language {}", code))
}

/// The language of the project `code` stands for: the same one, else the only one that differs in the region.
fn same_language<'a>(languages: &'a Languages, code: &str) -> Option<&'a str> {
    let code = normalize_code(code)?;
    let all = || std::iter::once(&languages.source).chain(&languages.targets);
    if let Some(l) = all().find(|l| **l == code) {
        return Some(l);
    }
    let primary = |c: &str| c.split('-').next().unwrap_or(c).to_string();
    let mut near = all().filter(|l| primary(l) == primary(&code));
    near.next().filter(|_| near.next().is_none()).map(String::as_str)
}

/// The names of the modules of a station in the file, by card: the card name, else the tag. The names on a rack have
/// to differ: one used again gets a number (`Inputs_1`, `Inputs_2`).
fn module_names(prj: &Project, modules: &[plc_hw::Module]) -> HashMap<String, String> {
    let name = |m: &plc_hw::Module| prj.plc_cards.get(&m.card).map(|c| c.description.trim()).filter(|d| !d.is_empty()).unwrap_or(&m.card).to_string();
    let mut taken: BTreeSet<(u32, String)> = BTreeSet::new();
    let mut uses: BTreeMap<(u32, String), usize> = BTreeMap::new();
    for m in modules {
        *uses.entry((m.rack, name(m))).or_default() += 1;
    }
    taken.extend(uses.iter().filter(|(_, n)| **n == 1).map(|(k, _)| k.clone()));
    let mut out = HashMap::new();
    for m in modules {
        let own = name(m);
        let shown = if uses[&(m.rack, own.clone())] == 1 { own } else { (1..).map(|i| format!("{own}_{i}")).find(|n| !taken.contains(&(m.rack, n.clone()))).unwrap_or(own) };
        taken.insert((m.rack, shown.clone()));
        out.insert(m.card.clone(), shown);
    }
    out
}

/// What another program may miss in a file exported with `options`: devices without a type designation, names of
/// modules used twice on a rack, points without a symbolic address or with one another point of the station has.
pub fn problems(prj: &Project, nl: &Netlist, options: &Options) -> Result<Vec<Issue>, String> {
    let hw = options.hardware(prj)?;
    let points = crate::plc::points(prj, nl);
    let mut v = Vec::new();
    for st in &hw.stations {
        if type_identifier(plc_hw::station_description(prj, st).as_ref()).is_none() {
            v.push(openecraft_core::issue!(Severity::Warning, None, "Station {} has no type designation: choose a device description or a part", st.name));
        }
        let modules = plc_hw::modules(prj, st.id);
        let mut names: BTreeMap<(u32, &str), Vec<&str>> = BTreeMap::new();
        for m in &modules {
            if type_identifier(m.description.as_ref()).is_none() {
                v.push(openecraft_core::issue!(Severity::Warning, None, "PLC card {} has no type designation: choose a device description or a part", m.card));
            }
            if let Some(name) = prj.plc_cards.get(&m.card).map(|c| c.description.trim()).filter(|d| !d.is_empty()) {
                names.entry((m.rack, name)).or_default().push(&m.card);
            }
        }
        for ((_, name), cards) in names.into_iter().filter(|(_, c)| c.len() > 1) {
            v.push(openecraft_core::issue!(Severity::Warning, None, "The PLC cards {} of station {} have the same name {}: the file numbers them", cards.join(", "), st.name, name));
        }
        let mut open: BTreeMap<&str, usize> = BTreeMap::new();
        let mut symbolic: BTreeMap<String, Vec<&crate::plc::Point>> = BTreeMap::new();
        for p in points.iter().filter(|p| p.direction.is_some() && !p.address.is_empty() && plc_hw::station_of(prj, &p.card).is_some_and(|s| s.id == st.id)) {
            match p.symbolic.trim() {
                "" => *open.entry(&p.card).or_default() += 1,
                name => symbolic.entry(name.to_lowercase()).or_default().push(p),
            }
        }
        for (card, n) in open {
            v.push(openecraft_core::issue!(Severity::Info, None, "PLC card {}: {} points without a symbolic address, the file names them after their function text or address", card, n));
        }
        for p in symbolic.values().filter(|p| p.len() > 1) {
            let addresses: Vec<&str> = p.iter().map(|p| p.address.as_str()).collect();
            v.push(openecraft_core::issue!(Severity::Error, Some((p[1].page, p[1].id)), "Symbolic address {} used by {} points: {}", p[0].symbolic.trim(), p.len(), addresses.join(", ")));
        }
    }
    Ok(v)
}

/// [`export_with`] with everything.
pub fn export(prj: &Project, nl: &Netlist) -> String {
    export_with(prj, nl, &Options::default()).unwrap_or_default()
}

/// Exports stations, modules, bus systems, the bus ports of other devices and the PLC tags.
pub fn export_with(prj: &Project, nl: &Netlist, options: &Options) -> Result<String, String> {
    let hw = &options.hardware(prj)?;
    let main = project_language(&prj.languages, &options.language)?;
    let mut w = Writer::new();
    let file = format!("{}.aml", prj.info.name);
    w.open(
        "CAEXFile",
        &[("FileName", &file), ("SchemaVersion", "2.15"), ("xsi:noNamespaceSchemaLocation", "CAEX_ClassModel_V2.15.xsd"), ("xmlns:xsi", "http://www.w3.org/2001/XMLSchema-instance")],
    );
    w.empty("AdditionalInformation", &[("AutomationMLVersion", "2.0")]);
    w.open("AdditionalInformation", &[("DocumentVersions", "Recommendations")]);
    w.empty("Document", &[("DocumentIdentifier", "AR_APC"), ("Version", options.version)]);
    w.close("AdditionalInformation");
    w.open("AdditionalInformation", &[]);
    w.open("WriterHeader", &[]);
    w.text("WriterName", &[], "OpenECraft");
    w.text("WriterID", &[], "OpenECraft");
    w.text("WriterVendor", &[], "OpenECraft");
    w.text("WriterVersion", &[], env!("CARGO_PKG_VERSION"));
    w.text("WriterProjectTitle", &[], &prj.info.name);
    w.close("WriterHeader");
    w.close("AdditionalInformation");

    let tags = crate::plc::tags(prj, nl);
    w.open("InstanceHierarchy", &[("Name", &prj.info.name)]);
    for st in &hw.stations {
        let desc = plc_hw::station_description(prj, st);
        w.open("InternalElement", &[("ID", &guid(&st.name)), ("Name", &st.name)]);
        attribute(&mut w, "StationKind", "xs:string", st.kind.key());
        attribute(&mut w, "AddressScheme", "xs:string", st.scheme.key());
        let controller = hw.controller_name(st);
        if !controller.is_empty() {
            attribute(&mut w, "Controller", "xs:string", controller);
        }
        if !st.comment.is_empty() {
            attribute(&mut w, "Comment", "xs:string", &st.comment);
        }
        let modules = plc_hw::modules(prj, st.id);
        let names = module_names(prj, &modules);
        let mut racks: BTreeSet<u32> = modules.iter().map(|m| m.rack).collect();
        racks.insert(0);
        for rack in racks {
            let rack_name = format!("Rack_{rack}");
            w.open("InternalElement", &[("ID", &guid(&format!("{}/{rack_name}", st.name))), ("Name", &rack_name)]);
            attribute(&mut w, "PositionNumber", "xs:int", &rack.to_string());
            if rack == 0 {
                let head = if st.tag.is_empty() { desc.as_ref().map(|d| d.title()).unwrap_or_else(|| st.name.clone()) } else { st.tag.to_string() };
                w.open("InternalElement", &[("ID", &guid(&format!("{}/head", st.name))), ("Name", &head)]);
                attribute(&mut w, "PositionNumber", "xs:int", &plc_hw::head_slot(st).to_string());
                if let Some(t) = type_identifier(desc.as_ref()) {
                    attribute(&mut w, "TypeIdentifier", "xs:string", &t);
                }
                if !st.tag.is_empty() {
                    attribute(&mut w, "DeviceTag", "xs:string", &st.tag);
                }
                let bus = hw.bus(st.bus).map(|n| n.kind).or(desc.as_ref().and_then(|d| d.bus())).unwrap_or_default();
                w.open("InternalElement", &[("ID", &interface_id(st)), ("Name", &format!("{} interface", bus.title()))]);
                if !st.address.is_empty() {
                    attribute(&mut w, "NetworkAddress", "xs:string", &st.address);
                }
                net_attributes(&mut w, &st.net);
                if st.device_number > 0 {
                    attribute(&mut w, "DeviceNumber", "xs:int", &st.device_number.to_string());
                }
                w.empty("ExternalInterface", &[("ID", &guid(&format!("{}/node", st.name))), ("Name", "Node"), ("RefBaseClassPath", &format!("{INTERFACES}/LogicalEndPoint"))]);
                for p in plc_hw::ports(prj, st) {
                    w.empty("ExternalInterface", &[("ID", &guid(&format!("{}/port/{}", st.name, p.name))), ("Name", &p.name), ("RefBaseClassPath", &format!("{INTERFACES}/CommunicationPortInterface"))]);
                }
                role(&mut w, "DeviceItem");
                w.close("InternalElement");
                role(&mut w, "DeviceItem");
                w.close("InternalElement");
            }
            for m in modules.iter().filter(|m| m.rack == rack) {
                // A card is a device: its GUID stays when it or its station is renamed. A project
                // without an ID keeps the name based one: its GUIDs would be those of every such project.
                let id = prj.device_id(&m.card).filter(|_| !prj.info.id.is_empty()).map_or_else(|| guid(&format!("{}/{}", st.name, m.card)), |id| prj.guid(id));
                w.open("InternalElement", &[("ID", &id), ("Name", &names[&m.card])]);
                attribute(&mut w, "PositionNumber", "xs:int", &m.slot.to_string());
                if let Some(t) = type_identifier(m.description.as_ref()) {
                    attribute(&mut w, "TypeIdentifier", "xs:string", &t);
                }
                attribute(&mut w, "DeviceTag", "xs:string", &m.card);
                if m.input_bytes + m.output_bytes > 0 {
                    w.open("Attribute", &[("Name", "Address")]);
                    let mut i = 0;
                    for (io, start, bytes) in [("Input", m.input_start, m.input_bytes), ("Output", m.output_start, m.output_bytes)] {
                        if bytes == 0 {
                            continue;
                        }
                        i += 1;
                        w.open("Attribute", &[("Name", &i.to_string())]);
                        attribute(&mut w, "StartAddress", "xs:int", &start.to_string());
                        attribute(&mut w, "Length", "xs:int", &(bytes * 8).to_string());
                        attribute(&mut w, "IoType", "xs:string", io);
                        w.close("Attribute");
                    }
                    w.close("Attribute");
                }
                role(&mut w, "DeviceItem");
                w.close("InternalElement");
            }
            role(&mut w, "DeviceItem");
            w.close("InternalElement");
        }
        let own: Vec<&(String, crate::plc::Point)> = tags.iter().filter(|(_, p)| plc_hw::station_of(prj, &p.card).is_some_and(|s| s.name == st.name)).collect();
        if !own.is_empty() {
            w.open("InternalElement", &[("ID", &guid(&format!("{}/tags", st.name))), ("Name", "PLC tags")]);
            for (name, p) in own {
                let p = crate::plc::Point { address: crate::plc::standard(prj, p).into_owned(), ..p.clone() };
                export_tag(&mut w, &st.name, name, &p, &prj.languages, main);
            }
            role(&mut w, "TagTable");
            w.close("InternalElement");
        }
        role(&mut w, "Device");
        w.close("InternalElement");
    }
    export_bus_devices(&mut w, &hw.ports);
    for net in &hw.networks {
        export_subnet(&mut w, hw, net);
    }
    w.close("InstanceHierarchy");
    w.open("InterfaceClassLib", &[("Name", INTERFACES)]);
    for c in ["LogicalEndPoint", "CommunicationPortInterface"] {
        w.empty("InterfaceClass", &[("Name", c)]);
    }
    w.close("InterfaceClassLib");
    w.open("RoleClassLib", &[("Name", ROLES)]);
    for c in ["Device", "DeviceItem", "Subnet", "TagTable", "Tag"] {
        w.empty("RoleClass", &[("Name", c)]);
    }
    w.close("RoleClassLib");
    w.close("CAEXFile");
    Ok(w.out)
}

// ------------------------------------------------------------------ import

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ImportResult {
    pub stations: usize,
    pub modules: usize,
    pub networks: usize,
    /// Bus ports of devices that are no stations.
    pub ports: usize,
    pub connections: usize,
    /// Changed point addresses.
    pub addresses: usize,
    /// Changed function texts (from the tag tables).
    pub texts: usize,
    /// Cards found by the ID of their element although their device tag changed.
    pub recognized: usize,
    /// Type designations of the file no part has, each once.
    pub missing_parts: Vec<String>,
    /// Cards on the stations of the file that it does not have; they stay as they are.
    pub not_in_file: Vec<String>,
    /// Translations of function texts taken into the dictionary.
    pub translations: usize,
    /// Texts of the file in a translation that were not taken: the project has another one (`text (language)`), or
    /// their lines do not match those of the function text.
    pub translations_kept: Vec<String>,
    /// Languages of the file the project does not have.
    pub other_languages: Vec<String>,
    /// Cards and points marked for deletion because the file does not have them.
    pub marked: Vec<String>,
    /// How many the file has again lost their mark.
    pub unmarked: usize,
}

/// How a file is imported.
#[derive(Clone, Copy, Debug, Default)]
pub struct ImportOptions<'a> {
    /// The language of the project the function texts are in where the file names none; empty: the source language.
    pub language: &'a str,
    /// The cards of the stations of the file and their points the file does not have are marked for deletion.
    pub mark_missing: bool,
}

fn role_of(el: &Element) -> String {
    let path = el
        .child("RoleRequirements")
        .and_then(|r| r.attr("RefBaseRoleClassPath"))
        .or_else(|| el.child("SupportedRoleClass").and_then(|r| r.attr("RefRoleClassPath")))
        .unwrap_or("");
    path.rsplit('/').next().unwrap_or("").to_string()
}

fn value(el: &Element, name: &str) -> Option<String> {
    el.children("Attribute").find(|a| a.attr("Name") == Some(name)).and_then(|a| a.child("Value")).map(|v| v.text.trim().to_string()).filter(|v| !v.is_empty())
}

/// The network data an element gives.
fn net_of(el: &Element) -> PortNet {
    let text = |name| value(el, name).unwrap_or_default();
    PortNet { subnet_mask: text("SubnetMask"), interface: text("InterfaceName"), logical_network: text("LogicalNetwork"), master: matches!(text("Master").as_str(), "true" | "1") }
}

fn number(el: &Element, name: &str) -> Option<u32> {
    value(el, name).and_then(|v| v.parse().ok())
}

/// Order number of a `TypeIdentifier` (`OrderNumber:6ES7 …/V2.0`); `System:` types are
/// no orderable hardware (racks).
fn order_number(el: &Element) -> Option<String> {
    let t = value(el, "TypeIdentifier")?;
    let o = t.strip_prefix("OrderNumber:")?;
    Some(o.split('/').next().unwrap_or(o).trim().to_string()).filter(|o| !o.is_empty())
}

/// I/O ranges of the `Address` attribute: (input, start byte, bytes).
fn io_ranges(el: &Element) -> Vec<(bool, u32, u32)> {
    let Some(addr) = el.children("Attribute").find(|a| a.attr("Name") == Some("Address")) else { return Vec::new() };
    addr.children("Attribute")
        .filter_map(|a| {
            let input = match value(a, "IoType")?.to_ascii_lowercase().as_str() {
                "input" => true,
                "output" => false,
                _ => return None,
            };
            Some((input, number(a, "StartAddress")?, number(a, "Length").unwrap_or(8).div_ceil(8)))
        })
        .collect()
}

fn elements(el: &Element) -> impl Iterator<Item = &Element> {
    el.children("InternalElement")
}

/// A text of the file.
struct FileText {
    value: String,
    /// The same in single languages, with their codes as the file has them.
    languages: Vec<(String, String)>,
}

impl FileText {
    /// The comment of a tag, without one its name.
    fn of_tag(tag: &Element) -> FileText {
        let comment = tag.children("Attribute").find(|a| a.attr("Name") == Some("Comment"));
        let languages = comment.into_iter().flat_map(|c| c.children("Attribute")).filter_map(|a| {
            let code = a.attr("Name")?.strip_prefix(LANGUAGE)?;
            Some((code.to_string(), a.child("Value")?.text.trim().to_string()))
        });
        let languages: Vec<_> = languages.filter(|(_, t)| !t.is_empty()).collect();
        let name = || if languages.is_empty() { tag.attr("Name").unwrap_or("").to_string() } else { String::new() };
        FileText { value: value(tag, "Comment").unwrap_or_else(name), languages }
    }

    /// The text per language of the project; the value is in `main` where the file does not say otherwise.
    fn in_languages<'a>(&'a self, languages: &'a Languages, main: &'a str, other: &mut Vec<String>) -> BTreeMap<&'a str, &'a str> {
        let mut out = BTreeMap::new();
        for (code, text) in &self.languages {
            match same_language(languages, code) {
                Some(l) => {
                    out.entry(l).or_insert(text.as_str());
                }
                None if !other.contains(code) => other.push(code.clone()),
                None => {}
            }
        }
        if !self.value.is_empty() {
            out.entry(main).or_insert(&self.value);
        }
        out
    }
}

/// The text without the tag of the card before it, as an export writes it.
fn without_card<'a>(text: &'a str, cards: &BTreeSet<String>) -> &'a str {
    let rest = |c: &String| text.strip_prefix(c.as_str()).filter(|r| r.is_empty() || r.starts_with(char::is_whitespace));
    cards.iter().filter_map(rest).min_by_key(|r| r.len()).unwrap_or(text).trim()
}

/// Takes the function texts of the file and their translations. The dictionary serves every text of the project, so
/// a translation it has stays.
fn take_texts(prj: &mut Project, p: &Parsed, main: &str, res: &mut ImportResult) {
    let languages = prj.languages.clone();
    let cards: BTreeSet<String> = prj.plc_cards.keys().map(|t| t.to_string()).chain(p.modules.iter().map(|m| m.tag.clone())).collect();
    // Station, address and its text per language.
    let mut translated = Vec::new();
    for st in &p.stations {
        let Some(texts) = p.texts.get(&st.name) else { continue };
        let Some(st) = prj.plc.station(&st.name).cloned() else { continue };
        let dom = plc_hw::domain(prj, &st);
        let mut source = Vec::new();
        for (address, text) in texts {
            let mut all = text.in_languages(&languages, main, &mut res.other_languages);
            if let Some(own) = all.remove(languages.source.as_str()) {
                source.push((address.clone(), own.to_string()));
            }
            translated.extend(all.into_iter().map(|(l, t)| (st.name.clone(), address_key(address), l, t)));
        }
        res.texts += crate::plc::apply_texts(prj, Some(&dom), &source);
    }
    if translated.is_empty() {
        return;
    }
    // The texts the points have now, by station and address; channels of several cards share a local one.
    let mut points: HashMap<(String, String), Vec<(String, String)>> = HashMap::new();
    for (_, p) in crate::plc::tags(prj, &Netlist::build(prj, true)) {
        let Some(st) = plc_hw::station_of(prj, &p.card) else { continue };
        let address = address_key(&crate::plc::standard(prj, &p));
        points.entry((st.name.clone(), address)).or_default().push((p.card, p.function_text));
    }
    for (station, address, code, text) in translated {
        let Some(here) = points.get(&(station, address)) else { continue };
        let of_card = |card: &str| text.strip_prefix(card).is_some_and(|r| r.is_empty() || r.starts_with(char::is_whitespace));
        let Some((_, own)) = here.iter().find(|(c, _)| of_card(c)).or_else(|| here.first().filter(|_| here.len() == 1)) else { continue };
        let text = without_card(text, &cards);
        if !take_translation(&mut prj.languages, own.trim(), code, text, &mut res.translations) {
            let name = format!("{text} ({code})");
            if !res.translations_kept.contains(&name) {
                res.translations_kept.push(name);
            }
        }
    }
}

/// Takes the marks for deletion of what the file has; with `missing` the cards it lacks get one, and the points of its
/// stations no tag of the file has the address of. A station without a tag table says nothing of its points.
fn mark(prj: &mut Project, p: &Parsed, missing: bool, res: &mut ImportResult) -> Result<(), String> {
    for m in &p.modules {
        res.unmarked += usize::from(marks::mark_card(prj, &m.tag, false));
    }
    for card in res.not_in_file.iter().filter(|_| missing) {
        if marks::mark_card(prj, card, true) {
            res.marked.push(card.clone());
        }
    }
    let mut points = Vec::new();
    // What is connected to the points is not asked for.
    for point in crate::plc::points(prj, &Netlist::default()).into_iter().filter(|q| q.channel_index.is_none() && !q.address.trim().is_empty()) {
        let Some(texts) = plc_hw::station_of(prj, &point.card).and_then(|st| p.texts.get(&st.name)) else { continue };
        let address = address_key(&crate::plc::standard(prj, &point));
        let there = texts.iter().any(|(a, _)| address_key(a) == address);
        if there || missing {
            points.push((point.id, !there, format!("{} {}", point.card, point.address)));
        }
    }
    for (id, on, name) in points {
        match (marks::mark_point(prj, id, on)?, on) {
            (true, true) => res.marked.push(name),
            (true, false) => res.unmarked += 1,
            _ => {}
        }
    }
    Ok(())
}

/// Takes the translation `text` of `own` line by line; false if one of them has another already, or the lines do not match.
fn take_translation(languages: &mut Languages, own: &str, code: &str, text: &str, taken: &mut usize) -> bool {
    // A text that was not translated is written as it is.
    if text.is_empty() || own == text || languages.translate(own, code) == text {
        return true;
    }
    if own.is_empty() || own.lines().count() != text.lines().count() {
        return false;
    }
    let mut all = true;
    for (line, new) in own.lines().zip(text.lines()).map(|(l, n)| (l.trim(), n.trim())) {
        match languages.lookup(line, code).map(|old| old == new) {
            Some(same) => all &= same,
            None if line == new || line.is_empty() || new.is_empty() => {}
            None => {
                languages.set(line, code, new);
                *taken += 1;
            }
        }
    }
    all
}

/// An address as the keys of the points have it.
fn address_key(address: &str) -> String {
    address.trim().trim_start_matches('%').to_ascii_uppercase()
}

/// What an interface reference points to.
#[derive(Clone, Debug, PartialEq)]
enum End {
    Port(String, String),
    Node(String),
    /// A bus port of a device that is no station, by its place in [`Parsed::ports`], and its node.
    DevicePort(usize),
    DeviceNode(usize),
    Subnet(String),
}

struct ParsedModule {
    /// The ID of the element in the file.
    id: String,
    tag: String,
    /// The name of the card, where the file has one beside its tag.
    name: String,
    station: String,
    rack: u32,
    slot: u32,
    order: Option<String>,
    /// (input, start byte, bytes)
    ranges: Vec<(bool, u32, u32)>,
}

#[derive(Default)]
struct Parsed {
    stations: Vec<Station>,
    modules: Vec<ParsedModule>,
    /// station -> head order number, port names
    heads: HashMap<String, (Option<String>, Vec<String>)>,
    networks: Vec<BusSystem>,
    /// The bus ports of devices that are no stations.
    ports: Vec<BusPort>,
    /// station -> whether it is the master, where the file says
    masters: HashMap<String, bool>,
    ends: HashMap<String, End>,
    links: Vec<(String, String, String)>,
    /// station -> address key -> text
    texts: HashMap<String, Vec<(String, FileText)>>,
    /// Stations whose address scheme is given in the file.
    schemes: BTreeSet<String>,
    /// Stations whose kind is given in the file.
    explicit: BTreeSet<String>,
}

impl Parsed {
    fn interfaces(&mut self, el: &Element, station: &str, ports: &mut Vec<String>) {
        let id = el.attr("ID").unwrap_or("");
        for i in el.children("ExternalInterface") {
            let class = i.attr("RefBaseClassPath").unwrap_or("");
            let name = i.attr("Name").unwrap_or("");
            let end = if class.ends_with("LogicalEndPoint") || name == "Node" {
                End::Node(station.to_string())
            } else if class.ends_with("CommunicationPortInterface") || class.ends_with("PortInterface") {
                // TIA names the port element ("Port_1") and the interface generically.
                let port = if name.is_empty() || name.contains("Interface") || name == "Port" { el.attr("Name").unwrap_or(name) } else { name };
                ports.push(port.to_string());
                End::Port(station.to_string(), port.to_string())
            } else {
                continue;
            };
            if let Some(iid) = i.attr("ID") {
                self.ends.insert(iid.to_string(), end.clone());
            }
            self.ends.insert(format!("{id}:{name}"), end);
        }
    }

    /// A device that is no station, as [`export_bus_devices`] writes it.
    fn bus_device(&mut self, el: &Element) {
        let tag = value(el, "DeviceTag").unwrap_or_else(|| el.attr("Name").unwrap_or("").to_string());
        for item in elements(el) {
            let n = self.ports.len();
            let id = item.attr("ID").unwrap_or("");
            for (name, end) in [("Node", End::DeviceNode(n)), (PORT, End::DevicePort(n))] {
                if let Some(iid) = item.children("ExternalInterface").find(|i| i.attr("Name") == Some(name)).and_then(|i| i.attr("ID")) {
                    self.ends.insert(iid.to_string(), end.clone());
                }
                self.ends.insert(format!("{id}:{name}"), end);
            }
            self.ports.push(BusPort {
                device: tag.as_str().into(),
                name: item.attr("Name").unwrap_or("").to_string(),
                kind: value(item, "BusSystem").and_then(|k| BusKind::parse(&k)).unwrap_or_default(),
                address: value(item, "NetworkAddress").unwrap_or_default(),
                net: net_of(item),
                ..Default::default()
            });
        }
    }

    fn device_items(&mut self, el: &Element, st: &mut Station, rack: Option<u32>, ports: &mut Vec<String>) {
        for item in elements(el) {
            self.interfaces(item, &st.name.clone(), ports);
            if let Some(a) = value(item, "NetworkAddress") {
                st.address = a;
            }
            if let Some(n) = number(item, "DeviceNumber") {
                st.device_number = n;
            }
            let net = net_of(item);
            for (to, from) in [(&mut st.net.subnet_mask, net.subnet_mask), (&mut st.net.interface, net.interface), (&mut st.net.logical_network, net.logical_network)] {
                if !from.is_empty() {
                    *to = from;
                }
            }
            if value(item, "Master").is_some() {
                st.net.master = net.master;
                self.masters.insert(st.name.clone(), net.master);
            }
            if role_of(item) == "TagTable" {
                let texts = self.texts.entry(st.name.clone()).or_default();
                for tag in elements(item) {
                    let Some(addr) = value(tag, "LocalChannel").or_else(|| value(tag, "LogicalAddress")) else { continue };
                    texts.push((addr, FileText::of_tag(tag)));
                }
                continue;
            }
            let ranges = io_ranges(item);
            let pos = number(item, "PositionNumber");
            let is_rack = rack.is_none() && order_number(item).is_none() && elements(item).any(|c| number(c, "PositionNumber").is_some());
            if is_rack {
                let n = pos.or_else(|| item.attr("Name")?.rsplit('_').next()?.parse().ok()).unwrap_or(0);
                self.device_items(item, st, Some(n), ports);
            } else if !ranges.is_empty() {
                let own = item.attr("Name").unwrap_or("").trim().to_string();
                let tag = value(item, "DeviceTag");
                let name = if tag.as_ref().is_some_and(|t| *t != own) { own.clone() } else { String::new() };
                self.modules.push(ParsedModule { id: item.attr("ID").unwrap_or("").to_string(), tag: tag.unwrap_or(own), name, station: st.name.clone(), rack: rack.unwrap_or(0), slot: pos.unwrap_or(0), order: order_number(item), ranges });
            } else if let Some(order) = order_number(item).filter(|_| !self.heads.contains_key(&st.name)) {
                if let Some(t) = value(item, "DeviceTag") {
                    st.tag.set(t);
                }
                self.heads.insert(st.name.clone(), (Some(order), Vec::new()));
                let mut own = Vec::new();
                self.device_items(item, st, rack.or(Some(0)), &mut own);
                self.heads.get_mut(&st.name).unwrap().1 = own;
            } else {
                self.device_items(item, st, rack, ports);
            }
        }
    }

    fn links(&mut self, el: &Element) {
        for l in el.descendants("InternalLink") {
            let side = |n: &str| l.attr(n).unwrap_or("").to_string();
            self.links.push((l.attr("Name").unwrap_or("").to_string(), side("RefPartnerSideA"), side("RefPartnerSideB")));
        }
    }

    fn walk(&mut self, el: &Element) {
        for item in elements(el) {
            match role_of(item).as_str() {
                "Device" if value(item, "DeviceKind").as_deref() == Some(BUS_DEVICE) => self.bus_device(item),
                "Device" => {
                    let name = item.attr("Name").unwrap_or("").to_string();
                    let mut st = Station {
                        name: name.clone(),
                        kind: value(item, "StationKind").and_then(|k| StationKind::parse(&k)).unwrap_or_default(),
                        scheme: value(item, "AddressScheme").and_then(|k| Scheme::parse(&k)).unwrap_or_default(),
                        controller_name: value(item, "Controller").unwrap_or_default(),
                        comment: value(item, "Comment").unwrap_or_default(),
                        ..Default::default()
                    };
                    if value(item, "AddressScheme").is_some() {
                        self.schemes.insert(name.clone());
                    }
                    if value(item, "StationKind").is_some() {
                        self.explicit.insert(name.clone());
                    }
                    let mut ports = Vec::new();
                    self.interfaces(item, &name, &mut ports);
                    self.device_items(item, &mut st, None, &mut ports);
                    if let Some(h) = self.heads.get_mut(&name) {
                        h.1.extend(ports);
                    } else {
                        self.heads.insert(name, (None, ports));
                    }
                    self.stations.push(st);
                }
                "Subnet" => {
                    let name = item.attr("Name").unwrap_or("").to_string();
                    let ty = value(item, "Type").unwrap_or_default().to_ascii_lowercase();
                    let kind = value(item, "BusSystem").and_then(|k| BusKind::parse(&k)).unwrap_or(match ty.as_str() {
                        "profibus" => BusKind::ProfibusDp,
                        "ethercat" => BusKind::EtherCat,
                        "canopen" => BusKind::CanOpen,
                        _ => BusKind::Profinet,
                    });
                    let id = item.attr("ID").unwrap_or("");
                    for i in item.children("ExternalInterface") {
                        if let Some(iid) = i.attr("ID") {
                            self.ends.insert(iid.to_string(), End::Subnet(name.clone()));
                        }
                        self.ends.insert(format!("{id}:{}", i.attr("Name").unwrap_or("")), End::Subnet(name.clone()));
                    }
                    self.ends.insert(id.to_string(), End::Subnet(name.clone()));
                    self.networks.push(BusSystem { name, kind, subnet: value(item, "SubnetAddress").unwrap_or_default(), ..Default::default() });
                }
                _ => self.walk(item),
            }
        }
    }

    /// The port an end is, by the names of its station or device.
    fn port_ref(&self, end: &End) -> Option<PortRef> {
        match end {
            End::Port(station, port) => Some(PortRef::named(station, port)),
            End::DevicePort(i) => self.ports.get(*i).map(|p| PortRef { device_name: p.device.to_string(), port: p.name.clone(), ..Default::default() }),
            _ => None,
        }
    }

    fn resolve(&self, r: &str) -> Option<End> {
        self.ends.get(r).cloned().or_else(|| self.ends.get(r.rsplit_once(':')?.0).cloned())
    }
}

/// The station `file` with what the file leaves empty taken from `own`, the station of the project: it overwrites
/// nothing with nothing.
fn with_own(own: &Station, file: Station, scheme: bool) -> Station {
    let text = |file: &String, own: &String| if file.is_empty() { own.clone() } else { file.clone() };
    let (controller, controller_name) = if file.controller_name.is_empty() { (own.controller, own.controller_name.clone()) } else { (file.controller, file.controller_name.clone()) };
    Station {
        tag: if file.tag.is_empty() { own.tag.clone() } else { file.tag.clone() },
        address: text(&file.address, &own.address),
        comment: text(&file.comment, &own.comment),
        device: text(&file.device, &own.device),
        device_number: if file.device_number == 0 { own.device_number } else { file.device_number },
        scheme: if scheme { file.scheme } else { own.scheme },
        controller,
        controller_name,
        ..file
    }
}

/// The network data of a station after an import: what the file gives, otherwise what the station has.
fn kept_net(own: &PortNet, file: &PortNet, master: Option<bool>) -> PortNet {
    let text = |file: &String, own: &String| if file.is_empty() { own.clone() } else { file.clone() };
    PortNet {
        subnet_mask: text(&file.subnet_mask, &own.subnet_mask),
        interface: text(&file.interface, &own.interface),
        logical_network: text(&file.logical_network, &own.logical_network),
        master: master.unwrap_or(own.master),
    }
}

/// The `source` of a description made from the data of a file, for want of a part.
const FROM_FILE: &str = "AutomationML";

/// Whether two type designations name the same device by the placeholders `*` and `?` in one of them.
fn alike(a: &str, b: &str) -> bool {
    let placeholders = |s: &str| s.contains(['*', '?']);
    (placeholders(a) && crate::parts::wildcard(a, b)) || (placeholders(b) && crate::parts::wildcard(b, a))
}

/// The description of the first part (of the project, then of the built-in catalog) or known device of the type
/// designation `order`: the same one, else one with placeholders it fits, else one that differs in blanks only.
fn known_device(prj: &Project, order: &str) -> Option<DeviceDescription> {
    let blankless = |s: &str| s.split_whitespace().collect::<String>();
    let rules: [&dyn Fn(&str) -> bool; 3] = [&|d| d == order, &|d| alike(d, order), &|d| blankless(d) == blankless(order)];
    let project = plc_hw::descriptions(prj);
    rules.iter().find_map(|fits| {
        let own = project.iter().find(|d| d.source != FROM_FILE && !d.order_number.is_empty() && (fits(&d.order_number) || fits(&d.id))).cloned();
        own.or_else(|| crate::parts::catalog().iter().find(|p| (!p.order_number.is_empty() && fits(&p.order_number)) || fits(&p.number)).and_then(crate::devdesc::from_part))
    })
}

/// Description for a type designation: of a part or known device, otherwise the one an earlier import made or a new
/// one from the data of the file, and whether that has to be added. The designation goes to `missing` then.
fn description_for(prj: &Project, order: &str, missing: &mut Vec<String>, make: impl FnOnce() -> DeviceDescription) -> (DeviceDescription, bool) {
    if let Some(d) = known_device(prj, order) {
        return (d, false);
    }
    if !missing.iter().any(|m| m == order) {
        missing.push(order.to_string());
    }
    match prj.plc.descriptions.iter().find(|d| d.order_number == order || d.id == order) {
        Some(d) => (d.clone(), false),
        None => (make(), true),
    }
}

/// Imports an AutomationML hardware configuration: stations, racks and modules,
/// subnets with their node and port links and tag tables. Stations and bus systems
/// with the same name are replaced; cards are matched by their device tag (or the
/// module name). The points of the imported cards are readdressed.
pub fn import(prj: &mut Project, text: &str) -> Result<ImportResult, String> {
    import_with(prj, text, ImportOptions::default())
}

/// [`import`] as `options` say.
pub fn import_with(prj: &mut Project, text: &str, options: ImportOptions) -> Result<ImportResult, String> {
    let main = project_language(&prj.languages, options.language)?.to_string();
    let root = xml::parse(text)?;
    if root.name != "CAEXFile" {
        return Err(format!("not an AutomationML file (root element {})", root.name));
    }
    let mut p = Parsed::default();
    for ih in root.children("InstanceHierarchy") {
        p.walk(ih);
        p.links(ih);
    }
    if p.stations.is_empty() && p.networks.is_empty() {
        return Err("no devices or subnets found".into());
    }
    let mut res = ImportResult { stations: p.stations.len(), networks: p.networks.len(), modules: p.modules.len(), ports: p.ports.len(), ..Default::default() };
    let mut new_desc = Vec::new();

    // Links: node links give the bus system, port links the connections.
    let mut stations = p.stations.clone();
    let mut connections = Vec::new();
    let mut ports = p.ports.clone();
    for (name, a, b) in &p.links {
        let (a, b) = (p.resolve(a), p.resolve(b));
        if let (Some(a), Some(b)) = (a.as_ref().and_then(|e| p.port_ref(e)), b.as_ref().and_then(|e| p.port_ref(e))) {
            connections.push((a, b, if name.starts_with("Link") { String::new() } else { name.clone() }));
            continue;
        }
        match (a, b) {
            (Some(End::DeviceNode(i)), Some(End::Subnet(net))) | (Some(End::Subnet(net)), Some(End::DeviceNode(i))) => ports[i].network_name = net,
            (Some(End::Node(st)), Some(End::Subnet(net))) | (Some(End::Subnet(net)), Some(End::Node(st))) => {
                if let Some(s) = stations.iter_mut().find(|s| s.name == st) {
                    s.network_name = net;
                }
            }
            _ => {}
        }
    }
    for st in &mut stations {
        let (order, ports) = p.heads.get(&st.name).cloned().unwrap_or_default();
        let Some(order) = order else { continue };
        let bus = p.networks.iter().find(|n| n.name == st.network_name).map(|n| n.kind).unwrap_or_default();
        let (d, new) = description_for(prj, &order, &mut res.missing_parts, || DeviceDescription {
            id: order.clone(),
            name: order.clone(),
            order_number: order.clone(),
            kind: if st.kind == StationKind::Controller { ModuleKind::Cpu } else { ModuleKind::Coupler },
            slots: 32,
            ports: ports.iter().map(|n| DescPort { name: n.clone(), bus }).collect(),
            source: FROM_FILE.into(),
            ..Default::default()
        });
        if new {
            new_desc.push(d.clone());
        }
        if !p.explicit.contains(&st.name) && d.kind == ModuleKind::Coupler {
            st.kind = StationKind::IoDevice;
        }
        st.device = d.id;
    }
    // A station of the project keeps its ID, a new one gets one.
    for st in stations {
        match prj.plc.stations.iter_mut().find(|s| s.name == st.name) {
            // The file has no rack rows and no address scheme of the library, and may lack network data: the
            // station keeps its own.
            Some(s) => {
                let st = with_own(s, st, p.schemes.contains(&s.name));
                *s = Station { id: s.id, address_scheme: std::mem::take(&mut s.address_scheme), net: kept_net(&s.net, &st.net, p.masters.get(&st.name).copied()), racks: std::mem::take(&mut s.racks), configuration: s.configuration, configuration_name: std::mem::take(&mut s.configuration_name), ..st };
            }
            None => {
                let id = prj.new_id();
                prj.plc.stations.push(Station { id, ..st });
            }
        }
    }
    // A bus system of the project keeps its ID, a new one gets one; the stations take them by name.
    for net in p.networks.clone() {
        let id = prj.plc.bus_id(&net.name);
        // The connections to bus ports of devices that are not in the file stay, and all where it says nothing of ports.
        let hw = &mut prj.plc;
        let missing: BTreeSet<u64> = hw.ports.iter().filter(|q| !p.ports.iter().any(|f| f.device == q.device)).map(|q| q.id).collect();
        hw.connections.retain(|c| connections.is_empty() || id == 0 || c.bus != id || missing.contains(&c.a.device_port) || missing.contains(&c.b.device_port));
        match prj.plc.networks.iter_mut().find(|n| n.name == net.name) {
            Some(n) => *n = BusSystem { id, ..net },
            None => {
                let id = prj.new_id();
                prj.plc.networks.push(BusSystem { id, ..net });
            }
        }
    }
    // A bus port of the project keeps its ID; one the file does not have stays.
    for port in ports {
        let here = prj.plc.ports.iter().position(|q| q.device == port.device && q.name == port.name);
        match here.map(|i| &mut prj.plc.ports[i]) {
            Some(q) => {
                // The device stays bound as it is here.
                let device = q.device.clone();
                *q = BusPort { id: q.id, device, ..port };
            }
            None => {
                let id = prj.new_id();
                prj.plc.ports.push(BusPort { id, ..port });
            }
        }
    }
    prj.plc.resolve_own_names();
    let ids = prj.plc.station_ids();
    for (a, b, cable) in connections {
        let by_id = |p: PortRef| match p.device_name.is_empty() {
            true => PortRef::new(ids.get(&p.station_name).copied().unwrap_or(0), &p.port),
            false => PortRef::of_device(prj.plc.port_of(&p.device_name, &p.port).map_or(0, |d| d.id)),
        };
        let (a, b) = (by_id(a), by_id(b));
        if plc_hw::connect(prj, a, b, &cable).is_ok() {
            res.connections += 1;
        }
    }
    // Cables named in the file become bus cables of the project.
    for i in 0..prj.plc.connections.len() {
        let tag = &prj.plc.connections[i].cable;
        if !tag.is_empty() && prj.cable(tag).is_none() {
            plc_hw::add_bus_cable(prj, i);
        }
    }

    // Cards the file names by an element ID the project knows: the tag they have here now.
    prj.sync_device_ids();
    let tag_of: HashMap<u64, String> = prj.names.iter().map(|(t, id)| (*id, t.clone())).collect();
    p.modules = std::mem::take(&mut p.modules)
        .into_iter()
        .map(|m| {
            let here = (!m.id.is_empty()).then(|| prj.foreign_keys.object(SYSTEM, &m.id).or_else(|| own(prj, &m.id))).flatten().and_then(|o| tag_of.get(&o));
            match here.filter(|t| **t != m.tag && prj.plc_cards.contains_key(t.as_str())) {
                Some(tag) => {
                    res.recognized += 1;
                    ParsedModule { tag: tag.clone(), ..m }
                }
                None => m,
            }
        })
        .collect();

    // Modules.
    for ParsedModule { tag, name, station, rack, slot, order, ranges, .. } in &p.modules {
        let range = |input: bool| ranges.iter().find(|r| r.0 == input).copied();
        let (ri, ro) = (range(true), range(false));
        let device = order.as_ref().map(|order| {
            let (d, new) = description_for(prj, order, &mut res.missing_parts, || {
                let (ib, ob) = (ri.map(|r| r.2).unwrap_or(0), ro.map(|r| r.2).unwrap_or(0));
                DeviceDescription {
                    id: order.clone(),
                    name: order.clone(),
                    order_number: order.clone(),
                    kind: match (ib > 0, ob > 0) {
                        (true, true) => ModuleKind::DigitalMixed,
                        (true, false) => ModuleKind::DigitalInput,
                        _ => ModuleKind::DigitalOutput,
                    },
                    inputs: ib * 8,
                    outputs: ob * 8,
                    input_bytes: ib,
                    output_bytes: ob,
                    source: FROM_FILE.into(),
                    ..Default::default()
                }
            });
            if new && !new_desc.iter().any(|x: &DeviceDescription| x.id == d.id) {
                new_desc.push(d.clone());
            }
            d
        });
        // One an earlier import made of the file gives way to a part.
        let from_parts = plc_hw::description_of(prj, tag).filter(|d| d.source != FROM_FILE).map(|d| d.order_number);
        let station = prj.plc.station_id(station);
        let c = prj.plc_cards.entry(tag.clone()).or_default();
        let old = c.clone();
        // A name the project has already stays: the file may have numbered it.
        if c.description.trim().is_empty() {
            c.description.clone_from(name);
        }
        c.station = station;
        c.station_name.clear();
        c.rack = 0;
        c.rack_number = rack.to_string();
        c.slot = slot.to_string();
        match (ri, ro) {
            (Some(i), Some(o)) => {
                c.start_byte = i.1;
                c.output_byte = (o.1 != i.1).then_some(o.1);
            }
            (Some(r), None) | (None, Some(r)) => {
                c.start_byte = r.1;
                c.output_byte = None;
            }
            (None, None) => {}
        }
        // Stored address areas move with the start bytes the file gives.
        c.follow_starts(&old);
        if let Some(d) = device {
            if from_parts.as_deref() != Some(d.order_number.as_str()) {
                c.device = d.id;
            }
        }
    }
    prj.plc.add_descriptions(new_desc);
    prj.settle_racks();
    for m in &p.modules {
        res.addresses += crate::plc::readdress(prj, &m.tag);
    }
    let stations: BTreeSet<u64> = p.stations.iter().map(|s| prj.plc.station_id(&s.name)).filter(|id| *id != 0).collect();
    res.not_in_file = prj.plc_cards.iter().filter(|(tag, c)| stations.contains(&c.station) && !p.modules.iter().any(|m| m.tag == tag.as_str())).map(|(tag, _)| tag.to_string()).collect();
    // Every card remembers the ID of its element, so that a later import finds it renamed.
    prj.sync_device_ids();
    // The GUIDs of this project's own export name the card already.
    let project = prj.info.id.clone();
    for m in p.modules.iter().filter(|m| !m.id.is_empty() && openecraft_core::objectid::object_of_guid(&project, &m.id).is_none()) {
        let Some(object) = prj.device_id(&m.tag) else { continue };
        if let Some(old) = prj.foreign_keys.foreign(SYSTEM, object).map(str::to_string).filter(|o| *o != m.id) {
            prj.foreign_keys.put(SYSTEM, &old, None);
        }
        prj.foreign_keys.put(SYSTEM, &m.id, Some(object));
    }
    take_texts(prj, &p, &main, &mut res);
    mark(prj, &p, options.mark_missing, &mut res)?;
    Ok(res)
}

/// What [`import`] would change, row by row: the stations, bus systems and cards it adds or
/// changes, with the fields and their old and new value. The import is applied as a whole.
pub fn propose(prj: &Project, text: &str) -> Result<Proposal, String> {
    propose_with(prj, text, ImportOptions::default())
}

/// [`propose`] of what [`import_with`] would change.
pub fn propose_with(prj: &Project, text: &str, options: ImportOptions) -> Result<Proposal, String> {
    let mut after = prj.clone();
    let res = import_with(&mut after, text, options)?;
    let mut out = Proposal { system: SYSTEM.to_string(), whole: true, ..Default::default() };
    // The rows name stations and bus systems: their hidden IDs mean nothing to the reader.
    for st in &after.plc.stations {
        let old = prj.plc.stations.iter().find(|s| s.name == st.name).map(|s| json(&prj.plc.named(s)));
        out.rows.push(row(Kind::PlcStation, &st.name, "", old, json(&after.plc.named(st))));
    }
    let unnumbered = |n: &BusSystem| json(&BusSystem { id: 0, ..n.clone() });
    for net in &after.plc.networks {
        let old = prj.plc.networks.iter().find(|n| n.name == net.name);
        out.rows.push(row(Kind::PlcNetwork, &net.name, "", old.map(unnumbered), unnumbered(net)));
    }
    let port_json = |hw: &plc_hw::Hardware, q: &BusPort| {
        let mut v = json(&BusPort { id: 0, bus: 0, network_name: if q.bus == 0 { q.network_name.clone() } else { hw.bus_name(q.bus).to_string() }, ..q.clone() });
        v["device"] = q.device.as_str().into();
        v
    };
    for q in &after.plc.ports {
        let old = prj.plc.port_of(&q.device, &q.name).map(|q| port_json(&prj.plc, q));
        out.rows.push(row(Kind::PlcBusPort, &q.text(), "", old, port_json(&after.plc, q)));
    }
    for (tag, card) in after.plc_cards.iter() {
        let card_json = |prj: &Project, c: &PlcCard| {
            let mut v = json(&prj.plc.card_named(c));
            if marks::is_card_marked(prj, tag.as_str()) {
                v[marks::CARD] = true.into();
            }
            v
        };
        let old = prj.plc_cards.get(tag.as_str()).map(|c| card_json(prj, c));
        let foreign = after.device_id(tag).and_then(|id| after.foreign_keys.foreign(SYSTEM, id)).unwrap_or("").to_string();
        let mut r = row(Kind::PlcModule, tag, &foreign, old, card_json(&after, card));
        r.object = prj.device_id(tag);
        // Recorded unless the project has this key on this card already.
        r.records_key = !foreign.is_empty() && (r.object.is_none() || prj.foreign_keys.object(SYSTEM, &foreign) != r.object);
        if r.object.is_some() && prj.foreign_keys.object(SYSTEM, &foreign) == r.object && !foreign.is_empty() {
            r.matched = Some(Matched::ForeignKey);
        }
        out.rows.push(r);
    }
    out.rows.extend(point_rows(prj, &after));
    out.rows.retain(|r| r.action != Action::Unchanged || r.records_key);
    if !res.missing_parts.is_empty() {
        out.notes.push(tr_fmt!("No part has these type designations: {}. Their devices are taken as the file describes them", res.missing_parts.join(", ")));
    }
    if !res.not_in_file.is_empty() {
        out.notes.push(tr_fmt!("The file does not have these cards of its stations, they stay: {}", res.not_in_file.join(", ")));
    }
    if !res.marked.is_empty() {
        out.notes.push(tr_fmt!("Marked for deletion, the file does not have them: {}", res.marked.join(", ")));
    }
    if res.unmarked > 0 {
        out.notes.push(tr_fmt!("{} marks for deletion are taken away, the file has these cards and points again", res.unmarked));
    }
    if res.translations > 0 {
        out.notes.push(tr_fmt!("{} translations of function texts come into the dictionary", res.translations));
    }
    if !res.translations_kept.is_empty() {
        out.notes.push(tr_fmt!("These translations of the file are not taken, the project has others or their lines do not match: {}", res.translations_kept.join(", ")));
    }
    if !res.other_languages.is_empty() {
        out.notes.push(tr_fmt!("The project does not have these languages of the file: {}", res.other_languages.join(", ")));
    }
    if res.recognized > 0 {
        out.notes.push(openecraft_i18n::tr_fmt!("{} cards were found by their ID although their device tag changed", res.recognized));
    }
    Ok(out)
}

/// The points whose function text, its translations or mark for deletion an import changes. Their addresses follow from
/// the cards.
fn point_rows(prj: &Project, after: &Project) -> Vec<Row> {
    // What is connected to the points is not asked for.
    let points = |prj: &Project| crate::plc::points(prj, &Netlist::default());
    let before: HashMap<(u64, Option<usize>), String> = points(prj).into_iter().map(|p| ((p.id, p.channel_index), p.function_text)).collect();
    let marked = |prj: &Project| prj.pages.iter().flat_map(|pg| &pg.symbols).filter(|s| marks::is_marked(prj, s)).map(|s| s.id).collect::<BTreeSet<u64>>();
    let (marked_before, marked_after) = (marked(prj), marked(after));
    let mut out = Vec::new();
    for p in points(after) {
        let Some(text) = before.get(&(p.id, p.channel_index)) else { continue };
        let now = &p.function_text;
        let (mut old, mut new) = (serde_json::Map::new(), serde_json::Map::new());
        old.insert("function.function_text".into(), text.as_str().into());
        new.insert("function.function_text".into(), now.as_str().into());
        for lang in &after.languages.targets {
            let (a, b) = (prj.languages.translate(now, lang), after.languages.translate(now, lang));
            if a != b {
                let field = format!("function.function_text ({lang})");
                old.insert(field.clone(), if a == *now { String::new() } else { a }.into());
                new.insert(field, b.into());
            }
        }
        for (set, values) in [(&marked_before, &mut old), (&marked_after, &mut new)] {
            if p.channel_index.is_none() && set.contains(&p.id) {
                values.insert(marks::POINT.into(), true.into());
            }
        }
        if old != new {
            let mut r = row(Kind::PlcPoint, &format!("{} {}", p.card, p.address), "", Some(old.into()), new.into());
            r.object = Some(p.id);
            out.push(r);
        }
    }
    out
}

/// A row of `kind` and `key`: added without an old value, changed in the fields whose value differs.
fn row(kind: Kind, key: &str, foreign: &str, old: Option<serde_json::Value>, new: serde_json::Value) -> Row {
    let text = |v: Option<&serde_json::Value>| match v {
        None | Some(serde_json::Value::Null) => String::new(),
        Some(serde_json::Value::String(s)) => s.clone(),
        Some(v) => v.to_string(),
    };
    let mut changes = Vec::new();
    if let serde_json::Value::Object(n) = &new {
        let o = old.as_ref().and_then(|o| o.as_object());
        let mut fields: BTreeSet<&String> = n.keys().collect();
        fields.extend(o.into_iter().flat_map(|o| o.keys()));
        for f in fields {
            let (a, b) = (text(o.and_then(|o| o.get(f))), text(n.get(f)));
            if a != b {
                changes.push(FieldChange { field: f.clone(), old: a, new: b, conflict: false });
            }
        }
    }
    let action = match (&old, changes.is_empty()) {
        (None, _) => Action::Add,
        (Some(_), true) => Action::Unchanged,
        (Some(_), false) => Action::Change,
    };
    Row { kind, key: key.to_string(), foreign: foreign.to_string(), action, object: None, matched: None, changes, reason: String::new(), records_key: false }
}

/// A value of the hardware as JSON, for [`row`].
fn json<T: serde::Serialize>(v: &T) -> serde_json::Value {
    serde_json::to_value(v).unwrap_or_default()
}

#[cfg(test)]
mod tests;
