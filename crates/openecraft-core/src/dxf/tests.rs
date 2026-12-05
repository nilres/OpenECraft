use super::*;
use crate::sample::demo_project;

/// (group code, value) pairs of a DXF file.
fn pairs(dxf: &str) -> Vec<(i32, &str)> {
    let lines: Vec<&str> = dxf.lines().collect();
    assert_eq!(lines.len() % 2, 0, "odd number of lines");
    lines.chunks(2).map(|c| (c[0].trim().parse().expect("group code"), c[1])).collect()
}

#[test]
fn page_as_dxf() {
    let prj = demo_project();
    let dxf = pages_dxf(&prj, &[1]);
    let p = pairs(&dxf);
    assert_eq!(p.last(), Some(&(0, "EOF")));
    let count = |kind: &str| p.iter().filter(|x| **x == (0, kind)).count();
    assert_eq!(count("SECTION"), 4);
    assert_eq!(count("ENDSEC"), 4);
    assert!(count("LINE") > 50);
    assert!(count("TEXT") > 20);
    assert!(count("CIRCLE") > 0);
    assert_eq!(count("POLYLINE") + count("INSERT"), count("SEQEND"));
    // Every entity is on one of our layers (blocks are on layer 0).
    let layers: Vec<&str> = p.windows(2).filter(|w| w[0].0 == 0 && !["BLOCK", "ENDBLK"].contains(&w[0].1) && w[1].0 == 8).map(|w| w[1].1).collect();
    assert!(layers.iter().all(|l| LAYERS.iter().any(|(n, _)| n == l)), "{layers:?}");
    assert!(layers.contains(&"OEC_WIRES") && layers.contains(&"OEC_XREF"));
    // Every text in the text style of the table.
    assert!(p.windows(2).any(|w| w[0] == (0, "STYLE") && w[1] == (2, TEXT_STYLE)));
    assert_eq!(count("TEXT") + count("ATTRIB") + count("ATTDEF"), p.iter().filter(|x| **x == (7, TEXT_STYLE)).count());
    // Device tags are texts; y is flipped (page top = PAGE_H).
    assert!(p.contains(&(1, "-Q1")));
    let frame_top = p.windows(2).any(|w| w[0] == (20, "287.000") || w[1] == (20, "287.000"));
    assert!(frame_top);
}

#[test]
fn pages_side_by_side_and_unicode() {
    let prj = demo_project();
    let dxf = pages_dxf(&prj, &[1, 2]);
    let max_x = pairs(&dxf).iter().filter(|(c, _)| *c == 10).filter_map(|(_, v)| v.parse::<f32>().ok()).fold(0.0, f32::max);
    assert!(max_x > 420.0 + 20.0, "{max_x}");
    assert_eq!(dxf_text("1.5 mm²"), "1.5 mm\\U+00B2");
}

#[test]
fn project_layers_and_hidden_ones() {
    use crate::model::*;
    let mut prj = Project::default();
    prj.layers.push(crate::graphics::Layer::new("Notes 1"));
    prj.layers.push(crate::graphics::Layer { print: false, ..crate::graphics::Layer::new("Draft") });
    let pg = &mut prj.pages[0];
    pg.shapes.push(Shape { id: 90, kind: ShapeKind::Circle, a: crate::geom::p(50.0, 50.0), b: crate::geom::p(60.0, 50.0), layer: "Notes 1".into(), ..Default::default() });
    pg.texts.push(TextItem { id: 91, pos: crate::geom::p(50.0, 80.0), text: "only on screen".into(), layer: "Draft".into(), ..Default::default() });
    pg.dimensions.push(Dimension { id: 92, a: crate::geom::p(20.0, 100.0), b: crate::geom::p(60.0, 100.0), ..Default::default() });
    let dxf = pages_dxf(&prj, &[0]);
    let p = pairs(&dxf);
    assert!(p.contains(&(2, "USER_NOTES_1")));
    assert!(p.contains(&(8, "USER_NOTES_1")));
    assert!(p.contains(&(1, "40")), "dimension text");
    assert!(!dxf.contains("only on screen"));
}

#[test]
fn rotated_and_styled_texts() {
    use crate::model::*;
    let mut prj = Project::default();
    prj.pages[0].texts.push(TextItem {
        id: 90,
        pos: crate::geom::p(100.0, 100.0),
        text: "Up".into(),
        angle: 90.0,
        italic: true,
        underline: true,
        align: crate::symbols::Anchor::Center,
        ..Default::default()
    });
    let dxf = pages_dxf(&prj, &[0]);
    let p = pairs(&dxf);
    let at = p.iter().position(|x| *x == (1, "%%uUp")).expect("underlined text");
    let after: Vec<(i32, &str)> = p[at + 1..at + 6].to_vec();
    assert!(after.contains(&(50, "90.000")), "{after:?}");
    assert!(after.contains(&(51, "15.0")), "{after:?}");
    assert!(after.contains(&(72, "1")) && after.contains(&(73, "2")), "{after:?}");
}

