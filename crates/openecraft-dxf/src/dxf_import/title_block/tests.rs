use super::*;

/// A DXF file from `code value` lines: tables, blocks and entities.
fn drawing(tables: &str, blocks: &str, entities: &str) -> String {
    let body = |s: &str| s.trim().lines().flat_map(|l| l.trim().splitn(2, ' ').map(str::to_string).collect::<Vec<_>>()).collect::<Vec<_>>().join("\n");
    let mut out = String::new();
    for (name, content) in [("TABLES", tables), ("BLOCKS", blocks), ("ENTITIES", entities)] {
        out.push_str(&format!("0\nSECTION\n2\n{name}\n"));
        if !content.trim().is_empty() {
            out.push_str(&body(content));
            out.push('\n');
        }
        out.push_str("0\nENDSEC\n");
    }
    out.push_str("0\nEOF\n");
    out
}

const TABLES: &str = "0 TABLE\n2 LAYER\n0 LAYER\n2 FRAME\n70 0\n0 LAYER\n2 HELP\n70 0\n290 0\n0 LAYER\n2 OFF\n70 0\n62 -1\n0 LAYER\n2 FROZEN\n70 1\n0 ENDTAB
    0 TABLE\n2 STYLE\n0 STYLE\n2 NARROW\n70 0\n40 0\n41 0.8\n0 ENDTAB";

/// A 400 x 35 title strip in a block with a border around the sheet, a label in a
/// narrow style, fields (one invisible), a logo block (once more on a layer that is
/// off), a construction line, lines on layers off and frozen, a multiline text, an
/// aligned text and a hatch.
const BLOCKS: &str = "0 BLOCK\n2 LOGO\n10 0\n20 0\n0 CIRCLE\n10 0\n20 0\n40 5\n0 ENDBLK
    0 BLOCK\n2 STRIP\n10 0\n20 0
    0 LINE\n8 FRAME\n10 0\n20 0\n11 0\n21 280
    0 LINE\n8 FRAME\n10 0\n20 20\n11 400\n21 20
    0 LINE\n8 FRAME\n10 0\n20 20\n11 400\n21 20
    0 LWPOLYLINE\n90 4\n70 1\n10 200\n20 0\n10 400\n20 0\n10 400\n20 35\n10 200\n20 35
    0 LWPOLYLINE\n90 2\n70 0\n10 100\n20 5\n42 1\n10 110\n20 5
    0 LINE\n8 HELP\n10 0\n20 10\n11 400\n21 10
    0 TEXT\n8 FRAME\n7 NARROW\n10 225\n20 30\n40 1.5\n1 SCALE
    0 TEXT\n10 390\n20 5\n40 2.5\n50 90\n1 SHEET
    0 TEXT\n10 120\n20 30\n40 2\n1 JOB DESCRIPTION
    0 ATTDEF\n10 300\n20 10\n11 300\n21 10\n40 3.5\n41 0.8\n72 1\n74 2\n1 TITLE\n3 Title\n2 DRAWINGTITLE1
    0 ATTDEF\n10 250\n20 10\n40 2.5\n1 X\n3 Other\n2 OTHERFIELD
    0 INSERT\n2 LOGO\n10 20\n20 15\n41 2\n42 2
    0 INSERT\n8 OFF\n2 LOGO\n10 60\n20 15
    0 LINE\n8 OFF\n10 0\n20 12\n11 400\n21 12
    0 LINE\n8 frozen\n10 0\n20 14\n11 400\n21 14
    0 MTEXT\n10 150\n20 5\n40 2\n41 50\n71 1\n1 NOTES
    0 TEXT\n10 160\n20 20\n11 190\n21 20\n40 2\n72 3\n1 ALIGNED
    0 ATTDEF\n10 350\n20 25\n40 2\n70 1\n1 H\n3 Hidden\n2 HIDDENFIELD
    0 HATCH\n2 SOLID
    0 ENDBLK";

fn map() -> HashMap<String, String> {
    mapping("drawingtitle1 = {page.description}; JOB DESCRIPTION={prop:project.description};")
}

