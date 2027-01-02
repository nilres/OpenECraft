use super::*;

const WINDOW: Window = Window { at: (6.25, 9.75), size: (285.5, 181.0), view: (174.71, 110.76), center: (151.146_595, 108.495_106) };

fn p(x: f32, y: f32) -> P {
    P { x, y }
}

fn place(w: Window) -> Option<Place> {
    Place::new(&w, p(3.47, 2.48), p(293.5, 210.0), p(15.0, 15.0))
}

#[test]
fn the_middle_of_the_window_is_the_middle_of_its_place() {
    let place = place(WINDOW).unwrap();
    let (x, y) = place.point(p(135.78, 167.851_85));
    assert!((x - 105.05).abs() < 0.02 && (y - 184.16).abs() < 0.02, "{x} {y}");
    assert!(super::tests::place(Window { view: (174.71, 150.0), ..WINDOW }).is_none(), "not the same scale");
}

#[test]
fn only_what_the_window_shows_whole_is_drawn() {
    let line = |x: f32| Shape { kind: ShapeKind::Line, a: p(135.0, 120.0), b: p(x, 120.0), ..Default::default() };
    let mut sheet = Page::default();
    let area = Shape { kind: ShapeKind::Rect, a: p(140.0, 120.0), b: p(150.0, 130.0), angle: 45.0, fill: true, ..Default::default() };
    sheet.graphics_mut().shapes_mut().extend([line(140.0), line(400.0), Shape { a: p(390.0, 120.0), ..line(400.0) }, area]);
    sheet.texts.push(TextItem { pos: p(140.0, 120.0), text: "in".into(), size: 2.0, ..Default::default() });
    sheet.texts.push(TextItem { pos: p(400.0, 120.0), text: "out".into(), ..Default::default() });
    let (shapes, texts, cut) = on_page(&sheet, &place(WINDOW).unwrap());
    assert_eq!((shapes.iter().map(|s| s.kind.as_str()).collect::<Vec<_>>(), cut), (vec!["Line", "Polygon"], 1));
    assert!(!shapes[1].filled, "an area without a color");
    assert_eq!((texts.len(), texts[0].size), (1, 3.27));
}

#[test]
fn a_drawing_that_cannot_be_placed_is_named() {
    let d = |window, millimetres| Drawing { link: "a.dwg".into(), data: Vec::new(), millimetres, window };
    for (d, why) in [(d(None, true), "place"), (d(Some(WINDOW), false), "unit"), (d(Some(WINDOW), true), "a.dwg")] {
        let mut page = model::Page::default();
        let lost = draw(&mut page, &d);
        assert!(lost.len() == 1 && lost[0].place.contains(why) && page.shapes.is_empty(), "{lost:?}");
    }
}
