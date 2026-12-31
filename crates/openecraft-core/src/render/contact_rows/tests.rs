use super::*;
use crate::model::PartRef;
use crate::parts::{FunctionTemplate, Part};
use crate::text::TextStyle;

#[derive(Default)]
struct Rec {
    lines: Vec<(P, P)>,
    texts: Vec<(P, String, TextStyle)>,
    links: Vec<usize>,
}

impl Draw for Rec {
    fn line(&mut self, a: P, b: P, _: f32, _: Ink, _: bool) {
        self.lines.push((a, b));
    }
    fn poly(&mut self, _: &[P], _: bool, _: f32, _: Ink, _: bool) {}
    fn circle(&mut self, _: P, _: f32, _: f32, _: Ink, _: bool) {}
    fn text(&mut self, pos: P, text: &str, size: f32, h: Anchor, v: VAnchor, _: Ink) {
        self.texts.push((pos, text.into(), TextStyle::plain(size, h, v)));
    }
    fn styled_text(&mut self, pos: P, text: &str, style: &TextStyle, _: Ink) {
        self.texts.push((pos, text.into(), *style));
    }
    fn link(&mut self, _: P, _: P, page: usize) {
        self.links.push(page);
    }
}

/// Coil -K1 at (200, 100) with a normally open 13/14 in column 1 and a normally closed
/// contact 21/22 in column 3 placed, and a normally open contact 33/34 of its part that is not.
fn contactor(set: impl Fn(&mut ContactImageOptions)) -> Project {
    let mut prj = Project::default();
    set(&mut prj.xref.contact_image_options);
    let sym = |id: u64, key: &str, pos: P, pins: &[&str]| SymbolInst { id, sym: key.into(), pos, tag: "-K1".into(), pins: pins.iter().map(|s| s.to_string()).collect(), ..Default::default() };
    prj.pages[0].symbols.push(sym(1, "coil", p(200.0, 100.0), &["A1", "A2"]));
    prj.pages[0].symbols.push(sym(2, "no", p(40.0, 60.0), &["13", "14"]));
    prj.pages[0].symbols.push(sym(3, "nc", p(120.0, 60.0), &["21", "22"]));
    let functions = vec![FunctionTemplate::new(FnKind::No, "13 14"), FunctionTemplate::new(FnKind::Nc, "21 22"), FunctionTemplate::new(FnKind::No, "33 34")];
    prj.parts.push(Part { number: "K".into(), functions, ..Default::default() });
    prj.devices.entry("-K1".into()).or_default().parts.push(PartRef { number: "K".into(), count: 1, ..Default::default() });
    prj
}

fn image(prj: &Project) -> ContactImage {
    let an = crate::analysis::Analysis::build(prj);
    let s = &prj.pages[0].symbols[0];
    contact_image(prj, &an.index, 0, &prj.symbol(&s.sym).unwrap(), s).unwrap()
}

/// What the contact image of the coil draws.
fn drawn(prj: &Project) -> Rec {
    let mut d = Rec::default();
    draw_contact_image(&mut d, prj, false, prj.pages[0].symbols[0].contact_text.as_ref(), &image(prj), Ink::Text);
    d
}

impl Rec {
    fn at(&self, text: &str) -> P {
        self.texts.iter().find(|t| t.1 == text).unwrap_or_else(|| panic!("{text}: {:?}", self.words())).0
    }
    fn words(&self) -> Vec<&str> {
        self.texts.iter().map(|t| t.1.as_str()).collect()
    }
    /// The texts of cross references.
    fn references(&self) -> Vec<&(P, String, TextStyle)> {
        self.texts.iter().filter(|t| t.1.starts_with('/')).collect()
    }
}

