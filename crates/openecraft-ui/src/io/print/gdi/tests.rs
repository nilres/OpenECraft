use super::*;
use crate::io::print::{fonts, place, tree};
use windows_sys::Win32::Graphics::Gdi::{CloseEnhMetaFile, CreateCompatibleDC, CreateDIBSection, CreateEnhMetaFileW, DeleteDC, DeleteEnhMetaFile, GdiFlush, GetEnhMetaFileBits};

/// Red, green and blue of the pixels of a picture.
struct Picture {
    w: i32,
    h: i32,
    pixels: Vec<[u8; 3]>,
}

impl Picture {
    fn at(&self, x: i32, y: i32) -> [u8; 3] {
        self.pixels[(y * self.w + x) as usize]
    }

    /// Whether `color` lies between the colours within 3 pixels of (`x`, `y`): edges are
    /// smoothed in one picture and not in the other, and GDI moves those of letters to
    /// whole pixels.
    fn has_near(&self, x: i32, y: i32, color: [u8; 3]) -> bool {
        let (mut low, mut high) = ([255u8; 3], [0u8; 3]);
        for y in (y - 3).max(0)..=(y + 3).min(self.h - 1) {
            for x in (x - 3).max(0)..=(x + 3).min(self.w - 1) {
                let p = self.at(x, y);
                low = std::array::from_fn(|i| low[i].min(p[i]));
                high = std::array::from_fn(|i| high[i].max(p[i]));
            }
        }
        (0..3).all(|i| (low[i].saturating_sub(100)..=high[i].saturating_add(100)).contains(&color[i]))
    }
}

/// `tree` drawn through GDI on a white bitmap of `w` × `h` pixels.
fn printed(tree: &usvg::Tree, placed: &Placed, w: i32, h: i32) -> Picture {
    let header = BITMAPINFOHEADER {
        biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
        biWidth: w,
        biHeight: -h,
        biPlanes: 1,
        biBitCount: 32,
        biCompression: BI_RGB,
        ..Default::default()
    };
    let info = BITMAPINFO { bmiHeader: header, ..Default::default() };
    // SAFETY: the bitmap has `w * h` pixels of 4 bytes and lives until it is deleted.
    unsafe {
        let hdc = CreateCompatibleDC(std::ptr::null_mut());
        let mut bits = std::ptr::null_mut();
        let bitmap = CreateDIBSection(hdc, &info, DIB_RGB_COLORS, &mut bits, std::ptr::null_mut(), 0);
        assert!(!bitmap.is_null());
        let before = SelectObject(hdc, bitmap);
        let bytes = std::slice::from_raw_parts_mut(bits.cast::<u8>(), (w * h * 4) as usize);
        bytes.fill(255);
        draw(hdc, tree, placed).unwrap();
        GdiFlush();
        let pixels = bytes.as_chunks::<4>().0.iter().map(|p| [p[2], p[1], p[0]]).collect();
        SelectObject(hdc, before);
        DeleteObject(bitmap);
        DeleteDC(hdc);
        Picture { w, h, pixels }
    }
}

/// `tree` drawn by `resvg` at the same place.
fn expected(tree: &usvg::Tree, placed: &Placed, w: i32, h: i32) -> Picture {
    let mut pixmap = tiny_skia::Pixmap::new(w as u32, h as u32).unwrap();
    pixmap.fill(tiny_skia::Color::WHITE);
    resvg::render(tree, page_transform((tree.size().width(), tree.size().height()), placed), &mut pixmap.as_mut());
    Picture { w, h, pixels: pixmap.data().as_chunks::<4>().0.iter().map(|p| [p[0], p[1], p[2]]).collect() }
}

/// The most pixels of a tile that may differ: specks where the edges of letters are
/// smoothed or moved otherwise. A missing letter or 3 mm of a thin line are more; the
/// example pages have at most 51 (tiny digits half under a plate).
const SPECKS: usize = 60;

/// The tile of 32 x 32 pixels in which the pictures differ most, with the number of
/// pixels that have nothing like them near their place in the other picture.
fn worst(printed: &Picture, expected: &Picture) -> (usize, String) {
    let mut tiles: HashMap<(&str, i32, i32), usize> = HashMap::new();
    for (name, one, other) in [("missing", expected, printed), ("too much", printed, expected)] {
        for y in 0..one.h {
            for x in 0..one.w {
                let p = one.at(x, y);
                if p != other.at(x, y) && !other.has_near(x, y, p) {
                    *tiles.entry((name, x / 32, y / 32)).or_default() += 1;
                }
            }
        }
    }
    let most = tiles.into_iter().max_by_key(|(tile, n)| (*n, *tile));
    most.map_or((0, String::new()), |((name, x, y), n)| (n, format!("{name} at {}, {} of {} x {}", x * 32, y * 32, printed.w, printed.h)))
}