fn texts(tb: &TitleBlock) -> Vec<(P, String, f32, Anchor, f32, f32)> {
    tb.items
        .iter()
        .filter_map(|i| match i {
            FormItem::Text { pos, text, size, anchor, width_factor, angle, .. } => Some((*pos, text.clone(), *size, *anchor, *width_factor, *angle)),
            _ => None,
        })
        .collect()
}

fn lines(tb: &TitleBlock) -> Vec<(P, P)> {
    tb.items.iter().filter_map(|i| if let FormItem::Line { a, b, .. } = i { Some((*a, *b)) } else { None }).collect()
}

fn near(a: P, b: P) -> bool {
    (a.x - b.x).abs() < 0.01 && (a.y - b.y).abs() < 0.01
}

#[test]
fn a_block_becomes_a_title_block() {
    let text = drawing(TABLES, BLOCKS, "");
    let tb = read(&text, Some("strip"), &map(), Some(area("0,0,400,35").unwrap()), 1.0).unwrap();
    assert_eq!((tb.width, tb.height), (400.0, 35.0));
    // The separator once (it is drawn twice), the closed rectangle, the bulge as an arc,
    // the logo's circle; the border cut at the edge of the area, the lines not plotted
    // (not to plot, off, frozen in any case) left out.
    let l = lines(&tb);
    assert_eq!(l.iter().filter(|(a, b)| near(*a, p(0.0, 15.0)) && near(*b, p(400.0, 15.0))).count(), 1);
    assert!(l.contains(&(p(0.0, 35.0), p(0.0, 0.0))), "{l:?}");
    assert!(!l.iter().any(|(a, b)| a.y > 35.0 || b.y > 35.0 || [25.0, 23.0, 21.0].iter().any(|y| near(*a, p(0.0, *y)) && near(*b, p(400.0, *y)))));
    assert!(l.contains(&(p(200.0, 35.0), p(400.0, 35.0))) && l.contains(&(p(200.0, 0.0), p(200.0, 35.0))));
    let arc: Vec<&(P, P)> = l.iter().filter(|(a, b)| a.x >= 100.0 && b.x <= 110.0 && a.y > 29.0).collect();
    assert!(arc.len() >= 8 && arc.iter().all(|(a, b)| (a.dist(p(105.0, 30.0)) - 5.0).abs() < 0.01 && (b.dist(p(105.0, 30.0)) - 5.0).abs() < 0.01), "{arc:?}");
    assert!(near(arc[0].0, p(100.0, 30.0)) && near(arc[arc.len() - 1].1, p(110.0, 30.0)));
    // Counter-clockwise from left to right: the half circle below the chord, y down.
    assert!(arc.iter().all(|(a, _)| a.y >= 30.0 - 0.01));
    // Scaled by 2 around its insertion point.
    let logo: Vec<&(P, P)> = l.iter().filter(|(a, _)| a.dist(p(20.0, 20.0)) < 10.5).collect();
    assert!(logo.len() >= 8 && logo.iter().all(|(a, b)| (a.dist(p(20.0, 20.0)) - 10.0).abs() < 0.01 && (b.dist(p(20.0, 20.0)) - 10.0).abs() < 0.01), "{logo:?}");
    // Its circle on layer 0 takes the layer of the reference: off, so not drawn.
    assert!(!l.iter().any(|(a, _)| a.dist(p(60.0, 20.0)) < 5.5), "{l:?}");
    let t = texts(&tb);
    // The label keeps its narrow style and its place, the middle of its line.
    let scale = t.iter().find(|x| x.1 == "SCALE").unwrap();
    assert!(near(scale.0, p(225.0, 4.25)) && (scale.2 - 1.5).abs() < 1e-4 && scale.4 == 0.8, "{scale:?}");
    // In a project of em sizes the height of the capitals becomes the em.
    let em = read(&text, Some("strip"), &map(), Some(area("0,0,400,35").unwrap()), 1.0 / openecraft_core::text_height::Basis::Em.scale()).unwrap();
    let em = texts(&em).into_iter().find(|x| x.1 == "SCALE").unwrap();
    assert!((em.2 * openecraft_core::text_height::Basis::Em.scale() - 1.5).abs() < 1e-4, "{em:?}");
    // Fields and texts become placeholders, by tag (any case) and by text.
    let title = t.iter().find(|x| x.1 == "{page.description}").unwrap();
    assert!(near(title.0, p(300.0, 25.0)) && title.3 == Anchor::Center && title.4 == 0.8, "{title:?}");
    assert!(t.iter().any(|x| x.1 == "{prop:project.description}"));
    assert_eq!(t.iter().find(|x| x.1 == "SHEET").unwrap().5, 90.0);
    // 41 of a multiline text is the width of its frame, not a width factor.
    assert_eq!(t.iter().find(|x| x.1 == "NOTES").unwrap().4, 1.0);
    // An aligned text runs from its first point, fitted into the length to the second.
    let aligned = tb.items.iter().find_map(|i| match i {
        FormItem::Text { pos, text, anchor, max_width, .. } if text == "ALIGNED" => Some((*pos, *anchor, *max_width)),
        _ => None,
    });
    assert_eq!(aligned, Some((p(160.0, 14.0), Anchor::Left, 30.0)));
    // An attribute without a placeholder is left out and named; an invisible one is not
    // drawn.
    assert!(!t.iter().any(|x| x.1 == "X" || x.1 == "H"));
    assert_eq!((tb.unmapped.clone(), tb.skipped.clone()), (vec!["OTHERFIELD".to_string()], vec!["HATCH".to_string()]));
}

