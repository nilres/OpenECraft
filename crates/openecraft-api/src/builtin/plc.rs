//! PLC hardware commands: stations with racks and modules, bus systems and their port
//! connections, device descriptions, automatic configuration and AutomationML import.

use crate::builtin::common::{edit_unreleased, int_in, NO_LIMIT};
use crate::params::{optional, optional_values, param, Args, Kind, Param};
use crate::{Ctx, Info, Plugin, Registry};
use super::{add_ctx_commands, info, CtxSpec};
use openecraft_core::model::Project;
use openecraft_core::plc_hw::{self, BusKind, BusPort, BusSystem, DeviceDescription, PortRef, Scheme, Station, StationKind};
use openecraft_core::report_queries::Area;
use openecraft_core::table::Table;
use openecraft_i18n::{tr, tr_const, tr_fmt};
use serde_json::{json, Value};

mod lists;
mod moving;
mod numbering;

pub struct Plc;

impl Plugin for Plc {
    fn info(&self) -> Info {
        info("plc", tr_const!("PLC"), tr_const!("PLC hardware: stations, cards, bus systems and port connections"))
    }

    fn register(&self, reg: &mut Registry) -> Result<(), String> {
        add_ctx_commands(reg, CTX_COMMANDS)?;
        lists::register(reg);
        // The descriptions of the cards come from the parts.
        reg.report("plc_racks", tr_const!("PLC racks"), |prj, _| Ok(rack_report(prj)))
            .reads(&[Area::Rest, Area::Parts], None, |rd| Ok(rack_report(&rd.view(&[Area::Rest, Area::Parts]))));
        // Which bytes a card has follows from its points, its description and its part.
        const READS: [Area; 3] = [Area::Pages, Area::Rest, Area::Parts];
        reg.report("plc_address_space", tr_const!("PLC address space"), |prj, _| Ok(space_report(prj)))
            .reads(&READS, None, |rd| Ok(space_report(&rd.view(&READS))));
        Ok(())
    }
}

/// The highest start byte `address_station` takes.
const MAX_BYTE: i64 = 1_000_000;

/// The cards of every rack in the order of its table (E-10-083).
fn rack_report(prj: &Project) -> Table {
    let mut table = Table::new([tr_const!("Station"), tr_const!("Rack"), tr_const!("Slot"), tr_const!("Card"), tr_const!("Type designation"), tr_const!("Card name"), tr_const!("Roles")]);
    table.other_tag_columns = vec![3];
    for st in &prj.plc.stations {
        for r in &st.racks {
            for row in plc_hw::rack_rows(prj, r.id) {
                let roles: Vec<&str> = row.roles.iter().map(|t| tr(t)).collect();
                table.push(vec![st.name.clone(), r.number.clone(), row.slot, row.card, row.type_designation, row.name, roles.join(", ")], None);
            }
        }
    }
    table
}

/// The areas of every address space with their free bits, and the free areas between them (F10.5).
fn space_report(prj: &Project) -> Table {
    let mut table = Table::new([tr_const!("Address space"), tr_const!("Direction"), tr_const!("First byte"), tr_const!("Last byte"), tr_const!("Card"), tr_const!("Bits used"), tr_const!("Bits free")]);
    for s in plc_hw::space::spans(prj) {
        let card = if s.card.is_empty() { tr("Free").to_string() } else { s.card.clone() };
        let direction = if s.input { tr("Input") } else { tr("Output") };
        table.push(vec![s.space.clone(), direction.into(), s.bytes.start.to_string(), (s.bytes.end - 1).to_string(), card, s.taken.to_string(), s.free().to_string()], None);
    }
    table
}

