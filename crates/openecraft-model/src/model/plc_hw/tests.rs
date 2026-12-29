use super::*;
use crate::model::PlcCard;

#[test]
fn areas_parse_print_and_overlap() {
    let areas = AddressArea::parse_list("I0:16, q4:8").unwrap();
    assert_eq!(areas, vec![AddressArea::new(true, 0, 16), AddressArea::new(false, 4, 8)]);
    assert_eq!(areas.iter().map(ToString::to_string).collect::<Vec<_>>(), ["I0:16", "Q4:8"]);
    assert!(AddressArea::parse_list("").unwrap().is_empty());
    assert!(AddressArea::parse_list("X0:8").is_err());
    assert!(AddressArea::parse_list("I0").is_err());
    // An area of no bits would overlap the area around it without taking a bit of it.
    assert!(AddressArea::parse_list("I1:0").is_err());
    // Bits 0..16 and 8..16 of the inputs share byte 1; outputs are another process image.
    assert!(AddressArea::new(true, 0, 16).overlaps(&AddressArea::new(true, 1, 8)));
    assert!(!AddressArea::new(true, 0, 16).overlaps(&AddressArea::new(true, 2, 8)));
    assert!(!AddressArea::new(true, 0, 16).overlaps(&AddressArea::new(false, 0, 16)));
    // Four bits: the next card may start in the same byte only at bit 4, which byte starts cannot.
    assert!(AddressArea::new(true, 0, 4).overlaps(&AddressArea::new(true, 0, 8)));
}

#[test]
fn stored_areas_set_and_follow_the_start_bytes() {
    let mut card = PlcCard::default();
    card.set_areas(vec![AddressArea::new(true, 4, 16), AddressArea::new(false, 10, 8)]);
    assert_eq!((card.start_byte, card.output_byte), (4, Some(10)));
    let old = card.clone();
    (card.start_byte, card.output_byte) = (20, Some(30));
    card.follow_starts(&old);
    assert_eq!(card.areas, vec![AddressArea::new(true, 20, 16), AddressArea::new(false, 30, 8)]);
    // Outputs only: the start byte is that of the outputs.
    card.set_areas(vec![AddressArea::new(false, 6, 8)]);
    assert_eq!((card.start_byte, card.output_byte), (6, None));
}

/// A station and a device with a port on the bus system PN, connected.
fn with_bus_port() -> Hardware {
    let mut hw = Hardware {
        networks: vec![BusSystem { id: 1, name: "PN".into(), ..Default::default() }],
        stations: vec![Station { id: 2, name: "PLC1".into(), bus: 1, ..Default::default() }],
        ports: vec![BusPort { id: 3, device: "-T1".into(), name: "P1".into(), ..Default::default() }],
        ..Default::default()
    };
    hw.connect(PortRef::new(2, "X1 P1"), PortRef::of_device(3), "-W1").unwrap();
    hw
}

#[test]
fn a_port_without_bus_system_joins_the_one_of_its_connection() {
    let mut hw = with_bus_port();
    assert_eq!((hw.ports[0].bus, hw.connections[0].bus), (1, 1));
    assert!(hw.connect(PortRef::new(2, "X1 P1"), PortRef::of_device(9), "").is_err());
    hw.remove_network("PN");
    assert_eq!((hw.ports[0].bus, hw.connections.len()), (0, 0));
}

#[test]
fn bus_ports_go_to_another_project_by_name() {
    let mut hw = with_bus_port().by_name();
    assert_eq!(hw.port_text(&hw.connections[0].b), "-T1:P1");
    (hw.networks[0].id, hw.stations[0].id, hw.ports[0].id) = (11, 12, 13);
    hw.resolve_own_names();
    assert_eq!((hw.ports[0].bus, hw.connections[0].bus), (11, 11));
    assert_eq!((&hw.connections[0].a, &hw.connections[0].b), (&PortRef::new(12, "X1 P1"), &PortRef::of_device(13)));
    // A file of an older version reads and writes its connections as before.
    let old = r#"{"station_id":12,"port":"X1 P1"}"#;
    assert_eq!(serde_json::to_string(&serde_json::from_str::<PortRef>(old).unwrap()).unwrap(), old);
}

#[test]
fn a_port_that_joins_a_bus_system_takes_its_kind() {
    let mut hw = with_bus_port();
    hw.remove_network("PN");
    hw.networks.push(BusSystem { id: 4, name: "EC".into(), kind: BusKind::EtherCat, ..Default::default() });
    hw.stations[0].bus = 4;
    hw.connect(PortRef::new(2, "X1 P1"), PortRef::of_device(3), "").unwrap();
    assert_eq!((hw.ports[0].bus, hw.ports[0].kind), (4, BusKind::EtherCat));
}

#[test]
fn a_signal_type_names_one_or_two_functions() {
    assert_eq!(signal_functions("DI"), [(true, false)]);
    assert_eq!(signal_functions("di/do"), [(true, false), (false, false)]);
    assert_eq!(signal_functions("F-DO"), [(false, false)]);
    assert_eq!(signal_functions("f-di"), [(true, false)]);
    assert_eq!(signal_functions("AI / AO"), [(true, true), (false, true)]);
    assert!(signal_functions("24 V DC").is_empty() && signal_functions("").is_empty());
}

#[test]
fn a_subnet_mask_is_ones_followed_by_zeros() {
    for mask in ["255.255.255.0", "255.255.0.0", "255.255.255.252", " 255.0.0.0 ", "255.255.255.255"] {
        assert!(PortNet::is_mask(mask), "{mask}");
    }
    for text in ["255.0.255.0", "0.0.0.0", "255.255.255", "255.255.255.0.0", "255.255.256.0", "24", ""] {
        assert!(!PortNet::is_mask(text), "{text}");
    }
}
