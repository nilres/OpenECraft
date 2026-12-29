use super::*;
use crate::sample::demo_project;

fn configured() -> Project {
    let mut prj = demo_project();
    let (cpu, et1) = (prj.new_id(), prj.new_id());
    prj.plc.stations.push(Station { id: cpu, name: "CPU".into(), tag: "-A0".into(), device: "GEN.CPU-PN".into(), ..Default::default() });
    prj.plc.stations.push(Station { id: et1, name: "ET1".into(), kind: StationKind::IoDevice, device: "GEN.IM-PN".into(), comment: "Remote <I/O>".into(), ..Default::default() });
    prj.plc_cards.insert("-A1".into(), PlcCard { station: cpu, ..Default::default() });
    prj.plc_cards.insert("-A2".into(), PlcCard { station: et1, ..Default::default() });
    plc_hw::auto_configure(&mut prj, false);
    prj.plc.connections[0].cable = "-W10".into();
    prj
}

#[test]
fn export_has_devices_modules_subnets_and_tags() {
    let prj = configured();
    let text = export(&prj, &Netlist::build(&prj, true));
    let root = xml::parse(&text).unwrap();
    assert_eq!(root.attr("SchemaVersion"), Some("2.15"));
    let devices: Vec<&Element> = root.descendants("InternalElement").into_iter().filter(|e| role_of(e) == "Device").collect();
    assert_eq!(devices.iter().map(|d| d.attr("Name").unwrap()).collect::<Vec<_>>(), ["CPU", "ET1"]);
    let di = root.descendants("InternalElement").into_iter().find(|e| e.attr("Name") == Some("-A1")).unwrap();
    assert_eq!(number(di, "PositionNumber"), Some(2));
    assert_eq!(value(di, "TypeIdentifier").as_deref(), Some("OrderNumber:PLC-DI16"));
    assert_eq!(io_ranges(di), [(true, 0, 2)]);
    let subnet = root.descendants("InternalElement").into_iter().find(|e| role_of(e) == "Subnet").unwrap();
    assert_eq!(subnet.children("InternalLink").count(), 3, "two node links, one port link");
    let tags = root.descendants("InternalElement").into_iter().filter(|e| role_of(e) == "Tag").count();
    assert_eq!(tags, 5);
    assert!(text.contains("Remote &lt;I/O&gt;"));
}

#[test]
fn round_trip_into_an_empty_configuration() {
    let prj = configured();
    let text = export(&prj, &Netlist::build(&prj, true));
    let mut copy = demo_project();
    for pg in &mut copy.pages {
        for s in pg.symbols.iter_mut().filter(|s| s.tag == "-A1") {
            s.function_text = "old".into();
        }
    }
    let res = import(&mut copy, &text).unwrap();
    assert_eq!((res.stations, res.modules, res.networks, res.connections), (2, 2, 1, 1));
    assert_eq!(res.texts, 3, "texts of -A1 come back from the tag table");
    // The IDs are each project's own: compared by name.
    let (a, b) = (prj.plc.by_name(), copy.plc.by_name());
    assert_eq!((&b.stations, &b.networks, &b.connections), (&a.stations, &a.networks, &a.connections));
    for card in ["-A1", "-A2"] {
        let (a, b) = (prj.plc.card_named(&prj.plc_cards[card]), copy.plc.card_named(&copy.plc_cards[card]));
        assert_eq!((&a.station_name, &a.rack_number, &a.slot, a.start_byte, a.output_byte), (&b.station_name, &b.rack_number, &b.slot, b.start_byte, b.output_byte));
    }
    assert!(copy.plc.descriptions.is_empty(), "all order numbers are known");
    assert!(plc_hw::problems(&copy).is_empty(), "{:?}", plc_hw::problems(&copy).iter().map(|i| i.message()).collect::<Vec<_>>());
}