/// The commands of the area, run through a [`Ctx`]: those that read take `ctx.project()`, the
/// others change the project as typed ops.
pub static CTX_COMMANDS: &[CtxSpec] = &[
    CtxSpec {
        name:"get_plc_points",
        help:tr_const!("Lists every PLC channel with its module, address, symbol name and physical pins"),
        params:&[optional("representations",Kind::Bool,tr_const!("Include every graphical representation of each logical PLC channel"))],run: |c, a| get_plc_points(c.project(), a),
    },
    CtxSpec {
        name: "get_plc_hardware",
        help: tr_const!("Shows the PLC hardware configuration: stations with racks, slots, modules and address ranges, bus systems, port connections and the problems found"),
        params: &[],
        run: |c, a| get_plc_hardware(c.project(), a),
    },
    CtxSpec {
        name: "list_device_descriptions",
        help: tr_const!("Lists the device descriptions of PLC hardware: imported ones, from the project parts and the built-in generic ones"),
        params: &[optional("filter", Kind::Str, tr_const!("Text in id, name or order number"))],
        run: |c, a| list_device_descriptions(c.project(), a),
    },
    CtxSpec {
        name:"set_plc_channel",
        help:tr_const!("Changes one channel of a complete PLC module symbol"),
        params:&[
            param("symbol",Kind::Int,tr_const!("Symbol ID")),
            param("channel",Kind::Int,tr_const!("Zero-based PLC channel index")),
            optional("address",Kind::Str,tr_const!("Address")),
            optional("symbolic",Kind::Str,tr_const!("Symbolic address")),
            optional("comment",Kind::Str,tr_const!("Comment")),
            optional("data_type",Kind::Str,tr_const!("Data type")),
        ],run:set_plc_channel,
    },
    CtxSpec {
        name: "configure_plc_hardware",
        help: tr_const!("Automatic hardware configuration: stations for CPUs and bus couplers, bus systems, cards to stations, slots, start addresses, point addresses, IP addresses and a line topology"),
        params: &[optional("cables", Kind::Bool, tr_const!("Also create a bus cable for every connection without cable"))],
        run: configure_plc_hardware,
    },
    CtxSpec {
        name: "set_station",
        help: tr_const!("Creates or changes a PLC station (controller, remote I/O, drive, HMI). Changing the address scheme converts the addresses of its points"),
        params: &[
            param("name", Kind::Str, STATION),
            optional("new_name", Kind::Str, tr_const!("Renames the station")),
            optional("kind", Kind::Str, tr_const!("controller, io_device, drive, hmi or other")),
            optional("tag", Kind::Str, tr_const!("Device tag of the CPU / bus coupler, e.g. -A0")),
            optional("device", Kind::Str, tr_const!("Device description id of the head (list_device_descriptions)")),
            optional("scheme", Kind::Str, tr_const!("Address scheme: siemens, iec, rockwell or the name of one of list_address_schemes")),
            optional("network", Kind::Str, tr_const!("Bus system name")),
            optional("address", Kind::Str, tr_const!("IP address or bus address")),
            SUBNET_MASK,
            INTERFACE,
            LOGICAL_NETWORK,
            MASTER,
            optional("device_number", Kind::Int, tr_const!("Device number on the bus")),
            optional("controller", Kind::Str, tr_const!("Remote I/O: station of the controller")),
            optional("comment", Kind::Str, tr_const!("Comment")),
            optional("configuration", Kind::Str, tr_const!("Configuration project name (empty: none)")),
        ],
        run: set_station,
    },
    CtxSpec {
        name: "list_address_schemes",
        help: tr_const!("Lists the PLC address schemes of the project and its standards: their formats, an example of each at byte 2 bit 1, the standard a scheme comes from (general: the project's own) and the stations that use it"),
        params: &[],
        run: |c, _| Ok(address_schemes(c.project())),
    },
    CtxSpec {
        name: "set_address_scheme",
        help: tr_const!("Adds or changes a PLC address scheme, a library item: how the addresses of the stations that use it read; their addresses follow. A format is text with counters in braces: {byte}, {bit} (0 to 7), {word}, {bit16} (0 to 15 in a word) or {point} (all bits); {point+1} counts from 1, {bit:02} fills up with zeros, {point:o} is octal, {byte:x} hexadecimal. A station takes it with set_station --scheme"),
        params: &[
            param("name", Kind::Str, tr_const!("Name of the scheme")),
            optional("input", Kind::Str, tr_const!("Digital inputs, e.g. X{point:03o}")),
            optional("output", Kind::Str, tr_const!("Digital outputs, e.g. Y{point:03o}")).no_file(),
            optional("analog_input", Kind::Str, tr_const!("Analog inputs, e.g. D{word} (empty: IW{byte})")),
            optional("analog_output", Kind::Str, tr_const!("Analog outputs, e.g. R{word} (empty: QW{byte})")),
            optional("remove", Kind::Bool, tr_const!("Remove the scheme instead")),
        ],
        run: set_address_scheme,
    },
    CtxSpec {
        name: "list_plc_numbering",
        help: tr_const!("Lists the schemes that number terminals, pins and devices with the data of the PLC points they are connected to, and what a scheme can have: the placeholders of a format, the extents and what a net goes on behind"),
        params: &[],
        run: |c, _| Ok(numbering::list(c.project())),
    },
    CtxSpec {
        name: "set_plc_numbering",
        help: tr_const!("Adds or changes a scheme that numbers with PLC data (only the given settings). A format is text with placeholders in braces (list_plc_numbering), e.g. {address} or {letter}{byte:3}.{bit}, where :3 fills up with zeros; a part in square brackets is left out while a placeholder in it is empty"),
        params: &[
            param("name", Kind::Str, tr_const!("Name of the scheme")),
            optional("new_name", Kind::Str, tr_const!("New name of the scheme")),
            optional_values("group", tr_const!("What the format and the extent are for: terminals (default), pins or devices"), numbering::GROUPS),
            optional("format", Kind::Str, tr_const!("Format of the designations of the group; empty: the scheme does not number it")),
            optional_values("extent", tr_const!("How far from the PLC point: first_target (default), net, first_sensor (up to the first sensor of an input or actuator of an output) or each_sensor (up to every one)"), numbering::EXTENTS),
            optional("groups", Kind::List, tr_const!("All groups at once instead of group, format and extent: objects with group, format and extent; what is not named is not numbered")),
            optional("beyond", Kind::Str, tr_const!("What a net goes on behind, separated by commas: terminals, pins, contacts; empty: nothing")),
            optional("remove", Kind::Bool, tr_const!("Remove the scheme instead")),
        ],
        run: numbering::set,
    },
    CtxSpec {
        name: "number_with_plc_data",
        help: tr_const!("Gives the terminals, pins and devices connected to PLC inputs and outputs the designations of a scheme (set_plc_numbering): of the points on the given pages or with the given IDs, without them of the whole project. What would get a designation that is taken, and what is on a released page, stays and is listed with the reason"),
        params: &[
            optional("scheme", Kind::Str, tr_const!("Name of the scheme; not needed when the project has one")),
            optional("pages", Kind::Str, tr_const!("Only the PLC points on these pages (names separated by commas)")),
            optional("points", Kind::Ids, tr_const!("Only the PLC points with these symbol IDs")),
            optional_values("overwrite", tr_const!("Which designations are replaced: all (default), numbered (only those marked as numbered with PLC data) or open (only those still to be numbered, with a ?)"), &openecraft_core::plc_numbering::Overwrite::KEYS),
            optional("mark", Kind::Bool, tr_const!("Mark what is numbered as numbered with PLC data (default true)")),
            optional("dry_run", Kind::Bool, tr_const!("Only list the old and new designations, change nothing")),
        ],
        run: numbering::run,
    },
    CtxSpec {
        name: "remove_station",
        help: tr_const!("Removes a station; its cards stay unassigned, its bus connections are removed"),
        params: &[param("name", Kind::Str, STATION)],
        run: remove_station,
    },
    CtxSpec {
        name: "set_plc_card",
        help: tr_const!("Sets PLC card hardware; preserves channel addresses unless address parameters or readdress are supplied"),
        params: &[
            param("card", Kind::Str, tr_const!("Card tag, e.g. -A1")),
            optional("station", Kind::Str, tr_const!("Station name (empty: unassigned)")),
            optional("rack", Kind::Int, tr_const!("Rack number")),
            optional("slot", Kind::Int, tr_const!("Slot number")),
            optional("start_byte", Kind::Int, tr_const!("First byte of the inputs (and outputs)")),
            optional("output_byte", Kind::Int, tr_const!("First byte of the outputs if it differs; -1 removes it")),
            optional("areas", Kind::Str, tr_const!("Address areas as I0:16, Q4:8 (inputs or outputs, start byte, size in bits); they set the start bytes; empty: from the start bytes and the description")),
            optional("device", Kind::Str, tr_const!("Device description id (empty: from the parts)")),
            optional("description", Kind::Str, tr_const!("Card name")),
            optional("readdress", Kind::Bool, tr_const!("Rebuild channel addresses from the card configuration")),
            optional("cpu", Kind::Bool, tr_const!("The card holds the CPU of its station")),
            optional("cpu_name", Kind::Str, tr_const!("CPU identifier of a CPU card, without a period")),
            optional("bus_coupler", Kind::Bool, tr_const!("The card is the bus coupler of its station")),
            optional("power_supply", Kind::Bool, tr_const!("The card is a power supply")),
            optional("bus_distributor", Kind::Bool, tr_const!("The card is a bus distribution device")),
            optional("on_head", Kind::Bool, tr_const!("The card is placed on or integrated in the head station of its rack")),
            optional("ports_at_head", Kind::Bool, tr_const!("The bus ports of a card plugged into the head station of its rack are managed there")),
        ],
        run: set_plc_card,
    },
    CtxSpec {
        name: "set_plc_subdevice",
        help: tr_const!("Creates, changes or removes a subdevice of a PLC card: an integrated module with an address range of its own"),
        params: &[
            param("card", Kind::Str, tr_const!("Card tag, e.g. -A1")),
            param("index", Kind::Int, tr_const!("Index of the subdevice, 1 to 12")),
            optional("name", Kind::Str, tr_const!("Name")),
            optional("position", Kind::Str, tr_const!("Slot or module position")),
            optional("input_start", Kind::Int, tr_const!("First byte of the inputs; -1 removes it")),
            optional("output_start", Kind::Int, tr_const!("First byte of the outputs; -1 removes it")),
            optional("input_bits", Kind::Int, tr_const!("Data length of the inputs in bits")),
            optional("output_bits", Kind::Int, tr_const!("Data length of the outputs in bits")),
            optional("safety_source", Kind::Str, tr_const!("Safety source address")),
            optional("safety_target", Kind::Str, tr_const!("Safety target address")),
            optional("type_designation", Kind::Str, tr_const!("PLC type designation of an independent subdevice")),
            optional("file_index", Kind::Str, tr_const!("Index in the device description file with its prefix D/, R/, DAP/ or M/, e.g. M/1000")).no_file(),
            optional("remove", Kind::Bool, tr_const!("Removes the subdevice")),
        ],
        run: set_plc_subdevice,
    },
    CtxSpec {
        name: "set_plc_point",
        help: tr_const!("Sets the function definition group of a PLC point and the subdevice of its card that addresses it"),
        params: &[
            param("symbol", Kind::Int, tr_const!("Symbol ID")),
            optional("group", Kind::Str, tr_const!("Function definition group: io, power_supply, card_supply or variable")),
            optional("subdevice", Kind::Int, tr_const!("Index of the subdevice of the card, 1 to 12; 0: the card itself")),
            optional("channel", Kind::Str, tr_const!("Channel designation (empty: that of the function template of the card's part)")),
            optional("signal_type", Kind::Str, tr_const!("Signal type: DI, DO, AI, AO, F-DI, F-DO, or two of them for a multi-function point, e.g. DI/DO")),
            optional("signal_range", Kind::Str, tr_const!("Signal range, e.g. 0-10 V or 4-20 mA")),
            optional("data_type", Kind::Str, tr_const!("Data type, which sets the data length: BOOL, BYTE, WORD, DWORD, INT, DINT, REAL")),
            optional("not_addressed", Kind::Bool, tr_const!("Leaves the point out of addressing: it keeps its address")),
            optional("symbolic", Kind::Str, tr_const!("Symbolic address entered (empty: the one target tracking determines)")),
            optional("target_search", Kind::Bool, tr_const!("Determine the symbolic address by sensor / actuator search (false: without search)")),
            optional("active", Kind::Bool, tr_const!("The point is the active one of its safety channel pair")),
            optional("readdress", Kind::Bool, tr_const!("Rebuild channel addresses from the card configuration")),
        ],
        run: set_plc_point,
    },
    CtxSpec {
        name: "set_plc_card_point",
        help: tr_const!("Creates, changes or removes a point a PLC card keeps without a placed symbol; it is listed as unplaced until a point of the card with its designation is placed, which takes the channel data it lacks from it"),
        params: &[
            param("card", Kind::Str, tr_const!("Card tag, e.g. -A1")),
            param("designation", Kind::Str, tr_const!("Connection point designation, unique on the card")),
            optional("channel", Kind::Str, tr_const!("Channel designation")),
            optional("signal_type", Kind::Str, tr_const!("Signal type: DI, DO, AI, AO, F-DI, F-DO, or two of them for a multi-function point, e.g. DI/DO")),
            optional("signal_range", Kind::Str, tr_const!("Signal range, e.g. 0-10 V or 4-20 mA")),
            optional("data_type", Kind::Str, tr_const!("Data type, which sets the data length: BOOL, BYTE, WORD, DWORD, INT, DINT, REAL")),
            optional("address", Kind::Str, tr_const!("PLC address, e.g. I0.3")),
            optional("symbolic", Kind::Str, tr_const!("Symbolic address")),
            optional("comment", Kind::Str, tr_const!("Function text")),
            optional("remove", Kind::Bool, tr_const!("Removes the point")),
        ],
        run: set_plc_card_point,
    },
    CtxSpec {
        name: "set_drive",
        help: tr_const!("Puts a function into a drive or takes it out of one (drive names 1 to 64 of the function) and sets its device type"),
        params: &[
            param("symbol", Kind::Int, tr_const!("Symbol ID")),
            optional("drive", Kind::Str, tr_const!("Drive name; empty: takes the function out of the drive of the index")),
            optional("index", Kind::Int, tr_const!("Index of the drive name, 1 to 64 (default: the one of the drive, else the first free one)")),
            optional("device_type", Kind::Str, tr_const!("Device type of the function, e.g. synchronous motor, converter, encoder (empty: that of its part)")),
        ],
        run: set_drive,
    },
    CtxSpec {
        name: "get_drives",
        help: tr_const!("Lists the drives with their functions and device types"),
        params: &[],
        run: |c, a| get_drives(c.project(), a),
    },
    CtxSpec {
        name: "move_plc_card",
        help: tr_const!("Moves a PLC card in the table of its rack; number_rack then numbers the slots in that order"),
        params: &[
            param("card", Kind::Str, tr_const!("Card tag, e.g. -A1")),
            optional("before", Kind::Str, tr_const!("Card of the same rack to put it before (empty: at the end)")),
        ],
        run: move_plc_card,
    },
    CtxSpec {
        name: "number_rack",
        help: tr_const!("Numbers the slots of the cards of a rack in the order of its table"),
        params: &[
            param("station", Kind::Str, STATION),
            param("number", Kind::Str, tr_const!("Rack number")),
            optional("start", Kind::Int, tr_const!("First slot (default 0)")),
            optional("step", Kind::Int, tr_const!("Increment (default 1)")),
            optional("cards", Kind::Str, tr_const!("Only these cards, separated by commas")),
        ],
        run: number_rack,
    },
    CtxSpec {
        name: "address_station",
        help: tr_const!("Addresses the PLC cards of a station one after the other in the order of their racks; refused while cards or addresses would clash"),
        params: &[
            param("station", Kind::Str, STATION),
            optional("remote", Kind::Bool, tr_const!("Also the remote stations of this controller, by device number")),
            optional("input_start", Kind::Int, tr_const!("First byte of the inputs (none: that of the cards now)")),
            optional("output_start", Kind::Int, tr_const!("First byte of the outputs (none: that of the cards now)")),
            optional("analog_input_start", Kind::Int, tr_const!("First byte of the analog input cards (none: they run on with the inputs)")),
            optional("analog_output_start", Kind::Int, tr_const!("First byte of the analog output cards (none: they run on with the outputs)")),
            optional("dry_run", Kind::Bool, tr_const!("Only lists the new addresses and what would clash")),
        ],
        run: address_station,
    },
    CtxSpec {
        name: "list_plc_places",
        help: tr_const!("Lists the points of the PLC cards inputs and outputs can be moved from and to (move_plc_points): the drawn ones, those the cards keep without a symbol and those the function templates of their parts offer"),
        params: &[
            optional("card", Kind::Str, tr_const!("Card tag, e.g. -A1 (default: all)")),
            optional("free", Kind::Bool, tr_const!("Only the points nothing is assigned to")),
        ],
        run: |c, a| moving::list(c.project(), a),
    },
    CtxSpec {
        name: "move_plc_points",
        help: tr_const!("Moves PLC inputs and outputs to other points of their card or of another one: the drawn point keeps its place, its wires, its symbolic address and its function text and takes the designation, the address and the channel data of the target. The point it leaves stays free on its card. Names given with PLC data are not changed; those that no longer fit are listed, and so are the safety channel pairs the move takes apart"),
        params: &[
            param("from", Kind::Str, tr_const!("The points to move, separated by commas: card and designation, e.g. -A1:3, or an address only one point has")),
            param("to", Kind::Str, tr_const!("As many targets in the same order, points of the same kind")),
            optional("channels", Kind::Bool, tr_const!("The other points of the channel move too (default true); false: only the points named")),
            optional("swap", Kind::Bool, tr_const!("A target in use is exchanged with the point moved to it; without it that is refused")),
            optional("dry_run", Kind::Bool, tr_const!("Only lists the old and new addresses, changes nothing")),
        ],
        run: moving::run,
    },
    CtxSpec {
        name: "set_configuration_project",
        help: tr_const!("Creates, renames or removes a configuration project, which groups PLC stations for an exchange"),
        params: &[
            param("name", Kind::Str, tr_const!("Configuration project name, without a period")),
            optional("new_name", Kind::Str, tr_const!("Renames the configuration project")),
            optional("comment", Kind::Str, tr_const!("Comment")),
            optional("remove", Kind::Bool, tr_const!("Removes the configuration project; its stations stay without one")),
        ],
        run: set_configuration_project,
    },
    CtxSpec {
        name: "set_rack",
        help: tr_const!("Creates or changes a rack of a PLC station"),
        params: &[
            param("station", Kind::Str, STATION),
            param("number", Kind::Str, tr_const!("Rack number")),
            optional("slots", Kind::Int, tr_const!("Number of slots (0: no limit)")),
            optional("part", Kind::Str, tr_const!("Part number")),
        ],
        run: set_rack,
    },
    CtxSpec {
        name: "remove_rack",
        help: tr_const!("Removes a rack of a PLC station; its cards stay on the station without rack"),
        params: &[param("station", Kind::Str, STATION), param("number", Kind::Str, tr_const!("Rack number"))],
        run: remove_rack,
    },
    CtxSpec {
        name: "set_bus_system",
        help: tr_const!("Creates or changes a bus system (PROFINET, EtherCAT, …)"),
        params: &[
            param("name", Kind::Str, tr_const!("Bus system name, e.g. PN/IE_1")),
            optional("kind", Kind::Str, tr_const!("Kind of bus system by its key or name, e.g. profinet, ethercat or io_link (list_bus_kinds)")),
            optional("subnet", Kind::Str, tr_const!("First address of the subnet, e.g. 192.168.0.0")),
            optional("new_name", Kind::Str, tr_const!("Renames the bus system")),
            optional("remove", Kind::Bool, tr_const!("Removes the bus system with its connections")),
        ],
        run: set_bus_system,
    },
    CtxSpec {
        name: "list_bus_kinds",
        help: tr_const!("Lists the kinds of bus systems: key, name, whether their devices have an IP address, whether a port takes two cables of a line, and the usual ports of a device"),
        params: &[],
        run: |_, _| Ok(json!({ "kinds": BusKind::ALL.map(|k| json!({ "key": k.key(), "name": k.title(), "ip": k.ethernet(), "line": k.line_bus(), "ports": k.default_ports() })).to_vec() })),
    },
    CtxSpec {
        name: "set_bus_port",
        help: tr_const!("Creates or changes a bus port of a device that is no PLC station (drive, valve terminal, converter), so that it joins a bus system"),
        params: &[
            param("device", Kind::Str, tr_const!("Device tag, e.g. -T1")),
            param("port", Kind::Str, tr_const!("Port designation, e.g. X1 P1")),
            optional("new_name", Kind::Str, tr_const!("Renames the port")),
            optional("kind", Kind::Str, tr_const!("Kind of bus system by its key or name, e.g. profinet, ethercat or io_link (list_bus_kinds); empty: that of the bus system")),
            optional("network", Kind::Str, tr_const!("Bus system name")),
            optional("address", Kind::Str, tr_const!("IP address or bus address")),
            SUBNET_MASK,
            INTERFACE,
            LOGICAL_NETWORK,
            MASTER,
        ],
        run: set_bus_port,
    },
    CtxSpec {
        name: "remove_bus_port",
        help: tr_const!("Removes a bus port of a device with its bus connections"),
        params: &[param("device", Kind::Str, tr_const!("Device tag, e.g. -T1")), param("port", Kind::Str, tr_const!("Port designation, e.g. X1 P1"))],
        run: remove_bus_port,
    },
    CtxSpec {
        name: "connect_ports",
        help: tr_const!("Connects two ports of stations or devices with a network cable; connections already on these ports are replaced"),
        params: &[
            param("a", Kind::Str, tr_const!("First port as station:port or device:port, e.g. PLC1:X1 P2")),
            param("b", Kind::Str, tr_const!("Second port as station:port or device:port")),
            optional("cable", Kind::Str, tr_const!("Cable tag")),
            optional("create_cable", Kind::Bool, tr_const!("Creates a bus cable for the connection (without cable tag)")),
        ],
        run: connect_ports,
    },
    CtxSpec {
        name: "create_bus_cables",
        help: tr_const!("Creates a cable of the bus type (type, cores, cross-section) for every bus connection without cable"),
        params: &[],
        run: create_bus_cables,
    },
    CtxSpec {
        name: "connect_drawn_ports",
        help: tr_const!("Enters the bus connections drawn in the schematic into the PLC hardware: a line between two connection points that are bus ports of their devices. A port that is full gives up a connection that is not drawn; the answer names what was not connected and why"),
        params: &[],
        run: connect_drawn_ports,
    },
    CtxSpec {
        name: "import_automationml",
        help: tr_const!("Imports a PLC hardware configuration from AutomationML (e.g. exported from TIA Portal): stations, modules, addresses, subnets, port connections and tag comments"),
        params: &[
            param("text", Kind::Str, tr_const!("AutomationML content")),
            optional("dry_run", Kind::Bool, tr_const!("Only shows what would change")),
            optional("language", Kind::Str, tr_const!("Language of the project the function texts are in where the file does not say it (default: the source language)")).no_file(),
            optional("mark_missing", Kind::Bool, tr_const!("Marks the cards of the stations and their points the file does not have for deletion; nothing is deleted")),
        ],
        run: import_automationml,
    },
    CtxSpec {
        name: "check_plc_export",
        help: tr_const!("Lists what another program may miss in the AutomationML file of the PLC hardware: stations and cards without a type designation, card names used twice on a rack, points without a symbolic address or with one used twice"),
        params: &[optional("configuration", Kind::Str, tr_const!("Only the stations of this configuration project, with what is on their bus systems (default: all)"))],
        run: check_plc_export,
    },
    CtxSpec {
        name: "disconnect_port",
        help: tr_const!("Removes the bus connection of a port"),
        params: &[param("port", Kind::Str, tr_const!("Port as station:port or device:port"))],
        run: disconnect_port,
    },
];

