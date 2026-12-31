use crate::*;
use openecraft_core::netlist::Netlist;
use openecraft_core::symbols::ContactKind;
use openecraft_import::model::Function;

const MM: f64 = 72.0 / 25.4;
const HEIGHT: f64 = 297.0;
const COLUMNS: u32 = 45;

/// The drawing of a page, in millimetres from its upper left corner.
#[derive(Default)]
struct Sheet(String);

impl Sheet {
    fn line(&mut self, a: (f64, f64), b: (f64, f64)) -> &mut Self {
        self.0 += &format!("{:.4} {:.4} m {:.4} {:.4} l S\n", a.0 * MM, (HEIGHT - a.1) * MM, b.0 * MM, (HEIGHT - b.1) * MM);
        self
    }

    fn rect(&mut self, a: (f64, f64), size: (f64, f64)) -> &mut Self {
        self.0 += &format!("{:.4} {:.4} {:.4} {:.4} re S\n", a.0 * MM, (HEIGHT - a.1 - size.1) * MM, size.0 * MM, size.1 * MM);
        self
    }

    fn text(&mut self, at: (f64, f64), text: &str) -> &mut Self {
        self.0 += &format!("BT /F 7 Tf 1 0 0 1 {:.4} {:.4} Tm ({text}) Tj ET\n", at.0 * MM, (HEIGHT - at.1) * MM);
        self
    }

    /// A device with a connection above and below, as wide as a coil.
    fn device(&mut self, x: f64, y: f64, tag: &str, names: [&str; 2]) -> &mut Self {
        self.rect((x - 5.0, y - 2.5), (10.0, 5.0)).line((x, y - 5.0), (x, y - 2.5)).line((x, y + 2.5), (x, y + 5.0));
        self.text((x - 14.0, y + 1.0), tag).text((x + 1.0, y - 3.2), names[0]).text((x + 1.0, y + 4.8), names[1])
    }
}

/// What a printer driver writes: each line a path of its own, conductors right after the symbols they lead to.
impl Sheet {
    fn sides(&mut self, a: (f64, f64), size: (f64, f64)) -> &mut Self {
        let b = (a.0 + size.0, a.1 + size.1);
        self.line(a, (b.0, a.1)).line((b.0, a.1), b).line(b, (a.0, b.1)).line((a.0, b.1), a)
    }

    fn circle(&mut self, c: (f64, f64), r: f64, paint: &str) -> &mut Self {
        let k = 0.5523 * r;
        let p = |x: f64, y: f64| format!("{:.4} {:.4} ", (c.0 + x) * MM, (HEIGHT - c.1 - y) * MM);
        self.0 += &format!("{}m ", p(r, 0.0));
        for [a, b, e] in [[(r, k), (k, r), (0.0, r)], [(-k, r), (-r, k), (-r, 0.0)], [(-r, -k), (-k, -r), (0.0, -r)], [(k, -r), (r, -k), (r, 0.0)]] {
            self.0 += &format!("{}{}{}c ", p(a.0, a.1), p(b.0, b.1), p(e.0, e.1));
        }
        self.0 += paint;
        self.0.push('\n');
        self
    }

    fn dot(&mut self, c: (f64, f64)) -> &mut Self {
        self.circle(c, 0.7, "f").circle(c, 0.7, "S")
    }

    /// An arrow to the right at the end of a conductor, with its name and reference.
    fn goes_on(&mut self, tip: (f64, f64), name: &str, to: &str) -> &mut Self {
        let left = tip.0 < 100.0;
        self.line(tip, (tip.0 - 1.6, tip.1 - 0.9)).line(tip, (tip.0 - 1.6, tip.1 + 0.9));
        self.text((if left { tip.0 + 1.0 } else { tip.0 - 6.0 }, tip.1 - 0.6), name).text((if left { tip.0 - 11.0 } else { tip.0 + 2.0 }, tip.1 + 0.8), to)
    }