const TIA_EXPORT: &str = r#"<CAEXFile FileName="x.aml" SchemaVersion="2.15">
 <InstanceHierarchy Name="Project">
  <InternalElement ID="d1" Name="PLC_1">
   <InternalElement ID="r1" Name="Rack_0">
    <Attribute Name="TypeIdentifier"><Value>System:Rack.S71500</Value></Attribute>
    <InternalElement ID="c1" Name="PLC_1">
     <Attribute Name="PositionNumber"><Value>1</Value></Attribute>
     <Attribute Name="TypeIdentifier"><Value>OrderNumber:6ES7 515-2AM02-0AB0/V2.9</Value></Attribute>
     <InternalElement ID="if1" Name="PROFINET interface_1">
      <Attribute Name="NetworkAddress"><Value>192.168.0.10</Value></Attribute>
      <ExternalInterface ID="n1" Name="Node" RefBaseClassPath="AutomationProjectConfigurationInterfaceClassLib/LogicalEndPoint" />
      <InternalElement ID="p1" Name="Port_1">
       <ExternalInterface ID="pi1" Name="CommunicationPortInterface" RefBaseClassPath="CommunicationInterfaceClassLib/CommunicationPortInterface" />
      </InternalElement>
     </InternalElement>
    </InternalElement>
    <InternalElement ID="m1" Name="DI 32x24VDC HF_1">
     <Attribute Name="PositionNumber"><Value>2</Value></Attribute>
     <Attribute Name="TypeIdentifier"><Value>OrderNumber:6ES7 521-1BL00-0AB0/V2.2</Value></Attribute>
     <Attribute Name="Address"><Attribute Name="1">
      <Attribute Name="StartAddress"><Value>10</Value></Attribute><Attribute Name="Length"><Value>32</Value></Attribute><Attribute Name="IoType"><Value>Input</Value></Attribute>
     </Attribute></Attribute>
    </InternalElement>
   </InternalElement>
   <RoleRequirements RefBaseRoleClassPath="AutomationProjectConfigurationRoleClassLib/Device" />
  </InternalElement>
  <InternalElement ID="s1" Name="PN/IE_1">
   <Attribute Name="Type"><Value>Ethernet</Value></Attribute>
   <ExternalInterface ID="sn" Name="LogicalEndPoint" RefBaseClassPath="AutomationProjectConfigurationInterfaceClassLib/LogicalEndPoint" />
   <InternalLink Name="Link" RefPartnerSideA="if1:Node" RefPartnerSideB="s1:LogicalEndPoint" />
   <RoleRequirements RefBaseRoleClassPath="AutomationProjectConfigurationRoleClassLib/Subnet" />
  </InternalElement>
 </InstanceHierarchy>
</CAEXFile>"#;

#[test]
fn foreign_files_with_unknown_hardware() {
    // Layout of a TIA Portal export: rack as system type, ports as device items,
    // CAEX 2.15 links with `ID:Interface` references.
    let text = TIA_EXPORT;
    let mut prj = Project::default();
    let res = import(&mut prj, text).unwrap();
    assert_eq!((res.stations, res.modules, res.networks), (1, 1, 1));
    let st = &prj.plc.stations[0];
    assert_eq!((st.name.as_str(), st.kind, prj.plc.bus_name(st.bus), st.address.as_str()), ("PLC_1", StationKind::Controller, "PN/IE_1", "192.168.0.10"));
    assert_eq!(st.device, "6ES7 515-2AM02-0AB0");
    let card = &prj.plc_cards["DI 32x24VDC HF_1"];
    assert_eq!((card.slot.as_str(), card.start_byte, card.device.as_str()), ("2", 10, "6ES7 521-1BL00-0AB0"));
    let di = plc_hw::find_description(&prj, &card.device).unwrap();
    assert_eq!((di.kind, di.inputs, di.input_bytes), (ModuleKind::DigitalInput, 32, 4));
    assert_eq!(plc_hw::find_description(&prj, &st.device).unwrap().ports[0].name, "Port_1");
    assert!(import(&mut prj, "<Root/>").is_err());
}

/// Roadmap 2.30 PR 4: the stored address areas of a card move with the start byte the file gives.
#[test]
fn an_import_moves_the_stored_address_areas_with_the_start_bytes() {
    let mut prj = Project::default();
    let mut card = PlcCard::default();
    card.set_areas(vec![plc_hw::AddressArea::new(true, 0, 32)]);
    prj.plc_cards.insert("DI 32x24VDC HF_1".into(), card);
    import(&mut prj, TIA_EXPORT).unwrap();
    let card = &prj.plc_cards["DI 32x24VDC HF_1"];
    assert_eq!((card.start_byte, card.areas.clone()), (10, vec![plc_hw::AddressArea::new(true, 10, 32)]));
}