const STATION: &str = tr_const!("Station name, e.g. PLC1");
const SUBNET_MASK: Param = optional("subnet_mask", Kind::Str, tr_const!("Subnet mask of an Ethernet based bus system, e.g. 255.255.255.0"));
const INTERFACE: Param = optional("interface", Kind::Str, tr_const!("Name of the bus interface: the ports of one share an address"));
const LOGICAL_NETWORK: Param = optional("logical_network", Kind::Str, tr_const!("Logical network in the bus system, e.g. the master system"));
const MASTER: Param = optional("master", Kind::Bool, tr_const!("Whether it is the master of its logical network"));

/// Takes over what `a` says of the network data; a text that is no subnet mask is refused.
fn set_net(net: &mut plc_hw::PortNet, a: &Args) -> Result<(), String> {
    let text = |key: &str| a.str(key).map(|v| v.trim().to_string());
    if let Some(mask) = text("subnet_mask") {
        if !mask.is_empty() && !plc_hw::PortNet::is_mask(&mask) {
            return Err(crate::coded(crate::ErrorKind::OutOfRange, tr_fmt!("{} is no subnet mask", mask)));
        }
        net.subnet_mask = mask;
    }
    if let Some(v) = text("interface") {
        net.interface = v;
    }
    if let Some(v) = text("logical_network") {
        net.logical_network = v;
    }
    if let Some(on) = a.value("master").and_then(Value::as_bool) {
        net.master = on;
    }
    Ok(())
}

