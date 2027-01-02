//! The automatic function text and the step that follows the signal.
use openecraft_core::block_format::{self, evaluate_text};
use openecraft_core::geom::p;
use openecraft_core::model::{Project, SymbolInst, Wire};
use openecraft_core::properties::{self, get, set, set_project_default, Object, AUTOMATIC_TEXT, AUTOMATIC_TEXT_FORMAT};
use openecraft_core::symbols::Func;

const SIGNAL: &str = "first(map(connection_points.signal_target, coalesce(function.function_text, device.tag)))";

fn station() -> Project {
    openecraft_core::sample::example("pump_station").unwrap()
}

fn point(prj: &Project, address: &str) -> Object {
    Object::Function(prj.pages.iter().flat_map(|p| p.symbols.iter()).find(|s| s.label == address).unwrap().id)
}

fn text(prj: &Project, obj: &Object, source: &str) -> String {
    let c = evaluate_text(prj, obj, source).unwrap();
    assert!(!matches!(c.value, openecraft_core::format_lang::Value::Error(_)), "{source}: {:?}", c.value);
    c.value.text()
}

#[test]
fn the_text_entered_wins_over_the_format_and_comes_back_when_it_is_cleared() {
    let mut prj = station();
    let i0 = point(&prj, "I0.0");
    let entered = get(&prj, &i0, "function.function_text");
    assert!(!entered.is_empty());
    assert_eq!(get(&prj, &i0, AUTOMATIC_TEXT), entered);
    set_project_default(&mut prj, AUTOMATIC_TEXT_FORMAT, "\"Point \" & plc.address").unwrap();
    assert_eq!(get(&prj, &i0, AUTOMATIC_TEXT), entered);
    set(&mut prj, &i0, "function.function_text", "").unwrap();
    assert_eq!(get(&prj, &i0, AUTOMATIC_TEXT), "Point I0.0");
    // One function has a format of its own, and none at all is the path function text.
    set(&mut prj, &i0, AUTOMATIC_TEXT_FORMAT, "upper(plc.address) & \"!\"").unwrap();
    assert_eq!(get(&prj, &i0, AUTOMATIC_TEXT), "I0.0!");
    set(&mut prj, &i0, AUTOMATIC_TEXT_FORMAT, "").unwrap();
    set_project_default(&mut prj, AUTOMATIC_TEXT_FORMAT, "").unwrap();
    let (page, s) = properties::find_symbol(&prj, match i0 { Object::Function(id) => id, _ => unreachable!() }).unwrap();
    assert_eq!(get(&prj, &i0, AUTOMATIC_TEXT), properties::shown_function_text(&prj, page, s));
    assert!(set(&mut prj, &i0, AUTOMATIC_TEXT, "x").is_err(), "it is computed");
}

#[test]
fn a_text_is_not_entered_on_a_released_page() {
    let mut prj = station();
    let Object::Function(id) = point(&prj, "I0.0") else { unreachable!() };
    set(&mut prj, &Object::Function(id), "function.function_text", "").unwrap();
    set_project_default(&mut prj, AUTOMATIC_TEXT_FORMAT, "\"Point \" & plc.address").unwrap();
    let page = prj.pages.iter().position(|p| p.symbols.iter().any(|s| s.id == id)).unwrap();
    prj.pages[page].locked = true;
    assert!(properties::enter_automatic_texts(&mut prj, &[id]).is_err(), "asked for by its id");
    assert!(!properties::enter_automatic_texts(&mut prj, &[]).unwrap().contains(&id), "all: those that can be changed");
    prj.pages[page].locked = false;
    assert_eq!(properties::enter_automatic_texts(&mut prj, &[id]).unwrap(), [id]);
}

#[test]
fn a_text_that_is_no_format_is_refused_and_one_that_reads_itself_says_so() {
    let mut prj = station();
    let i0 = point(&prj, "I0.0");
    assert!(set(&mut prj, &i0, AUTOMATIC_TEXT_FORMAT, "join(").is_err());
    assert!(set_project_default(&mut prj, AUTOMATIC_TEXT_FORMAT, "a +").is_err());
    set(&mut prj, &i0, "function.function_text", "").unwrap();
    set(&mut prj, &i0, AUTOMATIC_TEXT_FORMAT, "function.automatic_text & \"x\"").unwrap();
    // The reader of itself ends, with the message at the property.
    assert!(get(&prj, &i0, AUTOMATIC_TEXT).contains("#ERR"));
    set(&mut prj, &i0, AUTOMATIC_TEXT_FORMAT, "error(\"no text\")").unwrap();
    assert_eq!(get(&prj, &i0, AUTOMATIC_TEXT), "#ERR");
    assert_eq!(block_format::error(&prj, &i0, AUTOMATIC_TEXT).as_deref(), Some("no text"));
}