/// The comments of two analog channels of an EPLAN macro card go out to AutomationML and come back.
#[test]
fn function_texts_of_a_macro_card_survive_automationml() {
    use crate::netlist::Netlist;
    use openecraft_core::{ops, plc, symlib::ema};
    let source = r#"<EplanPxfRoot Name="Analog" Type="WindowMacro"><MacroVariant MacroFuncType="1" VariantId="0" ReferencePoint="0/0/0">
    <ESymLib ID="0" Name="SPECIAL"/><O4><O26>
    <O17 A1261="0" A1262="13" A1263="0" A1381="300" A1382="3" A1383="7" A185="9" A186="U1-"><S61x183 A1061="1"/><P11 P20407="AI Standard Channel 1.Value"/><S40x1201 A762="8/0"/></O17>
    <O17 A1261="0" A1262="13" A1263="0" A1381="300" A1382="1" A1383="4" A185="1" A186="U1+"><S61x183 A1061="1"/><P11 P20405="INT" P20407="AI Standard Channel 1.Value"/></O17>
    </O26></O4></MacroVariant></EplanPxfRoot>"#;
    let vs = ema::decode(source).unwrap();
    let mut prj = Project::new_default();
    ema::import_project(&mut prj, &vs);
    let def = prj.symbol(&vs[0].symbol.key).unwrap();
    let s = ops::new_symbol(&mut prj, 0, &Default::default(), &def, openecraft_core::geom::p(40., 40.), 0, false);
    let tag = s.tag.clone();
    prj.pages[0].symbols.push(s);
    plc::readdress(&mut prj, &tag);
    let mut second = prj.pages[0].symbols[0].clone();
    second.id = prj.new_id();
    second.tag = "-A2".into();
    second.function_text = "Pressure".into();
    prj.pages[0].symbols[0].function_text = "Temperature".into();
    prj.pages[0].symbols.push(second);
    plc_hw::auto_configure(&mut prj, false);
    let aml = export(&prj, &Netlist::build(&prj, true));
    for s in &mut prj.pages[0].symbols {
        s.function_text.clear();
    }
    assert_eq!(import(&mut prj, &aml).unwrap().texts, 2);
    assert_eq!(prj.pages[0].symbols[0].function_text, "Temperature");
    assert_eq!(prj.pages[0].symbols[1].function_text, "Pressure");
}

#[test]
fn an_import_is_proposed_first_and_finds_renamed_cards_by_their_id() {
    let prj = configured();
    let text = export(&prj, &Netlist::build(&prj, true));
    let mut copy = demo_project();
    let p = propose(&copy, &text).unwrap();
    assert!(p.whole && p.system == SYSTEM);
    let keys = |k: Kind| p.rows.iter().filter(|r| r.kind == k).map(|r| (r.key.as_str(), r.action)).collect::<Vec<_>>();
    assert_eq!(keys(Kind::PlcStation), [("CPU", Action::Add), ("ET1", Action::Add)]);
    assert_eq!(keys(Kind::PlcModule), [("-A1", Action::Add), ("-A2", Action::Add)]);
    assert!(p.rows.iter().filter(|r| r.kind == Kind::PlcModule).all(|r| r.records_key && !r.foreign.is_empty()), "{p:?}");
    // The rows name the stations and bus systems, never their hidden IDs.
    let fields: Vec<&str> = p.rows.iter().flat_map(|r| &r.changes).map(|c| c.field.as_str()).collect();
    assert!(!fields.iter().any(|f| ["id", "bus", "station_id", "controller_id"].contains(f)), "{fields:?}");
    let change = |key: &str, field: &str| p.rows.iter().find(|r| r.key == key).and_then(|r| r.changes.iter().find(|c| c.field == field)).map(|c| c.new.clone());
    assert_eq!((change("-A2", "station"), change("ET1", "controller")), (Some("ET1".to_string()), Some("CPU".to_string())), "{p:?}");
    assert!(copy.plc.stations.is_empty() && copy.plc_cards.is_empty(), "a proposal changes nothing");

    import(&mut copy, &text).unwrap();
    let a1 = copy.device_id("-A1").unwrap();
    assert!(copy.foreign_keys.foreign(SYSTEM, a1).is_some(), "the card remembers its element");
    assert!(propose(&copy, &text).unwrap().rows.iter().all(|r| r.action == Action::Unchanged || r.kind != Kind::PlcModule), "nothing new the second time");

    // Renamed here: the next import finds the card by its ID instead of adding -A1 again.
    openecraft_core::ops::rename_device(&mut copy, "-A1", "-A9");
    copy.sync_device_ids();
    let res = import(&mut copy, &text).unwrap();
    assert_eq!(res.recognized, 1);
    assert!(copy.plc_cards.contains_key("-A9") && !copy.plc_cards.contains_key("-A1"));
}