#[test]
fn inserts_bring_their_attributes() {
    // The strip inserted in the drawing: its fields come as attributes with values.
    let blocks = "0 BLOCK\n2 TB\n10 0\n20 0\n0 LINE\n10 0\n20 0\n11 100\n21 0\n0 ATTDEF\n10 5\n20 5\n40 2\n1 -\n2 JOBNO\n0 ENDBLK";
    let entities = "0 INSERT\n66 1\n2 TB\n10 50\n20 100
        0 ATTRIB\n10 55\n20 105\n40 2\n1 4711\n2 JOBNO\n0 SEQEND";
    let text = drawing("", blocks, entities);
    let tb = read(&text, None, &mapping("JOBNO={project}"), None, 1.0).unwrap();
    let t = texts(&tb);
    assert_eq!(t.len(), 1);
    assert_eq!(t[0].1, "{project}");
    // Without an area: the extents of what is read, in the bottom right corner of the
    // title block area.
    assert_eq!((tb.width, tb.height), (100.0, 6.0));
    assert!(near(t[0].0, p(305.0, 26.0)), "{t:?}");
    assert!(lines(&tb).contains(&(p(300.0, 32.0), p(400.0, 32.0))));
}

#[test]
fn a_drawing_of_a_title_block_brings_its_fields() {
    // A title block written as a drawing of its own: its fields are attribute definitions.
    let entities = "0 LINE\n10 0\n20 0\n11 100\n21 0
        0 ATTDEF\n10 5\n20 5\n40 2\n1 -\n3 Job\n2 JOBNO
        0 ATTDEF\n10 50\n20 5\n40 2\n1 -\n3 Other\n2 OTHER";
    let tb = read(&drawing("", "", entities), None, &mapping("JOBNO={project}"), None, 1.0).unwrap();
    assert_eq!(texts(&tb).iter().map(|t| t.1.as_str()).collect::<Vec<_>>(), ["{project}"]);
    assert_eq!(tb.unmapped, ["OTHER"]);
}

#[test]
fn lines_over_the_area_are_cut_at_its_edges() {
    // A sheet frame with the title block in its bottom right corner: the border and a
    // separator running on give the outer edges and the separator of the block.
    let entities = "0 LWPOLYLINE\n90 4\n70 1\n10 0\n20 0\n10 420\n20 0\n10 420\n20 297\n10 0\n20 297
        0 LINE\n10 240\n20 0\n11 240\n21 40
        0 LINE\n10 240\n20 40\n11 420\n21 40
        0 LINE\n10 200\n20 20\n11 420\n21 20
        0 LINE\n10 100\n20 100\n11 200\n21 200";
    let tb = read(&drawing("", "", entities), None, &HashMap::new(), Some(area("240,0,420,40").unwrap()), 1.0).unwrap();
    let l = lines(&tb);
    // 180 mm wide: at the right of the 400 mm title block area.
    let want = [(p(220.0, 40.0), p(400.0, 40.0)), (p(400.0, 40.0), p(400.0, 0.0)), (p(220.0, 40.0), p(220.0, 0.0)), (p(220.0, 0.0), p(400.0, 0.0)), (p(220.0, 20.0), p(400.0, 20.0))];
    assert_eq!(l.len(), want.len(), "{l:?}");
    assert!(want.iter().all(|(a, b)| l.iter().any(|(c, d)| near(*a, *c) && near(*b, *d))), "{l:?}");
}