/// Where the pictures differ: a line, a text or a fill that is missing, moved or of
/// another colour. Colours less than about 100 apart pass for each other, so a light fill
/// on white has to be checked by its pixels.
fn difference(printed: &Picture, expected: &Picture) -> Option<String> {
    let (n, place) = worst(printed, expected);
    (n > SPECKS).then(|| format!("{n} pixels {place}"))
}

fn svg(w: f32, h: f32, content: &str) -> usvg::Tree {
    let svg = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{w}mm\" height=\"{h}mm\" viewBox=\"0 0 {w} {h}\" font-family=\"Arial, Helvetica, sans-serif\">\
         <rect x=\"0\" y=\"0\" width=\"{w}\" height=\"{h}\" fill=\"#fff\"/>{content}</svg>"
    );
    tree(&svg, fonts()).unwrap()
}

/// Draws `content` on a page of 60 × 40 mm upright and turned, compares both with
/// `resvg` and returns the upright one (20 pixels per mm).
fn same(content: &str) -> Picture {
    let tree = svg(60.0, 40.0, content);
    let [_, upright] = [(800, 1200), (1200, 800)].map(|(w, h)| {
        let placed = place((60.0, 40.0), (w, h));
        assert_eq!(placed.turned, w < h);
        let printed = printed(&tree, &placed, w, h);
        assert_eq!(difference(&printed, &expected(&tree, &placed, w, h)), None, "{content} on {w} x {h}");
        printed
    });
    upright
}

/// The types and bytes of the records of `tree` drawn into a metafile.
fn records(tree: &usvg::Tree, placed: &Placed) -> Vec<(u32, Vec<u8>)> {
    // SAFETY: `bytes` has the size the first call returns.
    let bytes = unsafe {
        let hdc = CreateEnhMetaFileW(std::ptr::null_mut(), std::ptr::null(), std::ptr::null(), std::ptr::null());
        draw(hdc, tree, placed).unwrap();
        let file = CloseEnhMetaFile(hdc);
        let mut bytes = vec![0u8; GetEnhMetaFileBits(file, 0, std::ptr::null_mut()) as usize];
        GetEnhMetaFileBits(file, bytes.len() as u32, bytes.as_mut_ptr());
        DeleteEnhMetaFile(file);
        bytes
    };
    let mut out = Vec::new();
    let mut rest = &bytes[..];
    while rest.len() >= 8 {
        let (kind, size) = (number(rest, 0), number(rest, 4) as usize);
        out.push((kind, rest[..size].to_vec()));
        rest = &rest[size..];
    }
    out
}

fn number(bytes: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap())
}

const EMR_FILLPATH: u32 = 62;
const EMR_STROKEPATH: u32 = 64;
const EMR_STRETCHDIBITS: u32 = 81;
const EMR_EXTTEXTOUTW: u32 = 84;

fn count(records: &[(u32, Vec<u8>)], kind: u32) -> usize {
    records.iter().filter(|r| r.0 == kind).count()
}

/// The texts sent as texts.
fn texts(records: &[(u32, Vec<u8>)]) -> Vec<String> {
    let text = |r: &[u8]| {
        let (chars, start) = (number(r, 44) as usize, number(r, 48) as usize);
        String::from_utf16(&r[start..start + chars * 2].as_chunks::<2>().0.iter().map(|c| u16::from_le_bytes(*c)).collect::<Vec<_>>()).unwrap()
    };
    records.iter().filter(|r| r.0 == EMR_EXTTEXTOUTW).map(|r| text(&r.1)).collect()
}

fn sent(content: &str) -> Vec<(u32, Vec<u8>)> {
    records(&svg(60.0, 40.0, content), &place((60.0, 40.0), (6000, 4000)))
}

#[test]
fn a_missing_letter_or_line_is_a_difference() {
    let placed = Placed { x: 0, y: 0, width: 709, height: 472, turned: false };
    let drawn = |content: &str| expected(&svg(60.0, 40.0, content), &placed, 709, 472);
    let text = |t: &str| format!("<text x=\"5\" y=\"8\" font-size=\"3.5\">{t}</text>");
    assert!(difference(&drawn(&text("-K1")), &drawn(&text("-K"))).is_some());
    let line = "<line x1=\"5\" y1=\"5\" x2=\"8\" y2=\"5\" stroke=\"#000\" stroke-width=\"0.25\"/>";
    assert!(difference(&drawn(line), &drawn("")).is_some());
    assert!(difference(&drawn(""), &drawn(line)).is_some());
    assert_eq!(difference(&drawn(line), &drawn(line)), None);
}