#[test]
fn the_own_export_of_a_project_finds_its_renamed_cards_without_stored_keys() {
    let mut prj = configured();
    prj.info.id = "0190c5d2-1111-7000-8000-000000000001".into();
    prj.sync_device_ids();
    let text = export(&prj, &Netlist::build(&prj, true));
    let a1 = prj.device_id("-A1").unwrap();
    assert!(text.contains(&format!("ID=\"{}\" Name=\"-A1\"", prj.guid(a1))), "the card's ID is the GUID of its device");
    let mut renamed = configured();
    renamed.info.id = "0190c5d2-1111-7000-8000-000000000002".into();
    renamed.sync_device_ids();
    assert_ne!(export(&renamed, &Netlist::build(&renamed, true)), text, "another project, other IDs");
    // Without an ID the GUIDs would be those of every such project: the name based ones stay.
    let mut plain = configured();
    plain.sync_device_ids();
    let plain_a1 = plain.device_id("-A1").unwrap();
    assert!(!export(&plain, &Netlist::build(&plain, true)).contains(&plain.guid(plain_a1)));

    openecraft_core::ops::rename_device(&mut prj, "-A1", "-A9");
    prj.sync_device_ids();
    let keys = prj.foreign_keys.clone();
    let res = import(&mut prj, &text).unwrap();
    assert_eq!(res.recognized, 1);
    assert!(prj.plc_cards.contains_key("-A9") && !prj.plc_cards.contains_key("-A1"));
    assert_eq!(prj.foreign_keys, keys, "its own IDs are no keys to store");
}

/// Roadmap F10.3: drives and valve terminals on a bus, the network data and every bus connection are in the file.
#[test]
fn the_network_goes_out_with_its_bus_ports_and_comes_back() {
    let mut prj = configured();
    let bus = prj.plc.networks[0].id;
    let (cpu, tag) = (prj.plc.stations[0].id, prj.all_tags().into_iter().find(|t| !["-A0", "-A1", "-A2"].contains(&t.as_str())).unwrap().to_string());
    prj.plc.stations[0].net = PortNet { subnet_mask: "255.255.255.0".into(), logical_network: "IO system 1".into(), master: true, ..Default::default() };
    for (name, address) in [("P1", "192.168.0.70"), ("P2", "")] {
        let id = prj.new_id();
        let net = PortNet { interface: "X1".into(), ..Default::default() };
        prj.plc.ports.push(BusPort { id, device: tag.as_str().into(), name: name.into(), bus, address: address.into(), net, ..Default::default() });
    }
    let first = prj.plc.port_of(&tag, "P1").unwrap().id;
    prj.plc.connect(PortRef::new(cpu, "X1 P1"), PortRef::of_device(first), "").unwrap();
    let text = export(&prj, &Netlist::build(&prj, true));
    let mut copy = demo_project();
    let proposal = propose(&copy, &text).unwrap();
    assert_eq!(proposal.rows.iter().filter(|r| r.kind == Kind::PlcBusPort && r.action == Action::Add).count(), 2);
    let res = import(&mut copy, &text).unwrap();
    assert_eq!((res.stations, res.ports, res.connections), (2, 2, 2));
    let plain = |hw: &plc_hw::Hardware| hw.ports.iter().map(|p| (p.text(), p.kind, hw.bus_name(p.bus).to_string(), p.address.clone(), p.net.clone())).collect::<Vec<_>>();
    assert_eq!(plain(&copy.plc), plain(&prj.plc));
    assert_eq!(copy.plc.stations[0].net, prj.plc.stations[0].net);
    let ends = |hw: &plc_hw::Hardware| hw.connections.iter().map(|c| (hw.port_text(&c.a), hw.port_text(&c.b), c.cable.to_string())).collect::<BTreeSet<_>>();
    assert_eq!(ends(&copy.plc), ends(&prj.plc));
    // Again into the same project: nothing doubled, nothing to change.
    import(&mut copy, &text).unwrap();
    assert_eq!((copy.plc.ports.len(), ends(&copy.plc)), (2, ends(&prj.plc)));
    assert!(propose(&copy, &text).unwrap().rows.iter().all(|r| r.kind != Kind::PlcBusPort));
}