/// Adds the network data to the row of a station or port, only what is set.
fn net_json(net: &plc_hw::PortNet, row: &mut Value) {
    if let (Value::Object(row), Ok(Value::Object(net))) = (row, serde_json::to_value(net)) {
        row.extend(net);
    }
}

pub fn description_json(d: &DeviceDescription) -> Value {
    json!({
        "id": d.id,
        "name": d.title(),
        "manufacturer": d.manufacturer,
        "order_number": d.order_number,
        "kind": format!("{:?}", d.kind),
        "inputs": d.inputs,
        "outputs": d.outputs,
        "input_bytes": d.input_bytes,
        "output_bytes": d.output_bytes,
        "slots": d.slots,
        "ports": d.ports.iter().map(|p| json!({ "name": p.name, "bus": p.bus.key() })).collect::<Vec<_>>(),
        "source": if d.source.is_empty() { "built-in" } else { d.source.as_str() },
    })
}

/// The structure data of a card (F10.1): its roles and CPU, only those set, and its subdevices.
fn structure_json(c: &openecraft_core::model::PlcCard, row: &mut Value) {
    for (key, on) in [("cpu", c.cpu), ("bus_coupler", c.bus_coupler), ("power_supply", c.power_supply), ("bus_distributor", c.bus_distributor), ("on_head", c.on_head), ("ports_at_head", c.ports_at_head)] {
        if on {
            row[key] = true.into();
        }
    }
    if !c.cpu_name.is_empty() {
        row["cpu_name"] = c.cpu_name.clone().into();
    }
    if !c.subdevices.is_empty() {
        row["subdevices"] = serde_json::to_value(&c.subdevices).unwrap_or_default();
    }
}

pub fn hardware_json(prj: &Project) -> Value {
    let hw = &prj.plc;
    let stations: Vec<Value> = hw
        .stations
        .iter()
        .map(|st| {
            let modules: Vec<Value> = plc_hw::modules(prj, st.id)
                .iter()
                .map(|m| {
                    let mut row = json!({
                        "card": m.card,
                        "rack": m.rack,
                        "slot": m.slot,
                        "device": m.description.as_ref().map(|d| d.id.clone()),
                        "inputs": [m.inputs_used, m.description.as_ref().map(|d| d.inputs)],
                        "outputs": [m.outputs_used, m.description.as_ref().map(|d| d.outputs)],
                        "input_range": [m.input_start, m.input_bytes],
                        "output_range": [m.output_start, m.output_bytes],
                        "areas": m.areas.iter().map(ToString::to_string).collect::<Vec<_>>(),
                    });
                    if let Some(c) = prj.plc_cards.get(&m.card) {
                        structure_json(c, &mut row);
                    }
                    row
                })
                .collect();
            let mut row = json!({
                "name": st.name,
                "kind": st.kind.key(),
                "tag": st.tag,
                "device": plc_hw::station_description(prj, st).map(|d| d.id),
                "scheme": st.scheme_key(),
                "network": if st.network_name.is_empty() { prj.plc.bus_name(st.bus) } else { &st.network_name },
                "address": st.address,
                "device_number": st.device_number,
                "controller": hw.controller_name(st),
                "comment": st.comment,
                "ports": plc_hw::ports(prj, st).iter().map(|p| p.name.clone()).collect::<Vec<_>>(),
                "configuration": hw.station_configuration(st),
                "racks": st.racks.iter().map(|r| json!({ "number": r.number, "slots": r.slots, "part": r.part, "cards": plc_hw::rack_cards(prj, r.id) })).collect::<Vec<_>>(),
                "modules": modules,
            });
            net_json(&st.net, &mut row);
            row
        })
        .collect();
    let unassigned: Vec<String> = openecraft_core::plc::cards(prj).into_iter().filter(|c| plc_hw::station_of(prj, c).is_none()).collect();
    json!({
        "stations": stations,
        "unassigned_cards": unassigned,
        "configurations": hw.configurations.iter().map(|c| json!({ "name": c.name, "comment": c.comment, "stations": hw.stations.iter().filter(|s| s.configuration == c.id).map(|s| s.name.clone()).collect::<Vec<_>>() })).collect::<Vec<_>>(),
        "bus_systems": hw.networks.iter().map(|n| json!({ "name": n.name, "kind": n.kind.key(), "subnet": n.subnet })).collect::<Vec<_>>(),
        "bus_ports": hw.ports.iter().map(|p| {
            let mut row = json!({ "device": p.device, "port": p.name, "kind": p.kind.key(), "network": if p.network_name.is_empty() { hw.bus_name(p.bus) } else { &p.network_name }, "address": p.address });
            net_json(&p.net, &mut row);
            if let Some(head) = plc_hw::superior(prj, p.device.as_str()) {
                row["managed_at"] = head.into();
            }
            row
        }).collect::<Vec<_>>(),
        "connections": hw.connections.iter().map(|c| json!({ "network": if c.network_name.is_empty() { hw.bus_name(c.bus) } else { &c.network_name }, "a": hw.port_text(&c.a), "b": hw.port_text(&c.b), "cable": c.cable })).collect::<Vec<_>>(),
        "bus_cables": prj.cables.iter().filter(|c| c.bus.is_some() || !plc_hw::cable_links(prj, &c.tag).is_empty()).map(|c| json!({
            "cable": c.tag,
            "type": c.cable_type,
            "bus": c.bus.map(|b| b.key()),
            "cores": c.cores,
            "length_m": c.length,
            "connections": plc_hw::cable_links(prj, &c.tag).len(),
        })).collect::<Vec<_>>(),
        "problems": plc_hw::problems(prj).into_iter().map(|i| i.message()).collect::<Vec<_>>(),
    })
}

fn get_plc_hardware(prj: &Project, _: &Args) -> Result<Value, String> {
    Ok(hardware_json(prj))
}

fn get_plc_points(prj:&Project,a:&Args)->Result<Value,String> {
    let closed=openecraft_core::netlist::Netlist::build(prj,true);
    let nl=openecraft_core::netlist::as_drawn(prj,&closed);
    let points=if a.flag("representations") {openecraft_core::plc::representations(prj,&nl)} else {openecraft_core::plc::points(prj,&nl)};
    Ok(json!(points.iter().map(|p| {
        let channels=openecraft_core::plc::channels::definitions(prj,p.id);
        let pins=p.channel_index.and_then(|i|channels.get(i)).map(|c|c.pins.clone()).unwrap_or_default();
        json!({"symbol":p.id,"channel":p.channel_index,"card":p.card,"address":p.address,"input":p.direction,
               "kind":p.io_kind(),"designation":p.channel,"terminal":p.terminal,"pins":pins,"comment":p.function_text,
               "symbolic":p.shown_symbolic(),"symbolic_entered":p.symbolic,"symbolic_determined":p.determined,"data_type":p.data_type,"signal_type":p.signal_type,"signal_range":p.signal_range,"fail_safe":p.fail_safe,"active":p.active,"placed":true,"group":p.group.code(),"subdevice":p.subdevice,"connected":p.connected,"page":prj.pages[p.page].name,
               "binding":p.channel_index.and_then(|index|prj.pages[p.page].symbols[p.sym].plc_bindings.get(&index)),
               "hardware_index":p.channel_index.and_then(|index|openecraft_core::model::plc_hw::bindings::index(prj,p.id,index))})
    }).chain(openecraft_core::plc::unplaced_points(prj).into_iter().map(|(card,p)| card_point_json(card,p))).collect::<Vec<_>>()))
}

/// A point a card keeps without a placed symbol (F10.2).
fn card_point_json(card: &str, p: &plc_hw::CardPoint) -> Value {
    json!({"card": card, "designation": p.designation, "placed": false, "channel": p.channel, "signal_type": p.signal_type,
           "signal_range": p.signal_range, "data_type": p.data_type, "address": p.address, "symbolic": p.symbolic, "comment": p.comment})
}

/// A signal type of one or two functions (E-10-013) as the property lists it (`di / do`: `DI/DO`), or none.
fn signal_type(a: &Args) -> Result<Option<String>, String> {
    let Some(t) = a.str("signal_type").map(str::trim) else { return Ok(None) };
    let functions = plc_hw::signal_functions(t);
    let known = match functions[..] {
        [] => t.is_empty(),
        [_] => true,
        [a, b] => a != b,
        _ => false,
    };
    if !known || !t.is_empty() && functions.len() != t.split('/').count() {
        return Err(crate::coded(crate::ErrorKind::OutOfRange, tr_fmt!("Unknown signal type: {}", t)));
    }
    let mut names: Vec<String> = t.split('/').map(|n| n.trim().to_ascii_uppercase()).collect();
    // The input first.
    names.sort_by_key(|n| n.ends_with('O'));
    Ok(Some(names.join("/")))
}

fn set_plc_card_point(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    ctx.edit(|prj| {
        let card = card_of(prj, a)?.to_string();
        let designation = a.req("designation").trim().to_string();
        if designation.is_empty() {
            return Err(tr_fmt!("Missing parameter: {}", "designation"));
        }
        let kind = signal_type(a)?;
        let points = &mut prj.plc_cards.entry(card.clone()).or_default().points;
        let at = points.iter().position(|p| p.designation.trim() == designation);
        if a.flag("remove") {
            let at = at.ok_or_else(|| crate::coded(crate::ErrorKind::NotFound, tr_fmt!("No connection point {}", format!("{card}:{designation}"))))?;
            points.remove(at);
            return Ok(json!({"card": card, "designation": designation, "removed": true}));
        }
        let at = at.unwrap_or_else(|| {
            points.push(plc_hw::CardPoint { designation: designation.clone(), ..Default::default() });
            points.len() - 1
        });
        let p = &mut points[at];
        if let Some(t) = kind {
            p.signal_type = t;
        }
        for (key, field) in [("channel", &mut p.channel), ("signal_range", &mut p.signal_range), ("data_type", &mut p.data_type), ("address", &mut p.address), ("symbolic", &mut p.symbolic), ("comment", &mut p.comment)] {
            if let Some(v) = a.str(key) {
                *field = v.trim().to_string();
            }
        }
        let p = p.clone();
        let placed = !openecraft_core::plc::unplaced_points(prj).iter().any(|(c, q)| *c == card && q.designation == p.designation);
        let mut v = card_point_json(&card, &p);
        v["placed"] = placed.into();
        Ok(v)
    })
}

