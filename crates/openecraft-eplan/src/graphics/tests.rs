use super::*;
use crate::eod::files;

fn number(id: u16, n: u16) -> Vec<u8> {
    [id.to_le_bytes(), n.to_le_bytes()].concat()
}

fn byte(id: u16, b: u8) -> Vec<u8> {
    [&id.to_le_bytes()[..], &[b]].concat()
}

fn floats(id: u16, v: &[f64]) -> Vec<u8> {
    v.iter().fold(id.to_le_bytes().to_vec(), |mut out, x| {
        out.extend(x.to_le_bytes());
        out
    })
}

fn text(id: u16, t: &str) -> Vec<u8> {
    [&id.to_le_bytes()[..], t.as_bytes(), &[0]].concat()
}

fn named(id: u16, class: u16, object: u32) -> Vec<u8> {
    [&id.to_le_bytes()[..], &class.to_le_bytes(), &object.to_le_bytes()].concat()
}

fn inner(id: u16, class: u16, parts: &[Vec<u8>]) -> Vec<u8> {
    [&id.to_le_bytes()[..], &class.to_le_bytes(), &parts.concat(), &[0xFF, 0xFF]].concat()
}

fn line(layer: u16) -> Vec<u8> {
    [number(0xEBFB, layer), floats(0xEC73, &[1.0, 1.0]), floats(0xEC74, &[5.0, 1.0])].concat()
}

#[test]
fn a_page_with_a_line_a_text_and_a_block() {
    let on_page = |id| named(0xEBF2, PAGE, id);
    let format = inner(0xEC59, 1, &[number(0xEE25, 1), byte(0xEE26, 5)]);
    let label = [on_page(3), number(0xEBFB, 7), text(0xEC5F, "de_DE@Pumpe;en_US@Pump;"), floats(0xEC55, &[2.0, 3.0]), format].concat();
    let placed = [on_page(3), named(0xEA69, BLOCK, 9), floats(0xED5A, &[10.0, 20.0])].concat();
    let files = files(&[
        ("Layer", vec![(1, 1, [number(0xEFF2, 7), floats(0xEE21, &[3.5]), floats(0xEFF5, &[0.25])].concat()), (2, 1, [text(0xEFF0, "HIDDEN"), number(0xEFF2, 8)].concat())]),
        ("Instance", vec![(1, 31, [on_page(3), line(7)].concat()), (2, 31, [on_page(3), line(8)].concat()), (3, 30, label), (4, BLOCK, placed), (5, 31, [on_page(4), line(7)].concat()), (6, 200, on_page(3))]),
        ("Block", vec![(9, BLOCK, inner(0xEA65, 31, &[line(7)]))]),
    ]);
    let read = |version| Graphics::read(&files, "", None, Some("en_US"), version);
    let page = read("2.9").page(3, &HashSet::new());
    let style = Style { width: Some(0.25), ..Default::default() };
    assert_eq!(page.left_out, [LeftOut::HiddenLayer, LeftOut::Class(200)]);
    let [first, Item::Text(t), moved] = &page.items[..] else { panic!("{:?}", page.items) };
    assert_eq!(*first, Item::Shape(Shape::Line([(1.0, 1.0), (5.0, 1.0)]), style));
    assert_eq!((t.text.as_str(), t.pos, t.height, t.anchor, t.bold, t.italic), ("Pump", (2.0, 3.0), 3.5, 5, true, false));
    assert_eq!(*moved, Item::Shape(Shape::Line([(11.0, 21.0), (15.0, 21.0)]), style));
    assert_eq!(read("2.9").pages(), BTreeSet::from([3, 4]));
    // Old versions print no bold texts.
    assert!(matches!(&read("2.2").page(3, &HashSet::new()).items[1], Item::Text(t) if !t.bold));
}