#[test]
fn a_file_without_network_data_leaves_that_of_the_station_and_the_bus_ports() {
    let mut prj = Project::default();
    import(&mut prj, TIA_EXPORT).unwrap();
    let net = PortNet { subnet_mask: "255.255.0.0".into(), master: true, ..Default::default() };
    (prj.plc.stations[0].net, prj.plc.stations[0].address_scheme) = (net.clone(), "Mine".into());
    let (id, bus, station) = (prj.new_id(), prj.plc.networks[0].id, prj.plc.stations[0].id);
    prj.plc.ports.push(BusPort { id, device: "-T1".into(), name: "X1".into(), bus, ..Default::default() });
    prj.plc.connect(PortRef::new(station, "Port_1"), PortRef::of_device(id), "").unwrap();
    import(&mut prj, TIA_EXPORT).unwrap();
    assert_eq!((&prj.plc.stations[0].net, prj.plc.stations[0].address_scheme.as_str()), (&net, "Mine"));
    assert_eq!((prj.plc.ports.len(), prj.plc.connections.len()), (1, 1));
}

/// Roadmap F10.8: the file holds one configuration project, names its version and leaves the ports out when asked.
#[test]
fn the_options_choose_the_stations_the_version_and_the_port_links() {
    let mut prj = configured();
    let id = prj.new_id();
    prj.plc.configurations.push(plc_hw::Configuration { id, name: "Line 1".into(), ..Default::default() });
    prj.plc.stations[0].configuration = id;
    let nl = Netlist::build(&prj, true);
    let of = |options: &Options| export_with(&prj, &nl, options).unwrap();
    let devices = |text: &str| xml::parse(text).unwrap().descendants("InternalElement").into_iter().filter(|e| role_of(e) == "Device").map(|d| d.attr("Name").unwrap().to_string()).collect::<Vec<_>>();
    assert_eq!(of(&Options::default()), export(&prj, &nl));
    let one = of(&Options { configuration: "Line 1".into(), version: "1.1.0", ..Default::default() });
    assert_eq!(devices(&one), ["CPU"]);
    assert!(one.contains("Version=\"1.1.0\"") && !one.contains("ET1") && !one.contains("-W10"), "nothing names the other station");
    assert!(export_with(&prj, &nl, &Options { configuration: "Line 2".into(), ..Default::default() }).is_err());
    let plain = of(&Options { port_links: false, ..Default::default() });
    assert!(devices(&plain) == ["CPU", "ET1"] && !plain.contains("-W10"));
    // Such a file says nothing of the connections: those of the project stay.
    let before = prj.plc.connections.len();
    let mut copy = prj.clone();
    import(&mut copy, &plain).unwrap();
    assert_eq!((copy.plc.connections.len(), before), (1, 1));
}

#[test]
fn modules_are_named_after_their_cards_and_differ_on_a_rack() {
    let mut prj = configured();
    let station = prj.plc.stations[0].id;
    prj.plc_cards.insert("-A2".into(), PlcCard { station, slot: "7".into(), description: "Inputs".into(), start_byte: 40, ..Default::default() });
    prj.plc_cards.get_mut("-A1").unwrap().description = "Inputs".into();
    prj.settle_racks();
    let nl = Netlist::build(&prj, true);
    let text = export(&prj, &nl);
    assert!(text.contains("Name=\"Inputs_1\"") && text.contains("Name=\"Inputs_2\""));
    let found: Vec<String> = problems(&prj, &nl, &Options::default()).unwrap().iter().map(|i| i.message()).collect();
    assert_eq!(found.iter().filter(|m| m.contains("Inputs")).count(), 1, "{found:?}");
    let mut copy = prj.clone();
    import(&mut copy, &text).unwrap();
    assert_eq!((copy.plc_cards["-A1"].description.as_str(), copy.plc_cards.len()), ("Inputs", prj.plc_cards.len()), "found by their tags, the names stay");
    copy.plc_cards.get_mut("-A1").unwrap().description.clear();
    import(&mut copy, &text).unwrap();
    assert_eq!(copy.plc_cards["-A1"].description, "Inputs_1", "a card without a name takes that of the file");
}