/// Roadmap F07.5: in a subproject the image names the contact that stayed in the main project, not as a reserve.
#[test]
fn a_contact_in_the_main_project_of_a_subproject_has_its_row() {
    let mut prj = contactor(|_| {});
    let mut other = Page::new(prj.new_id() + 100, "2", "", PageKind::Schematic);
    let nc = prj.pages[0].symbols.remove(2);
    other.symbols.push(nc);
    prj.pages.push(other);
    prj.pages[0].id = 90;
    let sub = crate::subproject::extract(&mut prj, "Part", "", &[90], "").unwrap();
    let (whole, taken) = (drawn(&prj), drawn(&sub));
    assert_eq!((taken.words(), taken.links.len()), (whole.words(), whole.links.len() - 1), "the same rows, one without a link");
    assert_eq!(taken.words().iter().filter(|w| **w == "reserve").count(), 1, "{:?}", taken.words());
}

#[test]
fn without_options_the_image_is_drawn_as_before() {
    let d = drawn(&contactor(|_| {}));
    let words = d.words();
    assert_eq!((words[0], words[1], words[3], words[4]), ("13", "14", "21", "22"));
    assert!(words[6..] == ["33", "34", "reserve"], "{words:?}");
    let c = image(&contactor(|_| {})).row_at(0);
    assert_eq!((d.at("13"), d.at("14"), d.references()[0].0), (c - p(3.6, 0.0), c + p(3.6, 0.0), c + p(7.5, 0.0)));
}

#[test]
fn references_can_stand_left_of_the_contacts_and_stay_clear_of_the_wires() {
    let prj = contactor(|o| o.references_left = true);
    let (d, image) = (drawn(&prj), image(&prj));
    for (reference, text) in d.references().iter().zip(["13", "21"]) {
        assert_eq!((reference.2.h, reference.0.y), (Anchor::Right, d.at(text).y));
        assert!(reference.0.x < d.at(text).x);
    }
    assert!(image.bounds().min.x > 200.0, "right of the wire at x = 200: {:?}", image.bounds());
}

#[test]
fn upright_contacts_stand_side_by_side_with_their_texts_in_a_column() {
    let prj = contactor(|o| o.upright = true);
    let (d, image) = (drawn(&prj), image(&prj));
    let (a, b, reference) = (d.at("13"), d.at("14"), d.references()[0].0);
    assert!(a.x == b.x && a.x == reference.x && a.y < b.y && b.y < reference.y, "{a:?} {b:?} {reference:?}");
    assert!(d.at("21").x > a.x && d.at("21").y == a.y);
    // Neighbouring references keep clear of each other, and all lies in the area to grab it.
    let gap = d.references()[1].0.x - reference.x;
    assert!(gap >= row_text_width(&d.references()[0].1), "{gap}");
    assert!(d.texts.iter().all(|t| image.bounds().contains(t.0)));
    assert!(d.lines.iter().all(|l| image.bounds().contains(l.0) && image.bounds().contains(l.1)));
    // The references above, the designations below.
    let above = drawn(&contactor(|o| (o.upright, o.references_left) = (true, true)));
    assert!(above.references()[0].0.y < above.at("13").y);
}

#[test]
fn references_of_contacts_that_open_are_underlined() {
    let d = drawn(&contactor(|o| o.underline_nc = true));
    assert_eq!(d.references().iter().map(|t| t.2.underline).collect::<Vec<_>>(), [false, true]);
    assert!(d.texts.iter().filter(|t| !t.1.starts_with('/')).all(|t| !t.2.underline));
}

#[test]
fn small_texts_scale_the_usual_height_and_that_of_the_arrangement_entry() {
    let mut prj = contactor(|o| o.small_texts = true);
    assert!(drawn(&prj).texts.iter().all(|t| t.2.size == SMALL_SIZE * ContactImageOptions::SMALL));
    prj.pages[0].symbols[0].contact_text = Some(ArrangedText { size: 4.0, ..Default::default() });
    assert!(drawn(&prj).texts.iter().all(|t| t.2.size == 4.0 * ContactImageOptions::SMALL));
}

