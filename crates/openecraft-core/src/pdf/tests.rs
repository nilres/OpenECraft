use super::*;
use crate::sample::demo_project;

#[test]
fn document_structure_is_valid() {
    let prj = demo_project();
    let pdf = document(&prj);
    assert!(pdf.starts_with("%PDF-1.4\n") && pdf.ends_with("%%EOF\n"));
    assert!(pdf.is_ascii());
    // startxref points at the cross reference table, whose offsets point at the objects.
    let start: usize = pdf.rsplit("startxref\n").next().unwrap().lines().next().unwrap().parse().unwrap();
    assert!(pdf[start..].starts_with("xref\n"));
    let table: Vec<&str> = pdf[start..].lines().skip(3).take_while(|l| !l.starts_with("trailer")).collect();
    for (i, entry) in table.iter().enumerate() {
        let off: usize = entry[..10].parse().unwrap();
        assert!(pdf[off..].starts_with(&format!("{} 0 obj", i + 1)), "object {}", i + 1);
    }
    // Stream lengths match.
    for part in pdf.split("<< /Length ").skip(1) {
        let len: usize = part[..part.find(' ').unwrap()].parse().unwrap();
        let body = &part[part.find("stream\n").unwrap() + 7..];
        assert!(body[len..].starts_with("endstream"));
    }
    assert_eq!(pdf.matches("/Type /Page ").count(), prj.pages.len());
    assert_eq!(pdf.matches("/Parent 4 0 R").count(), prj.pages.len(), "one bookmark per page");
}

#[test]
fn bookmarks_follow_the_page_tree() {
    let mut prj = demo_project();
    for (i, kind) in [(0, "EAA"), (1, "EFS"), (2, "EFS")] {
        prj.pages[i].designation.insert("document".into(), kind.into());
    }
    prj.structures.define_code("document", "EFS", "Circuit diagrams", None);
    let flat = document(&prj);
    assert_eq!(flat.matches("/Parent 4 0 R").count(), prj.pages.len(), "without levels one bookmark per page");
    prj.structures.page_tree = vec!["document".into()];
    let pdf = document(&prj);
    let n = prj.pages.len();
    // Two groups and the pages without a document kind at the top; the pages in the groups.
    assert_eq!(pdf.matches("/Parent 4 0 R").count(), 2 + n - 3);
    assert!(pdf.contains("/Title (&EFS  Circuit diagrams)"), "the group is titled");
    assert_eq!(pdf.matches("/Title (").count(), n + 2 + 1, "pages, groups and the document info");
    assert!(pdf.contains(&format!("/Count {}", n + 2)), "the root counts every bookmark");
    assert!(pdf.contains("/Count 2 "), "the group counts its pages");
}

#[test]
fn cross_references_are_links() {
    let prj = demo_project();
    let pdf = document(&prj);
    // Contacts on page 3 refer to the coil, the coil's contact image to page 2 and 3,
    // report rows to their pages.
    assert!(pdf.matches("/Subtype /Link").count() > 10);
    assert!(pdf.contains("(-K1) Tj"));
}

#[test]
fn text_encoding_and_metrics() {
    assert_eq!(pdf_string("a(b)\\"), "a\\(b\\)\\\\");
    assert_eq!(pdf_string("1.5 mm² – x"), "1.5 mm\\262 \\226 x");
    assert_eq!(pdf_string("Ω"), "?");
    // Helvetica at 1.25 times the size, other WinAnsi letters as wide as a digit.
    assert!((crate::text::drawn_width("A", 8.0, false) - 6.67).abs() < 0.01);
    assert!((crate::text::drawn_width("1.5 mm² – x", 8.0, false) - crate::text::drawn_width("1.5 mm0 0 x", 8.0, false)).abs() < 1e-4);
    // Text strings (bookmarks, title, file names): literals for ASCII, else UTF-16BE.
    assert_eq!(text_string("=A1/1 (Main)"), "(=A1/1 \\(Main\\))");
    assert_eq!(text_string("Łódź – Ω"), "<FEFF014100F30064017A00202013002003A9>");
    assert_eq!(text_string("𝔸"), "<FEFFD835DD38>");
}