#[test]
fn what_another_program_may_miss_is_listed() {
    let mut prj = Project::default();
    prj.plc.stations.push(Station { id: 5, name: "PLC1".into(), device: "unknown".into(), ..Default::default() });
    prj.next_id = 100;
    for (id, label, symbolic) in [(10, "I0.0", "Start"), (11, "I0.1", "start"), (12, "I0.2", "")] {
        prj.pages[0].symbols.push(SymbolInst { id, sym: "plc_in".into(), tag: "-A1".into(), label: label.into(), pos: openecraft_core::geom::p(id as f32 * 10.0, 40.0), ..Default::default() });
        prj.put_function_value(id, "plc.symbolic", symbolic);
    }
    prj.plc_cards.insert("-A1".into(), PlcCard { station: 5, ..Default::default() });
    let found = problems(&prj, &Netlist::build(&prj, true), &Options::default()).unwrap();
    let text: Vec<String> = found.iter().map(|i| i.message()).collect();
    assert_eq!(found.len(), 4, "{text:?}");
    assert!(text[0].contains("PLC1") && text[1].contains("-A1") && text[2].contains("1 points") && text[3].contains("Start"), "{text:?}");
}

/// Roadmap F10.8: the parts of an import are found by their type designation, also with placeholders or other blanks.
#[test]
fn parts_are_found_by_placeholders_and_whatever_their_blanks() {
    let part = |number: &str, order: &str| crate::parts::Part { number: number.into(), order_number: order.into(), group: "PLC".into(), ..Default::default() };
    let with = |parts: Vec<crate::parts::Part>| {
        let mut prj = Project { parts, ..Default::default() };
        let res = import(&mut prj, TIA_EXPORT).unwrap();
        (prj.plc_cards["DI 32x24VDC HF_1"].device.clone(), res.missing_parts)
    };
    let (device, missing) = with(Vec::new());
    assert_eq!((device.as_str(), missing.len()), ("6ES7 521-1BL00-0AB0", 2), "each missing part once: {missing:?}");
    let (device, missing) = with(vec![part("ANY", "6ES7 521-1B?00-*"), part("OTHER", "6ES7 5*")]);
    assert_eq!((device.as_str(), missing.is_empty()), ("ANY", true), "the first that fits");
    assert_eq!(with(vec![part("ANY", "6ES7 521-*"), part("DI32", "6ES7 521-1BL00-0AB0")]).0, "DI32", "the same designation before a placeholder");
    assert_eq!(with(vec![part("BLANKS", "6ES7521-1BL00-0AB0")]).0, "BLANKS");
    assert_eq!(with(vec![part("CASE", "6es7 521-1BL00-0AB0")]).0, "6ES7 521-1BL00-0AB0", "upper and lower case count");
}

#[test]
fn a_part_added_later_takes_the_place_of_the_device_made_from_the_file() {
    let mut prj = Project::default();
    assert_eq!(import(&mut prj, TIA_EXPORT).unwrap().missing_parts.len(), 2);
    assert_eq!(import(&mut prj, TIA_EXPORT).unwrap().missing_parts.len(), 2, "still missing the second time");
    prj.parts.push(crate::parts::Part { number: "DI32".into(), order_number: "6ES7 521-1BL00-0AB0".into(), group: "PLC".into(), ..Default::default() });
    assert_eq!(import(&mut prj, TIA_EXPORT).unwrap().missing_parts, ["6ES7 515-2AM02-0AB0"]);
    assert_eq!(prj.plc_cards["DI 32x24VDC HF_1"].device, "DI32");
}