#[test]
fn designations_and_contacts_not_placed_can_be_left_out() {
    let words = |set: fn(&mut ContactImageOptions)| drawn(&contactor(set)).texts.iter().map(|t| t.1.clone()).collect::<Vec<_>>();
    let has = |words: &[String], t: &str| words.iter().any(|w| w == t);
    let first = words(|o| o.hide_first_pin = true);
    assert!(!has(&first, "13") && has(&first, "14") && !has(&first, "33"));
    let second = words(|o| o.hide_second_pin = true);
    assert!(has(&second, "13") && !has(&second, "14"));
    let placed = words(|o| o.placed_only = true);
    assert!(has(&placed, "21") && !has(&placed, "33") && !has(&placed, "reserve"));
}

#[test]
fn a_table_has_a_column_per_kind_with_references_and_contacts_not_placed() {
    let mut prj = contactor(|_| {});
    prj.xref.contact_image_form = ContactImageForm::Table;
    let (plain, area) = (drawn(&prj), image(&prj).bounds());
    let (no, nc, reserve) = (plain.references()[0].0, plain.references()[1].0, plain.at("33/34"));
    assert!(no.x == reserve.x && reserve.y > no.y && nc.x > no.x && nc.y == no.y);
    assert_eq!(plain.links.len(), 2);
    assert!(plain.texts.iter().all(|t| area.contains(t.0)) && area.min.x > 200.0);
    // Headings in place of the contacts.
    (prj.xref.contact_image_options.no_heading, prj.xref.contact_image_options.nc_heading) = ("NO".into(), "NC".into());
    let named = drawn(&prj);
    assert_eq!((named.at("NO").x, named.at("NC").x), (no.x, nc.x));
    assert!(named.lines.len() < plain.lines.len());
    // Turned: a line per kind.
    prj.xref.contact_image_options.upright = true;
    let turned = drawn(&prj);
    assert!(turned.at("NO").x == turned.at("NC").x && turned.at("NO").y == turned.references()[0].0.y);
    // At the bottom of the page.
    prj.xref.contact_image_place = ContactImagePlace::PageBottom;
    let (bottom, area) = (crate::frame::of_page(&prj, 0).area().max.y, image(&prj).bounds());
    assert!((bottom - 1.0 - area.max.y).abs() < 0.01 && (area.center().x - 200.0).abs() < 0.01, "{area:?}");
}

#[test]
fn the_style_of_a_device_wins_over_that_of_the_project() {
    let mut prj = contactor(|o| o.references_left = true);
    prj.pages[0].symbols[0].contact_image_style = Some(ContactImageStyle { form: ContactImageForm::Cross, ..Default::default() });
    let own = image(&prj);
    assert!(own.style.form == ContactImageForm::Cross && !own.style.options.references_left);
    prj.pages[0].symbols[0].contact_image_style = None;
    assert!(image(&prj).style.options.references_left);
}

#[test]
fn a_device_can_draw_no_image_or_one_although_the_project_draws_none() {
    let mut prj = contactor(|_| {});
    let state = |prj: &Project| {
        let (an, s) = (crate::analysis::Analysis::build(prj), &prj.pages[0].symbols[0]);
        let def = prj.symbol(&s.sym).unwrap();
        (contact_image(prj, &an.index, 0, &def, s).is_some(), references::in_tag_block(prj, &an.index, 0, &def, s).len())
    };
    assert_eq!(state(&prj), (true, 0));
    // Without an image the tag block lists the contacts.
    prj.pages[0].symbols[0].contact_image_place = Some(ContactImagePlace::None);
    assert_eq!(state(&prj), (false, 2));
    prj.xref.hide_contact_image = true;
    prj.pages[0].symbols[0].contact_image_place = None;
    assert!(!state(&prj).0);
    prj.pages[0].symbols[0].contact_image_place = Some(ContactImagePlace::PageBottom);
    assert_eq!(state(&prj), (true, 0));
}