fn set_plc_channel(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    ctx.edit(|prj| {
        let id=int_in(a,"symbol",1,NO_LIMIT)?.unwrap_or(0) as u64;
        let index=int_in(a,"channel",0,NO_LIMIT)?.unwrap_or(0) as usize;
        if index>=openecraft_core::plc::channels::definitions(prj,id).len() {return Err(crate::coded(crate::ErrorKind::NotFound, tr_fmt!("No connection point {}",format!("{id}:{index}"))));}
        let mut changed=false;
        for (param,field) in [("address","address"),("symbolic","symbol"),("comment","comment"),("data_type","data_type")] {
            if let Some(value)=a.str(param) {changed|=openecraft_core::plc::channels::set(prj,id,index,field,value)?;}
        }
        Ok(json!({"changed":changed,"symbol":id,"channel":index}))
    })
}

fn configure_plc_hardware(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    ctx.edit(|prj| {
        let r = plc_hw::auto_configure(prj, a.flag("cables"));
        let mut v = hardware_json(prj);
        v["created"] = json!({ "stations": r.stations, "bus_systems": r.networks, "cards_assigned": r.assigned, "addresses_changed": r.addresses, "connections": r.connections, "cables": r.cables });
        Ok(v)
    })
}

fn set_station(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    ctx.edit(|prj| {
        // A station's own name as stored (an import keeps spaces) before the trimmed one of a new station.
        let raw = a.req("name");
        let name = if prj.plc.station(raw).is_some() { raw.to_string() } else { raw.trim().to_string() };
        if name.is_empty() && prj.plc.station(&name).is_none() {
            return Err(tr_fmt!("Missing parameter: {}", "name"));
        }
        let kind = a.str("kind").map(|k| StationKind::parse(k).ok_or_else(|| crate::coded(crate::ErrorKind::NotFound, tr_fmt!("Unknown station kind: {}", k)))).transpose()?;
        // A built-in scheme, or one of the library, whose addresses count as those of the default do.
        let scheme = a.str("scheme").map(|k| match Scheme::parse(k) {
            Some(s) => Ok((s, String::new())),
            None => prj.library_address_scheme(k.trim()).map(|s| (Scheme::default(), s.name.clone())).ok_or_else(|| crate::coded(crate::ErrorKind::NotFound, tr_fmt!("Unknown address scheme: {}", k))),
        }).transpose()?;
        if let Some(d) = a.str("device").filter(|d| !d.is_empty()) {
            if plc_hw::find_description(prj, d).is_none() {
                return Err(crate::coded(crate::ErrorKind::NotFound, tr_fmt!("No device description {}", d)));
            }
        }
        let bus = match a.str("network") {
            Some(n) if n.trim().is_empty() => Some(0),
            Some(n) => Some(prj.plc.network(n).or_else(|| prj.plc.network(n.trim())).map(|n| n.id).ok_or_else(|| crate::coded(crate::ErrorKind::NotFound, tr_fmt!("No bus system {}", n)))?),
            None => None,
        };
        let new_name = a.str("new_name").map(str::trim).filter(|n| !n.is_empty() && *n != name);
        if let Some(new) = new_name.filter(|n| prj.plc.station(n).is_some()) {
            return Err(crate::coded(crate::ErrorKind::NameConflict, tr_fmt!("Station {} exists already", new)));
        }
        let controller = match a.str("controller") {
            Some(c) if c.trim().is_empty() => Some(0),
            Some(c) => Some(prj.plc.station(c).or_else(|| prj.plc.station(c.trim())).map(|s| s.id).ok_or_else(|| crate::coded(crate::ErrorKind::NotFound, tr_fmt!("No station {}", c)))?),
            None => None,
        };
        let configuration = match a.str("configuration") {
            Some(c) if c.trim().is_empty() => Some(0),
            Some(c) => Some(prj.plc.configuration(c.trim()).map(|c| c.id).ok_or_else(|| crate::coded(crate::ErrorKind::NotFound, tr_fmt!("No configuration project {}", c.trim())))?),
            None => None,
        };
        if prj.plc.station(&name).is_none() {
            let id = prj.new_id();
            prj.plc.stations.push(Station { id, name: name.clone(), ..Default::default() });
        }
        let i = prj.plc.stations.iter().position(|st| st.name == name).unwrap();
        let old_scheme = prj.plc.stations[i].scheme;
        let held = scheme.as_ref().map(|_| plc_hw::schemes::Held::new(prj));
        {
            let st = &mut prj.plc.stations[i];
            st.kind = kind.unwrap_or(st.kind);
            if let Some((built_in, own)) = scheme {
                (st.scheme, st.address_scheme) = (built_in, own);
            }
            if let Some(bus) = bus {
                st.bus = bus;
                st.network_name.clear();
            }
            if let Some(v) = a.str("tag").filter(|v| st.tag != *v) {
                st.tag.set(v);
            }
            if let Some(c) = controller {
                st.controller = c;
                st.controller_name.clear();
            }
            if let Some(c) = configuration {
                st.configuration = c;
                st.configuration_name.clear();
            }
            for (key, field) in [
                ("device", &mut st.device),
                ("address", &mut st.address),
                ("comment", &mut st.comment),
            ] {
                if let Some(v) = a.str(key) {
                    *field = v.to_string();
                }
            }
            if let Some(n) = int_in(a, "device_number", 0, u32::MAX.into())? {
                st.device_number = n as u32;
            }
            set_net(&mut st.net, a)?;
        }
        let shown = held.map_or(0, |h| h.show(prj));
        let converted = shown + if prj.plc.stations[i].scheme != old_scheme { plc_hw::convert_addresses(prj) } else { 0 };
        // Cards, remote I/O and connections refer to the ID: a rename changes only the name.
        if let Some(new) = new_name {
            prj.plc.stations[i].name = new.to_string();
        }
        // Those an older file put on a station of this name, which did not exist then, are on it now.
        prj.plc.resolve_own_names();
        prj.plc.resolve_cards(&mut prj.plc_cards);
        prj.settle_racks();
        let mut v = hardware_json(prj);
        v["addresses_changed"] = converted.into();
        Ok(v)
    })
}

fn address_schemes(prj: &Project) -> Value {
    let list = plc_hw::schemes::all(prj).into_iter().map(|s| {
        let mut out = json!(s);
        out["examples"] = json!([s.bit(true, 2, 1), s.bit(false, 2, 1), s.word(true, 2), s.word(false, 2)]);
        out["standard"] = json!(prj.resolve(openecraft_core::model::address_schemes::KIND, &s.name).map(|r| r.standard));
        out["stations"] = json!(plc_hw::schemes::stations_with(prj, &s.name));
        out
    });
    json!({ "schemes": list.collect::<Vec<_>>() })
}

fn set_address_scheme(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    use openecraft_core::model::address_schemes::AddressScheme;
    ctx.edit(|prj| {
        let name = a.req("name").trim();
        let changed = if a.flag("remove") {
            plc_hw::schemes::remove(prj, name).map(|()| 0)?
        } else {
            let mut scheme = prj.library_address_scheme(name).cloned().unwrap_or_else(|| AddressScheme { name: name.into(), ..Default::default() });
            for (key, field) in [("input", &mut scheme.input), ("output", &mut scheme.output), ("analog_input", &mut scheme.analog_input), ("analog_output", &mut scheme.analog_output)] {
                if let Some(v) = a.str(key) {
                    *field = v.trim().into();
                }
            }
            plc_hw::schemes::set(prj, scheme)?
        };
        let mut v = address_schemes(prj);
        v["addresses_changed"] = changed.into();
        Ok(v)
    })
}

fn remove_station(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    ctx.edit(|prj| {
        let name = a.req("name");
        if prj.plc.station(name).is_none() {
            return Err(crate::coded(crate::ErrorKind::NotFound, tr_fmt!("No station {}", name)));
        }
        plc_hw::remove_station(prj, name);
        Ok(hardware_json(prj))
    })
}

