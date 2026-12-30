use super::outline::{plate_drawn_freely, plate_of_macro, plate_with_dimensions, rectangles};
use super::*;
use crate::archive::Files;
use crate::eod::files;

fn frame(r: Rect) -> Shape {
    Shape::Path(vec![(r[0], r[1]), (r[2], r[1]), (r[2], r[3]), (r[0], r[3])], true)
}

fn lines(r: Rect) -> Vec<Shape> {
    let c = [(r[0], r[1]), (r[2], r[1]), (r[2], r[3]), (r[0], r[3])];
    (0..4).map(|i| Shape::Line([c[i], c[(i + 1) % 4]])).collect()
}

const PLATE: Rect = [10.0, 20.0, 710.0, 1720.0];
const CABINET: Option<Point> = Some((800.0, 1800.0));

#[test]
fn a_rectangle_is_an_outline_or_four_lines() {
    assert_eq!(rectangles(&[frame(PLATE)]), [PLATE]);
    assert_eq!(rectangles(&lines(PLATE)), [PLATE]);
    assert!(rectangles(&lines(PLATE)[..3]).is_empty());
    assert!(rectangles(&[Shape::Path(vec![(0.0, 0.0), (5.0, 3.0), (9.0, 9.0), (1.0, 8.0)], true)]).is_empty());
}

#[test]
fn a_plate_has_a_corner_at_the_origin_and_fits_into_the_cabinet() {
    let origin = (10.0, 20.0);
    assert_eq!(plate_of_macro(&[frame(PLATE)], origin, CABINET), Ok((PLATE, Evidence::Rectangle)));
    assert_eq!(plate_of_macro(&[frame(PLATE)], origin, None), Err(Refused::NoCabinet));
    assert_eq!(plate_of_macro(&[frame(PLATE)], origin, Some((700.0, 1800.0))), Err(Refused::LargerThanCabinet));
    assert_eq!(plate_of_macro(&[frame(PLATE)], (50.0, 20.0), CABINET), Err(Refused::NothingAtOrigin));
    // Two of them, and none is around all that is drawn.
    let two = [frame([10.0, 20.0, 300.0, 1720.0]), frame([10.0, 20.0, 710.0, 900.0])];
    assert_eq!(plate_of_macro(&two, origin, CABINET), Err(Refused::Ambiguous));
    // The edges are bent: lines beside each other instead of a rectangle.
    let mut bent = lines(PLATE);
    bent[0] = Shape::Line([(10.0, 20.0), (690.0, 20.0)]);
    let Ok((r, Evidence::Outline(share))) = plate_of_macro(&bent, origin, CABINET) else { panic!() };
    assert!(r == PLATE && share > 0.97 && share < 0.98);
}

#[test]
fn a_plate_drawn_freely_has_about_the_size_of_the_cabinet() {
    let origin = (10.0, 20.0);
    assert!(matches!(plate_drawn_freely(&lines(PLATE), origin, CABINET), Ok((PLATE, Evidence::FreeOutline(_)))));
    assert_eq!(plate_drawn_freely(&lines(PLATE), origin, Some((2000.0, 1800.0))), Err(Refused::FreeOddSize));
    assert_eq!(plate_drawn_freely(&[], origin, CABINET), Err(Refused::NoMacro));
}

#[test]
fn dimensions_tell_the_size_of_a_plate_without_a_cabinet() {
    let group = [vec![frame(PLATE)]];
    let across = [(10.0, 5.0), (710.0, 5.0)];
    let up = |from, to| [(5.0, from), (5.0, to)];
    let on = [(100.0, 100.0), (200.0, 900.0)];
    let of = |dimensions: &[[Point; 2]], devices: &[Point]| plate_with_dimensions(&group, &[], dimensions, devices).map(|p| p.1);
    assert_eq!(of(&[across, up(20.0, 1720.0)], &on), Some(Evidence::Dimensions { devices: 2, of: 2, chains: [false; 2] }));
    // A chain of dimensions, and one with a gap.
    assert_eq!(of(&[across, up(20.0, 800.0), up(800.0, 1720.0)], &on), Some(Evidence::Dimensions { devices: 2, of: 2, chains: [false, true] }));
    assert_eq!(of(&[across, up(20.0, 800.0), up(900.0, 1720.0)], &on), None);
    assert_eq!(of(&[across], &on), None);
    assert_eq!(of(&[across, up(20.0, 1720.0)], &[]), None);
    assert_eq!(of(&[across, up(20.0, 1720.0)], &[(100.0, 100.0), (900.0, 900.0)]), None);
}