#[test]
fn style_and_options_survive_the_file_and_old_files_have_none() {
    assert!(!serde_json::to_string(&Project::default().xref).unwrap().contains("contact_image_options"));
    let mut prj = contactor(|o| (o.upright, o.nc_heading) = (true, "NC".into()));
    prj.pages[0].symbols[0].contact_image_style = Some(ContactImageStyle { form: ContactImageForm::Table, options: ContactImageOptions { small_texts: true, ..Default::default() } });
    let xref: CrossRefs = serde_json::from_value(serde_json::to_value(&prj.xref).unwrap()).unwrap();
    assert_eq!(xref, prj.xref);
    let symbol: SymbolInst = serde_json::from_value(serde_json::to_value(&prj.pages[0].symbols[0]).unwrap()).unwrap();
    assert_eq!(symbol.contact_image_style, prj.pages[0].symbols[0].contact_image_style);
}

/// A contactor whose part has a type and a second part beside it.
fn contactor_with_parts(set: impl Fn(&mut ContactImageOptions)) -> Project {
    let mut prj = contactor(set);
    prj.parts[0].type_number = "TYPE-K".into();
    prj.parts.push(Part { number: "AUX".into(), ..Default::default() });
    prj.devices.entry("-K1".into()).or_default().parts.push(PartRef { number: "AUX".into(), count: 1, ..Default::default() });
    prj
}

/// Roadmap F07.6: the lines about the device stand around the image, whatever its form.
#[test]
fn lines_of_the_symbol_and_its_parts_stand_above_and_below_every_form() {
    use ContactImageLine::{Above, Below};
    for form in ContactImageForm::ALL {
        let with = |set: fn(&mut ContactImageOptions)| {
            let mut prj = contactor_with_parts(set);
            prj.xref.contact_image_form = form;
            prj
        };
        let plain = image(&with(|_| {})).bounds();
        let prj = with(|o| (o.own_reference, o.first_part, o.first_type, o.second_part, o.second_type) = (true, Above, Below, Below, Below));
        let (d, area) = (drawn(&prj), image(&prj).bounds());
        let own = crate::frame::reference(&prj, 0, prj.pages[0].symbols[0].pos);
        assert!(d.at(&own).y < d.at("K").y && d.at("K").y < d.at("TYPE-K").y && d.at("TYPE-K").y < d.at("AUX").y, "{form:?}: {:?}", d.words());
        // The contacts lie between them.
        let contact = d.texts.iter().find(|t| t.1.starts_with('/') && t.1 != own).unwrap().0;
        assert!(d.at("K").y < contact.y && contact.y < d.at("TYPE-K").y, "{form:?}");
        assert!(d.texts.iter().all(|t| area.contains(t.0)), "{form:?}");
        // The image made room: the lines begin where it began, clear of the symbol.
        assert!((area.min.y - plain.min.y).abs() < 0.01 && area.max.y > plain.max.y, "{form:?}: {area:?} {plain:?}");
        // The second part has no type: it gives no line. The own reference links to the symbol like those of the contacts.
        assert_eq!(d.links.len(), drawn(&with(|_| {})).links.len() + 1, "{form:?}");
        assert!(d.texts.iter().all(|t| !t.1.is_empty()));
    }
}

#[test]
fn a_long_part_number_stays_clear_of_the_wires_of_the_symbol() {
    for form in ContactImageForm::ALL {
        let mut prj = contactor_with_parts(|o| o.first_part = ContactImageLine::Above);
        prj.xref.contact_image_form = form;
        let short = image(&prj).bounds();
        let long = "A-PART-NUMBER-THAT-IS-MUCH-LONGER-THAN-THE-CONTACT-IMAGE-IS-WIDE";
        prj.parts[0].number = long.into();
        prj.devices.entry("-K1".into()).or_default().parts[0].number = long.into();
        let area = image(&prj).bounds();
        assert!(area.min.x >= short.min.x - 0.01 && area.width() > short.width(), "{form:?}: {area:?} {short:?}");
    }
}