fn set_plc_card(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    ctx.edit(|prj| {
        let card = a.req("card").to_string();
        plc_device(prj, &card)?;
        let cpu_name = a.str("cpu_name").map(str::trim);
        if let Some(n) = cpu_name.filter(|n| n.contains('.')) {
            return Err(crate::coded(crate::ErrorKind::OutOfRange, tr_fmt!("The name {} must not contain a period", n)));
        }
        if let Some(st) = a.str("station").filter(|st| !st.is_empty()) {
            if prj.plc.station(st).is_none() {
                return Err(crate::coded(crate::ErrorKind::NotFound, tr_fmt!("No station {}", st)));
            }
        }
        if let Some(d) = a.str("device").filter(|d| !d.is_empty()) {
            if plc_hw::find_description(prj, d).is_none() {
                return Err(crate::coded(crate::ErrorKind::NotFound, tr_fmt!("No device description {}", d)));
            }
        }
        let areas = a.str("areas").map(plc_hw::AddressArea::parse_list).transpose()?;
        let station = prj.plc.station_id(a.str("station").unwrap_or(""));
        let moved = a.str("station").is_some() && prj.plc_cards.get(&card).map_or(0, |c| c.station) != station;
        let held = moved.then(|| plc_hw::schemes::Held::new(prj));
        let c = prj.plc_cards.entry(card.clone()).or_default();
        let old = c.clone();
        if a.str("station").is_some() {
            c.station = station;
            c.station_name.clear();
        }
        if let Some(v) = a.str("device") {
            c.device = v.to_string();
        }
        if let Some(v) = int_in(a, "rack", 0, NO_LIMIT)? {
            c.rack = 0;
            c.rack_number = v.to_string();
        }
        if let Some(v) = int_in(a, "slot", 0, NO_LIMIT)? {
            c.slot = v.to_string();
        }
        if let Some(v) = int_in(a, "start_byte", 0, u32::MAX.into())? {
            c.start_byte = v as u32;
        }
        if let Some(v) = a.int("output_byte") {
            c.output_byte = (v >= 0).then_some(v as u32);
        }
        match areas {
            Some(areas) => c.set_areas(areas),
            None => c.follow_starts(&old),
        }
        if let Some(n) = cpu_name {
            c.cpu_name = n.to_string();
        }
        if let Some(d) = a.str("description") {
            c.description = d.trim().to_string();
        }
        for (key, field) in [("cpu", &mut c.cpu), ("bus_coupler", &mut c.bus_coupler), ("power_supply", &mut c.power_supply), ("bus_distributor", &mut c.bus_distributor), ("on_head", &mut c.on_head), ("ports_at_head", &mut c.ports_at_head)] {
            if let Some(v) = a.value(key).and_then(Value::as_bool) {
                *field = v;
            }
        }
        // The rack of that number of the card's station, made where it has none.
        prj.settle_racks();
        // Its place in the table of the rack it left says nothing about another one.
        if let Some(c) = prj.plc_cards.get_mut(&card).filter(|c| c.rack != old.rack) {
            c.sort_key.clear();
        }
        let shown = held.map_or(0, |h| h.show(prj));
        let readdress=a.flag("readdress") || a.int("start_byte").is_some() || a.int("output_byte").is_some() || a.str("areas").is_some_and(|t| !t.trim().is_empty())
            || a.int("slot").is_some() && plc_hw::scheme_of(prj,&card)==Scheme::Rockwell;
        let n = if readdress {openecraft_core::plc::readdress(prj, &card)} else {shown};
        let mut v = hardware_json(prj);
        v["addresses_changed"] = n.into();
        Ok(v)
    })
}

/// `card` is a PLC device (E-10-004): a PLC box of the schematic, a card already configured or a
/// device with a PLC part, placed or not.
fn plc_device(prj: &Project, card: &str) -> Result<(), String> {
    if plc_hw::is_plc_device(prj, card) { Ok(()) } else { Err(crate::coded(crate::ErrorKind::NotFound, tr_fmt!("{} is not a PLC device", card))) }
}

/// The card `card` of `a`, which has to be a PLC device.
fn card_of<'a>(prj: &Project, a: &'a Args) -> Result<&'a str, String> {
    let card = a.req("card");
    plc_device(prj, card)?;
    Ok(card)
}

fn set_plc_subdevice(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    ctx.edit(|prj| {
        let card = card_of(prj, a)?.to_string();
        let index = int_in(a, "index", 1, plc_hw::MAX_SUBDEVICES.into())?.unwrap_or(1) as u8;
        if let Some(f) = a.str("file_index").map(str::trim).filter(|f| !f.is_empty() && !plc_hw::Subdevice::FILE_PREFIXES.iter().any(|p| f.starts_with(p))) {
            return Err(crate::coded(crate::ErrorKind::OutOfRange, tr_fmt!("Index in file {} needs the prefix D/, R/, DAP/ or M/", f)));
        }
        let (input_bits, output_bits) = (int_in(a, "input_bits", 0, u32::MAX.into())?, int_in(a, "output_bits", 0, u32::MAX.into())?);
        let c = prj.plc_cards.entry(card.clone()).or_default();
        if a.flag("remove") {
            let before = c.subdevices.len();
            c.subdevices.retain(|s| s.index != index);
            if c.subdevices.len() == before {
                return Err(crate::coded(crate::ErrorKind::NotFound, tr_fmt!("PLC card {} has no subdevice {}", card, index)));
            }
            return Ok(hardware_json(prj));
        }
        if !c.subdevices.iter().any(|s| s.index == index) {
            c.subdevices.push(plc_hw::Subdevice { index, ..Default::default() });
            c.subdevices.sort_by_key(|s| s.index);
        }
        let s = c.subdevices.iter_mut().find(|s| s.index == index).unwrap();
        for (key, field) in [
            ("name", &mut s.name), ("position", &mut s.position), ("safety_source", &mut s.safety_source), ("safety_target", &mut s.safety_target),
            ("type_designation", &mut s.type_designation), ("file_index", &mut s.file_index),
        ] {
            if let Some(v) = a.str(key) {
                *field = v.trim().to_string();
            }
        }
        for (key, field) in [("input_start", &mut s.input_start), ("output_start", &mut s.output_start)] {
            if let Some(v) = a.int(key) {
                *field = u32::try_from(v).ok();
            }
        }
        s.input_bits = input_bits.map_or(s.input_bits, |n| n as u32);
        s.output_bits = output_bits.map_or(s.output_bits, |n| n as u32);
        Ok(hardware_json(prj))
    })
}

/// The page and the symbol of an ID, refused on a released page.
fn editable_symbol(prj: &Project, id: u64) -> Result<(usize, usize), String> {
    let at = prj.pages.iter().enumerate().find_map(|(pi, p)| p.symbols.iter().position(|s| s.id == id).map(|si| (pi, si)));
    let (pi, si) = at.ok_or_else(|| crate::coded(crate::ErrorKind::NotFound, tr_fmt!("No symbol with id {}", id)))?;
    if prj.pages[pi].locked {
        return Err(openecraft_core::model::released::Refusal::of(prj, [prj.pages[pi].id]).refuse());
    }
    Ok((pi, si))
}

fn set_plc_point(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    ctx.edit(|prj| {
        let id = int_in(a, "symbol", 1, NO_LIMIT)?.unwrap_or(0) as u64;
        let (pi, si) = editable_symbol(prj, id)?;
        let s = &prj.pages[pi].symbols[si];
        if !openecraft_core::plc::is_plc(&prj.symbol_table(), s) || prj.symbol(&s.sym).is_some_and(|d| !d.plc_channels.is_empty()) {
            return Err(crate::coded(crate::ErrorKind::NotFound, tr_fmt!("No connection point {}", id)));
        }
        let card = s.tag.clone();
        let subdevice = int_in(a, "subdevice", 0, plc_hw::MAX_SUBDEVICES.into())?;
        if let Some(code) = a.str("group").map(str::trim) {
            let group = plc_hw::PointGroup::ALL.into_iter().find(|g| g.code() == code || code.is_empty() && *g == plc_hw::PointGroup::Io)
                .ok_or_else(|| crate::coded(crate::ErrorKind::OutOfRange, tr_fmt!("Unknown function definition group: {}", code)))?;
            prj.put_function_value(id, "plc.function_group", if group == plc_hw::PointGroup::Io { "" } else { group.value() });
        }
        if let Some(n) = subdevice {
            prj.put_function_value(id, "plc.subdevice", &if n == 0 { String::new() } else { n.to_string() });
        }
        if let Some(on) = a.value("not_addressed").and_then(Value::as_bool) {
            prj.put_function_value(id, "plc.not_addressed", if on { "true" } else { "" });
        }
        if let Some(t) = signal_type(a)? {
            prj.put_function_value(id, "plc.signal_type", &t);
        }
        if let Some(search) = a.value("target_search").and_then(Value::as_bool) {
            prj.put_function_value(id, "plc.no_target_search", if search { "" } else { "true" });
        }
        for (param, key) in [("channel", "plc.channel_designation"), ("signal_range", "plc.signal_range"), ("data_type", "plc.data_type"), ("symbolic", "plc.symbolic")] {
            if let Some(v) = a.str(param) {
                prj.put_function_value(id, key, v.trim());
            }
        }
        if let Some(on) = a.value("active").and_then(Value::as_bool) {
            prj.put_function_value(id, "plc.active_channel", if on { "true" } else { "" });
        }
        openecraft_core::plc::clear_supply_address(prj, pi, si);
        let changed = if a.flag("readdress") { openecraft_core::plc::readdress(prj, &card) } else { 0 };
        let s = &prj.pages[pi].symbols[si];
        let pin = prj.symbol(&s.sym).and_then(|d| d.plc_channel.as_ref().and_then(|c| c.signal_terminal()).and_then(|t| d.pins.iter().position(|p| p.label == t))).unwrap_or(0);
        let template = openecraft_core::parts::pair_templates(prj, None, &card).pairs.into_iter().find(|(f, _)| f.id == id && f.channel.is_none()).map(|(_, t)| t);
        let data = openecraft_core::plc::channel_data(prj, s, s.pins.get(pin).map_or("", String::as_str), template.as_ref());
        Ok(json!({"symbol": id, "card": card, "group": openecraft_core::plc::point_group(prj, s).code(),
                  "subdevice": openecraft_core::plc::point_subdevice(prj, s), "address": s.label, "not_addressed": openecraft_core::plc::not_addressed(prj, s), "addresses_changed": changed,
                  "channel": data.channel, "signal_type": data.signal_type, "signal_range": data.signal_range, "data_type": data.data_type,
                  "symbolic": s.own(prj, "plc.symbolic").map(|v| v.trim().to_string()).unwrap_or_default(),
                  "target_search": s.own(prj, "plc.no_target_search").is_none_or(|v| v.trim() != "true")}))
    })
}

