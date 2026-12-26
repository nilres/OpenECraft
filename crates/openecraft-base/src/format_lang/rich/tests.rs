use super::*;
use crate::format_lang::{compile, evaluate, parse, Elem, Options, Resolve, ResolveError, Step};

/// A model with a set `points` of two elements.
struct Points;

impl Resolve for Points {
    fn path(&mut self, _: &[Step]) -> Result<Value, ResolveError> {
        Err(ResolveError::Unknown)
    }

    fn members(&mut self, _: Option<Elem>, steps: &[Step]) -> Result<Option<Vec<Elem>>, ResolveError> {
        Ok((steps[0].name == "points").then(|| vec![Elem(1), Elem(2)]))
    }

    fn value_at(&mut self, at: Elem, steps: &[Step]) -> Result<Value, ResolveError> {
        match steps {
            [] => Ok(Value::Text(format!("P{}", at.0))),
            [s] if s.name == "no" => Ok(Value::Num(f64::from(at.0))),
            [s] if s.name == "here" => Ok(Value::Text(format!("here {}", at.0))),
            _ => Err(ResolveError::Unknown),
        }
    }

    fn reference(&mut self, at: Elem) -> Option<String> {
        Some(format!("point:{}", at.0))
    }
}

/// The parts a format gives, by the tree and by the program alike.
fn rich(source: &str) -> Rich {
    let expr = parse(source).unwrap();
    let options = Options::default();
    let tree = evaluate(&expr, &mut Points, &options);
    let program = compile(&expr, &options);
    let run = program.run(&mut Points, options.budget);
    // A program folds constants: it takes no more steps.
    assert_eq!(tree.value, run.value, "{source}");
    assert!(run.steps <= tree.steps);
    assert!(program.gives_parts());
    match tree.value {
        Value::Rich(r) => r,
        v => panic!("{source}: {v:?}"),
    }
}

fn element(n: u32) -> Option<Link> {
    Some(Link::Element(format!("point:{n}")))
}

#[test]
fn sizes_and_positions_stay_within_bounds() {
    let nested = (0..25).fold("\"a\"".to_string(), |inner, _| format!("style({inner}, scale: 100)"));
    assert_eq!(rich(&nested).runs[0].look.size(2.5), 1000.0);
    assert_eq!(rich("\"a\" & tab(at: 1000000000) & \"b\"").runs[1].tab.unwrap().at, Some(10_000.0));
}

#[test]
fn the_parts_of_a_text_keep_their_look() {
    let r = rich("\"a \" & style(\"b\", bold: true, color: \"#0f8\", bigger: 0.2) & \" c\"");
    assert_eq!(r.runs.iter().map(|r| r.text.as_str()).collect::<Vec<_>>(), ["a ", "b", " c"]);
    let look = r.runs[1].look;
    assert_eq!((look.bold, look.italic, look.color), (Some(true), None, Some([0, 255, 136])));
    assert_eq!(r.runs[0].look, Look::default());
}

#[test]
fn the_size_of_a_part_follows_that_of_the_text() {
    let look = rich("style(\"b\", bigger: 0.2)").runs[0].look;
    assert!((look.size(2.0) - 2.2).abs() < 1e-6 && (look.size(3.5) - 3.7).abs() < 1e-6);
    assert!((rich("style(\"b\", bigger: 0.5 mm)").runs[0].look.size(2.0) - 2.5).abs() < 1e-6);
    // A part in a part is relative to that one.
    let look = rich("style(style(\"b\", bigger: 0.2), scale: 2)").runs[0].look;
    assert!((look.size(2.0) - 4.2).abs() < 1e-6);
    let look = rich("style(style(\"b\", scale: 2), bigger: 0.2)").runs[0].look;
    assert!((look.size(2.0) - 4.4).abs() < 1e-6);
    // Never smaller than can be drawn.
    assert!(rich("style(\"b\", bigger: -5)").runs[0].look.size(2.0) > 0.0);
}

#[test]
fn what_an_inner_part_sets_wins() {
    let r = rich("style(\"a\" & style(\"b\", bold: false), bold: true, italic: true)");
    assert_eq!((r.runs[0].look.bold, r.runs[1].look.bold, r.runs[1].look.italic), (Some(true), Some(false), Some(true)));
}

#[test]
fn every_row_of_a_set_leads_to_its_element() {
    let r = rich("join(\"\\n\", map(points, link(here, points[no = 2]) & tab(5) & \"x\"))");
    assert_eq!(r.text(), "here 1 x\nhere 2 x");
    assert_eq!(rich("link(\"a\", points)").runs[0].link, element(1));
    assert_eq!(rich("link(\"a\", last(points))").runs[0].link, element(2));
    assert_eq!(rich("link(\"a\", nth(points, 2))").runs[0].link, element(2));
    assert_eq!(rich("link(\"a\" & link(\"b\", last(points)), points)").runs[1].link, element(2));
    assert_eq!(rich("link(\"a\", \"www.example.com\")").runs[0].link, Some(Link::Url("https://www.example.com".into())));
}

#[test]
fn a_join_keeps_the_parts_of_its_values_and_separators() {
    let r = rich("join(tab(3), \"a\", style(\"b\", bold: true), \"c\")");
    assert_eq!(r.runs.iter().map(|r| r.tab.is_some()).collect::<Vec<_>>(), [false, true, false, true, false]);
    let r = rich("join(\"\", \"a\", sep(tab(3)), \"b\")");
    assert_eq!((r.runs.len(), r.text().as_str()), (3, "a b"));
}

#[test]
fn a_plain_format_gives_no_parts() {
    let program = compile(&parse("join(\" \", \"a\", length(\"b\"))").unwrap(), &Options::default());
    assert!(!program.gives_parts());
}

#[test]
fn a_broken_text_keeps_its_parts() {
    let r = rich("\"one two\\n\" & style(\"three\", bold: true) & \" four\"");
    let lines = r.split(&["one", "two", "three four"]).unwrap();
    assert_eq!(lines.iter().map(Vec::len).collect::<Vec<_>>(), [1, 1, 2]);
    assert_eq!((lines[2][0].text.as_str(), lines[2][0].look.bold, lines[2][1].text.as_str()), ("three", Some(true), " four"));
    assert_eq!(r.split(&["another"]), None);
    // A broken word and a cut text end with a sign that is not in the text.
    let broken = r.split(&["one two", "thr-", "ee f…"]).unwrap();
    assert_eq!(broken.iter().map(|l| l.iter().map(|r| r.text.as_str()).collect::<String>()).collect::<Vec<_>>(), ["one two", "thr-", "ee f…"]);
    assert_eq!(r.split(&["one two", "thr-", "four"]), None);
    let umlauts = Rich::plain("ä ö");
    assert_eq!(umlauts.split(&["ä", "ö"]).unwrap()[1][0].text, "ö");
}