#[test]
fn at_the_bottom_of_the_page_the_lines_stay_on_it_and_by_hand_the_contacts_stay_where_they_are() {
    let mut prj = contactor_with_parts(|o| o.first_part = ContactImageLine::Below);
    prj.xref.contact_image_place = ContactImagePlace::PageBottom;
    let bottom = crate::frame::of_page(&prj, 0).area().max.y;
    assert!(image(&prj).bounds().max.y <= bottom, "{:?}", image(&prj).bounds());
    prj.pages[0].symbols[0].contact_image_offset = Some(p(20.0, 10.0));
    assert_eq!(image(&prj).origin, p(220.0, 110.0));
}

/// Roadmap F07.6: every form turns as a whole, begins where it would unturned and keeps its texts readable.
#[test]
fn a_turned_image_stays_in_its_place_with_readable_texts() {
    for form in ContactImageForm::ALL {
        let with = |rotation: u16| {
            let mut prj = contactor_with_parts(|o| (o.own_reference, o.rotation) = (true, rotation));
            prj.xref.contact_image_form = form;
            prj
        };
        let (plain, area) = (drawn(&with(0)), image(&with(0)).bounds());
        for rotation in [90, 180, 270] {
            let prj = with(rotation);
            let (d, turned) = (drawn(&prj), image(&prj).bounds());
            let what = format!("{form:?} {rotation}: {turned:?} {area:?}");
            // Right of the wire at 200, a little nearer where a text is wider than estimated.
            assert!(turned.min.x > 200.5 && turned.min.x < area.min.x + 0.01 && (turned.min.y - area.min.y).abs() < 0.01, "{what}");
            let (w, h) = if rotation == 180 { (area.width(), area.height()) } else { (area.height(), area.width()) };
            assert!(turned.width() >= w - 0.01 && turned.height() >= h - 0.01, "{what}");
            assert_eq!((d.words().len(), d.lines.len(), &d.links), (plain.words().len(), plain.lines.len(), &plain.links), "{what}");
            assert!(d.texts.iter().all(|t| turned.expand(0.01).contains(t.0) && t.2.angle == if rotation == 180 { 0.0 } else { 90.0 }), "{what}");
        }
        // By hand the origin stays where it was put.
        let mut prj = with(90);
        prj.pages[0].symbols[0].contact_image_offset = Some(p(20.0, 10.0));
        assert_eq!(image(&prj).origin, p(220.0, 110.0));
    }
}

#[test]
fn the_texts_of_a_turned_image_end_within_its_area() {
    let mut prj = contactor(|o| o.rotation = 90);
    prj.pages[0].symbols[2].pins = vec!["WWWWWW".into(), "MMMMMM".into()];
    let (d, area) = (drawn(&prj), image(&prj).bounds());
    for (at, text, style) in &d.texts {
        // Read from below: a text anchored at its left end runs up from there.
        let w = crate::text::drawn_width(text, style.size, false);
        let (up, down) = match style.h {
            Anchor::Left => (w, 0.0),
            Anchor::Center => (w / 2.0, w / 2.0),
            Anchor::Right => (0.0, w),
        };
        assert!(at.y - up >= area.min.y - 0.01 && at.y + down <= area.max.y + 0.01, "{text}: {at:?} {w} {area:?}");
    }
}

#[test]
fn a_turned_image_at_the_bottom_stays_on_the_page() {
    let mut prj = contactor(|o| o.rotation = 90);
    prj.xref.contact_image_place = ContactImagePlace::PageBottom;
    assert!(image(&prj).bounds().max.y <= crate::frame::of_page(&prj, 0).area().max.y);
}