#[test]
fn bookmarks_title_and_file_names_keep_their_letters() {
    let mut prj = demo_project();
    prj.info.name = "Zakład Łódź".into();
    prj.pages[0].description = "Zasilanie główne – łączniki".into();
    let pdf = document(&prj);
    let utf16 = |s: &str| s.encode_utf16().map(|u| format!("{u:04X}")).collect::<String>();
    assert!(pdf.contains(&format!("/Title <FEFF{}>", utf16("Zakład Łódź"))), "document title");
    let first = format!("{} {}", crate::structure::page_full_name(&prj.pages[0]), prj.pages[0].description);
    assert!(pdf.contains(&format!("/Title <FEFF{}>", utf16(&first))), "bookmark of the first page");
    assert!(!pdf.contains("Zak?ad"));
}

fn png(color_type: u8) -> Vec<u8> {
    let mut bytes=Vec::new();
    {
        let mut encoder=png::Encoder::new(&mut bytes,2,1);
        let color=if color_type==6 {png::ColorType::Rgba} else {png::ColorType::Rgb};
        encoder.set_color(color);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer=encoder.write_header().unwrap();
        writer.write_image_data(&vec![128; if color_type==6 {8} else {6}]).unwrap();
    }
    bytes
}

#[test]
fn images_become_xobjects() {
    let mut prj = crate::model::Project::default();
    crate::graphics::add_image(&mut prj, 0, crate::geom::p(20.0, 20.0), "logo.png", &png(2), 40.0, "");
    let jpeg = [0xFF, 0xD8, 0xFF, 0xC0, 0, 11, 8, 0, 1, 0, 2, 3, 0, 0, 0, 0xFF, 0xD9];
    crate::graphics::add_image(&mut prj, 0, crate::geom::p(80.0, 20.0), "photo.jpg", &jpeg, 40.0, "");
    crate::graphics::add_image(&mut prj, 0, crate::geom::p(140.0, 20.0), "alpha.png", &png(6), 40.0, "");
    let pdf = document(&prj);
    assert!(pdf.is_ascii());
    assert_eq!(pdf.matches("/Subtype /Image").count(), 4);
    assert!(pdf.contains("/FlateDecode"));
    assert!(pdf.contains("/DCTDecode"));
    assert!(pdf.contains("/XObject << /Im0 "));
    assert!(pdf.contains("/SMask "));
    assert!(!pdf.contains("(alpha.png) Tj"));
}

/// Decodes ASCII85 up to its end marker `~>`.
fn from_ascii85(text: &str) -> Vec<u8> {
    let mut out = Vec::new();
    let mut group = Vec::new();
    for c in text[..text.find("~>").unwrap()].bytes() {
        if c == b'z' && group.is_empty() {
            out.extend_from_slice(&[0; 4]);
            continue;
        }
        group.push(c - b'!');
        if group.len() == 5 {
            let v = group.iter().fold(0u32, |v, d| v * 85 + *d as u32);
            out.extend_from_slice(&v.to_be_bytes());
            group.clear();
        }
    }
    if !group.is_empty() {
        let n = group.len();
        group.resize(5, 84);
        let v = group.iter().fold(0u32, |v, d| v * 85 + *d as u32);
        out.extend_from_slice(&v.to_be_bytes()[..n - 1]);
    }
    out
}

#[test]
fn an_image_on_several_pages_is_written_once() {
    let mut prj = crate::model::Project::default();
    crate::ops::add_page(&mut prj, crate::model::PageKind::Schematic, 1);
    let jpeg = [0xFF, 0xD8, 0xFF, 0xC0, 0, 11, 8, 0, 1, 0, 2, 3, 0, 0, 0, 0xFF, 0xD9];
    for page in 0..2 {
        crate::graphics::add_image(&mut prj, page, crate::geom::p(20.0, 20.0), "logo.jpg", &jpeg, 40.0, "");
        crate::graphics::add_image(&mut prj, page, crate::geom::p(80.0, 20.0), "logo.jpg", &jpeg, 40.0, "");
    }
    crate::graphics::add_image(&mut prj, 1, crate::geom::p(140.0, 20.0), "alpha.png", &png(6), 40.0, "");
    let pdf = document(&prj);
    assert_eq!(pdf.matches("/Type /Page ").count(), 2);
    // The JPEG once for four uses, the PNG with its soft mask.
    assert_eq!(pdf.matches("/Subtype /Image").count(), 3);
    let jpeg_obj = pdf[..pdf.find("/DCTDecode").unwrap()].rsplit(" 0 obj\n").nth(1).unwrap().rsplit('\n').next().unwrap().to_string();
    assert_eq!(pdf.matches(&format!("/Im0 {jpeg_obj} 0 R /Im1 {jpeg_obj} 0 R")).count(), 2, "both pages use the same object twice");
    // The data is ASCII85 and decodes to the file.
    let body = &pdf[pdf.find("/DCTDecode").unwrap()..];
    let data = &body[body.find("stream\n").unwrap() + 7..];
    assert_eq!(from_ascii85(data), jpeg);
    assert!(!pdf.contains("ASCIIHexDecode"));
}