fn set_drive(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    ctx.edit(|prj| {
        let id = int_in(a, "symbol", 1, NO_LIMIT)?.unwrap_or(0) as u64;
        let (pi, si) = editable_symbol(prj, id)?;
        let index = int_in(a, "index", 1, plc_hw::MAX_DRIVES.into())?.map(|i| i as u16);
        let drive = a.str("drive").map(str::trim);
        let own = |prj: &Project, i: u16| prj.pages[pi].symbols[si].own(prj, &format!("function.drive[{i}]")).map(|v| v.trim().to_string()).unwrap_or_default();
        let index = match (index, drive) {
            (Some(i), _) => Some(i),
            (None, Some(d)) if !d.is_empty() => {
                let i = (1..=plc_hw::MAX_DRIVES).find(|&i| own(prj, i) == d).or_else(|| (1..=plc_hw::MAX_DRIVES).find(|&i| own(prj, i).is_empty()));
                Some(i.ok_or_else(|| crate::coded(crate::ErrorKind::OutOfRange, tr_fmt!("Function {} is in {} drives already", id, plc_hw::MAX_DRIVES)))?)
            }
            (None, Some(_)) => return Err(tr_fmt!("Missing parameter: {}", "index")),
            (None, None) => None,
        };
        if index.is_some() && drive.is_none() {
            return Err(tr_fmt!("Missing parameter: {}", "drive"));
        }
        if let (Some(i), Some(d)) = (index, drive) {
            prj.put_function_value(id, &format!("function.drive[{i}]"), d);
        }
        if let Some(t) = a.str("device_type") {
            prj.put_function_value(id, "function.drive_device_type", t.trim());
        }
        let drives: Vec<Value> = (1..=plc_hw::MAX_DRIVES).filter_map(|i| Some(own(prj, i)).filter(|d| !d.is_empty()).map(|d| json!({"index": i, "drive": d}))).collect();
        let device_type = openecraft_core::properties::get(prj, &openecraft_core::properties::Object::Function(id), "function.drive_device_type");
        Ok(json!({"symbol": id, "drives": drives, "device_type": device_type}))
    })
}

fn get_drives(prj: &Project, _: &Args) -> Result<Value, String> {
    let mut out: Vec<Value> = Vec::new();
    for f in plc_hw::drives(prj) {
        let row = json!({"symbol": f.function, "tag": f.tag, "index": f.index, "device_type": f.device_type, "page": prj.pages[f.page].name});
        match out.last_mut().filter(|d| d["drive"] == f.drive.as_str()) {
            Some(d) => d["functions"].as_array_mut().unwrap().push(row),
            None => out.push(json!({"drive": f.drive, "functions": [row]})),
        }
    }
    Ok(json!(out))
}

fn move_plc_card(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    ctx.edit(|prj| {
        let card = card_of(prj, a)?.to_string();
        plc_hw::move_card(prj, &card, a.str("before").map(str::trim).filter(|b| !b.is_empty()))?;
        Ok(hardware_json(prj))
    })
}

fn number_rack(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    ctx.edit(|prj| {
        let (i, number) = rack_of(prj, a)?;
        let st = &prj.plc.stations[i];
        let Some(rack) = st.racks.iter().find(|r| r.number == number).map(|r| r.id) else {
            return Err(crate::coded(crate::ErrorKind::NotFound, tr_fmt!("No rack {} in station {}", number, st.name)));
        };
        let start = int_in(a, "start", 0, u32::MAX.into())?.unwrap_or(0) as u32;
        let step = int_in(a, "step", 1, u32::MAX.into())?.unwrap_or(1) as u32;
        let only: Vec<String> = a.str("cards").unwrap_or("").split(',').map(str::trim).filter(|t| !t.is_empty()).map(String::from).collect();
        let on_rack = plc_hw::rack_cards(prj, rack);
        if let Some(card) = only.iter().find(|c| !on_rack.contains(*c)) {
            return Err(crate::coded(crate::ErrorKind::NotFound, tr_fmt!("PLC card {} is not on rack {}", card, number)));
        }
        let n = plc_hw::number_rack(prj, rack, start, step, &only);
        // Rockwell addresses count from the slot.
        let mut changed = 0;
        let rockwell: Vec<String> = plc_hw::rack_cards(prj, rack).into_iter().filter(|c| plc_hw::scheme_of(prj, c) == Scheme::Rockwell).collect();
        for card in rockwell {
            changed += openecraft_core::plc::readdress(prj, &card);
        }
        let mut v = hardware_json(prj);
        v["numbered"] = n.into();
        v["addresses_changed"] = changed.into();
        Ok(v)
    })
}

fn address_station(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    use openecraft_core::plc::addressing;
    let name = a.req("station");
    let station = ctx.project().plc.station(name).map(|s| s.id).ok_or_else(|| crate::coded(crate::ErrorKind::NotFound, tr_fmt!("No station {}", name)))?;
    let byte = |key: &str| Ok::<_, String>(int_in(a, key, 0, MAX_BYTE)?.map(|n| n as u32));
    let starts = addressing::Starts { digital: [byte("input_start")?, byte("output_start")?], analog: [byte("analog_input_start")?, byte("analog_output_start")?] };
    let run = |prj: &mut Project| addressing::address_station(prj, station, a.flag("remote"), &starts);
    let r = if a.flag("dry_run") {
        run(&mut ctx.project().clone())?
    } else {
        edit_unreleased(ctx, |prj| run(prj).and_then(|r| if r.conflicts.is_empty() { Ok(r) } else { Err(r.conflicts.join("\n")) }))?
    };
    let cards: Vec<Value> = r.cards.iter().map(|c| json!({ "card": c.card, "input_before": c.before[0], "input_after": c.after[0], "output_before": c.before[1], "output_after": c.after[1] })).collect();
    let points: Vec<Value> = r.points.iter().map(|p| json!({ "card": p.card, "symbol": p.symbol, "channel": p.channel, "terminal": p.terminal, "before": p.before, "after": p.after })).collect();
    Ok(json!({ "cards": cards, "points": points, "kept": r.kept, "conflicts": r.conflicts }))
}

fn set_configuration_project(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    ctx.edit(|prj| {
        let name = a.req("name").trim().to_string();
        if name.is_empty() {
            return Err(tr_fmt!("Missing parameter: {}", "name"));
        }
        if a.flag("remove") {
            let Some(id) = prj.plc.configuration(&name).map(|c| c.id) else {
                return Err(crate::coded(crate::ErrorKind::NotFound, tr_fmt!("No configuration project {}", name)));
            };
            prj.plc.configurations.retain(|c| c.id != id);
            for st in prj.plc.stations.iter_mut().filter(|s| s.configuration == id) {
                st.configuration = 0;
            }
            return Ok(hardware_json(prj));
        }
        let new_name = a.str("new_name").map(str::trim).filter(|n| !n.is_empty() && *n != name);
        if let Some(n) = [Some(name.as_str()), new_name].into_iter().flatten().find(|n| n.contains('.')) {
            return Err(crate::coded(crate::ErrorKind::OutOfRange, tr_fmt!("The name {} must not contain a period", n)));
        }
        if let Some(new) = new_name.filter(|n| prj.plc.configuration(n).is_some()) {
            return Err(crate::coded(crate::ErrorKind::NameConflict, tr_fmt!("Configuration project {} exists already", new)));
        }
        if prj.plc.configuration(&name).is_none() {
            let id = prj.new_id();
            prj.plc.configurations.push(plc_hw::Configuration { id, name: name.clone(), ..Default::default() });
        }
        let c = prj.plc.configurations.iter_mut().find(|c| c.name == name).unwrap();
        // Stations refer to the ID: a rename changes only the name.
        if let Some(new) = new_name {
            c.name = new.to_string();
        }
        if let Some(v) = a.str("comment") {
            c.comment = v.to_string();
        }
        prj.plc.resolve_own_names();
        Ok(hardware_json(prj))
    })
}

/// The index of the station `name` and the rack number of `a`.
fn rack_of(prj: &Project, a: &Args) -> Result<(usize, String), String> {
    let name = a.req("station");
    let i = prj.plc.stations.iter().position(|s| s.name == name).ok_or_else(|| crate::coded(crate::ErrorKind::NotFound, tr_fmt!("No station {}", name)))?;
    match a.req("number").trim() {
        "" => Err(tr_fmt!("Missing parameter: {}", "number")),
        n => Ok((i, n.to_string())),
    }
}

fn set_rack(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    ctx.edit(|prj| {
        let (i, number) = rack_of(prj, a)?;
        let slots = int_in(a, "slots", 0, u32::MAX.into())?;
        if !prj.plc.stations[i].racks.iter().any(|r| r.number == number) {
            let id = prj.new_id();
            prj.plc.stations[i].racks.push(plc_hw::Rack { id, number: number.clone(), ..Default::default() });
        }
        let r = prj.plc.stations[i].racks.iter_mut().find(|r| r.number == number).unwrap();
        if let Some(n) = slots {
            r.slots = n as u32;
        }
        if let Some(p) = a.str("part") {
            r.part = p.to_string();
        }
        // Cards that name the rack by number are on it now.
        prj.settle_racks();
        Ok(hardware_json(prj))
    })
}

fn remove_rack(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    ctx.edit(|prj| {
        let (i, number) = rack_of(prj, a)?;
        let st = &mut prj.plc.stations[i];
        let Some(id) = st.racks.iter().find(|r| r.number == number).map(|r| r.id) else {
            return Err(crate::coded(crate::ErrorKind::NotFound, tr_fmt!("No rack {} in station {}", number, st.name)));
        };
        st.racks.retain(|r| r.id != id);
        for c in prj.plc_cards.values_mut().filter(|c| c.rack == id) {
            c.rack = 0;
        }
        Ok(hardware_json(prj))
    })
}