#[test]
fn layers_that_become_equal_stay_apart() {
    use crate::model::*;
    let mut prj = Project::default();
    for (id, name) in [(90, "Layer A"), (91, "layer_a")] {
        prj.layers.push(crate::graphics::Layer::new(name));
        prj.pages[0].shapes.push(Shape { id, kind: ShapeKind::Circle, a: crate::geom::p(50.0, 50.0), b: crate::geom::p(60.0, 50.0), layer: name.into(), ..Default::default() });
    }
    let dxf = pages_dxf(&prj, &[0]);
    let p = pairs(&dxf);
    let table: Vec<&str> = p.iter().filter(|(c, v)| *c == 2 && v.starts_with("USER_")).map(|(_, v)| *v).collect();
    assert_eq!(table, ["USER_LAYER_A", "USER_LAYER_A_2"]);
    assert!(p.contains(&(8, "USER_LAYER_A")) && p.contains(&(8, "USER_LAYER_A_2")));
}

#[test]
fn characters_beyond_the_basic_plane() {
    assert_eq!(dxf_text("Ω \u{1F600}"), "\\U+03A9 ?");
}

#[test]
fn a_symbol_alone_as_a_drawing() {
    let def = crate::symbols::builtin("no").unwrap();
    let symbol = crate::model::SymbolInst { sym: "no".into(), pos: crate::geom::p(10.0, 10.0), ..Default::default() };
    let dxf = drawing_dxf(30.0, |d| crate::render::draw_symbol(d, def, &symbol, Ink::Line));
    assert!(dxf.starts_with("0\nSECTION\n2\nHEADER\n") && dxf.ends_with("0\nENDSEC\n0\nEOF\n"));
    let p = pairs(&dxf);
    assert!(p.contains(&(0, "LINE")) && p.contains(&(8, "OEC_LINES")));
    assert!(!p.iter().any(|(c, v)| *c == 2 && v.starts_with("USER_")));
}

/// A block reference: block name and attributes (tag, value, flags).
type Reference<'a> = (&'a str, Vec<(&'a str, &'a str, &'a str)>);

/// The block references of a DXF drawing.
fn inserts<'a>(p: &[(i32, &'a str)]) -> Vec<Reference<'a>> {
    let mut out = Vec::new();
    let mut k = 0;
    while k < p.len() {
        if p[k] == (0, "INSERT") {
            let name = p[k + 1..].iter().find(|(c, _)| *c == 2).unwrap().1;
            let mut attribs = Vec::new();
            k += 1;
            while p[k] != (0, "SEQEND") {
                if p[k] == (0, "ATTRIB") {
                    let end = p[k + 1..].iter().position(|(c, _)| *c == 0).unwrap() + k + 1;
                    let get = |code: i32| p[k..end].iter().find(|(c, _)| *c == code).map_or("", |x| x.1);
                    attribs.push((get(2), get(1), get(70)));
                }
                k += 1;
            }
            out.push((name, attribs));
        }
        k += 1;
    }
    out
}

/// The block definitions of a DXF drawing: name and the tags of their attribute definitions.
fn block_defs<'a>(p: &[(i32, &'a str)]) -> Vec<(&'a str, Vec<&'a str>)> {
    let mut out = Vec::new();
    for (k, x) in p.iter().enumerate() {
        if *x == (0, "BLOCK") {
            let name = p[k + 1..].iter().find(|(c, _)| *c == 2).unwrap().1;
            let end = p[k..].iter().position(|x| *x == (0, "ENDBLK")).unwrap() + k;
            let tags = (k..end).filter(|&i| p[i] == (0, "ATTDEF")).map(|i| p[i + 1..end].iter().find(|(c, _)| *c == 2).unwrap().1).collect();
            out.push((name, tags));
        }
    }
    out
}