fn number(id: u16, n: u16) -> Vec<u8> {
    [id.to_le_bytes(), n.to_le_bytes()].concat()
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

/// A page (3) with a plate and a door of a cabinet, both in macros.
fn cabinet() -> Files {
    let in_macro = |m, more: Vec<u8>| [named(0xEBF1, 26, m), named(0xEBF2, 4, 3), more].concat();
    let rect = |r: Rect| [floats(0xF0D3, &r[..2]), floats(0xF0D4, &r[2..])].concat();
    let sign = |t: &str, x: f64| [text(0xEC5F, t), floats(0xEC55, &[x, 20.0])].concat();
    files(&[(
        "Instance",
        vec![
            (1, 26, named(0xEBF2, 4, 3)),
            (2, 26, named(0xEBF2, 4, 3)),
            (3, 89, in_macro(1, rect(PLATE))),
            (4, 30, in_macro(1, sign("??_??@&MAKER.VX.9999.999.MPL;", 10.0))),
            (5, 89, in_macro(2, rect([1000.0, 0.0, 1800.0, 1800.0]))),
            (6, 30, in_macro(2, sign("??_??@&MAKER.VX.9999.999.D;", 1000.0))),
            (7, 200, number(0xEBFB, 1)),
        ],
    )])
}

#[test]
fn devices_are_placed_on_the_plate_and_not_on_the_door() {
    let files = cabinet();
    let graphics = Graphics::read(&files, "", None, None, "");
    let drawn = drawn(&graphics, 3);
    let body = Size { width: 800.0, height: 1800.0, depth: 400.0, group: Some(CABINETS), subgroup: Some(1) };
    let sizes = HashMap::from([("BODY", body), ("RAIL", Size { group: Some(RAIL.0), subgroup: Some(RAIL.1), ..Default::default() })]);
    let function = |part: &str| Function { readable: true, tag: format!("-{part}"), part_numbers: vec![part.to_string()], ..Default::default() };
    let functions = ["BODY", "RAIL", "K1", "S1", "X"].map(function);
    let outlines = [None, Some([5.0, 100.0, 105.0, 135.0]), Some([110.0, 1600.0, 160.0, 1700.0]), Some([1100.0, 900.0, 1130.0, 930.0]), None];
    let place = |(i, f)| Place { id: i as u32, f, page: 3, is_plate: i == 0, location: "+S1".into(), legend: String::new(), outline: outlines[i] };
    let places: Vec<Place> = functions.iter().enumerate().map(place).collect();
    let refs: Vec<&Place> = places.iter().collect();
    let cabinets = cabinets(&places, &sizes);
    let views = views(&drawn, &cabinets[&3]);
    assert_eq!(views, [View { sign: "D".into(), shows: Some(Shows::Door), outline: [1000.0, 0.0, 1800.0, 1800.0], from_side: false }]);
    let (found, refused) = plates(&drawn, &refs, &sizes, true);
    assert!(refused.is_empty());

    let mut l = Layout { views: BTreeMap::from([(3, views)]), ..Default::default() };
    l.place(3, &refs, found, &sizes, &HashMap::from([("K1", 80.0)]));
    l.find_depths(&cabinets, &sizes);
    let [plate] = &l.plates[..] else { panic!() };
    assert_eq!((plate.location.as_str(), plate.size, plate.depth), ("+S1", (700.0, 1700.0), Ok(400.0)));
    let devices: Vec<_> = plate.devices.iter().map(|d| (d.function, d.pos, d.size, d.depth, d.rail, d.over_edge)).collect();
    assert_eq!(devices, [(1, (-5.0, 1585.0), (100.0, 35.0), None, true, true), (2, (100.0, 20.0), (50.0, 100.0), Some(80.0), false, false)]);
    let unplaced: Vec<_> = l.devices.iter().map(|d| d.unplaced).collect();
    assert_eq!(unplaced, [Some(Unplaced::Plate), None, None, Some(Unplaced::InView), Some(Unplaced::NoOutline)]);
}

#[test]
fn texts_that_name_views() {
    let props = |t: &str| [Prop { id: 0xEC5F, kind: crate::eod::Kind::Text, value: Value::Text(t.into()) }];
    let origin = |t: &str| is_origin(&props(t));
    assert!(origin("&MAKER.SE.MP.9999;") && origin("de_DE@&MAKER.VX.1.MPL;") && origin("old MPL;"));
    assert!(!origin("&MP.VX.9999;") && !origin("&MAKER.MPL") && !origin("Lamp;"));
    let sign = |t: &str| view_sign(&props(t));
    assert_eq!((sign("&MAKER.VX.9999.swr;").as_deref(), sign("&MAKER.VX.9999;"), sign("&MAKER.VX.MPL;"), sign("Pump.A.B;")), (Some("SWR"), None, None, None));
}