fn set_bus_system(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    ctx.edit(|prj| {
        let raw = a.req("name");
        let name = if prj.plc.network(raw).is_some() { raw.to_string() } else { raw.trim().to_string() };
        if name.is_empty() && prj.plc.network(&name).is_none() {
            return Err(tr_fmt!("Missing parameter: {}", "name"));
        }
        if a.flag("remove") {
            if prj.plc.network(&name).is_none() {
                return Err(crate::coded(crate::ErrorKind::NotFound, tr_fmt!("No bus system {}", name)));
            }
            plc_hw::remove_network(prj, &name);
            return Ok(hardware_json(prj));
        }
        let kind = a.str("kind").map(|k| BusKind::parse(k).ok_or_else(|| crate::coded(crate::ErrorKind::NotFound, tr_fmt!("Unknown bus system: {}", k)))).transpose()?;
        let new_name = a.str("new_name").map(str::trim).filter(|n| !n.is_empty() && *n != name);
        if let Some(new) = new_name.filter(|n| prj.plc.network(n).is_some()) {
            return Err(crate::coded(crate::ErrorKind::NameConflict, tr_fmt!("Bus system {} exists already", new)));
        }
        if prj.plc.network(&name).is_none() {
            let kind = kind.unwrap_or_default();
            let subnet = if kind.ethernet() { "192.168.0.0".to_string() } else { String::new() };
            let id = prj.new_id();
            prj.plc.networks.push(BusSystem { id, name: name.clone(), kind, subnet });
        }
        let net = prj.plc.networks.iter_mut().find(|n| n.name == name).unwrap();
        // Stations and connections refer to the ID: a rename changes only the name.
        if let Some(new) = new_name {
            net.name = new.to_string();
        }
        if let Some(k) = kind {
            net.kind = k;
        }
        if let Some(v) = a.str("subnet") {
            net.subnet = v.to_string();
        }
        // Stations an older file put on a bus system of this name, which did not exist then, are on it now.
        prj.plc.resolve_own_names();
        Ok(hardware_json(prj))
    })
}

fn set_bus_port(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    ctx.edit(|prj| {
        let (tag, name) = (a.req("device").trim().to_string(), a.req("port").trim().to_string());
        if name.is_empty() {
            return Err(tr_fmt!("Missing parameter: {}", "port"));
        }
        if !prj.all_tags().contains(&tag) && !prj.unplaced_tags().any(|t| t == tag) {
            return Err(crate::coded(crate::ErrorKind::NotFound, tr_fmt!("No device {}", tag)));
        }
        if let Some(st) = prj.plc.stations.iter().find(|s| s.tag == tag) {
            return Err(tr_fmt!("Device {} is the station {}, which has ports of its own", tag, st.name));
        }
        let kind = a.str("kind").filter(|k| !k.trim().is_empty()).map(|k| BusKind::parse(k).ok_or_else(|| crate::coded(crate::ErrorKind::NotFound, tr_fmt!("Unknown bus system: {}", k)))).transpose()?;
        let bus = match a.str("network") {
            Some(n) if n.trim().is_empty() => Some(0),
            Some(n) => Some(prj.plc.network(n).or_else(|| prj.plc.network(n.trim())).map(|n| n.id).ok_or_else(|| crate::coded(crate::ErrorKind::NotFound, tr_fmt!("No bus system {}", n)))?),
            None => None,
        };
        let new_name = a.str("new_name").map(str::trim).filter(|n| !n.is_empty() && *n != name);
        if let Some(new) = new_name.filter(|n| prj.plc.port_of(&tag, n).is_some()) {
            return Err(crate::coded(crate::ErrorKind::NameConflict, tr_fmt!("Device {} has a bus port {} already", tag, new)));
        }
        if prj.plc.port_of(&tag, &name).is_none() {
            let id = prj.new_id();
            prj.plc.ports.push(BusPort { id, device: tag.as_str().into(), name: name.clone(), ..Default::default() });
        }
        let net_kind = bus.and_then(|id| prj.plc.bus(id)).map(|n| n.kind);
        let p = prj.plc.ports.iter_mut().find(|p| p.device == tag && p.name == name).unwrap();
        // Connections refer to the ID: a rename changes only the name.
        if let Some(new) = new_name {
            p.name = new.to_string();
        }
        if let Some(id) = bus {
            p.bus = id;
            p.network_name.clear();
        }
        if let Some(k) = kind.or(net_kind) {
            p.kind = k;
        }
        if let Some(v) = a.str("address") {
            p.address = v.trim().to_string();
        }
        set_net(&mut p.net, a)?;
        // A connection that names this port, which did not exist then, is on it now.
        prj.plc.resolve_own_names();
        Ok(hardware_json(prj))
    })
}

fn remove_bus_port(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    ctx.edit(|prj| {
        let (tag, name) = (a.req("device").trim(), a.req("port").trim());
        let Some(id) = prj.plc.port_of(tag, name).map(|p| p.id) else {
            return Err(crate::coded(crate::ErrorKind::NotFound, tr_fmt!("Device {} has no bus port {}", tag, name)));
        };
        prj.plc.remove_port(id);
        Ok(hardware_json(prj))
    })
}

/// A port given as `station:port` or `device:port`, by the ID of its station or its own.
fn port(prj: &Project, s: &str) -> Result<PortRef, String> {
    let (st, p) = s.split_once(':').ok_or_else(|| tr_fmt!("Port must be given as station:port: {}", s))?;
    let (st, p) = (st.trim(), p.trim());
    plc_hw::find_port(prj, st, p).ok_or_else(|| {
        let device = prj.plc.ports.iter().any(|d| d.device == st);
        crate::coded(crate::ErrorKind::NotFound, if device { tr_fmt!("Device {} has no bus port {}", st, p) } else { tr_fmt!("No station {}", st) })
    })
}

fn connect_ports(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    ctx.edit(|prj| {
        let (pa, pb) = (port(prj, a.req("a"))?, port(prj, a.req("b"))?);
        plc_hw::connect(prj, pa.clone(), pb.clone(), a.str("cable").unwrap_or(""))?;
        let i = prj.plc.connections.iter().position(|c| c.a == pa && c.b == pb).unwrap();
        if a.flag("create_cable") && prj.plc.connections[i].cable.is_empty() {
            plc_hw::add_bus_cable(prj, i);
        }
        Ok(hardware_json(prj))
    })
}

fn create_bus_cables(ctx: &mut Ctx, _: &Args) -> Result<Value, String> {
    ctx.edit(|prj| {
        let n = plc_hw::create_cables(prj);
        let mut v = hardware_json(prj);
        v["created"] = n.into();
        Ok(v)
    })
}

/// The bus connections the lines between ports draw (F10.3).
fn connect_drawn_ports(ctx: &mut Ctx, _: &Args) -> Result<Value, String> {
    let prj = ctx.project();
    let (nl, open) = (openecraft_core::netlist::Netlist::build(prj, true), openecraft_core::netlist::Netlist::build(prj, false));
    let links = openecraft_core::plc::bus::drawn_links(prj, &openecraft_core::netlist::connections(prj, &nl, &open));
    ctx.edit(|prj| {
        let (made, refused) = openecraft_core::plc::bus::connect_drawn(prj, &links)?;
        let mut v = hardware_json(prj);
        v["connected"] = made.iter().map(|l| json!({ "a": prj.plc.port_text(&l.a), "b": prj.plc.port_text(&l.b), "cable": l.cable_tag })).collect();
        v["not_connected"] = refused.iter().map(|i| i.message()).collect();
        Ok(v)
    })
}

fn disconnect_port(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    ctx.edit(|prj| {
        let p = port(prj, a.req("port"))?;
        let before = prj.plc.connections.len();
        prj.plc.connections.retain(|c| c.a != p && c.b != p);
        if prj.plc.connections.len() == before {
            return Err(tr_fmt!("Port {} is not connected", prj.plc.port_text(&p)));
        }
        Ok(hardware_json(prj))
    })
}

/// With `dry_run` the rows of what the import would change (`interchange::Proposal`,
/// applied as a whole), otherwise the import with the hardware after it.
fn import_automationml(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    let options = openecraft_aml::aml::ImportOptions { language: a.str("language").unwrap_or_default(), mark_missing: a.flag("mark_missing") };
    if a.flag("dry_run") {
        let p = openecraft_aml::aml::propose_with(ctx.project(), a.req("text"), options)?;
        return serde_json::to_value(p).map_err(|e| e.to_string());
    }
    ctx.edit(|prj| {
        let r = openecraft_aml::aml::import_with(prj, a.req("text"), options)?;
        let mut v = hardware_json(prj);
        v["imported"] = json!({ "stations": r.stations, "modules": r.modules, "bus_systems": r.networks, "bus_ports": r.ports, "connections": r.connections, "addresses_changed": r.addresses, "texts_changed": r.texts, "recognized_by_id": r.recognized, "parts_not_found": r.missing_parts, "not_in_file": r.not_in_file, "translations": r.translations, "translations_not_taken": r.translations_kept, "languages_not_in_project": r.other_languages, "marked_for_deletion": r.marked, "marks_taken_away": r.unmarked });
        Ok(v)
    })
}

fn check_plc_export(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    let options = openecraft_aml::aml::Options { configuration: a.str("configuration").unwrap_or_default().trim().to_string(), ..Default::default() };
    let prj = ctx.project();
    let issues = openecraft_aml::aml::problems(prj, &openecraft_core::netlist::Netlist::build(prj, true), &options).map_err(|e| crate::coded(crate::ErrorKind::NotFound, e))?;
    Ok(json!({ "problems": issues.iter().map(|i| i.message()).collect::<Vec<_>>() }))
}

fn list_device_descriptions(prj: &Project, a: &Args) -> Result<Value, String> {
    let f = a.str("filter").unwrap_or("").to_lowercase();
    Ok(plc_hw::descriptions(prj)
        .iter()
        .filter(|d| f.is_empty() || [&d.id, &d.title(), &d.order_number].iter().any(|t| t.to_lowercase().contains(&f)))
        .map(description_json)
        .collect())
}

#[cfg(test)]
mod tests;