    /// The conductors to a coil at `y` from above and on to the rail below it.
    fn coil(&mut self, x: f64, y: f64, tag: &str, from: f64) -> &mut Self {
        self.sides((x - 5.0, y - 2.5), (10.0, 5.0)).line((x, y - 5.0), (x, y - 2.5)).line((x, y + 2.5), (x, y + 5.0));
        self.line((x, from), (x, y - 5.0)).line((x, y + 5.0), (x, RAIL)).dot((x, RAIL));
        self.text((x - 18.0, y + 1.0), tag).text((x + 0.5, y - 3.2), "A1").text((x + 0.5, y + 4.8), "A2")
    }

    /// A number at one place of the title block, the numbers of the columns and the letters of the rows.
    fn numbered(&mut self, sheet: usize) -> &mut Self {
        self.text((380.0, 280.0), &sheet.to_string()).text((400.0, 280.0), "3");
        for k in 0..10 {
            self.text((20.0 + 42.0 * f64::from(k), 18.0), &k.to_string());
        }
        for (k, c) in ('A'..='H').enumerate() {
            self.text((7.0, 41.0 + 30.0 * k as f64), &c.to_string());
        }
        self
    }
}

const RAIL: f64 = 160.0;

/// Two sheets joined by three signals. `back`: the sheet to which the second one refers.
fn printed(back: usize) -> [Sheet; 2] {
    let (mut a, mut b) = (Sheet::default(), Sheet::default());
    a.numbered(1);
    a.sides((79.0, 52.5), (2.0, 5.0)).line((80.0, 50.0), (80.0, 60.0)).line((80.0, 40.0), (80.0, 50.0)).line((80.0, 60.0), (80.0, 83.3)).dot((80.0, 40.0));
    a.text((66.0, 56.0), "1F1/B").text((80.5, 51.8), "1").text((80.5, 60.5), "2");
    a.circle((80.0, 85.0), 0.5, "S").line((80.0, 83.3), (80.0, 84.5)).line((80.0, 85.5), (80.0, 86.7));
    a.text((70.0, 86.0), "XM1").text((81.0, 84.0), "7");
    a.coil(80.0, 120.0, "1K1/D", 86.7);
    a.line((140.0, 60.0), (140.0, 61.8)).line((140.0, 65.3), (140.0, 67.1)).line((140.0, 65.3), (137.6, 61.2)).line((140.0, 40.0), (140.0, 60.0)).line((140.0, 67.1), (140.0, 70.0)).dot((140.0, 40.0));
    a.text((122.0, 65.0), "1S3/B").text((140.5, 60.5), "13").text((140.5, 69.0), "14");
    a.coil(200.0, 120.0, "1K4/D", 40.0).dot((200.0, 40.0)).coil(240.0, 120.0, "1K5/D", 40.0).dot((240.0, 40.0));
    a.line((80.0, 40.0), (395.0, 40.0)).line((140.0, 70.0), (395.0, 70.0)).line((80.0, RAIL), (395.0, RAIL));
    b.numbered(2);
    b.coil(50.0, 120.0, "2K0/D", 40.0).dot((50.0, 40.0)).coil(80.0, 120.0, "2K1/D", 40.0).coil(140.0, 120.0, "2K3/D", 70.0);
    b.line((25.0, 40.0), (80.0, 40.0)).line((25.0, 70.0), (140.0, 70.0)).line((25.0, RAIL), (140.0, RAIL));
    for (y, name, row) in [(40.0, "+24", 'A'), (70.0, "S1", 'B'), (RAIL, "0V", 'E')] {
        a.goes_on((395.0, y), name, &format!("2.0/{row}"));
        b.goes_on((25.0, y), name, &format!("{back}.9/{row}"));
    }
    [a, b]
}