#[test]
fn palette_png_transparency_is_preserved_as_a_soft_mask() {
    let mut bytes=Vec::new();
    {
        let mut encoder=png::Encoder::new(&mut bytes,2,1);
        encoder.set_color(png::ColorType::Indexed);
        encoder.set_depth(png::BitDepth::Eight);
        encoder.set_palette(vec![255,0,0,0,255,0]);
        encoder.set_trns(vec![255,0]);
        encoder.write_header().unwrap().write_image_data(&[0,1]).unwrap();
    }
    let image=pdf_image(&bytes).unwrap();
    assert!(image.dict.contains("/DeviceRGB"));
    assert!(image.mask.unwrap().dict.contains("/DeviceGray"));
    assert!(pdf_image(&bytes[..20]).is_none());
}

#[test]
fn styled_texts_fonts_rotation_and_hyperlinks() {
    use crate::geom::p;
    use crate::model::*;
    let mut prj = Project::default();
    let pg = &mut prj.pages[0];
    pg.texts.push(TextItem { id: 1, pos: p(100.0, 100.0), text: "Up".into(), angle: 90.0, bold: true, ..Default::default() });
    pg.texts.push(TextItem { id: 2, pos: p(50.0, 50.0), text: "Docs".into(), italic: true, underline: true, link: "https://example.org/a(b)".into(), ..Default::default() });
    let pdf = document(&prj);
    for name in ["Helvetica-Bold", "Helvetica-Oblique", "Helvetica-BoldOblique"] {
        assert!(pdf.contains(&format!("/BaseFont /{name}")), "{name}");
    }
    assert!(pdf.contains("/F2 ") && pdf.contains("/F3 ") && pdf.contains("/F4 "), "the page lists the four fonts");
    let up = pdf.lines().find(|l| l.ends_with("(Up) Tj ET")).expect("rotated text");
    assert!(up.contains("rg BT /F2 ") && up.contains(" 1.0000 -1.0000 ") && up.contains(" Tm "), "{up}");
    let docs = pdf.lines().find(|l| l.ends_with("(Docs) Tj ET")).expect("italic text");
    assert!(docs.contains("rg BT /F3 ") && docs.contains(" Td "), "{docs}");
    assert!(pdf.contains("/A << /S /URI /URI (https://example.org/a\\(b\\)) >>"), "{pdf}");
}

#[test]
fn texts_beyond_winansi_use_the_embedded_font() {
    use crate::geom::p;
    use crate::model::*;
    assert!(needs_unicode("Łódź") && needs_unicode("Ωμ") && !needs_unicode("Grüße 1.5 mm² – €") && !needs_unicode("a?"));
    assert_eq!(ascii85(b"Man "), "9jqo^~>");
    assert_eq!(ascii85(&[0, 0, 0, 0]), "z~>");
    assert_eq!(ascii85(b"M"), "9`~>");

    let plain = document(&Project::default());
    assert!(!plain.contains("/F5 "), "no font without such texts");

    let mut prj = Project::default();
    prj.pages[0].texts.push(TextItem { id: 1, pos: p(50.0, 50.0), text: "Łódź Ж".into(), bold: true, ..Default::default() });
    prj.pages[0].texts.push(TextItem { id: 2, pos: p(50.0, 70.0), text: "Wire 1.5 mm²".into(), ..Default::default() });
    let pdf = document(&prj);
    assert!(pdf.is_ascii(), "the file stays ASCII");
    assert!(pdf.contains("/Subtype /Type0 /BaseFont /OECUBU+Ubuntu-Light /Encoding /Identity-H"));
    assert!(pdf.contains("/FontFile2 ") && pdf.contains("/Filter [/ASCII85Decode /FlateDecode]"));
    assert!(pdf.contains("/F5 ") && pdf.contains(" 2 Tr "), "bold by stroking");
    let f = unicode_font().unwrap();
    let l = format!("<{:04X}> <0141>", f.glyph('Ł'));
    assert!(pdf.contains(&l), "ToUnicode maps the glyph back to the character");
    assert!(pdf.contains("(Wire 1.5 mm\\262) Tj"), "WinAnsi texts keep Helvetica");
}

