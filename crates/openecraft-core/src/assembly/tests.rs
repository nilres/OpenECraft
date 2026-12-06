use super::*;
use crate::model::panel::Enclosure;

fn netlist(prj: &Project) -> (Netlist, Vec<Connection>) {
    let (nl, open) = (Netlist::build(prj, true), Netlist::build(prj, false));
    let conns = crate::netlist::connections(prj, &nl, &open);
    (nl, conns)
}

fn messages(prj: &Project) -> Vec<String> {
    let (nl, conns) = netlist(prj);
    problems(prj, &nl, &conns).iter().map(|i| i.message()).collect()
}

/// The PV metering example with these ratings on its distribution board +HV.
fn metering(ratings: AssemblyRatings) -> Project {
    let mut prj = crate::sample::example("pv_transformer_metering").unwrap();
    prj.layout.enclosures.iter_mut().find(|e| e.name == "+HV").unwrap().ratings = ratings;
    prj
}

#[test]
fn line_ups_are_assemblies_with_the_ratings_of_their_left_enclosure() {
    let mut prj = Project::default();
    let cabinet = |id: u64, name: &str, bayed_to: u64| Enclosure { id, name: name.into(), bayed_to, ..Enclosure::default() };
    prj.layout.enclosures = vec![cabinet(1, "+A1", 0), cabinet(2, "+A2", 1), cabinet(3, "+B1", 0)];
    prj.layout.enclosures[0].ratings.current = 630.0;
    prj.layout.enclosures[1].ratings.current = 100.0;
    let room = crate::panel::new_room(&mut prj, "+R1", 4000.0, 3000.0, 2500.0);
    prj.layout.enclosures.push(room);
    let list = assemblies(&prj);
    assert_eq!(list.iter().map(|a| a.name.as_str()).collect::<Vec<_>>(), ["+A1, +A2", "+B1"]);
    assert_eq!(list[0].enclosures, [0, 1]);
    assert_eq!(list[0].ratings.current, 630.0);
    assert_eq!(rated_enclosure(&prj, 1), 0);
    assert_eq!(rated_enclosure(&prj, 2), 2);
    // Without ratings nothing is checked.
    assert!(messages(&crate::sample::example("pv_transformer_metering").unwrap()).is_empty());
}

#[test]
fn separations_have_codes() {
    assert_eq!(Separation::parse("Form 2b"), Some(Separation::Form2b));
    assert_eq!(Separation::parse("4A"), Some(Separation::Form4a));
    assert_eq!(Separation::parse("5"), None);
    assert!(Separation::ALL.iter().all(|s| Separation::parse(s.code()) == Some(*s)));
    assert_eq!(Separation::Form3b.title(), "Form 3b");
}

#[test]
fn the_incoming_device_feeds_the_outgoing_circuits() {
    // The fuse switch =MS1+HV-F10 feeds the board; the fuse of the measuring voltages
    // =GRID+HV-F2 sits beside it, before the meter.
    let prj = metering(AssemblyRatings::default());
    let (nl, conns) = netlist(&prj);
    let list = assemblies(&prj);
    let v = &verify(&prj, &nl, &conns, &list)[0];
    assert_eq!(v.incoming, [("=MS1+HV-F10".to_string(), 125.0)]);
    assert_eq!(v.inflow, Some((vec!["=MS1+HV-F10".to_string()], 125.0)));
    let out: Vec<&str> = v.outgoing.iter().map(|o| o.0.as_str()).collect();
    assert_eq!(out, ["=GRID+HV-F2", "=MS1+HV-F11", "=DIST+HV-Q21", "=DIST+HV-Q22", "=NA+HV-Q30", "=NA+HV-F31", "=NA+HV-F32", "=NA+HV-F33"]);
    // Eight circuits: the rated diversity factor 0.7 of table 101.
    assert_eq!(v.diversity, 0.7);
    assert!((v.load - 317.0 * 0.7).abs() < 0.1, "{}", v.load);
    assert_eq!(v.scpd.as_ref().map(|s| s.0.as_str()), Some("=MS1+HV-F10"));
    let (ik, ip) = v.ik.unwrap();
    assert!(ik > 9000.0 && ip > ik * 2f32.sqrt(), "{ik} {ip}");
    // The enclosures of the meters hold no circuits of the mains.
    assert_eq!(verify(&prj, &nl, &conns, &list)[1].ik, None);
    // Many circuits fed directly beside one feeding a few: no incoming device, the
    // house connection fuse upstream limits the current.
    let prj = crate::sample::example("industrial_main_distribution").unwrap();
    let (nl, conns) = netlist(&prj);
    let list = assemblies(&prj);
    let v = &verify(&prj, &nl, &conns, &list)[0];
    assert!(v.incoming.is_empty());
    assert_eq!(v.inflow, Some((vec!["=GRID+HAK1-F1".to_string()], 315.0)));
    assert_eq!(v.outgoing.len(), 16);
    assert_eq!(v.diversity, 0.6);
}