#[test]
fn lines_dashes_and_fills_are_drawn_as_in_the_svg() {
    let page = same("<line x1=\"5\" y1=\"5\" x2=\"55\" y2=\"5\" stroke=\"#000\" stroke-width=\"0.35\" stroke-linecap=\"round\"/>\
          <line x1=\"5\" y1=\"8\" x2=\"55\" y2=\"14\" stroke=\"#c00\" stroke-width=\"0.5\" stroke-linecap=\"round\" stroke-dasharray=\"1.5 1\"/>\
          <polyline points=\"5,18 15,18 15,28 8,20\" fill=\"none\" stroke=\"#000\" stroke-width=\"1\"/>\
          <circle cx=\"25\" cy=\"25\" r=\"5\" fill=\"none\" stroke=\"#1a3d8f\" stroke-width=\"0.7\"/>\
          <circle cx=\"25\" cy=\"25\" r=\"2\" fill=\"#000\" />\
          <polygon points=\"35,18 50,18 42,34\" fill=\"#dcdcdc\" stroke=\"#000\" stroke-width=\"0.35\" stroke-linecap=\"round\"/>\
          <path d=\"M5,32 C10,25 20,40 25,35 Q30,30 32,36\" fill=\"none\" stroke=\"#000\" stroke-width=\"0.5\"/>\
          <path fill-rule=\"evenodd\" d=\"M52,20 h6 v6 h-6 z M54,22 h2 v2 h-2 z\" fill=\"#000\"/>");
    // Too light for the comparison: the inside of the triangle.
    assert_eq!(page.at(840, 440), [0xdc; 3]);
}

#[test]
fn a_line_without_length_is_a_dot() {
    let dot = same("<line x1=\"30\" y1=\"20\" x2=\"30\" y2=\"20\" stroke=\"#000\" stroke-width=\"2\" stroke-linecap=\"round\"/>");
    assert_eq!(dot.at(600, 400), [0; 3]);
}

/// As in the SVG: a line without length has no dashes.
#[test]
fn a_dashed_line_without_length_is_not_drawn() {
    let page = same("<line x1=\"30\" y1=\"20\" x2=\"30\" y2=\"20\" stroke=\"#000\" stroke-width=\"2\" stroke-linecap=\"round\" stroke-dasharray=\"1.5 1\"/>");
    assert!(page.pixels.iter().all(|p| *p == [255; 3]));
}

/// Each picture shows what lies under its own place, on turned paper too.
#[test]
fn several_transparent_pictures_show_what_is_under_each() {
    let image = |x: u32, y: u32| format!("<image x=\"{x}\" y=\"{y}\" width=\"20\" height=\"10\" preserveAspectRatio=\"none\" image-rendering=\"optimizeSpeed\" href=\"data:image/png;base64,{}\"/>", half_red());
    let page = same(&format!("<rect x=\"16\" y=\"6\" width=\"6\" height=\"6\" fill=\"#00f\"/><rect x=\"46\" y=\"26\" width=\"6\" height=\"6\" fill=\"#080\"/>{}{}", image(5, 4), image(35, 24)));
    assert_eq!((page.at(380, 180), page.at(980, 580)), ([0, 0, 255], [0, 0x88, 0]));
    assert_eq!((page.at(200, 180), page.at(800, 580)), ([255, 0, 0], [255, 0, 0]));
}

#[test]
fn a_stroke_stretched_one_way_keeps_its_shape() {
    same("<g transform=\"scale(3 1)\"><circle cx=\"10\" cy=\"20\" r=\"6\" fill=\"none\" stroke=\"#000\" stroke-width=\"1\"/></g>");
}

#[test]
fn what_reaches_beyond_the_page_is_cut_off() {
    let tree = svg(60.0, 40.0, "<line x1=\"30\" y1=\"20\" x2=\"90\" y2=\"20\" stroke=\"#000\" stroke-width=\"2\"/>");
    let placed = Placed { x: 100, y: 100, width: 600, height: 400, turned: false };
    let printed = printed(&tree, &placed, 1000, 600);
    assert_eq!((printed.at(690, 300), printed.at(710, 300)), ([0; 3], [255; 3]));
}