#[test]
fn a_cross_and_a_table_are_at_least_as_large_as_set() {
    for form in [ContactImageForm::Cross, ContactImageForm::Table] {
        let size = |width: f32, height: f32| {
            let mut prj = contactor(|o| (o.table_width, o.table_height) = (width, height));
            prj.xref.contact_image_form = form;
            image(&prj).bounds()
        };
        let fitted = size(0.0, 0.0);
        let large = size(60.0, 40.0);
        assert!((large.width() - 60.0).abs() < 0.01 && (large.height() - 40.0).abs() < 0.01, "{form:?}: {large:?}");
        // Smaller than its entries it is as large as they need.
        let small = size(1.0, 1.0);
        assert!((small.width() - fitted.width()).abs() < 0.01 && (small.height() - fitted.height()).abs() < 0.01, "{form:?}: {small:?}");
    }
}

#[test]
fn a_contact_is_drawn_with_the_contact_image_variant_of_its_symbol() {
    use crate::symlib::{variants, UserPin, UserSymbol};
    let line = |a: P, b: P| Prim::Line { a, b, dashed: false.into(), color: None, width: 0.0 };
    let pin = |y: f32| UserPin { pos: p(0.0, y), ..Default::default() };
    // Without the contacts of the part: the two placed are the rows.
    let placed_alone = |upright: bool| {
        let mut prj = contactor(|o| o.upright = upright);
        prj.devices.clear();
        prj
    };
    let of = |change: &dyn Fn(&mut UserSymbol), upright: bool| {
        let mut prj = placed_alone(upright);
        // A contact with its blade 4 mm to the left, 20 mm long.
        let mut u = UserSymbol { key: "user:contact".into(), func: Func::Aux(ContactKind::No), prims: vec![line(p(0.0, -10.0), p(-4.0, 10.0))], pins: vec![pin(-10.0), pin(10.0)], ..Default::default() };
        change(&mut u);
        prj.symbols.push(u);
        prj.pages[0].symbols[1].sym = "user:contact@2".into();
        prj
    };
    let first = |prj: &Project| (drawn(prj).lines[0], image(prj).row_at(0));
    let near = |a: P, b: P| assert!(a.dist(b) < 0.01, "{a:?} {b:?}");

    // Without the variant it is the contact every normally open one is, with other letters too.
    let plain = drawn(&of(&|_| {}, false));
    assert_eq!(plain.lines, drawn(&placed_alone(false)).lines);
    assert_eq!(drawn(&of(&|u| drop(variants::make(u, None, None, 1, false).unwrap()), false)).lines, plain.lines);

    // With it the drawing lies there, between its connection points, as large as the row allows.
    let with = |u: &mut UserSymbol| drop(variants::make(u, Some("image"), None, 1, false).unwrap());
    let ((a, b), c) = first(&of(&with, false));
    let f = (a.x - c.x) / 10.0;
    assert!((0.28..=0.3).contains(&f), "20 mm and the width of the line on 6 mm: {f}");
    near(a, c + p(10.0 * f, 0.0));
    near(b, c + p(-10.0 * f, -4.0 * f));
    let ((a, b), c) = first(&of(&with, true));
    near(a, c + p(0.0, 10.0 * f));
    near(b, c + p(4.0 * f, -10.0 * f));
    // The designations, the reference and the other contacts stay.
    let shown = drawn(&of(&with, false));
    assert_eq!(shown.words(), plain.words());
    assert!(shown.lines.ends_with(&plain.lines[plain.lines.len() - 4..]));

    // One with nothing drawn is a box, never another contact.
    let empty = |u: &mut UserSymbol| {
        with(u);
        u.prims.retain(|prim| variants::split(&crate::symlib::inputs::condition(prim)).1 != Some(variants::CONTACT_IMAGE));
    };
    assert_eq!(drawn(&of(&empty, false)).lines.len(), plain.lines.len() - 3);
}