#[test]
fn the_rated_current_takes_what_flows_in_and_out() {
    let messages = messages(&metering(AssemblyRatings { current: 100.0, icw: 50.0, ..Default::default() }));
    assert_eq!(
        messages,
        [
            "+HV: =MS1+HV-F10 let 125 A flow in, above the rated current of the assembly 100 A",
            "+HV: the 8 outgoing circuits take 222 A with the diversity factor 0.7, above the rated current of the assembly 100 A",
        ]
    );
    // A declared diversity factor replaces the one of the table.
    let messages = self::messages(&metering(AssemblyRatings { current: 125.0, diversity: 0.35, icw: 50.0, ..Default::default() }));
    assert!(messages.is_empty(), "{messages:?}");
    // Above its incoming devices.
    let messages = self::messages(&metering(AssemblyRatings { current: 400.0, icw: 50.0, ..Default::default() }));
    assert_eq!(messages, ["+HV: rated current of the assembly 400 A above the rated current of its incoming devices =MS1+HV-F10 (125 A)"]);
    // The house connection fuse upstream of the industrial distribution.
    let mut prj = crate::sample::example("industrial_main_distribution").unwrap();
    prj.layout.enclosures[0].ratings = AssemblyRatings { current: 250.0, icw: 50.0, ..Default::default() };
    assert!(self::messages(&prj).contains(&"+HV1, +HV2: =GRID+HAK1-F1 let 315 A flow in, above the rated current of the assembly 250 A".to_string()));
    // Fed from the supply without a protective device.
    let mut prj = metering(AssemblyRatings { current: 100.0, icw: 50.0, ..Default::default() });
    prj.electrical.supply.rated_current = 0.0;
    let (nl, conns) = netlist(&prj);
    let list = assemblies(&prj);
    assert!(verify(&prj, &nl, &conns, &list)[0].inflow.is_some());
}

#[test]
fn the_short_circuit_ratings_take_the_currents_at_the_incoming_terminals() {
    // Without Icw or Icc: a note.
    let messages = self::messages(&metering(AssemblyRatings { current: 125.0, diversity: 0.35, ..Default::default() }));
    assert_eq!(messages, ["+HV: neither a rated short-time withstand current (Icw) nor a rated conditional short-circuit current (Icc) is declared"]);
    // The fuse lets little energy through: 5 kA for 1 s are enough, not for 10 ms.
    assert!(self::messages(&metering(AssemblyRatings { icw: 5.0, ..Default::default() })).is_empty());
    let messages = self::messages(&metering(AssemblyRatings { icw: 1.0, icw_time: 0.01, ..Default::default() }));
    assert_eq!(messages.len(), 1, "{messages:?}");
    assert!(messages[0].starts_with("+HV: =MS1+HV-F10 lets through ") && messages[0].contains(" A²s at 9.4 kA, the assembly withstands 10000 A²s (Icw 1.0 kA for 0.01 s)"), "{}", messages[0]);
    // The peak.
    let messages = self::messages(&metering(AssemblyRatings { icw: 50.0, ipk: 20.0, ..Default::default() }));
    assert_eq!(messages.len(), 1, "{messages:?}");
    assert!(messages[0].starts_with("+HV: peak short-circuit current 21.") && messages[0].ends_with("above the rated peak withstand current of the assembly 20.0 kA"), "{}", messages[0]);
    // The conditional short-circuit current: above it, and a protective device larger
    // than the one it holds for.
    let messages = self::messages(&metering(AssemblyRatings { icc: 6.0, icc_protection: 100.0, ..Default::default() }));
    assert_eq!(messages.len(), 2, "{messages:?}");
    assert_eq!(messages[0], "+HV: short-circuit current 9.4 kA at the incoming terminals above the rated conditional short-circuit current of the assembly 6.0 kA");
    assert_eq!(messages[1], "+HV: =MS1+HV-F10 is rated 125 A, the rated conditional short-circuit current of the assembly holds for protective devices up to 100 A");
    assert!(self::messages(&metering(AssemblyRatings { icc: 10.0, icc_protection: 125.0, ..Default::default() })).is_empty());
}

#[test]
fn the_rating_plate_lists_every_assembly() {
    let mut prj = metering(AssemblyRatings {
        current: 125.0,
        icw: 15.0,
        ipk: 30.0,
        ip: "IP54".into(),
        ..Default::default()
    });
    let hv = prj.layout.enclosures.iter().position(|e| e.name == "+HV").unwrap();
    prj.layout.enclosures[hv].separation = Some(Separation::Form2b);
    prj.electrical.supply.voltage = 400.0;
    prj.electrical.supply.frequency = 50.0;
    let t = crate::analysis::Analysis::checked(&prj).report(&prj, crate::model::ReportKind::AssemblyRatings).unwrap();
    assert_eq!(t.rows.len(), 3);
    let row = &t.rows[0];
    assert_eq!(&row[..11], ["+HV", "400", "50", "125", "by table 101", "15 for 1 s", "30", "–", "IP54", "Form 2b", "=MS1+HV-F10 125 A"]);
    assert_eq!(row[11], "317 × RDF 0.7 = 222");
    assert!(row[12].starts_with("9."), "{}", row[12]);
    assert_eq!(t.rows[1][3], "–");
}