/// A PDF file of these pages, with an attached file.
fn file(pages: &[Sheet], attached: Option<(&str, &[u8])>) -> Vec<u8> {
    let kids: String = (0..pages.len()).map(|k| format!("{} 0 R ", 10 + 2 * k)).collect();
    let names = attached.map_or(String::new(), |(name, _)| format!("/Names << /EmbeddedFiles << /Names [({name}) << /Type /Filespec /F ({name}) /EF << /F 4 0 R >> >>] >> >>"));
    let mut objects: Vec<(usize, Vec<u8>)> = vec![
        (1, format!("<< /Type /Catalog /Pages 2 0 R {names} >>").into_bytes()),
        (2, format!("<< /Type /Pages /Count {} /Kids [{kids}] >>", pages.len()).into_bytes()),
        (3, b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>".to_vec()),
    ];
    let stream = |data: &[u8]| [format!("<< /Length {} >>\nstream\n", data.len()).as_bytes(), data, b"\nendstream"].concat();
    if let Some((_, data)) = attached {
        objects.push((4, stream(data)));
    }
    for (k, p) in pages.iter().enumerate() {
        objects.push((10 + 2 * k, format!("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {:.3} {:.3}] /Resources << /Font << /F 3 0 R >> >> /Contents {} 0 R >>", 420.0 * MM, HEIGHT * MM, 11 + 2 * k).into_bytes()));
        objects.push((11 + 2 * k, stream(format!("0.7 w\n{}", p.0).as_bytes())));
    }
    let mut out = b"%PDF-1.4\n".to_vec();
    let mut table = String::new();
    for (n, body) in &objects {
        table += &format!("{n} 1\n{:010} 00000 n \n", out.len());
        out.extend(format!("{n} 0 obj\n").into_bytes());
        out.extend(body);
        out.extend(b"\nendobj\n");
    }
    let start = out.len();
    out.extend(format!("xref\n0 1\n0000000000 65535 f \n{table}trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{start}\n%%EOF\n", 12 + 2 * pages.len()).into_bytes());
    out
}

/// Branches of two devices each between two rails; the wires come first in the file. The wire of the last branch
/// crosses the others.
fn sheet(crossing: bool) -> Sheet {
    let mut s = Sheet::default();
    s.line((40.0, 40.0), (200.0, 40.0)).line((40.0, 160.0), (200.0, 160.0));
    for x in [80.0, 140.0] {
        s.line((x, 40.0), (x, 65.0)).line((x, 75.0), (x, 115.0)).line((x, 125.0), (x, 160.0));
    }
    if crossing {
        s.line((60.0, 40.0), (60.0, 65.0)).line((60.0, 75.0), (60.0, 95.0)).line((60.0, 95.0), (170.0, 95.0)).line((170.0, 95.0), (170.0, 115.0)).line((170.0, 125.0), (170.0, 160.0));
    }
    // The columns of the sheet: what is drawn far apart in the file is not one symbol.
    for k in 0..COLUMNS {
        let x = 10.0 + 9.0 * f64::from(k);
        s.line((x, 0.0), (x, 4.0));
    }
    for (x, a, b) in [(80.0, "-F1", "-K1"), (140.0, "-F2", "-K2")] {
        s.device(x, 70.0, a, ["1", "2"]).device(x, 120.0, b, ["A1", "A2"]);
    }
    if crossing {
        s.device(60.0, 70.0, "-F3", ["1", "2"]).device(170.0, 120.0, "-H1", ["A1", "A2"]);
    }
    s
}

fn circuit() -> Sheet {
    sheet(true)
}

/// The connections of each net, by device and name.
fn nets(src: &Source) -> Vec<Vec<String>> {
    let project = openecraft_import::output::project(src).unwrap().0;
    let mut out: Vec<Vec<String>> = Netlist::build(&project, true).nets.iter().map(|n| {
        let mut pins: Vec<String> = n.pins.iter().map(|p| {
            let s = &src.pages[p.page].placements[p.sym];
            format!("{}:{}", s.tag, s.pin_names.get(p.pin).cloned().unwrap_or_default())
        }).collect();
        pins.sort();
        pins
    }).filter(|n| n.len() > 1).collect();
    out.sort();
    out
}

#[test]
fn a_printed_circuit_is_one_again() {
    let src = read(&file(&[circuit()], None), "Demo").unwrap();
    let page = &src.pages[0];
    assert_eq!((src.format.as_str(), page.kind.as_str()), ("pdf", Some("Schematic")));
    let mut tags: Vec<&str> = page.placements.iter().map(|p| p.tag.as_str()).collect();
    tags.sort();
    assert_eq!(tags, ["-F1", "-F2", "-F3", "-H1", "-K1", "-K2"]);
    // Six devices of one look have one symbol for each kind.
    assert_eq!(src.definitions.values().map(|d| d.function).collect::<Vec<_>>(), [Function::Main, Function::Coil]);
    assert_eq!(nets(&src), [vec!["-F1:1", "-F2:1", "-F3:1"], vec!["-F1:2", "-K1:A1"], vec!["-F2:2", "-K2:A1"], vec!["-F3:2", "-H1:A1"], vec!["-H1:A2", "-K1:A2", "-K2:A2"]]);
    // What became a wire or symbol is not drawn a second time.
    assert_eq!(page.shapes.len(), COLUMNS as usize);
    assert!(page.texts.iter().any(|t| t.text == "-F1"));
}

#[test]
fn a_contact_belongs_to_the_coil_of_its_tag() {
    let contact = |tag: &str| {
        let mut s = circuit();
        s.line((230.0, 60.0), (230.0, 61.8)).line((230.0, 65.3), (230.0, 67.1)).line((230.0, 65.3), (227.6, 61.2)).line((200.0, 40.0), (230.0, 40.0)).line((230.0, 40.0), (230.0, 60.0)).line((230.0, 67.1), (230.0, 160.0)).line((200.0, 160.0), (230.0, 160.0));
        s.text((214.0, 65.0), tag).text((230.5, 60.5), "13").text((230.5, 69.0), "14");
        let src = read(&file(&[s], None), "").unwrap();
        let p = src.pages[0].placements.iter().find(|p| p.at.0 > 220.0).unwrap();
        (p.tag.clone(), src.definitions[&p.definition].function)
    };
    assert_eq!(contact("-K1"), ("-K1".into(), Function::Contact(ContactKind::No)));
    assert_eq!(contact("-S1"), ("-S1".into(), Function::Main));
}

#[test]
fn what_is_drawn_in_the_box_of_a_device_is_a_part_of_it() {
    let mut s = circuit();
    s.sides((220.0, 90.0), (60.0, 30.0)).text((214.0, 93.0), "-T1");
    for (x, name) in [(235.0, "L1"), (255.0, "N")] {
        s.line((x, 40.0), (x, 90.0)).line((x, 90.0), (x, 94.3)).circle((x, 95.0), 0.7, "S").text((x + 1.5, 95.8), name);
    }
    s.line((200.0, 40.0), (255.0, 40.0));
    let src = read(&file(&[s], None), "").unwrap();
    let net = nets(&src).into_iter().find(|n| n.contains(&"-T1:L1".to_string())).unwrap();
    assert_eq!(net, ["-F1:1", "-F2:1", "-F3:1", "-T1:L1", "-T1:N"]);
}

#[test]
fn references_alone_show_a_circuit() {
    let mut s = sheet(false);
    s.numbered(1);
    assert!(read(&file(&[s], None), "").unwrap().pages[0].wires.is_empty());
    let mut s = sheet(false);
    s.numbered(1).line((200.0, 40.0), (395.0, 40.0)).line((200.0, 160.0), (395.0, 160.0)).goes_on((395.0, 40.0), "+24", "2.0/A").goes_on((395.0, 160.0), "0V", "2.0/E");
    assert!(!read(&file(&[s], None), "").unwrap().pages[0].wires.is_empty());
}

#[test]
fn a_page_that_does_not_show_what_it_is_stays_a_drawing() {
    // No wires cross: it may as well be a table or a view.
    let src = read(&file(&[sheet(false)], None), "").unwrap();
    assert!(src.pages[0].wires.is_empty() && src.pages[0].placements.is_empty());
}

#[test]
fn crossing_lines_without_names_of_devices_are_no_circuit() {
    // The numbers of parts and dimensions, as on the drawing of a machine.
    let plain = |s: Sheet| {
        let tags = [("(-F1)", "(12)"), ("(-F2)", "(13)"), ("(-F3)", "(14)"), ("(-K1)", "(21)"), ("(-K2)", "(22)"), ("(-H1)", "(35.5)"), ("(A1)", "(7)"), ("(A2)", "(8)")];
        Sheet(tags.iter().fold(s.0, |s, (from, to)| s.replace(from, to)))
    };
    let wires = |sheets: &[Sheet]| -> Vec<usize> { read(&file(sheets, None), "").unwrap().pages.iter().map(|p| p.wires.len()).collect() };
    assert!(wires(&[circuit(), circuit()]).iter().all(|n| *n > 0));
    assert_eq!(wires(&[plain(circuit()), plain(circuit())]), [0, 0]);
    // The names on the other sheets tell what the section is.
    assert!(wires(&[circuit(), circuit(), plain(circuit())]).iter().all(|n| *n > 0));
}

#[test]
fn coils_show_a_circuit_whose_names_are_drawn_as_lines() {
    let nameless = |keep: bool| {
        let tags = [("(-F1)", "(12)"), ("(-F2)", "(13)"), ("(-F3)", "(14)"), ("(-K1)", "(21)"), ("(-K2)", "(22)"), ("(-H1)", "(35.5)"), ("(A1)", "(7)"), ("(A2)", "(8)")];
        Sheet(tags[..if keep { 6 } else { 8 }].iter().fold(circuit().0, |s, (from, to)| s.replace(from, to)))
    };
    let wired = |sheets: &[Sheet]| read(&file(sheets, None), "").unwrap().pages.iter().filter(|p| !p.wires.is_empty()).count();
    assert_eq!(wired(&[nameless(true), nameless(true), nameless(false)]), 3);
    // One sheet alone may have such texts by chance.
    assert_eq!(wired(&[nameless(true), nameless(false), nameless(false)]), 0);
}

#[test]
fn a_page_without_a_circuit_is_a_drawing() {
    let mut s = Sheet::default();
    for k in 0..8 {
        s.line((20.0, 20.0 + 10.0 * f64::from(k)), (200.0, 20.0 + 10.0 * f64::from(k))).text((22.0, 26.0 + 10.0 * f64::from(k)), &format!("Line {k}"));
    }
    for x in [20.0, 80.0, 200.0] {
        s.line((x, 20.0), (x, 90.0));
    }
    let src = read(&file(&[s], None), "").unwrap();
    let page = &src.pages[0];
    assert!(page.wires.is_empty() && page.placements.is_empty(), "{} wires", page.wires.len());
    assert_eq!((page.shapes.len(), page.texts.len()), (11, 8));
}

#[test]
fn the_wires_of_pages_without_a_circuit_are_counted_by_page() {
    // Lines of the width of conductors that meet, but neither cross nor lead to another sheet.
    let mut s = Sheet::default();
    s.line((20.0, 20.0), (200.0, 20.0)).line((60.0, 20.0), (60.0, 80.0)).line((120.0, 20.0), (120.0, 80.0));
    s.rect((55.0, 80.0), (10.0, 5.0)).rect((115.0, 80.0), (10.0, 5.0));
    let mut other = Sheet::default();
    other.text((20.0, 20.0), "Contents");
    let doc = document::read(&file(&[circuit(), s, other], None)).unwrap();
    let mut drawings: Vec<_> = doc.pages.iter().map(|p| Some(symbols::recognise(p))).collect();
    let found = drawings[1].as_ref().unwrap().wiring.nets.iter().filter(|n| n.real).map(|n| n.wires.len()).sum::<usize>();
    assert!(found > 0);
    assert_eq!(kinds::decide(&doc, &mut drawings)[1], kinds::Kind::Other);
    let src = source::source(&doc, "");
    let told: Vec<_> = src.losses.iter().filter(|l| l.text.starts_with("wires drawn only")).map(|l| (l.text.as_str(), l.count)).collect();
    assert_eq!(told, [(format!("wires drawn only, as their page shows no circuit, by page: 2 ({found})").as_str(), found)]);
}

#[test]
fn what_all_pages_show_is_their_frame() {
    let sheets: Vec<Sheet> = (1..=3).map(|k| {
        let mut s = circuit();
        s.rect((5.0, 5.0), (410.0, 287.0)).text((300.0, 280.0), "Pumping station").text((380.0, 280.0), &format!("Sheet {k}"));
        s
    }).collect();
    let src = read(&file(&sheets, None), "").unwrap();
    let frame = &src.frames[&src.pages[0].frame];
    assert!(src.pages.iter().all(|p| p.frame == frame.name && !p.texts.iter().any(|t| t.text.contains("Sheet") || t.text.contains("Pumping"))));
    let texts: Vec<&str> = frame.texts.iter().map(|t| t.text.as_str()).collect();
    assert!(texts.contains(&"Pumping station") && !texts.iter().any(|t| t.contains("Sheet")), "{texts:?}");
}

#[test]
fn an_attached_file_is_found() {
    let doc = document::read(&file(&[circuit()], Some(("plan.qet", b"<project/>")))).unwrap();
    assert_eq!((doc.attachments.len(), doc.attachments[0].name.as_str(), doc.attachments[0].data.as_slice()), (1, "plan.qet", b"<project/>".as_slice()));
}

#[test]
fn no_file_makes_it_fail() {
    let good = file(&[circuit()], None);
    assert!(read(b"", "").is_err() && read(b"%PDF-1.4", "").is_err());
    for cut in (0..good.len()).step_by(97) {
        let _ = read(&good[..cut], "");
        let mut changed = good.clone();
        changed[cut] ^= 0x15;
        let _ = read(&changed, "");
    }
    assert_eq!(read(&good, "").unwrap().pages[0].placements.iter().filter(|p| p.definition != "pdf.interruption").count(), 6);
    assert!(read(&good, "").unwrap().definitions.values().all(|d| matches!(d.function, Function::Main | Function::Coil)));
}

#[test]
fn a_circuit_from_a_printer_is_one_again() {
    let src = read(&file(&printed(1), None), "").unwrap();
    let terminal = src.pages[0].placements.iter().find(|p| p.tag == "XM1").unwrap();
    assert_eq!(terminal.label, "7");
    let devices: Vec<Vec<String>> = nets(&src).into_iter().map(|n| n.into_iter().filter(|p| p != ":").collect()).collect();
    // The fuse and the contact do not connect their ends, the terminal does.
    assert_eq!(devices, [
        vec!["1F1/B:1", "1K4/D:A1", "1K5/D:A1", "1S3/B:13", "2K0/D:A1", "2K1/D:A1"],
        vec!["1F1/B:2", "1K1/D:A1", "XM1:", "XM1:"],
        vec!["1K1/D:A2", "1K4/D:A2", "1K5/D:A2", "2K0/D:A2", "2K1/D:A2", "2K3/D:A2"],
        vec!["1S3/B:14", "2K3/D:A1"],
    ]);
}

#[test]
fn sheets_are_joined_only_by_references_that_agree() {
    let named = |back| read(&file(&printed(back), None), "").unwrap().pages.iter().flat_map(|p| &p.placements).filter(|p| p.definition == "pdf.interruption" && !p.label.is_empty()).count();
    assert_eq!((named(1), named(5)), (6, 0));
}
