use super::*;

#[test]
fn page_names_are_numbers_with_sub_pages_and_unique() {
    let page = |id: &str, sub: &str| xml::parse(&format!("<O4 A1101=\"{id}\" A1102=\"{sub}\"/>")).unwrap();
    let mut used = BTreeSet::new();
    assert_eq!(page_name(&page_number(&page("1 1:7", "")), &mut used), ("7".into(), false));
    assert_eq!(page_name(&page_number(&page("1 1:7", "a")), &mut used), ("7.a".into(), false));
    // The same number again, in whatever structure: the number with a count.
    assert_eq!(page_name(&page_number(&page("1 1:7", "")), &mut used), ("7_2".into(), true));
    assert_eq!(page_name(&page_number(&page("2 5:7", "")), &mut used), ("7_3".into(), true));
    assert_eq!(page_name(&page_number(&page("", "")), &mut used), ("1".into(), false));
}

#[test]
fn the_header_ends_before_the_first_library() {
    let text = "<?xml version=\"1.0\"?>\n<EplanPxfRoot Type=\"Project\">\n <ESymLib Name=\"A\" ID=\"0\"/>\n <O76 A1426=\"5\"/>\n <O46 A1=\"46/1\"/>\n <ESymLib Name=\"late\" ID=\"9\"/>\n</EplanPxfRoot>";
    let header = header(text).unwrap();
    assert_eq!(header.all("ESymLib").count(), 1);
    assert_eq!(header.all("O76").count(), 1);
}

#[test]
fn the_header_stop_is_a_whole_record_name() {
    // `<O45` and `<O4` + digits are other records: only `<O4 ` stops the header.
    let text = "<EplanPxfRoot Type=\"Project\"><ESymLib Name=\"A\" ID=\"0\"/><O76 A1426=\"5\"/><O461 A1=\"x\"/><ESymLib Name=\"B\" ID=\"1\"/><O4 A1=\"4/1\"/><ESymLib Name=\"C\" ID=\"2\"/></EplanPxfRoot>";
    assert_eq!(header(text).unwrap().all("ESymLib").count(), 2);
}

#[test]
fn a_form_has_its_size_in_millimetres() {
    let text = "<O21 A902=\"F1\"><P11 P12033=\"420\" P12034=\"297\"/></O21><O21 A902=\"empty\"/><O21 A902=\"G\"><P11 P12033=\"594\" P12034=\"420\"/></O21><O21 A902=\"none\"><P11/></O21>";
    let forms = forms(text);
    assert_eq!(forms.get("F1"), Some(&(420.0, 297.0)));
    assert_eq!(forms.get("G"), Some(&(594.0, 420.0)));
    assert_eq!(forms.len(), 2);
}

#[test]
fn the_sheet_is_the_form_times_the_scale() {
    let forms = BTreeMap::from([("F".to_string(), (420.0, 297.0))]);
    let page = |p11: &str| xml::parse(&format!("<O4><P11 {p11}/></O4>")).unwrap();
    assert_eq!(sheet(&page("P11016=\"F\""), &forms), Some((420.0, 297.0)));
    assert_eq!(sheet(&page("P11016=\"F\" P11048=\"1.2\""), &forms), Some((504.0, 356.4)));
    assert_eq!(sheet(&page("P11016=\"other\""), &forms), None);
    assert_eq!(sheet(&page(""), &forms), None);
}

#[test]
fn a_function_is_tagged_by_its_designation() {
    let function = |inner: &str| xml::parse(&format!("<O17>{inner}</O17>")).unwrap();
    assert_eq!(ema::designation_of(&function("<P150 P20013=\"K\" P20014=\"11\"/>")), "-K11");
    // Not numbered, unknown letters, no designation: no tag.
    assert_eq!(ema::designation_of(&function("<P150 P20013=\"K\"/>")), "");
    assert_eq!(ema::designation_of(&function("<P150 P20013=\"?K\" P20014=\"1\"/>")), "");
    assert_eq!(ema::designation_of(&function("")), "");
    // The second designation of the function is used when the first one has none.
    assert_eq!(ema::designation_of(&function("<P150 P20013=\"K\"/><P144 P20013=\"Q\" P20014=\"2\"/>")), "-Q2");
}