/// The place at the origin is not stored.
#[test]
fn a_block_at_the_origin_of_another_is_drawn() {
    let nested = |place: Vec<u8>| inner(0xEA65, BLOCK, &[named(0xEA69, BLOCK, 10), inner(0xEF11, 40, &[place])]);
    let page = |place| {
        let files = files(&[
            ("Instance", vec![(4, BLOCK, [named(0xEBF2, PAGE, 3), named(0xEA69, BLOCK, 9), floats(0xED5A, &[10.0, 20.0])].concat())]),
            ("Block", vec![(9, BLOCK, nested(place)), (10, BLOCK, inner(0xEA65, 31, &[line(7)]))]),
        ]);
        Graphics::read(&files, "", None, None, "2.9").page(3, &HashSet::new()).items
    };
    let at = |x: f64| [Item::Shape(Shape::Line([(x, 21.0), (x + 4.0, 21.0)]), Style::default())];
    assert_eq!(page(Vec::new()), at(11.0));
    assert_eq!(page(floats(0xED5A, &[2.0, 0.0])), at(13.0));
}

#[test]
fn a_block_in_itself_ends() {
    let placed = |owner: Vec<u8>| [owner, named(0xEA69, BLOCK, 9), floats(0xED5A, &[1.0, 0.0])].concat();
    let block = [inner(0xEA65, BLOCK, &[placed(Vec::new())]), inner(0xEA65, 31, &[line(7)])].concat();
    let files = files(&[("Instance", vec![(4, BLOCK, placed(named(0xEBF2, PAGE, 3)))]), ("Block", vec![(9, BLOCK, block)])]);
    assert_eq!(Graphics::read(&files, "", None, None, "").page(3, &HashSet::new()).items.len(), DEEPEST + 1);
}

#[test]
fn the_size_of_a_frame_is_that_of_its_edge() {
    let of = |id| named(0xEBF2, FRAME, id);
    let mark = [of(1), number(0xED63, 11012), number(0xEE17, 4), floats(0xEC55, &[5.0, 6.0])].concat();
    let files = files(&[
        ("Form", vec![(1, FRAME, text(0xEDE6, "A4")), (2, FORM, text(0xEDE6, "List"))]),
        ("Instance", vec![(1, 89, [of(1), floats(0xF0D4, &[210.0, 297.0])].concat()), (2, PLACEHOLDER, mark), (3, 31, [of(1), line(7)].concat())]),
    ]);
    let g = Graphics::read(&files, "", None, None, "");
    let frame = g.frame("A4").unwrap();
    assert_eq!((frame.size, frame.drawing.items.len(), g.frame("List")), (Some((210.0, 297.0)), 1, None));
    assert_eq!(frame.placeholders, [Placeholder { property: Some(11012), index: 0, source: Some(4), pos: (5.0, 6.0), height: 2.5, angle: 0.0, anchor: 7, frame: None }]);
}

#[test]
fn texts_in_languages_and_their_line_breaks() {
    assert_eq!(in_language("de_DE@Ein;;Aus;en_US@On;", Some("en_US")), "On");
    assert_eq!(in_language("de_DE@Ein;;Aus;en_US@;", Some("en_US")), "Ein;Aus");
    assert_eq!(in_language("??_??@a@@b;", None), "a@b");
    assert_eq!(in_language("fr_FR@x;", None), "x");
    assert_eq!(in_language("{{M12}} {{offen", None), "M12 {{offen");
    assert_eq!(wrapped("one two three", 4.8, 1.0), "one two\nthree");
    assert_eq!(wrapped("a;b\u{a0}c", 1.2, 1.0), "a;\nb\u{a0}c");
    assert_eq!(wrapped("unbroken", 1.0, 1.0), "unbroken");
}