#[test]
fn an_import_overwrites_nothing_with_nothing_and_names_what_the_file_lacks() {
    let mut prj = Project::default();
    import(&mut prj, TIA_EXPORT).unwrap();
    let id = prj.plc.stations[0].id;
    (prj.plc.stations[0].comment, prj.plc.stations[0].scheme, prj.plc.stations[0].device_number) = ("Hall 3".into(), Scheme::Iec, 7);
    prj.plc.stations[0].tag = "-A0".into();
    prj.plc_cards.insert("-A9".into(), PlcCard { station: id, slot: "9".into(), ..Default::default() });
    let res = import(&mut prj, TIA_EXPORT).unwrap();
    let st = &prj.plc.stations[0];
    assert_eq!((st.comment.as_str(), st.scheme, st.device_number, st.tag.as_str(), st.address.as_str()), ("Hall 3", Scheme::Iec, 7, "-A0", "192.168.0.10"));
    assert_eq!(res.not_in_file, ["-A9"]);
    assert!(prj.plc_cards.contains_key("-A9"));
    assert!(propose(&prj, TIA_EXPORT).unwrap().notes.iter().any(|n| n.contains("-A9")));
}

/// A project in English with German and French, one function text of which is translated.
fn translated() -> (Project, String) {
    let mut prj = configured();
    prj.languages.targets = vec!["de-de".into(), "fr".into()];
    let text = crate::plc::tags(&prj, &Netlist::build(&prj, true)).into_iter().map(|(_, p)| p.function_text).find(|t| !t.is_empty() && !t.contains('\n')).unwrap();
    prj.languages.set(&text, "de-de", "Übersetzt");
    (prj, text)
}

/// Roadmap F10.8: a function text is in the file in all languages it has, its value in the one that is asked for.
#[test]
fn function_texts_go_out_in_all_languages_and_come_back() {
    let (prj, text) = translated();
    let nl = Netlist::build(&prj, true);
    let comments = |file: &str| {
        let root = xml::parse(file).unwrap();
        let tags = root.descendants("InternalElement").into_iter().filter(|e| role_of(e) == "Tag").map(FileText::of_tag).collect::<Vec<_>>();
        tags.into_iter().map(|t| (t.value, t.languages)).collect::<Vec<_>>()
    };
    let plain = export(&prj, &nl);
    let (value, languages) = comments(&plain).into_iter().find(|(_, l)| !l.is_empty()).unwrap();
    assert!(value.ends_with(&text));
    assert_eq!(languages.iter().map(|(l, _)| l.as_str()).collect::<Vec<_>>(), ["en", "de-DE"], "French has no translation");
    assert!(languages[1].1.ends_with(" Übersetzt"), "with the card before it");
    let german = export_with(&prj, &nl, &Options { language: "de".into(), ..Default::default() }).unwrap();
    assert!(comments(&german).iter().any(|(v, _)| v.ends_with(" Übersetzt")));
    assert!(export_with(&prj, &nl, &Options { language: "it".into(), ..Default::default() }).is_err());

    for file in [&plain, &german] {
        let mut back = prj.clone();
        back.languages.dictionary.clear();
        let res = import(&mut back, file).unwrap();
        assert_eq!((res.texts, res.translations), (0, 1), "the English texts are found whatever the value is in");
        assert_eq!(back.languages.dictionary, prj.languages.dictionary);
        let again = import(&mut back, file).unwrap();
        assert_eq!((again.translations, again.translations_kept.len()), (0, 0));
    }
}

#[test]
fn an_import_keeps_translations_and_names_what_it_does_not_take() {
    let (prj, text) = translated();
    let file = export(&prj, &Netlist::build(&prj, true));
    let mut other = prj.clone();
    other.languages.set(&text, "de-de", "Anders");
    let res = import(&mut other, &file).unwrap();
    assert_eq!((res.translations, res.translations_kept), (0, vec!["Übersetzt (de-de)".to_string()]));
    assert_eq!(other.languages.translate(&text, "de-de"), "Anders");
    let notes = propose(&other, &file).unwrap().notes;
    assert!(notes.iter().any(|n| n.contains("Übersetzt (de-de)")), "{notes:?}");
    other.languages.targets = vec!["fr".into()];
    assert_eq!(import(&mut other, &file).unwrap().other_languages, ["de-DE"]);
}