/// A device point, a terminal, an interruption point and on another page its counterpart, the same
/// terminal strip and a lamp: `-A9:1` leads through all of them to `-P9`.
fn chained() -> (Project, u64, u64) {
    let mut prj = station();
    let pages: Vec<usize> = (0..prj.pages.len()).filter(|i| prj.analysed(&prj.pages[*i])).take(2).collect();
    let table = prj.symbol_table();
    let key = |prj: &Project, want: &dyn Fn(Func) -> bool, pins: usize| {
        prj.pages.iter().flat_map(|p| p.symbols.iter()).map(|s| s.sym.clone()).find(|k| table.get(k).is_some_and(|d| want(d.func) && d.pins.len() >= pins)).expect("a symbol of the kind")
    };
    let (terminal, stop) = (key(&prj, &|f| f == Func::Terminal, 2), key(&prj, &|f| f == Func::Plc, 1));
    let lamp = key(&prj, &|f| matches!(f, Func::Main { .. }), 2);
    let add = |prj: &mut Project, page: usize, sym: &str, tag: &str, label: &str, x: f32| {
        let id = prj.new_id();
        prj.pages[page].symbols.push(SymbolInst { id, sym: sym.into(), tag: tag.into(), label: label.into(), pos: p(x, 1000.0), ..Default::default() });
        id
    };
    let (a, t, i1) = (add(&mut prj, pages[0], &stop, "-A9", "I9.9", 1000.0), add(&mut prj, pages[0], &terminal, "-X9", "7", 1100.0), add(&mut prj, pages[0], "intr", "", "SIG9", 1200.0));
    let (i2, l) = (add(&mut prj, pages[1], "intr", "", "SIG9", 1000.0), add(&mut prj, pages[1], &lamp, "-P9", "", 1100.0));
    let at = |prj: &Project, page: usize, id: u64, pin: usize| {
        let s = prj.pages[page].symbols.iter().find(|s| s.id == id).unwrap();
        prj.symbol(&s.sym).unwrap().pin_world(pin, s.pos, s.rot, s.mirror)
    };
    let other = table.get(&terminal).unwrap().bridges.first().map(|&(x, y)| (x, y)).expect("a terminal joins its points");
    for (page, from, to) in [(pages[0], (a, 0), (t, other.0)), (pages[0], (t, other.1), (i1, 0)), (pages[1], (i2, 0), (l, 0))] {
        let (id, a, b) = (prj.new_id(), at(&prj, page, from.0, from.1), at(&prj, page, to.0, to.1));
        prj.pages[page].wires.push(Wire { id, a, b, ..Default::default() });
    }
    (prj, a, l)
}

#[test]
fn the_signal_is_followed_through_terminals_and_interruption_points_to_another_page() {
    let (mut prj, a, l) = chained();
    let (a, lamp) = (Object::Function(a), Object::Function(l));
    assert_eq!(text(&prj, &a, "connection_points.target.device.tag"), "-X9");
    assert_eq!(text(&prj, &a, "connection_points.signal_target.device.tag"), "-P9");
    assert_eq!(text(&prj, &lamp, "connection_points[1].signal_target.device.tag"), "-A9");
    set(&mut prj, &lamp, "function.function_text", "Fault lamp").unwrap();
    set_project_default(&mut prj, AUTOMATIC_TEXT_FORMAT, SIGNAL).unwrap();
    assert_eq!(get(&prj, &a, AUTOMATIC_TEXT), "Fault lamp");
    let kept = properties::keep_device_symbols(&prj);
    assert_eq!(get(&prj, &a, AUTOMATIC_TEXT), "Fault lamp", "the same with the symbols kept");
    drop(kept);
    // Entered, it stays when the lamp gets another text.
    let Object::Function(id) = a else { unreachable!() };
    assert_eq!(properties::enter_automatic_texts(&mut prj, &[id]).unwrap(), [id]);
    set(&mut prj, &lamp, "function.function_text", "Other").unwrap();
    assert_eq!(get(&prj, &a, "function.function_text"), "Fault lamp");
    assert_eq!(properties::enter_automatic_texts(&mut prj, &[id]).unwrap(), Vec::<u64>::new());
}

/// The points of a busbar need no designations for the signal to reach what hangs at the others.
#[test]
fn the_signal_is_followed_through_a_busbar() {
    let mut k = openecraft_core::testkit::Kit::new();
    let (relay, fed) = (k.sym("coil", 60.0, 40.0, "-K1", ""), k.sym("busbar_point_2", 60.0, 80.0, "-W1", ""));
    let (off, lamp) = (k.sym("busbar_point", 120.0, 80.0, "-W1", ""), k.sym("lamp", 120.0, 120.0, "-P1", ""));
    k.wire_at((relay, 1), (fed, 0));
    k.wire_at((off, 0), (lamp, 0));
    assert_eq!(text(&k.prj, &Object::Function(relay), "connection_points[2].signal_target.device.tag"), "-P1");
}