#[test]
fn a_function_names_its_parts_with_their_counts() {
    let function = |inner: &str| xml::parse(&format!("<O17>{inner}</O17>")).unwrap();
    let el = function(r#"<P11 P20100_2="ACME.B-2" P20100_1="ACME.A-1" P20101_1="3" P20100_3=" "/>"#);
    let pairs: Vec<(String, u32)> = ema::part_refs(&el).into_iter().map(|r| (r.number, r.count)).collect();
    assert_eq!(pairs, [("ACME.A-1".to_string(), 3), ("ACME.B-2".to_string(), 1)]);
    // A function without part numbers names no parts.
    let plain = function(r#"<P11 P20006="X"/><P150 P20013="H" P20014="1"/>"#);
    assert!(ema::part_refs(&plain).is_empty());
}

#[test]
fn a_device_gets_each_part_once_and_the_data_of_a_catalog_part() {
    let known = crate::parts::catalog()[0].number.clone();
    let named = |number: &str, count| PartRef { number: number.into(), count, total: false, ..Default::default() };
    let mut project = Project::default();
    // Two functions of the device name the same part: its count is not added up.
    add_parts(&mut project, "-K1", &[named("ACME.A-1", 2), named(&known, 1)]);
    add_parts(&mut project, "-K1", &[named("ACME.A-1", 3)]);
    assert_eq!(PartRef::materials(&project.devices["-K1"].parts), PartRef::materials(&[named("ACME.A-1", 2), named(&known, 1)]));
    // A part the export names without a record comes from the built-in catalog.
    assert!(project.parts.iter().any(|p| p.number == known));
    assert!(!project.parts.iter().any(|p| p.number == "ACME.A-1"));
}

#[test]
fn the_structure_of_a_page_is_the_numbers_before_its_page_number() {
    let page = |id: &str| xml::parse(&format!("<O4 A1101=\"{id}\"/>")).unwrap();
    assert_eq!(structure_key(&page("2 5:6")), "2 5");
    assert_eq!(structure_key(&page("2  5:10")), "2 5");
    assert_eq!(structure_key(&page("A:6")), "A");
    assert_eq!(structure_key(&page("7")), "");
    assert_eq!(structure_key(&page("TESTING")), "");
}

#[test]
fn the_parts_of_the_export_records_are_read() {
    let text = "<EplanPxfRoot Type=\"Project\">\n\
 <O117 A1=\"117/907\"><P11 P22001=\"ACME.RELAY-1\" P22002=\"RELAY\" P22007=\"ACME\"/><S99x5 A3=\"0\"/></O117>\n\
 <O117 A1=\"117/908\"><P11 P22001=\"ACME.KONTAKTOR-1\" P22007=\"ACME\"/><S99x5 A1381=\"200\" A1382=\"1\" A1383=\"1\"><P11 P20030=\"X1\" P21000_1=\"13\" P21000_2=\"14\"/></S99x5></O117>\n\
 <O117 A1=\"117/909\"><P11 P22001=\"ACME.RELAY-1\" P22007=\"OTHER\"/></O117>\n\
</EplanPxfRoot>";
    let (parts, cores) = parts(text);
    assert!(cores.is_empty());
    // Two records of the same part number give one part, the first of them.
    assert_eq!(parts.len(), 2);
    assert_eq!((parts[0].number.as_str(), parts[0].manufacturer.as_str()), ("ACME.RELAY-1", "ACME"));
    // The S99x5 without a connection point is the main function: no template.
    assert!(parts[0].functions.is_empty());
    assert_eq!((parts[1].number.as_str(), parts[1].manufacturer.as_str()), ("ACME.KONTAKTOR-1", "ACME"));
    let f = &parts[1].functions;
    assert_eq!(f.len(), 1);
    assert_eq!((f[0].kind, f[0].pins.as_str(), f[0].description.as_str()), (openecraft_parts::FnKind::Generic, "X1.13 X1.14", ""));
}

/// A small project export with a terminal strip: two functions of the terminal category
/// on one strip and a plain function on another.
const STRIP_EXPORT: &str = r#"<?xml version="1.0" encoding="utf-8" ?>
<EplanPxfRoot Name="ACME" Type="Project">
 <ESymLib Name="LIB" ID="1"/>
 <O21 A902="Form"><P11 P12033="420" P12034="297"/></O21>
 <O46 A1="46/1">
  <O20 A1="20/1" A241="Terminal" A242="20">
   <O45 A1="45/1">
    <S48x823 A861="0" A862="0/0" A863="4"/>
    <S48x823 A861="1" A862="0/10" A863="1"/>
   </O45>
  </O20>
  <O20 A1="20/2" A241="Relay" A242="21">
   <O45 A1="45/2">
    <S48x823 A861="0" A862="0/0" A863="4"/>
    <S48x823 A861="1" A862="0/10" A863="1"/>
   </O45>
  </O20>
 </O46>
 <O4 A1="4/1" A47="1" A1101="1 1:1" A1102="">
  <P11 P11016="Form"/>
  <O17 A1="17/1" A1261="1" A1262="20" A1263="0" A185="1;2" A1381="100"><P11 P20030="1"/><P150 P20013="X" P20014="1"/><S40x1201 A762="100/200"/></O17>
  <O17 A1="17/2" A1261="1" A1262="20" A1263="0" A185="1;2" A1381="100"><P11 P20030="2"/><P150 P20013="X" P20014="1"/><S40x1201 A762="140/200"/></O17>
  <O17 A1="17/3" A1261="1" A1262="21" A1263="0" A185="1;2"><P150 P20013="R" P20014="1"/><S40x1201 A762="180/200"/></O17>
 </O4>
</EplanPxfRoot>"#;

#[test]
fn a_function_of_the_terminal_category_is_a_terminal_of_its_strip() {
    let imported = import(STRIP_EXPORT.as_bytes()).unwrap();
    let project = &imported.project;
    let func = |s: &crate::model::SymbolInst| project.symbols.iter().find(|d| d.key == s.sym).map(|d| d.func);
    let strip: Vec<_> = project.pages[0].symbols.iter().filter(|s| s.tag == "-X1").collect();
    assert_eq!(strip.len(), 2);
    // Both placements of the strip are terminals: neither is demoted to an auxiliary
    // function because they share the tag of the strip.
    let kinds: Vec<_> = strip.iter().copied().map(func).collect();
    assert!(kinds.iter().all(|f| *f == Some(crate::symbols::Func::Terminal)), "{kinds:?}");
    assert_eq!(strip.iter().map(|s| s.label.as_str()).collect::<Vec<_>>(), ["1", "2"]);
    // So their function definition is the one of a terminal.
    assert!(strip.iter().all(|s| openecraft_core::functions::of_symbol(project, s).is_some_and(|d| d.key == "fn.terminal")));
    // A function of another category stays what it is.
    let relay = project.pages[0].symbols.iter().find(|s| s.tag == "-R1").unwrap();
    assert!(matches!(func(relay), Some(crate::symbols::Func::Main { .. })), "{:?}", func(relay));
    // The export names no order, jumpers, levels or spares of the strip.
    assert!(project.strips.is_empty());
}

/// The head of the cable fixtures: the symbol libraries, the 420 × 297 mm form and the
/// lamp symbol the pages are drawn with.
const CABLE_HEAD: &str = r#"<?xml version="1.0" encoding="utf-8" ?>
<EplanPxfRoot Name="ACME" Type="Project">
 <ESymLib Name="SPECIAL" ID="0"/>
 <ESymLib Name="LIB" ID="1"/>
 <O21 A902="Form"><P11 P12033="420" P12034="297"/></O21>
 <O46 A1="46/1"/>
 <O46 A1="46/2">
  <O20 A1="20/1" A241="Lamp" A242="20">
   <O45 A1="45/1">
    <S48x823 A861="0" A862="0/0" A863="4"/>
    <S48x823 A861="1" A862="0/10" A863="1"/>
   </O45>
  </O20>
 </O46>
"#;

/// An export of the pages `body`.
fn cable_export(body: &str) -> String {
    format!("{CABLE_HEAD}{body}</EplanPxfRoot>")
}

/// A schematic page: `n` numbers its records, `id` is its identifier (A1101) and `body`
/// its records. The sheet is 297 mm high, so an export point (x, y) is the page point
/// (x, 297 - y).
fn cable_page(n: u32, id: &str, body: &str) -> String {
    format!(" <O4 A1=\"4/{n}\" A47=\"1\" A1101=\"{id}\" A1102=\"\">\n  <P11 P11016=\"Form\"/>\n{body} </O4>\n")
}

/// A lamp pair at every x of `xs` (export millimetres): its two functions of the letter
/// code `letter` meet in one wire. The cable definition line `line` (the record of its
/// S31x5) runs across them and is designated as cable -W1.
fn cable_lamps(letter: &str, xs: &[f32], line: &str) -> String {
    let mut body = String::new();
    let mut n = 0;
    for (i, x) in xs.iter().enumerate() {
        for (y, k) in [(200., 1usize), (150., 2)] {
            n += 1;
            body.push_str(&format!("  <O17 A1=\"17/{n}\" A1261=\"1\" A1262=\"20\" A1263=\"0\" A185=\"1;2\"><P150 P20013=\"{letter}\" P20014=\"{}\"/><S40x1201 A762=\"{x}/{y}\"/></O17>\n", i * 2 + k));
        }
    }
    body.push_str(&format!("  <O17 A1=\"17/9\" A1261=\"0\" A1262=\"4\" A1263=\"0\"><P150 P20013=\"W\" P20014=\"1\"/>{line}</O17>\n"));
    body
}

/// The cable definition line of the fixtures, across the wire of the lamp pair at x 100.
const LINE: &str = r#"<S31x5 A531="90/180" A532="160/180"/>"#;

#[test]
fn a_cable_definition_line_becomes_a_cable_of_the_wires_it_crosses() {
    let text = cable_export(&cable_page(1, "1 1:1", &cable_lamps("H", &[100.], LINE)));
    let imported = import(text.as_bytes()).unwrap();
    let project = &imported.project;
    // The cable keeps the designation of the export; the wire it crosses is its core.
    assert_eq!(project.cables.iter().map(|c| c.tag.as_str()).collect::<Vec<_>>(), ["-W1"]);
    let cores: Vec<_> = project.pages[0].wires.iter().filter(|w| !w.cable.is_empty()).map(|w| (w.cable.as_str(), w.core.as_str())).collect();
    assert_eq!(cores, [("-W1", "1")]);
    // The line is a cable definition in page coordinates (the sheet is 297 mm high).
    assert_eq!(project.pages[0].cable_defs.len(), 1);
    let def = &project.pages[0].cable_defs[0];
    assert_eq!(def.cable, "-W1");
    assert_eq!((def.a, def.b), (crate::geom::p(90., 117.), crate::geom::p(160., 117.)));
    // The line is no device of its own and no connection marker.
    assert!(!project.pages[0].symbols.iter().any(|s| s.tag == "-W1"));
    assert!(imported.left_out.iter().any(|s| s.starts_with("1 cables are defined by the cable definition lines")), "{:?}", imported.left_out);
}

#[test]
fn a_cable_definition_line_without_a_length_stays_a_marker() {
    // PXF omits zero-valued positions: a line record without points has no length.
    let text = cable_export(&cable_page(1, "1 1:1", &cable_lamps("H", &[100.], "<S31x5/>")));
    let imported = import(text.as_bytes()).unwrap();
    assert!(imported.project.cables.is_empty());
    assert!(imported.project.pages[0].cable_defs.is_empty());
    // The wire between the lamps stays; the line is counted among the markers left out.
    assert_eq!(imported.project.pages[0].wires.len(), 1);
    assert!(imported.left_out.iter().any(|s| s.contains("connection markers")), "{:?}", imported.left_out);
}

#[test]
fn two_wires_through_one_cable_definition_line_are_two_cores() {
    let line = r#"<S31x5 A531="60/180" A532="240/180"/>"#;
    let text = cable_export(&cable_page(1, "1 1:1", &cable_lamps("H", &[100., 200.], line)));
    let imported = import(text.as_bytes()).unwrap();
    let project = &imported.project;
    // The line crosses both wires, each of them a core of the one cable, in order from
    // the start of the line.
    assert_eq!(project.cables.iter().map(|c| (c.tag.as_str(), c.cores.as_str())).collect::<Vec<_>>(), [("-W1", "1 2")]);
    assert_eq!(project.pages[0].cable_defs.len(), 1);
    let core_at = |x: i32| project.pages[0].wires.iter().find(|w| w.a.x.round() as i32 == x).map(|w| (w.cable.as_str(), w.core.as_str()));
    assert_eq!((core_at(100), core_at(200)), (Some(("-W1", "1")), Some(("-W1", "2"))));
}

/// A connection definition point at `at` of the cable 17/9, whose core it names `core`.
fn core_point(n: u32, at: &str, core: &str) -> String {
    format!("  <O59 A1=\"59/{n}\" R1031=\"17/9\" A1261=\"0\" A1262=\"311\"><P11 P31004=\"{core}\"/><S40x1201 A762=\"{at}\"/></O59>\n")
}

#[test]
fn the_points_on_a_cable_definition_line_name_its_cores() {
    let line = r#"<S31x5 A531="60/180" A532="340/180"/>"#;
    let cores = |points: &str| {
        let text = cable_export(&cable_page(1, "1 1:1", &format!("{}{points}", cable_lamps("H", &[100., 200., 300.], line))));
        let Import { project, left_out } = import(text.as_bytes()).unwrap();
        // The core a wire shows, wherever it is stored: a point on the wire moves it onto its connection.
        let shown = crate::line::cores_of(&project, "-W1");
        let core = |id: u64| shown.iter().find(|s| s.1 == id).map(|s| s.2.clone()).unwrap_or_default();
        let mut wires: Vec<_> = project.pages[0].wires.iter().map(|w| (w.a.x.round() as i32, core(w.id))).collect();
        wires.sort();
        (project.cables[0].cores.clone(), wires.into_iter().map(|w| w.1).collect::<Vec<_>>(), left_out.iter().any(|s| s.contains("connection markers")))
    };
    let named = [core_point(1, "100/180", "BN"), core_point(2, "200/180", "GN YE"), core_point(3, "300/180", "BU")].concat();
    assert_eq!(cores(&named), ("BN GNYE BU".into(), vec!["BN".into(), "GNYE".into(), "BU".into()], false));
    // Numbers in another order than along the line.
    let turned = [core_point(1, "100/180", "3"), core_point(2, "200/180", "1")].concat();
    assert_eq!(cores(&turned), ("3 1 2".into(), vec!["3".into(), "1".into(), "2".into()], false));
    // A name the cable has already, and a point beside the crossing, name no core.
    let twice = [core_point(1, "100/180", "BN"), core_point(2, "200/180", "BN"), core_point(3, "300/170", "BU")].concat();
    assert_eq!(cores(&twice), ("BN 2 3".into(), vec!["BN".into(), "2".into(), "3".into()], true));
}

#[test]
fn the_wires_reach_the_connection_points_on_and_in_a_box() {
    // A box of -K1 with a connection point on its upper edge, one inside it and a lamp of
    // its own device above them; the cable line crosses the wire between lamp and box.
    let point = |n: u32, at: &str, name: &str| format!("  <O17 A1=\"17/{n}\" A1261=\"0\" A1262=\"17\" A1263=\"0\" A185=\"{name}\"><S61x183 A1061=\"1\"/><P150 P20013=\"K\" P20014=\"1\"/><S40x1201 A762=\"{at}\"/></O17>\n");
    let lamp = |n: u32, at: &str| format!("  <O17 A1=\"17/{n}\" A1261=\"1\" A1262=\"20\" A1263=\"0\" A185=\"1;2\"><P150 P20013=\"H\" P20014=\"{n}\"/><S40x1201 A762=\"{at}\"/></O17>\n");
    let body = [
        "  <O17 A1=\"17/20\" A1261=\"0\" A1262=\"0\" A1263=\"0\"><P150 P20013=\"K\" P20014=\"1\"/><S40x1201 A762=\"88/150\"/><S89x5 A1651=\"0/-40\" A1652=\"60/0\"/></O17>\n".to_string(),
        lamp(1, "100/200"),
        point(21, "100/146", "L1"),
        lamp(2, "120/200"),
        point(22, "120/126", "L2"),
        format!("  <O17 A1=\"17/9\" A1261=\"0\" A1262=\"4\" A1263=\"0\"><P150 P20013=\"W\" P20014=\"1\"/>{LINE}</O17>\n"),
        core_point(1, "100/180", "BN"),
        core_point(2, "120/180", "WH"),
    ]
    .concat();
    let project = import(cable_export(&cable_page(1, "1 1:1", &body)).as_bytes()).unwrap().project;
    let page = &project.pages[0];
    // Points of the sheet, 297 mm high: the lamps end at y 97, the points at 147 and 167.
    let mut wires: Vec<_> = page.wires.iter().map(|w| (w.a.x, w.a.y.min(w.b.y), w.a.y.max(w.b.y), w.core.as_str())).collect();
    wires.sort_by(|a, b| a.0.total_cmp(&b.0));
    assert_eq!(wires, [(100., 97., 147., "BN"), (120., 97., 167., "WH")]);
    // The box is still on the page, in its place among the symbols.
    assert_eq!(page.symbols.iter().filter(|s| s.tag == "-K1").count(), 3);
}

#[test]
fn a_cable_takes_its_part_and_cross_section_from_the_export() {
    let cable = |p11: &str| {
        let parts = "<O117 A1=\"117/1\"><P11 P22001=\"ACME.CABLE-1\" P22002=\"FLEX 4x0.34\" P22007=\"ACME\"/></O117>\n";
        let page = cable_page(1, "1 1:1", &cable_lamps("H", &[100.], LINE).replace("<P150 P20013=\"W\"", &format!("{p11}<P150 P20013=\"W\"")));
        let c = import(cable_export(&format!("{page}{parts}")).as_bytes()).unwrap().project.cables.remove(0);
        (c.part, c.cable_type, c.cross_section)
    };
    let named = |part: &str, kind: &str, size: &str| (part.to_string(), kind.to_string(), size.to_string());
    assert_eq!(cable("<P11 P20043=\"0.34\" P20100_1=\"ACME.CABLE-1\"/>"), named("ACME.CABLE-1", "FLEX 4x0.34", "0.34 mm²"));
    assert_eq!(cable("<P11 P20043=\"AWG 22\" P20100_1=\"ACME.OTHER\"/>"), named("ACME.OTHER", "", "AWG 22"));
    // The export names neither: the cable does not get the values of a new one.
    assert_eq!(cable(""), named("", "", ""));
}

#[test]
fn a_cable_has_the_spare_cores_of_its_part() {
    let core = |name: &str| format!("<S99x5 A1381=\"4\" A1382=\"1\" A1383=\"4\"><P11 P20030=\"0.34\" P21000_1=\"{name}\"/></S99x5>");
    let part = format!("<O117 A1=\"117/1\"><P11 P22001=\"ACME.CABLE-1\"/><S99x5 A1381=\"400\" A1382=\"1\" A1383=\"1\"><P11/></S99x5>{}</O117>\n", ["BN", "WH", "BU", "GN YE"].map(core).concat());
    let cores = |points: &str| {
        let lamps = cable_lamps("H", &[100., 200.], r#"<S31x5 A531="60/180" A532="240/180"/>"#).replace("<P150 P20013=\"W\"", "<P11 P20100_1=\"ACME.CABLE-1\"/><P150 P20013=\"W\"");
        let text = cable_export(&format!("{}{part}", cable_page(1, "1 1:1", &format!("{lamps}{points}"))));
        import(text.as_bytes()).unwrap().project.cables.remove(0).cores
    };
    assert_eq!(cores(&[core_point(1, "100/180", "BU"), core_point(2, "200/180", "BN")].concat()), "BU BN WH GNYE");
    // The export does not say which core of the part the second wire is.
    assert_eq!(cores(&core_point(1, "100/180", "BU")), "BU 2");
}

#[test]
fn the_objects_keep_their_eplan_ids_as_foreign_keys() {
    let text = cable_export(&cable_page(1, "1 1:1", &cable_lamps("H", &[100.], LINE)));
    let project = import(text.as_bytes()).unwrap().project;
    let page = &project.pages[0];
    let id = |foreign: &str| project.foreign_keys.object("eplan", foreign);
    assert_eq!(id("4/1"), Some(page.id));
    for (foreign, tag) in [("17/1", "-H1"), ("17/2", "-H2")] {
        assert_eq!(id(foreign), page.symbols.iter().find(|s| s.tag == tag).map(|s| s.id), "{foreign}");
    }
    assert_eq!(id("17/9"), Some(page.cable_defs[0].id));
    let objects: BTreeSet<u64> = project.object_ids().into_iter().collect();
    assert_eq!(project.foreign_keys.iter().count(), 4);
    assert!(project.foreign_keys.iter().all(|k| objects.contains(&k.object)));
}

#[test]
fn a_cable_drawn_on_two_pages_keeps_its_cores_and_is_counted_once() {
    let pages = format!("{}{}", cable_page(1, "1 1:1", &cable_lamps("H", &[100.], LINE)), cable_page(2, "1 1:2", &cable_lamps("H", &[100.], LINE)));
    let imported = import(cable_export(&pages).as_bytes()).unwrap();
    let project = &imported.project;
    assert_eq!(project.pages.len(), 2);
    // The second page draws the cable of the first: its wire is another core of it, and
    // the summary counts the cable once although two lines define it.
    assert_eq!(project.cables.iter().map(|c| (c.tag.as_str(), c.cores.as_str())).collect::<Vec<_>>(), [("-W1", "1 2")]);
    let cores: Vec<Vec<(&str, &str)>> = project.pages.iter()
        .map(|p| p.wires.iter().filter(|w| !w.cable.is_empty()).map(|w| (w.cable.as_str(), w.core.as_str())).collect())
        .collect();
    assert_eq!(cores, [[("-W1", "1")], [("-W1", "2")]]);
    assert_eq!(project.pages.iter().map(|p| p.cable_defs.len()).collect::<Vec<_>>(), [1, 1]);
    assert!(imported.left_out.iter().any(|s| s.starts_with("1 cables are defined by the cable definition lines")), "{:?}", imported.left_out);
}

#[test]
fn a_cable_without_a_designation_is_not_the_one_named_on_a_later_page() {
    // The line of the first page names no cable, the one of the second page names -W1.
    let unnamed = cable_lamps("H", &[100.], LINE).replace("<P150 P20013=\"W\" P20014=\"1\"/>", "");
    let pages = format!("{}{}", cable_page(1, "1 1:1", &unnamed), cable_page(2, "1 1:2", &cable_lamps("H", &[100.], LINE)));
    let project = import(cable_export(&pages).as_bytes()).unwrap().project;
    assert_eq!(project.cables.len(), 2);
    let cable_of = |page: usize| project.pages[page].cable_defs[0].cable.as_str();
    assert_eq!(cable_of(1), "-W1");
    assert_ne!(cable_of(0), "-W1");
    let cores: Vec<Vec<(&str, &str)>> = project.pages.iter().map(|p| p.wires.iter().map(|w| (w.cable.as_str(), w.core.as_str())).collect()).collect();
    assert_eq!(cores, [[(cable_of(0), "1")], [("-W1", "1")]]);
}

#[test]
fn a_line_across_the_wires_of_another_cable_adds_no_cores() {
    // -W1 on the first page; on the second one its line crosses a wire -W2 has already and
    // one that is free, so it gets neither.
    let second = |n: u32, name: u32, line: &str| format!("  <O17 A1=\"17/{n}\" A1261=\"0\" A1262=\"4\" A1263=\"0\"><P150 P20013=\"W\" P20014=\"{name}\"/>{line}</O17>\n");
    let body = cable_lamps("K", &[100., 200.], LINE).replace("<P150 P20013=\"W\" P20014=\"1\"/>", "<P150 P20013=\"W\" P20014=\"2\"/>") + &second(10, 1, r#"<S31x5 A531="60/170" A532="240/170"/>"#);
    let pages = format!("{}{}", cable_page(1, "1 1:1", &cable_lamps("H", &[100.], LINE)), cable_page(2, "1 1:2", &body));
    let project = import(cable_export(&pages).as_bytes()).unwrap().project;
    let cores = |tag: &str| project.cable(tag).map(|c| c.cores.as_str());
    assert_eq!((cores("-W1"), cores("-W2")), (Some("1"), Some("1")));
}

#[test]
fn a_cable_keeps_the_structure_texts_of_the_box_its_line_lies_in() {
    let line = r#"<S31x5 A531="60/180" A532="240/180"/>"#;
    // A structure box of every page (the export does not link the page identifier to the
    // structure texts) sets the function and the mounting location of the page.
    let box_of = |function: &str, location: &str| format!("  <O88 A1=\"88/1\" A1261=\"0\" A1262=\"2\" A1631=\"40/250\" A1632=\"380/60\"><P150 P1100=\"{function}\" P1200=\"{location}\"/></O88>\n");
    let pages = format!(
        "{}{}",
        cable_page(1, "1 1:1", &format!("{}{}", box_of("A1", "CAB1"), cable_lamps("H", &[100., 200.], line))),
        cable_page(2, "2 5:1", &format!("{}{}", box_of("B2", "MOT"), cable_lamps("H", &[100., 200.], line))));
    let imported = import(cable_export(&pages).as_bytes()).unwrap();
    let project = &imported.project;
    // The same designation under two structures is two cables, each with the texts of
    // the box its line lies in.
    assert_eq!(project.cables.iter().map(|c| c.tag.as_str()).collect::<Vec<_>>(), ["=A1+CAB1-W1", "=B2+MOT-W1"]);
    let cores: Vec<Vec<&str>> = project.pages.iter()
        .map(|p| p.wires.iter().filter(|w| !w.cable.is_empty()).map(|w| w.core.as_str()).collect())
        .collect();
    assert_eq!(cores, [["1", "2"], ["1", "2"]]);
    assert_eq!(project.pages.iter().map(|p| p.cable_defs.iter().map(|d| d.cable.as_str()).collect::<Vec<_>>()).collect::<Vec<_>>(), [vec!["=A1+CAB1-W1"], vec!["=B2+MOT-W1"]]);
    assert!(imported.left_out.iter().any(|s| s.starts_with("2 cables are defined by the cable definition lines")), "{:?}", imported.left_out);
}

#[test]
fn a_cable_under_another_structure_is_a_second_cable_the_import_cannot_name() {
    // Two pages of another structure, each drawing cable -W1 across one wire: the first
    // keeps the tag, the second is left without one (as a device under another structure
    // is), and the lamps of the two pages differ so that only the cable clashes.
    let pages = format!("{}{}", cable_page(1, "3 1:1", &cable_lamps("H", &[100.], LINE)), cable_page(2, "3 2:1", &cable_lamps("K", &[100.], LINE)));
    let imported = import(cable_export(&pages).as_bytes()).unwrap();
    let project = &imported.project;
    assert_eq!(project.cables.iter().map(|c| c.tag.as_str()).collect::<Vec<_>>(), ["-W1"]);
    assert_eq!(project.pages.iter().map(|p| p.cable_defs.len()).collect::<Vec<_>>(), [1, 0]);
    assert!(imported.left_out.iter().any(|s| s.starts_with("1 devices or cables have the tag")), "{:?}", imported.left_out);
}

#[test]
fn a_segment_touches_a_point_on_it_only() {
    let q = |x, y| crate::geom::p(x, y);
    assert!(touches(q(0., 0.), q(0., 10.), q(0., 5.)));
    // At an end it stops no wire: the break point sits on a connection point.
    assert!(!touches(q(0., 0.), q(0., 10.), q(0.3, 10.)));
    assert!(!touches(q(0., 0.), q(0., 10.), q(0., 0.)));
    assert!(touches(q(0., 0.), q(0., 10.), q(0.3, 5.)));
    assert!(!touches(q(0., 0.), q(0., 10.), q(2., 5.)));
    assert!(!touches(q(0., 0.), q(0., 10.), q(0., 11.)));
}

/// A function names its complete structure and a page its own: pages with the same number and devices with the same
/// designation under different structures keep both, however the identifiers of the pages look.
#[test]
fn pages_and_devices_have_the_structure_the_file_names() {
    let lamp = |n: u32, structure: &str| format!("  <O17 A1=\"17/{n}\" A1261=\"1\" A1262=\"20\" A1263=\"0\" A185=\"1;2\"><P150 {structure} P20013=\"H\" P20014=\"1\"/><S40x1201 A762=\"100/200\"/></O17>\n");
    let page = |n: u32, own: &str, structure: &str| cable_page(n, &format!("{n} {n}:1"), &format!("<P150 {own}/>{}", lamp(n, structure)));
    let pages = format!(
        "{}{}",
        page(1, r#"P1100="A1" P1200="CAB1" P1500="EFS""#, r#"P1100="A1" P1200="CAB1" P1201="X1""#),
        page(2, r#"P1100="B2" P1300="PLANT""#, r#"P1100="B2""#));
    let imported = import(cable_export(&pages).as_bytes()).unwrap();
    let project = &imported.project;
    assert_eq!(project.pages.iter().map(|p| (p.name.clone(), crate::structure::page_designation(p))).collect::<Vec<_>>(), [("1".into(), "=A1+CAB1&EFS".to_string()), ("1".into(), "==PLANT=B2".to_string())]);
    let tags: Vec<&str> = project.pages.iter().flat_map(|p| &p.symbols).map(|s| s.tag.as_str()).filter(|t| !t.is_empty()).collect();
    assert_eq!(tags, ["=A1+CAB1.X1-H1", "=B2-H1"]);
    assert!(!imported.left_out.iter().any(|s| s.contains("structure numbers") || s.contains("number of another page")), "{:?}", imported.left_out);
}

/// A connection definition point gives its wire what it names; the file has the symbol of a PLC connection point, so it
/// is drawn with that one.
#[test]
fn a_connection_definition_point_gives_its_wire_its_values() {
    let point = |n: u32, at: &str, values: &str| format!("  <O59 A1=\"59/{n}\" A1261=\"0\" A1262=\"308\" A1263=\"0\"><S40x1201 A762=\"{at}\"/><P11 {values}/></O59>\n");
    let body = cable_lamps("H", &[100., 200.], "")
        + &point(1, "100/180", r#"P31004="GNYE" P31002="0,75" P31059="0" P31048="H05V-K" P20100_1="ACME.1" P31000="1.5""#)
        + &point(2, "200/180", r#"P31004="7" P31002="18" P31059="1""#)
        + &point(3, "300/180", r#"P31004="BK""#)
        + &point(4, "100/170", r#"P31005="-16002""#);
    let imported = import(cable_export(&cable_page(1, "1 1:1", &body)).as_bytes()).unwrap();
    let page = &imported.project.pages[0];
    assert_eq!(page.conn_defs.len(), 2, "the third lies on no wire, the fourth names nothing");
    let c = &page.conn_defs[0];
    assert_eq!((c.color.as_str(), c.cross_section.as_str(), c.wire_type.as_str(), c.part.as_str(), c.length), ("GNYE", "0,75 mm²", "H05V-K", "ACME.1", 1.5));
    let wire = page.wires.iter().find(|w| w.id == c.line).unwrap();
    assert_eq!((wire.color.as_str(), wire.cross_section.as_str(), wire.wire_type.as_str()), ("GNYE", "0,75 mm²", "H05V-K"));
    // A number is no colour, and a unit that is not known is not made up.
    assert_eq!((page.conn_defs[1].color.as_str(), page.conn_defs[1].cross_section.as_str()), ("", "18"));
    assert!(imported.left_out.iter().any(|s| s.starts_with("2 connection definition points")), "{:?}", imported.left_out);
    assert_eq!(imported.project.foreign_keys.object(SYSTEM, "59/1"), Some(c.id));
}

/// A potential definition point names the net of its wire and defines the potential; a further point of the name adds what
/// the first left out. A point on no wire or without a name stays in the import report.
#[test]
fn a_potential_definition_point_names_and_defines_its_potential() {
    use crate::potentials::PotentialKind;
    let point = |n: u32, at: &str, values: &str| format!("  <O93 A1=\"93/{n}\" A1261=\"0\" A1262=\"309\" A1263=\"0\"><S40x1201 A762=\"{at}\"/><P11 {values}/></O93>\n");
    let body = cable_lamps("H", &[100., 200., 300.], "")
        + &point(1, "100/180", r#"P33000="PE" P33003="PE" P31006="3" P31004="GNYE" P31002="6" P31059="0""#)
        + &point(2, "200/180", r#"P33000="U1" P33003="24 V DC" P31006="4" P33001="U0" P20045="en_US@Supply;""#)
        + &point(3, "300/180", r#"P33000="PE" P33004="50" P31004="BU""#)
        + &point(4, "350/180", r#"P33000="X9""#)
        + &point(5, "100/170", r#"P31006="1""#);
    let imported = import(cable_export(&cable_page(1, "1 1:1", &body)).as_bytes()).unwrap();
    let project = &imported.project;
    let page = &project.pages[0];
    let placed: Vec<&str> = page.symbols.iter().filter(|s| s.sym == crate::symbols::POTENTIAL_POINT).map(|s| s.label.as_str()).collect();
    assert_eq!(placed, ["PE", "U1", "PE"]);
    assert_eq!(project.potentials.len(), 2);
    let (pe, u1) = (&project.potentials[0], &project.potentials[1]);
    assert_eq!((pe.kind, pe.voltage.as_str(), pe.color.as_str(), pe.cross_section.as_str(), pe.frequency), (PotentialKind::Pe, "", "GNYE", "6 mm²", 50.));
    assert_eq!((u1.kind, u1.voltage.as_str(), u1.signal_of.as_str(), u1.description.as_str()), (PotentialKind::DcPlus, "24 V DC", "U0", "Supply"));
    let nets = openecraft_core::netlist::Netlist::build(project, false);
    let of = |x: f32| page.wires.iter().find(|w| w.a.x == x).and_then(|w| nets.net_of_wire(w.id)).map(|n| n.name.clone());
    assert_eq!((of(100.), of(200.), of(300.)), (Some("PE".into()), Some("U1".into()), Some("PE".into())));
    assert!(imported.left_out.iter().any(|s| s.starts_with("3 potential definition points")), "{:?}", imported.left_out);
    assert!(project.foreign_keys.object(SYSTEM, "93/1").is_some() && project.foreign_keys.object(SYSTEM, "93/4").is_none());
}

/// The prefix and the subcounter belong to the name of an interruption point; its function only where another one has a
/// point of the same name.
#[test]
fn interruption_points_keep_their_complete_name() {
    let point = |n: u32, x: u32, name: &str, function: &str| format!("  <O70 A1=\"70/{n}\" A1261=\"0\" A1262=\"8\" A1263=\"0\"><P144 {name}/><P150 P1100=\"{function}\" {name}/><S40x1201 A762=\"{x}/250\"/></O70>\n");
    let l1 = |prefix: u32| format!("P20012=\"{prefix}\" P20013=\"L\" P20014=\"1\"");
    let sub = r#"P20013="T" P20014="1" P20015="9""#;
    let page = |n: u32, function: &str| cable_page(n, &format!("{n} {n}:1"), &(point(n * 10, 50, &l1(1), "A1") + &point(n * 10 + 1, 60, &l1(2), "A1") + &point(n * 10 + 2, 70, sub, function)));
    let project = import(cable_export(&(page(1, "B1") + &page(2, "B2"))).as_bytes()).unwrap().project;
    let names = |at: usize| project.pages[at].symbols.iter().filter(|s| s.sym == "intr").map(|s| (s.label.clone(), s.values.connection_scope().to_string())).collect::<Vec<_>>();
    assert_eq!(names(0), [("1L1".into(), String::new()), ("2L1".into(), String::new()), ("T1.9".into(), "=B1".to_string())]);
    assert_eq!(names(1)[2], ("T1.9".to_string(), "=B2".to_string()));
    assert_eq!(project.xref.interruptions, crate::model::InterruptionMode::Chain);
}

/// A connection point beside its symbol connects upwards, as its symbol says, although its side is nearer.
#[test]
fn a_connection_point_connects_in_the_direction_of_its_symbol() {
    let text = STRIP_EXPORT.replace("</O46>", r#"<O20 A1="20/9" A241="Ct" A242="99"><O45 A1="45/9"><S48x823 A861="0" A862="4/3.75" A863="1"/><O31 A531="-2/-8" A532="4/8"/></O45></O20></O46>"#);
    let place = |n: u32, at: &str, turn: &str| format!(r#"<O17 A1="17/{n}" A1261="1" A1262="99" A1263="0" A185="l"><P150 P20013="T" P20014="{n}"/><S40x1201 A762="{at}">{turn}</S40x1201></O17>"#);
    let text = text.replacen("</O4>", &format!("{}{}</O4>", place(901, "300/200", ""), place(902, "300/250", r#"<S39x761 A751="-1" A752="0" A753="0" A754="-1"/>"#)), 1);
    let project = import(text.as_bytes()).unwrap().project;
    let mask = |tag: &str| {
        let sym = &project.pages[0].symbols.iter().find(|s| s.tag == tag).unwrap().sym;
        project.symbols.iter().find(|d| d.key == *sym).unwrap().pin_directions.clone()
    };
    assert_eq!((mask("-T901"), mask("-T902")), ([(0, 1)].into(), [(0, 4)].into()), "up, and turned by half a turn down");
}

/// Two supply lines run across the page close below each other: their points join sideways, not to the nearer one below.
/// An odd variant connects upright.
#[test]
fn interruption_points_connect_in_the_directions_of_their_variant() {
    let mut n = 0;
    let mut point = |at: &str, name: &str, variant: u32| {
        n += 1;
        format!("  <O70 A1=\"70/{n}\" A1261=\"0\" A1262=\"8\" A1263=\"{variant}\"><P144 P20013=\"L\" P20014=\"{name}\"/><S40x1201 A762=\"{at}\"/></O70>\n")
    };
    let body = [("50/250", "1", 0), ("300/250", "1", 0), ("50/246", "2", 0), ("300/246", "2", 0), ("350/240", "3", 1), ("350/200", "3", 1), ("354/240", "4", 1), ("354/200", "4", 1)].map(|(at, name, variant)| point(at, name, variant)).concat();
    let project = import(cable_export(&cable_page(1, "1 1:1", &body)).as_bytes()).unwrap().project;
    let mut wires: Vec<_> = project.pages[0].wires.iter().map(|w| (w.a.x.min(w.b.x), w.a.x.max(w.b.x), w.a.y.min(w.b.y), w.a.y.max(w.b.y))).collect();
    wires.sort_by(|a, b| a.partial_cmp(b).unwrap());
    assert_eq!(wires, [(50., 300., 47., 47.), (50., 300., 51., 51.), (350., 350., 57., 97.), (354., 354., 57., 97.)]);
}

/// The defaults of the project fill what a point leaves open, and nothing it names.
#[test]
fn the_wire_defaults_of_the_project_stay_behind_an_imported_point() {
    use openecraft_core::{netlist::Netlist, potentials::data_of_wire};
    let point = |n: u32, x: u32, values: &str| format!("  <O59 A1=\"59/{n}\" A1261=\"0\" A1262=\"308\" A1263=\"0\"><S40x1201 A762=\"{x}/180\"/><P11 {values}/></O59>\n");
    let body = cable_lamps("H", &[100., 200.], "") + &point(1, 100, r#"P31048="H05V-K" P20100_1="ACME.1""#) + &point(2, 200, r#"P31004="BK""#);
    let mut prj = import(cable_export(&cable_page(1, "1 1:1", &body)).as_bytes()).unwrap().project;
    (prj.wire_defaults.wire_type, prj.wire_defaults.part) = ("H07V-K".into(), "OWN.1".into());
    openecraft_core::conndef::apply_all(&mut prj);
    let (nl, open) = (Netlist::build(&prj, true), Netlist::build(&prj, false));
    let data = |i: usize| data_of_wire(&prj, &nl, &open, prj.pages[0].conn_defs[i].line);
    let given = [0, 1].map(data).map(|d| (d.wire_type, d.part));
    assert_eq!(given, [("H05V-K".to_string(), "ACME.1".to_string()), ("H07V-K".to_string(), "OWN.1".to_string())]);
}

/// Two supplies `1L1` and `2L1` over two pages are two nets, each with the data of its own points and the defaults of the
/// project for what they leave open.
#[test]
fn two_supplies_told_apart_by_their_prefix_keep_their_wire_data() {
    use openecraft_core::{netlist::Netlist, potentials::data_of_wire};
    let mut n = 0;
    let mut supply = |prefix: u32, y: u32| {
        [50, 300].map(|x| {
            n += 1;
            format!("  <O70 A1=\"70/{n}\" A1261=\"0\" A1262=\"8\" A1263=\"0\"><P144 P20012=\"{prefix}\" P20013=\"L\" P20014=\"1\"/><S40x1201 A762=\"{x}/{y}\"/></O70>\n")
        }).concat()
    };
    let potential = |n: u32, y: u32, values: &str| format!("  <O93 A1=\"93/{n}\" A1261=\"0\" A1262=\"309\" A1263=\"0\"><S40x1201 A762=\"100/{y}\"/><P11 {values}/></O93>\n");
    let point = r#"  <O59 A1="59/1" A1261="0" A1262="308" A1263="0"><S40x1201 A762="150/246"/><P11 P31048="H05V-K"/></O59>"#.to_string() + "\n";
    let first = supply(1, 250) + &supply(2, 246) + &potential(1, 250, r#"P33000="1L1" P31006="1" P31004="BK""#) + &potential(2, 246, r#"P33000="2L1" P31006="1" P31004="BN""#) + &point;
    let second = supply(1, 250) + &supply(2, 246);
    let mut prj = import(cable_export(&(cable_page(1, "1 1:1", &first) + &cable_page(2, "1 1:2", &second))).as_bytes()).unwrap().project;
    // Without it the defaults stay off the wires of defined potentials.
    (prj.wire_defaults.wire_type, prj.wire_defaults.through_potentials) = ("H07V-K".into(), true);
    openecraft_core::conndef::apply_all(&mut prj);
    let (nl, open) = (Netlist::build(&prj, true), Netlist::build(&prj, false));
    let colors = openecraft_core::potentials::wire_colors(&prj, &nl, &open, None);
    let of = |page: usize, y: f32| {
        let w = prj.pages[page].wires.iter().find(|w| w.a.y == y).unwrap().id;
        let d = data_of_wire(&prj, &nl, &open, w);
        (nl.net_of_wire(w).unwrap().name.clone(), colors.get(&w).cloned().unwrap_or_default(), d.wire_type)
    };
    let data = |name: &str, color: &str, ty: &str| (name.to_string(), color.to_string(), ty.to_string());
    assert_eq!([of(0, 47.0), of(1, 47.0)], [data("1L1", "BK", "H07V-K"), data("1L1", "BK", "H07V-K")]);
    assert_eq!(of(0, 51.0), data("2L1", "BN", "H05V-K"));
    assert_eq!((of(1, 51.0).0, of(1, 51.0).1), ("2L1".to_string(), "BN".to_string()));
}

#[test]
fn a_symbol_the_file_has_is_drawn_instead_of_a_ring() {
    let ring = STRIP_EXPORT.replace(r#"A1262="21" A1263="0" A185="1;2">"#, r#"A1262="22" A1263="0" A185="3" A1381="300"><S61x183 A1061="1"/>"#).replace("Name=\"LIB\"", "Name=\"IEC_symbol\"");
    let own = ring.replace(" </O46>", "  <O20 A1=\"20/3\" A241=\"Plc\" A242=\"22\"><O45 A1=\"45/3\"><S48x823 A861=\"0\" A862=\"0/0\" A863=\"1\"/><O31 A531=\"0/0\" A532=\"0/8\"/></O45></O20>\n </O46>");
    let drawn = |text: &str| {
        let project = import(text.as_bytes()).unwrap().project;
        let placed = project.pages[0].symbols.iter().find(|s| s.tag == "-R1").unwrap().sym.clone();
        let symbol = project.symbols.iter().find(|d| d.key == placed).unwrap();
        (symbol.pins.len(), symbol.prims.iter().any(|p| matches!(p, crate::symbols::Prim::Circle { .. })))
    };
    assert_eq!((drawn(&ring), drawn(&own)), ((1, true), (1, false)));
}

/// The texts of a function stand where its symbol puts them: the tag, below it what has content, the designations at their
/// points, the number of a terminal; other arrangements and the places for the other direction are not drawn. Places of
/// the function itself come before those of the symbol.
#[test]
fn texts_stand_where_the_symbol_or_the_function_puts_them() {
    use crate::symbols::{FieldKind, Prim};
    let place = |n: u32, id: &str, at: &str, more: &str| format!("<S53x5 A4=\"{n}\" A771=\"{id}\" A501=\"{at}\" {more}><S54x505 A961=\"2\" A966=\"6\"/></S53x5>");
    let places = [
        place(1, "20010", "-4/0", "A503=\"4\""),
        place(2, "20300", "-9/-9", "A502=\"45/1/1\" A503=\"14\""),
        place(3, "20027", "-9/-9", "A502=\"45/1/2\" A503=\"10\""),
        place(4, "20011", "1/1", "A952=\"3\""),
        place(5, "20028", "-1/0", "A772=\"2\" A503=\"16\" A953=\"1\""),
        place(6, "20028", "2/0", "A772=\"2\" A503=\"16\" A953=\"2\""),
        place(7, "20030", "3/0", ""),
    ]
    .concat();
    let text = STRIP_EXPORT
        .replace("A863=\"1\"/>\n   </O45>", &format!("A863=\"1\"/>{places}\n   </O45>"))
        .replace("<P11 P20030=\"1\"/>", "<P11 P20030=\"1\" P20027=\"4 A\" P20011=\"Pump\"/><P144 P20013=\"X\" P20014=\"1\"/>")
        .replace("<P11 P20030=\"2\"/>", &format!("<P11 P20030=\"2\" P20027=\"4 A\"/>{}", place(1, "20027", "5/5", "")));
    let project = import(text.as_bytes()).unwrap().project;
    let symbol = |n: usize| {
        let placed = &project.pages[0].symbols[n];
        project.symbols.iter().find(|d| d.key == placed.sym).unwrap()
    };
    let drawn = |n: usize| -> Vec<(String, f32, f32)> {
        let round = |v: f32| (v * 100.).round() / 100.;
        symbol(n).prims.iter().filter_map(|p| match p {
            Prim::Field { kind, pos, .. } => Some((format!("{kind:?}"), round(pos.x), round(pos.y))),
            Prim::Text { text, pos, .. } => Some((text.clone(), round(pos.x), round(pos.y))),
            _ => None,
        }).collect()
    };
    // Middle justified texts sit 0.1 heights lower; Y goes down on the page. The empty 20300 leaves no gap.
    let middle = 0.2;
    assert_eq!(drawn(0), [
        (format!("{:?}", FieldKind::Tag), -4.0, middle), ("4 A".into(), -4.0, 2.8 + middle),
        (format!("{:?}", FieldKind::Pin(1)), -1.0, -10.0 + middle), (format!("{:?}", FieldKind::Label), 3.0, middle),
    ]);
    assert!(!symbol(0).show_tag && !symbol(0).show_pin_labels);
    assert_eq!(drawn(1), [("4 A".into(), 5.0, -5.0 + middle)]);
    assert!(symbol(1).show_tag, "the function places no tag");
    // The tag of the relay was not entered there: its place stays empty.
    assert!(drawn(2).iter().all(|t| t.0 != format!("{:?}", FieldKind::Tag)) && !symbol(2).show_tag);
}