const TEXTS: &str = "<text x=\"5\" y=\"8\" font-size=\"4\">-K1 AVATAR fi 24 V ÄÖÜß Ωµ</text>\
     <text x=\"55\" y=\"14\" font-size=\"3\" text-anchor=\"end\" font-weight=\"bold\" fill=\"#1a3d8f\">=A1+S2</text>\
     <text x=\"30\" y=\"14\" font-size=\"3\" text-anchor=\"middle\" font-style=\"italic\" text-decoration=\"underline\">italic</text>\
     <text x=\"10\" y=\"34\" font-size=\"4\" transform=\"rotate(-90 10 34)\">turned</text>\
     <text x=\"20\" y=\"30\" font-size=\"4\" transform=\"rotate(-30 20 30)\">leaning</text>\
     <text x=\"0\" y=\"0\" font-size=\"4\" transform=\"translate(30 36) rotate(0) scale(0.6 1)\">narrow letters</text>\
     <text x=\"33\" y=\"20\" font-size=\"3\" font-family=\"Courier New, Courier, monospace\">mono 1</text>\
     <text x=\"33\" y=\"25\" font-size=\"3\" font-family=\"Courier New, Courier, monospace\" font-weight=\"bold\">mono 2</text>\
     <text x=\"33\" y=\"30\" font-size=\"3\" font-family=\"Courier New, Courier, monospace\" font-style=\"italic\">mono 3</text>";

#[test]
fn texts_are_drawn_as_in_the_svg() {
    same(TEXTS);
}

#[test]
fn texts_of_installed_fonts_are_sent_as_texts_and_the_others_as_outlines() {
    let sent_texts = sent(TEXTS);
    assert_eq!(
        texts(&sent_texts),
        ["-K1 AVATAR fi 24 V ÄÖÜß Ωµ", "=A1+S2", "italic", "turned", "leaning", "narrow letters", "mono 1", "mono 2", "mono 3"]
    );
    // The page and the underline.
    assert_eq!((count(&sent_texts, EMR_FILLPATH), count(&sent_texts, EMR_STRETCHDIBITS)), (2, 0));
    let bundled = "<text x=\"5\" y=\"10\" font-size=\"5\">电机 モーター 모터</text>";
    same(bundled);
    let sent_bundled = sent(bundled);
    assert_eq!(texts(&sent_bundled), Vec::<String>::new());
    assert!(count(&sent_bundled, EMR_FILLPATH) > 1);
    assert_eq!(count(&sent_bundled, EMR_STRETCHDIBITS), 0);
}

#[test]
fn an_area_of_a_link_is_not_drawn() {
    let link = "<a href=\"https://example.com\"><rect x=\"10\" y=\"10\" width=\"20\" height=\"10\" fill=\"#000\" fill-opacity=\"0\"/></a>";
    assert!(same(link).pixels.iter().all(|p| *p == [255; 3]));
    assert_eq!(count(&sent(link), EMR_STRETCHDIBITS), 0);
}

/// A picture 2 × 1 pixels large: red, then transparent.
fn half_red() -> String {
    let mut png = tiny_skia::Pixmap::new(2, 1).unwrap();
    png.pixels_mut()[0] = tiny_skia::PremultipliedColorU8::from_rgba(255, 0, 0, 255).unwrap();
    const DIGITS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let bytes = png.encode_png().unwrap();
    bytes
        .chunks(3)
        .flat_map(|c| {
            let n = c.iter().fold(0u32, |n, b| n << 8 | u32::from(*b)) << (8 * (3 - c.len()));
            (0..4).map(move |i| if i > c.len() { '=' } else { DIGITS[(n >> (18 - 6 * i) & 63) as usize] as char })
        })
        .collect()
}

#[test]
fn pictures_stay_pictures_and_show_what_is_under_them() {
    let image = format!(
        "<line x1=\"5\" y1=\"20\" x2=\"55\" y2=\"20\" stroke=\"#000\" stroke-width=\"1\"/>\
         <image x=\"10\" y=\"10\" width=\"40\" height=\"20\" preserveAspectRatio=\"none\" image-rendering=\"optimizeSpeed\" href=\"data:image/png;base64,{}\"/>\
         <text x=\"12\" y=\"15\" font-size=\"4\">over</text>",
        half_red()
    );
    let page = same(&image);
    // The line is hidden by the red half and shows through the transparent one.
    assert_eq!((page.at(300, 400), page.at(900, 400)), ([255, 0, 0], [0; 3]));
    let sent = sent(&image);
    assert_eq!((count(&sent, EMR_STRETCHDIBITS), texts(&sent)), (1, vec!["over".to_string()]));
}

