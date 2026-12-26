use super::*;
use crate::format_lang::{Look, Tab};
use crate::model::properties::{FormatDef, Group, ObjectClass, PropDef};

fn text(text: &str) -> Run {
    Run { text: text.into(), ..Run::default() }
}

fn tab(gap: f64, at: Option<f64>, align: Align) -> Run {
    Run { text: " ".into(), tab: Some(Tab { gap, at, align }), ..Run::default() }
}

/// Every letter as wide as the text is high.
fn square(t: &str, style: &TextStyle) -> f32 {
    t.chars().count() as f32 * style.size
}

fn starts(lines: &[Vec<Run>], h: Anchor) -> Vec<Vec<f32>> {
    let style = TextStyle::plain(1.0, h, VAnchor::Middle);
    place(lines, &style, &square).iter().map(|l| l.iter().map(|q| q.at.x).collect()).collect()
}

#[test]
fn the_columns_start_below_each_other() {
    let row = |a: &str, b: &str, c: &str| vec![text(a), tab(5.0, None, Align::Left), text(b), tab(2.0, None, Align::Left), text(c)];
    let lines = [row("I0.0", "Start", "a"), row("I10.10", "On", "b")];
    // The widest text of a column and the blanks after it.
    assert_eq!(starts(&lines, Anchor::Left), [[0.0, 11.0, 18.0], [0.0, 11.0, 18.0]]);
    // The grid is anchored as a whole.
    assert_eq!(starts(&lines, Anchor::Right), [[-19.0, -8.0, -1.0], [-19.0, -8.0, -1.0]]);
    // An empty first cell keeps its column.
    let lines = [vec![text("abc"), tab(1.0, None, Align::Left), text("x")], vec![tab(1.0, None, Align::Left), text("y")]];
    assert_eq!(starts(&lines, Anchor::Left), [vec![0.0, 4.0], vec![4.0]]);
    // A line without columns does not mind.
    let lines = [vec![text("heading of the table")], vec![text("a"), tab(1.0, None, Align::Left), text("x")]];
    assert_eq!(starts(&lines, Anchor::Left)[1], [0.0, 2.0]);
}

#[test]
fn a_column_is_aligned_or_at_a_position() {
    let lines = |align, at| [vec![text("a"), tab(1.0, at, align), text("wide")], vec![text("a"), tab(1.0, at, align), text("xx")]];
    assert_eq!(starts(&lines(Align::Right, None), Anchor::Left), [[0.0, 2.0], [0.0, 4.0]]);
    assert_eq!(starts(&lines(Align::Center, None), Anchor::Left), [[0.0, 2.0], [0.0, 3.0]]);
    assert_eq!(starts(&lines(Align::Left, Some(20.0)), Anchor::Left), [[0.0, 20.0], [0.0, 20.0]]);
    assert_eq!(starts(&lines(Align::Right, Some(20.0)), Anchor::Left), [[0.0, 16.0], [0.0, 18.0]]);
    // Texts before the position that reach past it push the column on.
    assert_eq!(starts(&lines(Align::Left, Some(1.5)), Anchor::Left), [[0.0, 2.0], [0.0, 2.0]]);
}

#[test]
fn a_part_has_its_look_on_the_common_base_line() {
    let big = Run { look: Look { bold: Some(true), scale: 2.0, color: Some([255, 0, 0]), ..Look::default() }, ..text(" big") };
    let style = TextStyle { italic: true, ..TextStyle::plain(1.0, Anchor::Left, VAnchor::Middle) };
    let placed = place(&[vec![text("a"), big, text("b")]], &style, &square);
    let [a, big, b] = placed[0].as_slice() else { panic!() };
    // The blank a part starts with is left out by the back ends: it is in the position.
    assert_eq!((big.text.as_str(), big.at.x, big.width, b.at.x), ("big", 3.0, 6.0, 9.0));
    assert_eq!((big.style.bold, big.style.italic, big.style.size, big.color), (true, true, 2.0, Some([255, 0, 0])));
    let base = |q: &Piece| q.at.y + crate::draw::baseline(VAnchor::Middle) * q.style.size;
    assert!((base(a) - base(big)).abs() < 1e-6 && a.at.y == 0.0 && big.at.y < 0.0);
}

fn project(format: &str) -> Project {
    let mut prj = Project::default();
    prj.pages[0].symbols.push(SymbolInst { id: 50, sym: "coil".into(), tag: "-K1".into(), ..Default::default() });
    properties::define(&mut prj, PropDef { key: "user.rich".into(), name: "Rich".into(), class: ObjectClass::Function, group: Group::User, format: FormatDef { text: format.into(), ..Default::default() }, ..Default::default() }).unwrap();
    prj
}

#[test]
fn only_a_drawing_sees_the_parts() {
    let prj = project("style(device.tag, bold: true) & tab(5) & link(\"here\", page)");
    let obj = properties::Object::Function(50);
    assert_eq!(crate::block_format::error(&prj, &obj, "user.rich"), None);
    assert_eq!(properties::get(&prj, &obj, "user.rich"), "-K1 here");
    let rich = of(&prj, &obj, "user.rich", "Rich: -K1 here").unwrap();
    assert_eq!(rich.runs.iter().map(|r| r.text.as_str()).collect::<Vec<_>>(), ["Rich: ", "-K1", " ", "here"]);
    // Another text than that of the format (a translation) is plain.
    assert_eq!(of(&prj, &obj, "user.rich", "-K1 hier"), None);
    assert_eq!(of(&prj, &obj, "device.tag", "-K1"), None);
}

#[test]
fn links_lead_to_the_page_and_the_symbol() {
    let prj = project("link(\"a\", page) & link(\"b\", device) & link(\"c\", function) & link(\"d\", connection_points)");
    let obj = properties::Object::Function(50);
    let rich = of(&prj, &obj, "user.rich", "abcd").unwrap();
    let places: Vec<_> = rich.runs.iter().map(|r| match &r.link {
        Some(Link::Element(e)) => target(&prj, e),
        _ => None,
    }).collect();
    // Neighbours with the same target are one link.
    assert_eq!(rich.runs.iter().map(|r| r.text.as_str()).collect::<Vec<_>>(), ["a", "b", "cd"]);
    assert_eq!(places, [Some((0, 0)), Some((0, 50)), Some((0, 50))]);
    assert_eq!(targets(&prj, &rich).len(), 3);
    assert_eq!(target(&prj, "device:-K9"), None);
}

#[test]
fn a_value_of_its_own_has_no_parts() {
    let mut prj = project("style(device.tag, bold: true)");
    let obj = properties::Object::Function(50);
    let d = PropDef { override_levels: vec!["object".into()], ..properties::def(&prj, "user.rich").unwrap().clone() };
    properties::define(&mut prj, d).unwrap();
    assert!(of(&prj, &obj, "user.rich", "-K1").is_some());
    properties::set(&mut prj, &obj, "user.rich", "own").unwrap();
    assert_eq!(properties::get(&prj, &obj, "user.rich"), "own");
    assert_eq!(crate::block_format::parts(&prj, &obj, "user.rich"), None);
}
