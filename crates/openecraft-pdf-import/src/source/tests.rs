use crate::*;
use openecraft_core::netlist::Netlist;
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
    // Six devices of one look have one symbol.
    assert_eq!(src.definitions.len(), 1);
    assert_eq!(nets(&src), [vec!["-F1:1", "-F2:1", "-F3:1"], vec!["-F1:2", "-K1:A1"], vec!["-F2:2", "-K2:A1"], vec!["-F3:2", "-H1:A1"], vec!["-H1:A2", "-K1:A2", "-K2:A2"]]);
    // What became a wire or symbol is not drawn a second time.
    assert_eq!(page.shapes.len(), COLUMNS as usize);
    assert!(page.texts.iter().any(|t| t.text == "-F1"));
}

#[test]
fn a_page_that_does_not_show_what_it_is_stays_a_drawing() {
    // No wires cross: it may as well be a table or a view.
    let src = read(&file(&[sheet(false)], None), "").unwrap();
    assert!(src.pages[0].wires.is_empty() && src.pages[0].placements.is_empty());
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
    assert!(read(&good, "").unwrap().definitions.values().all(|d| d.function == Function::Main));
}