#[test]
fn selected_pages_only_with_links_among_them() {
    let prj = crate::sample::demo_project();
    let an = Analysis::checked(&prj);
    let all = document_with(&prj, &an);
    let two = document_pages(&prj, &an, &[1, 2]);
    assert!(two.contains("/Count 2"));
    assert!(two.len() < all.len());
    let pages = |s: &str| s.matches("/Type /Page ").count();
    assert_eq!(pages(&two), 2);
    assert_eq!(pages(&all), prj.pages.len());
}

#[test]
fn characters_the_bundled_font_lacks_use_the_fallback_font() {
    // The Hack font of egui stands in for a system CJK font: it has glyphs the
    // Ubuntu font lacks.
    let fb = Font::parse(epaint_default_fonts::HACK_REGULAR).unwrap();
    let primary = unicode_font().unwrap();
    let c = ('\u{2000}'..='\u{2BFF}').find(|c| primary.glyph(*c) == 0 && fb.glyph(*c) != 0).unwrap();
    assert!(set_fallback_font(epaint_default_fonts::HACK_REGULAR.to_vec()) || fallback_font().is_some());
    let mut prj = demo_project();
    let id = prj.new_id();
    prj.pages[1].texts.push(crate::model::TextItem { id, pos: crate::geom::p(50.0, 50.0), text: format!("A{c}b"), size: 3.0, ..Default::default() });
    let an = Analysis::checked(&prj);
    let pdf = document_with(&prj, &an);
    assert!(pdf.contains("/F6 "), "fallback font used");
    assert!(pdf.contains("OECFBK+Fallback"));
}

#[test]
fn chinese_japanese_and_korean_texts_use_the_bundled_fonts() {
    let mut prj = demo_project();
    let id = prj.new_id();
    prj.pages[1].texts.push(crate::model::TextItem { id, pos: crate::geom::p(50.0, 50.0), text: "日本語 한국어".into(), size: 3.0, ..Default::default() });
    let an = Analysis::checked(&prj);
    let pdf = openecraft_i18n::with_lang(openecraft_i18n::Lang::Ja, || document_with(&prj, &an));
    assert!(pdf.contains("OECCJK+NotoSansJP"), "the font of the language comes first");
    assert!(pdf.contains("OECCJK+NotoSansKR"));
    assert!(pdf.contains("/F9 "));
}

#[test]
fn bold_texts_are_aligned_by_the_widths_of_the_bold_font() {
    // Right-aligned: the baseline starts the width of the text before the anchor.
    let start = |bold: bool| {
        let mut d = PdfDraw::default();
        let st = TextStyle { bold, ..TextStyle::plain(2.0, Anchor::Right, VAnchor::Middle) };
        d.styled_text(p(100.0, 0.0), "little", &st, Ink::Text);
        let ops: Vec<&str> = d.ops.split_whitespace().collect();
        let td = ops.iter().position(|o| *o == "Td").unwrap();
        ops[td - 2].parse::<f32>().unwrap() / K
    };
    // Helvetica-Bold "little" is 2.056 em wide, Helvetica 1.778 em; at 2.5 mm.
    assert!((start(true) - (100.0 - 5.14)).abs() < 0.01, "{}", start(true));
    assert!((start(false) - (100.0 - 4.445)).abs() < 0.01, "{}", start(false));
}