/// A file of one language that is not the source language translates the texts the points have.
#[test]
fn a_file_in_another_language_brings_translations() {
    let (prj, text) = translated();
    let plain = Project { languages: Languages { targets: Vec::new(), ..prj.languages.clone() }, ..prj.clone() };
    let file = export(&plain, &Netlist::build(&plain, true)).replace(&text, "Auf Deutsch");
    let mut back = prj.clone();
    back.languages.dictionary.clear();
    let res = import_with(&mut back, &file, ImportOptions { language: "de", ..Default::default() }).unwrap();
    assert_eq!((res.texts, back.languages.translate(&text, "de-de")), (0, "Auf Deutsch".to_string()));
    assert!(import_with(&mut back, &file, ImportOptions { language: "it", ..Default::default() }).is_err());
}

/// Roadmap F10.7: what the file does not have is marked on request, and only that.
#[test]
fn cards_and_points_the_file_lacks_are_marked_for_deletion_on_request() {
    let full = configured();
    let file = |prj: &Project| export(prj, &Netlist::build(prj, true));
    let mut smaller = full.clone();
    let gone = smaller.pages.iter().flat_map(|pg| &pg.symbols).find(|s| s.tag == "-A1" && !s.label.is_empty() && smaller.symbol(&s.sym).is_some_and(|d| d.func == openecraft_core::symbols::Func::Plc)).unwrap().id;
    for pg in smaller.pages.iter_mut() {
        pg.symbols.retain(|s| s.id != gone);
    }
    let (whole, part) = (file(&full), file(&smaller));
    let mut prj = full.clone();
    prj.plc_cards.insert("-A9".into(), PlcCard { station: prj.plc.stations[0].id, ..Default::default() });
    assert!(import(&mut prj, &part).unwrap().marked.is_empty(), "not unasked");
    let res = import_with(&mut prj, &part, ImportOptions { mark_missing: true, ..Default::default() }).unwrap();
    assert_eq!((res.marked.len(), res.marked[0].as_str()), (2, "-A9"), "{:?}", res.marked);
    let marked = |prj: &Project| prj.pages.iter().flat_map(|pg| &pg.symbols).filter(|s| marks::is_marked(prj, s)).map(|s| s.id).collect::<Vec<_>>();
    assert_eq!((marked(&prj), marks::is_card_marked(&prj, "-A9")), (vec![gone], true));
    assert_eq!(import(&mut prj, &whole).unwrap().unmarked, 1);
    assert!(marked(&prj).is_empty() && marks::is_card_marked(&prj, "-A9"), "the file still lacks the card");
}

/// A file that changes only texts, translations or marks has rows for them: else the import window would refuse it.
#[test]
fn the_preview_has_rows_for_texts_translations_and_marks() {
    let (prj, text) = translated();
    let file = export(&prj, &Netlist::build(&prj, true));
    let fields = |p: &Proposal| p.rows.iter().filter(|r| r.kind == Kind::PlcPoint).flat_map(|r| &r.changes).map(|c| (c.field.clone(), c.new.clone())).collect::<Vec<_>>();
    let mut here = prj.clone();
    import(&mut here, &file).unwrap();
    assert!(fields(&propose(&here, &file).unwrap()).is_empty());
    let mut other = here.clone();
    other.languages.dictionary.clear();
    assert_eq!(fields(&propose(&other, &file).unwrap()), [("function.function_text (de-de)".to_string(), "Übersetzt".to_string())]);
    let changed = propose(&here, &file.replace(&text, "Other text")).unwrap();
    assert!(fields(&changed).contains(&("function.function_text".to_string(), "Other text".to_string())), "{changed:?}");
    let mut more = here.clone();
    more.plc_cards.insert("-A9".into(), PlcCard { station: more.plc.stations[0].id, ..Default::default() });
    let p = propose_with(&more, &file, ImportOptions { mark_missing: true, ..Default::default() }).unwrap();
    assert!(p.changes_anything() && p.rows.iter().any(|r| r.key == "-A9" && r.changes.iter().any(|c| c.field == marks::CARD)), "{p:?}");
}