#[test]
fn pictures_are_only_taken_from_their_folder() {
    let files: Files = ["images/logo.png", "images/m1a/x.png", "images/m1a/y.png", "images/2b/x.png", "secret.png"].map(|p| (p.to_string(), p.as_bytes().to_vec())).into_iter().collect();
    let used = [r"$(MD_IMG)\Sub\x.png", r"$(MD_IMG)\Sub\y.png", r"$(MD_IMG)\Other\x.png"];
    let p = Pictures::find(&files, "", used.into_iter());
    let file = |path| p.file(&files, "", path);
    assert_eq!(file(r"$(IMG)\Logo.png").as_deref(), Some("images/logo.png"));
    assert_eq!(file(used[0]).as_deref(), Some("images/m1a/x.png"));
    // Two folders have a picture of this name, with other contents.
    assert_eq!(file(used[2]), None);
    assert_eq!((file(r"$(IMG)\..\secret.png"), file(r"$(IMG)\.."), file(r"$(IMG)\C:secret.png"), file("secret.png")), (None, None, None, None));
}

#[test]
fn the_format_of_the_texts_of_a_layer_can_be_an_object_of_its_own() {
    let label = [named(0xEBF2, PAGE, 3), number(0xEBFB, 7), text(0xEC5F, "de_DE@Pumpe;"), floats(0xEC55, &[2.0, 3.0])].concat();
    let layer = [number(0xEFF2, 7), inner(0xEFF8, 54, &[floats(0xEE21, &[5.0]), byte(0xEE26, 9)])].concat();
    let files = files(&[("Layer", vec![(1, 76, layer)]), ("Instance", vec![(4, 30, label)])]);
    let page = Graphics::read(&files, "", None, Some("de_DE"), "2.9").page(3, &HashSet::new());
    assert!(matches!(&page.items[..], [Item::Text(t)] if (t.height, t.anchor) == (5.0, 9)), "{:?}", page.items);
}

#[test]
fn a_dimension_is_written_along_its_line() {
    let degrees = |b| along((10.0, 10.0), b).to_degrees().round();
    assert_eq!([(20.0, 10.0), (0.0, 10.0), (10.0, 10.0)].map(degrees), [0.0; 3]);
    // Upright lines are read from the right in both directions.
    assert_eq!([(10.0, 20.0), (10.0, 0.0)].map(degrees), [90.0; 2]);
    assert_eq!([(20.0, 20.0), (0.0, 0.0), (20.0, 0.0)].map(degrees), [45.0, 45.0, -45.0]);
}

#[test]
fn a_dimension_keeps_its_height_on_a_page_with_a_scale() {
    let text = |on_paper| Item::Text(Text { pos: (50.0, 20.0), text: "1400".into(), height: 2.5, on_paper, angle: 0.0, anchor: 8, color: None, bold: false, italic: false, of: None });
    let drawn = |on_paper| if let Item::Text(t) = text(on_paper).moved((0.0, 0.0), 10.0) { (t.pos, t.height) } else { unreachable!() };
    assert_eq!([drawn(true), drawn(false)], [((5.0, 2.0), 2.5), ((5.0, 2.0), 0.25)]);
}

#[test]
fn a_name_on_the_layout_of_a_panel_keeps_its_height_on_a_page_with_a_scale() {
    let label = |object, layer| (object, 30, [named(0xEBF2, PAGE, 3), number(0xEBFB, layer), text(0xEC5F, "de_DE@-K1;"), floats(0xEC55, &[2.0, 3.0]), inner(0xEC59, 54, &[floats(0xEE21, &[2.5])])].concat());
    let files = files(&[("Instance", vec![label(4, 489), label(5, 490), label(6, 493), label(7, 494)])]);
    let page = Graphics::read(&files, "", None, None, "2.9").page(3, &HashSet::new());
    let heights: Vec<f64> = page.items.into_iter().filter_map(|i| if let Item::Text(t) = i.moved((0.0, 0.0), 10.0) { Some(t.height) } else { None }).collect();
    assert_eq!(heights, [0.25, 2.5, 2.5, 0.25]);
}