#[test]
fn multiline_texts_stand_on_their_attachment_point() {
    // Bottom left and middle left, two lines: the last line ends on the point, the
    // middle of both lines lies on it.
    let entities = "0 LINE\n10 0\n20 0\n11 100\n21 32
        0 MTEXT\n10 10\n20 10\n40 2.5\n71 7\n1 A\\PB
        0 MTEXT\n10 50\n20 10\n40 2.5\n71 4\n1 C\\PD
        0 MTEXT\n10 80\n20 10\n40 2.5\n71 7\n1 E";
    let tb = read(&drawing("", "", entities), None, &HashMap::new(), Some(area("0,0,100,32").unwrap()), 1.0).unwrap();
    let t = texts(&tb);
    let first = |s: &str| t.iter().find(|x| x.1 == s).unwrap().clone();
    // Forms draw the further lines 1.4 times the size below the first one; y down.
    let (bottom, middle, single) = (first("A\nB"), first("C\nD"), first("E"));
    assert!((bottom.0.y + bottom.2 * 1.4 - (32.0 - 11.25)).abs() < 1e-3, "{bottom:?}");
    assert!((middle.0.y + middle.2 * 0.7 - 22.0).abs() < 1e-3, "{middle:?}");
    assert!((single.0.y - (32.0 - 11.25)).abs() < 1e-3, "{single:?}");
}

#[test]
fn line_weights_by_layer_block_and_polyline_width() {
    let tables = "0 TABLE\n2 LAYER\n0 LAYER\n2 FRAME\n70 0\n370 70\n0 ENDTAB";
    let blocks = "0 BLOCK\n2 THIN\n10 0\n20 0\n0 LINE\n370 -2\n10 0\n20 0\n11 100\n21 0\n0 ENDBLK";
    let entities = "0 LINE\n8 FRAME\n10 0\n20 0\n11 100\n21 0
        0 LINE\n8 FRAME\n370 -1\n10 0\n20 5\n11 100\n21 5
        0 LINE\n8 FRAME\n370 35\n10 0\n20 10\n11 100\n21 10
        0 LINE\n370 -3\n10 0\n20 15\n11 100\n21 15
        0 LWPOLYLINE\n90 2\n70 0\n43 1\n10 0\n20 20\n10 100\n20 20
        0 INSERT\n2 THIN\n370 50\n10 0\n20 25";
    let tb = read(&drawing(tables, blocks, entities), None, &HashMap::new(), None, 1.0).unwrap();
    // By drawing y: y down, at the bottom of the 32 mm title block area.
    let weight = |y: f32| tb.items.iter().find_map(|i| match i {
        FormItem::Line { a, width, .. } if (a.y - (32.0 - y)).abs() < 0.01 => Some(*width),
        _ => None,
    });
    assert_eq!([0.0, 5.0, 10.0, 15.0, 20.0, 25.0].map(weight), [Some(0.7), Some(0.7), Some(0.35), Some(0.25), Some(1.0), Some(0.5)]);
}

#[test]
fn mapping_area_and_errors() {
    let m = mapping(" A = {project} ;B={page};;=x;C");
    assert_eq!((m.get("A").map(String::as_str), m.get("B").map(String::as_str), m.len()), (Some("{project}"), Some("{page}"), 2));
    assert_eq!(area("0, 0, 400, 35"), Ok([0.0, 0.0, 400.0, 35.0]));
    assert!(area("0,0,400").is_err() && area("1,1,1,5").is_err());
    let text = drawing("", BLOCKS, "");
    assert!(read(&text, Some("NONE"), &map(), None, 1.0).unwrap_err().contains("NONE"));
    assert!(read(&text, Some("STRIP"), &map(), Some([1000.0, 1000.0, 1100.0, 1050.0]), 1.0).unwrap_err().contains("nothing"));
}