#[test]
fn a_line_over_a_picture_is_not_part_of_the_picture() {
    let content = format!(
        "<image x=\"0\" y=\"10\" width=\"100\" height=\"20\" preserveAspectRatio=\"none\" image-rendering=\"optimizeSpeed\" href=\"data:image/png;base64,{}\"/>\
         <line x1=\"5\" y1=\"20.03\" x2=\"45\" y2=\"20.03\" stroke=\"#000\" stroke-width=\"0.5\"/>",
        half_red()
    );
    // 1200 dpi: a pixel of the picture is 4 pixels of the device.
    let (w, h) = (2835, 1890);
    let page = printed(&svg(60.0, 40.0, &content), &place((60.0, 40.0), (w, h)), w, h);
    // Straight through the line: red and black, nothing smoothed between.
    assert!((600..1300).all(|y| [[255, 0, 0], [0; 3]].contains(&page.at(1000, y))));
    assert_eq!(page.at(1000, 946), [0; 3]);
}

#[test]
fn what_gdi_cannot_draw_is_sent_as_a_picture_of_its_place() {
    for content in [
        "<rect x=\"10\" y=\"10\" width=\"20\" height=\"10\" fill=\"#00f\" fill-opacity=\"0.5\"/>",
        "<g opacity=\"0.5\"><rect x=\"10\" y=\"10\" width=\"20\" height=\"10\" fill=\"#00f\"/></g>",
        "<linearGradient id=\"g\"><stop offset=\"0\" stop-color=\"#f00\"/><stop offset=\"1\" stop-color=\"#00f\"/></linearGradient>\
         <rect x=\"10\" y=\"10\" width=\"20\" height=\"10\" fill=\"url(#g)\"/>",
        "<clipPath id=\"c\"><circle cx=\"20\" cy=\"15\" r=\"4\"/></clipPath><rect x=\"10\" y=\"10\" width=\"20\" height=\"10\" clip-path=\"url(#c)\"/>",
    ] {
        let content = format!("<line x1=\"5\" y1=\"15\" x2=\"55\" y2=\"15\" stroke=\"#000\" stroke-width=\"1\"/>{content}");
        same(&content);
        let sent = sent(&content);
        assert_eq!((count(&sent, EMR_STRETCHDIBITS), count(&sent, EMR_STROKEPATH)), (1, 1), "{content}");
        // Only the place of the shape: 20 × 10 mm at 300 dpi are 236 × 118 pixels.
        let picture = sent.iter().find(|r| r.0 == EMR_STRETCHDIBITS).unwrap();
        assert!(picture.1.len() < 240 * 122 * 4, "{}", picture.1.len());
    }
}

#[test]
fn the_pages_of_the_example_projects_are_drawn_as_in_their_svg() {
    let (mut all, mut outlined) = (0, 0);
    for (n, example) in openecraft_core::sample::EXAMPLES.iter().enumerate() {
        let prj = (example.build)();
        let an = openecraft_analysis::builtin_analysis(&prj);
        for page in 0..prj.pages.len() {
            let mm = openecraft_core::frame::of_page(&prj, page).size();
            let svg = openecraft_core::svg::page_svg_with(&prj, &an, page);
            let tree = tree(&svg, fonts()).unwrap();
            // 300 dpi: on a coarser device GDI moves the edges of small texts to whole pixels.
            let (w, h) = ((mm.0 * 300.0 / 25.4) as i32, (mm.1 * 300.0 / 25.4) as i32);
            let placed = place(mm, (w, h));
            let name = format!("{} page {}", example.key, page + 1);
            // The pictures of every fourth page (many are alike, and one takes a third of a
            // second) and of the page with the most specks.
            if page % 4 == n % 4 || name == "building_services page 29" {
                assert_eq!(difference(&printed(&tree, &placed, w, h), &expected(&tree, &placed, w, h)), None, "{name}");
            }
            let records = records(&tree, &placed);
            all += texts_of(tree.root());
            outlined += texts_of(tree.root()).saturating_sub(texts(&records).len());
            assert!(count(&records, EMR_STROKEPATH) > 0, "{name} has no lines");
            assert!(count(&records, EMR_STRETCHDIBITS) <= svg.matches("<image").count(), "{name}: vectors sent as pictures");
        }
    }
    assert!(outlined * 20 < all, "{outlined} of {all} texts are outlines");
}

fn texts_of(group: &usvg::Group) -> usize {
    group.children().iter().map(|n| match n {
        Node::Group(g) => texts_of(g),
        Node::Text(_) => 1,
        _ => 0,
    }).sum()
}