#[test]
fn symbols_as_blocks_with_attributes() {
    let prj = demo_project();
    let page = prj.pages.iter().position(|p| p.symbols.iter().any(|s| s.tag == "-K1")).unwrap();
    let dxf = pages_dxf(&prj, &[page]);
    let p = pairs(&dxf);
    let refs = inserts(&p);
    let defs = block_defs(&p);
    // A block reference per symbol, with its full device tag and symbol hidden.
    let symbols: Vec<_> = prj.pages[page].symbols.iter().filter(|s| prj.symbol(&s.sym).is_some()).collect();
    assert_eq!(refs.len(), symbols.len());
    let mut tags: Vec<&str> = refs.iter().map(|(_, a)| a.iter().find(|x| x.0 == TAG_ATTRIBUTE).unwrap().1).collect();
    let mut expected: Vec<&str> = symbols.iter().map(|s| s.tag.as_str()).collect();
    tags.sort();
    expected.sort();
    assert_eq!(tags, expected);
    assert!(refs.iter().all(|(_, a)| a.iter().any(|x| x.0 == SYMBOL_ATTRIBUTE && x.2 == "1")));
    // The tag, the function text and the connection points are visible attributes.
    let k1 = refs.iter().find(|(_, a)| a.contains(&(TAG_ATTRIBUTE, "-K1", "1"))).unwrap();
    assert!(k1.1.iter().any(|x| x.0 == "TAG" && x.1.ends_with("K1") && x.2 == "0"), "{k1:?}");
    assert!(refs.iter().any(|(_, a)| a.iter().any(|x| x.0 == "PIN_1" && !x.1.is_empty())));
    assert!(refs.iter().any(|(_, a)| a.iter().any(|x| x.0 == "FUNCTION_TEXT")));
    // Every block is defined once, before it is used, with the attributes its references carry.
    assert!(p.iter().position(|x| *x == (2, "BLOCKS")) < p.iter().position(|x| *x == (2, "ENTITIES")));
    assert!(defs.len() < refs.len(), "equal symbols share a block");
    for (name, attribs) in &refs {
        assert!(name.starts_with("OEC_") && name.len() <= 31, "{name}");
        let tags = &defs.iter().find(|d| d.0 == *name).unwrap().1;
        assert_eq!(&attribs.iter().map(|x| x.0).collect::<Vec<_>>(), tags);
    }
    let mut names: Vec<&str> = defs.iter().map(|d| d.0).collect();
    names.dedup();
    assert_eq!(names.len(), defs.len());
}

#[test]
fn equal_symbols_share_a_block() {
    use crate::model::*;
    let mut prj = Project::default();
    for (id, x, rot, tag) in [(90, 40.0, 0, "-S1"), (91, 140.0, 0, "-S2"), (92, 240.0, 1, "-S3")] {
        prj.pages[0].symbols.push(SymbolInst { id, sym: "no".into(), pos: crate::geom::p(x, 100.0), rot, tag: tag.into(), ..Default::default() });
    }
    let dxf = pages_dxf(&prj, &[0]);
    let p = pairs(&dxf);
    let refs = inserts(&p);
    assert_eq!(refs.len(), 3);
    // The tags differ, the graphics not: one block; turned, another one.
    assert_eq!(refs[0].0, refs[1].0);
    assert_ne!(refs[0].0, refs[2].0);
    assert_eq!(block_defs(&p).len(), 2);
    assert_eq!(refs.iter().map(|(_, a)| a.iter().find(|x| x.0 == "TAG").unwrap().1).collect::<Vec<_>>(), ["-S1", "-S2", "-S3"]);
    // The names follow from the content: the same in every export.
    assert_eq!(dxf, pages_dxf(&prj, &[0]));
    // Inserted at the symbol: the block holds the graphics relative to it.
    let at = p.iter().position(|x| *x == (0, "INSERT")).unwrap();
    assert!(p[at..at + 8].contains(&(10, "40.000")) && p[at..at + 8].contains(&(20, "197.000")), "{:?}", &p[at..at + 8]);
}

#[test]
fn exploded_symbols_keep_their_texts() {
    let prj = demo_project();
    let an = Analysis::with_builtin(&prj);
    let page = prj.pages.iter().position(|p| p.symbols.iter().any(|s| s.tag == "-K1")).unwrap();
    let exploded = pages_dxf_with(&prj, &an, &[page], false);
    let blocks = pages_dxf_with(&prj, &an, &[page], true);
    let (e, b) = (pairs(&exploded), pairs(&blocks));
    assert!(!e.contains(&(0, "INSERT")) && !e.contains(&(2, "BLOCKS")) && !e.contains(&(0, "ATTRIB")));
    // The texts of the exploded drawing are the texts and the visible attributes of the
    // other, the texts of a block once per reference.
    let texts = |p: &[(i32, &str)], from: usize, to: usize| -> Vec<String> {
        (from..to).filter(|&k| p[k] == (0, "TEXT") || p[k] == (0, "ATTRIB")).filter_map(|k| {
            let end = p[k + 1..].iter().position(|(c, _)| *c == 0).unwrap() + k + 1;
            (!p[k..end].contains(&(70, "1"))).then(|| p[k..end].iter().find(|(c, _)| *c == 1).unwrap().1.to_string())
        }).collect()
    };
    let start = b.iter().position(|x| *x == (2, "ENTITIES")).unwrap();
    let mut shown = texts(&b, start, b.len());
    for (name, _) in inserts(&b) {
        let def = b.iter().enumerate().position(|(i, x)| *x == (2, name) && b[..i].iter().rev().find(|(c, _)| *c == 0) == Some(&(0, "BLOCK"))).unwrap();
        let end = b[def..].iter().position(|x| *x == (0, "ENDBLK")).unwrap() + def;
        shown.extend(texts(&b, def, end));
    }
    let mut exploded_texts = texts(&e, 0, e.len());
    exploded_texts.sort();
    shown.sort();
    assert_eq!(exploded_texts, shown);
}
