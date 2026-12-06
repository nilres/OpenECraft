use super::*;
use crate::format_lang::print;
use crate::format_lang::tests::cases;

fn tree(text: &str) -> Expr {
    parse(text).unwrap_or_else(|e| panic!("{text}: {e:?}"))
}

fn kinds(e: &Elements) -> Vec<ElementKind> {
    e.items().iter().map(|e| e.kind).collect()
}

/// The suite cases that parse, with their elements.
fn suite() -> Vec<(String, String, Elements)> {
    let out: Vec<_> = cases().into_iter().filter_map(|c| Elements::of(&c.format).ok().map(|e| (c.title, c.format, e))).collect();
    assert!(out.len() >= 100, "{} cases", out.len());
    out
}

#[test]
fn every_suite_format_opens_and_gives_its_text_back() {
    for (title, src, mut e) in suite() {
        assert_eq!(e.text(), src, "{title}");
        // Each element set to its own text is spliced back in place.
        for i in 0..e.lets().len() {
            let (name, text) = (e.lets()[i].name.clone(), e.lets()[i].text.clone());
            e.set_let(i, &name, &text).unwrap_or_else(|err| panic!("{title}: {err:?}"));
        }
        for i in 0..e.items().len() {
            let text = e.items()[i].text.clone();
            e.set(i, &text).unwrap_or_else(|err| panic!("{title}: {err:?}"));
        }
        assert_eq!(e.text(), src, "{title}: set to their own texts");
    }
}

#[test]
fn each_element_set_to_its_printed_tree_keeps_the_tree() {
    for (title, src, mut e) in suite() {
        for i in 0..e.lets().len() {
            let name = e.lets()[i].name.clone();
            let printed = print(&tree(&e.lets()[i].text));
            e.set_let(i, &name, &printed).unwrap_or_else(|err| panic!("{title}: {printed}: {err:?}"));
        }
        for i in 0..e.items().len() {
            let printed = print(&tree(&e.items()[i].text));
            e.set(i, &printed).unwrap_or_else(|err| panic!("{title}: {printed}: {err:?}"));
        }
        assert_eq!(tree(&e.text()), tree(&src), "{title}: {}", e.text());
    }
}

#[test]
fn moving_and_removing_elements_round_trips() {
    for (title, src, e) in suite() {
        for list in [List::Lets, List::Items] {
            let len = if list == List::Lets { e.lets().len() } else { e.items().len() };
            // The separator of a join stays first.
            let first = usize::from(list == List::Items && e.form() == Form::Join);
            if len > first + 1 {
                let mut m = e.clone();
                // A variable may not move below a use of it; a refused move changes nothing.
                match m.move_to(list, first, len - 1) {
                    Ok(()) => m.move_to(list, len - 1, first).unwrap_or_else(|err| panic!("{title}: {err:?}")),
                    Err(_) => assert_eq!(list, List::Lets, "{title}"),
                }
                assert_eq!(m.text(), src, "{title}: moved and back");
            }
        }
        let mut m = e.clone();
        let at = usize::from(e.form() == Form::Join);
        if m.items().len() > at + 1 {
            let text = m.items()[at].text.clone();
            m.remove(List::Items, at).unwrap_or_else(|err| panic!("{title}: {err:?}"));
            m.insert(at, &text).unwrap_or_else(|err| panic!("{title}: {err:?}"));
            assert_eq!(m.text(), src, "{title}: removed and inserted");
        } else {
            m.insert(1, "x").unwrap_or_else(|err| panic!("{title}: {err:?}"));
            m.remove(List::Items, 1).unwrap_or_else(|err| panic!("{title}: {err:?}"));
        }
        assert_eq!(tree(&m.text()), tree(&src), "{title}: removed and inserted: {}", m.text());
        if let Some(l) = e.lets().first() {
            let mut m = e.clone();
            let (name, text) = (l.name.clone(), l.text.clone());
            // A variable still in use cannot go.
            if m.remove(List::Lets, 0).is_ok() {
                m.insert_let(0, &name, &text).unwrap_or_else(|err| panic!("{title}: {err:?}"));
            }
            assert_eq!(tree(&m.text()), tree(&src), "{title}: let removed and inserted: {}", m.text());
        }
    }
}

#[test]
fn a_comment_on_an_untouched_let_survives_an_item_edit() {
    let src = "-- head\nlet a = 1 -- one\nlet b = 2\na & b -- tail\n";
    let mut e = Elements::of(src).unwrap();
    e.set(1, "\"x\"").unwrap();
    assert_eq!(e.text(), "-- head\nlet a = 1 -- one\nlet b = 2\na & \"x\" -- tail\n");
    e.set_let(1, "c", "3").unwrap();
    assert_eq!(e.text(), "-- head\nlet a = 1 -- one\nlet c = 3\na & \"x\" -- tail\n");
}

#[test]
fn a_loose_expression_set_into_a_chain_is_wrapped() {
    let mut e = Elements::of("a & b & c").unwrap();
    e.set(1, "x or y").unwrap();
    assert_eq!(e.text(), "a & (x or y) & c");
    e.set(2, "d & e").unwrap();
    assert_eq!(e.text(), "a & (x or y) & (d & e)");
    e.set(2, "(d & e)").unwrap();
    assert_eq!(e.text(), "a & (x or y) & (d & e)");
    let mut e = Elements::of("a or b").unwrap();
    e.insert(1, "c").unwrap();
    assert_eq!(e.text(), "(a or b) & c");
}

#[test]
fn set_refuses_a_syntax_error_a_let_and_a_bad_name() {
    let mut e = Elements::of("let a = 1\na & b").unwrap();
    assert!(e.set(0, "a +").is_err());
    assert!(e.set(0, "let x = 1\nx").is_err());
    assert!(e.set_let(0, "if", "1").is_err());
    assert!(e.set_let(0, "a b", "1").is_err());
    assert_eq!(e.text(), "let a = 1\na & b");
    // A braced block is one expression.
    e.set(0, "{ let x = 1\nx }").unwrap();
}

#[test]
fn a_value_that_would_run_into_the_result_leaves_no_result() {
    // `let a = f\n(2)` reads `f(2)`: the parser's own error, and nothing changes.
    let mut e = Elements::of("let a = 1\n(2)").unwrap();
    let err = e.set_let(0, "a", "f").unwrap_err();
    assert_eq!(err, parse("let a = f\n(2)").unwrap_err());
    assert_eq!(e.text(), "let a = 1\n(2)");
}

#[test]
fn each_kind_is_classified() {
    let e = Elements::of("let v = 1\na.b & \"t\" & round(x) & if c { 1 } else { 2 } & match x { _ => 1 } & if(c, 1, 2) & 1 + 2").unwrap();
    assert_eq!(e.lets()[0].kind, ElementKind::Variable);
    assert_eq!(e.form(), Form::Concat);
    use ElementKind::*;
    assert_eq!(kinds(&e), [Path, Text, Function, Condition, Condition, Condition, Expression]);
    let e = Elements::of("join(\" \", a, \"t\", sep(\"-\"))").unwrap();
    assert_eq!(e.form(), Form::Join);
    assert_eq!(kinds(&e), [Separator, Path, Text, Separator]);
    // The first argument is the separator whatever it is.
    let e = Elements::of("join(s, a)").unwrap();
    assert_eq!(kinds(&e), [Separator, Path]);
}

#[test]
fn a_single_part_and_an_insert_make_a_chain_and_back() {
    let mut e = Elements::of("a").unwrap();
    assert_eq!(e.form(), Form::Single);
    assert!(e.remove(List::Items, 0).is_err());
    e.insert(1, "b").unwrap();
    assert_eq!((e.form(), e.text()), (Form::Concat, "a & b".to_string()));
    e.remove(List::Items, 0).unwrap();
    assert_eq!((e.form(), e.text()), (Form::Single, "b".to_string()));
}

#[test]
fn a_join_with_a_named_argument_or_no_argument_and_anything_in_brackets_is_a_single_part() {
    assert_eq!(Elements::of("join(\" \", a, b, skip: 1)").map(|e| e.form()), Ok(Form::Single));
    assert_eq!(Elements::of("join()").map(|e| e.items().len()), Ok(1));
    assert_eq!(Elements::of("(join(\" \", a, b))").map(|e| e.form()), Ok(Form::Single));
    assert_eq!(Elements::of("{ join(\" \", a, b) }").map(|e| e.form()), Ok(Form::Single));
    assert_eq!(Elements::of("(a & b)").map(|e| e.form()), Ok(Form::Single));
    let e = Elements::of("(a & b) & c").unwrap();
    assert_eq!(e.items().iter().map(|e| e.text.as_str()).collect::<Vec<_>>(), ["(a & b)", "c"]);
    let e = Elements::of("{ let x = 1\nx }").unwrap();
    assert!(e.lets().is_empty());
}

#[test]
fn moved_lets_are_printed_anew() {
    let mut e = Elements::of("let a = 1\nlet b = 2 -- two\nb").unwrap();
    e.move_to(List::Lets, 1, 0).unwrap();
    assert_eq!(e.text(), "let b = 2\nlet a = 1\nb");
    e.insert_let(2, "c", "3").unwrap();
    assert_eq!(e.text(), "let b = 2\nlet a = 1\nlet c = 3\nb");
}

#[test]
fn removing_and_inserting_keeps_the_comments_of_the_other_elements() {
    let src = "-- head\nlet a = 1 -- one\nlet b = 2 -- two\nlet c = 3\n\n-- the label\na & b";
    let mut e = Elements::of(src).unwrap();
    e.remove(List::Lets, 2).unwrap();
    assert_eq!(e.text(), "-- head\nlet a = 1 -- one\nlet b = 2 -- two\n\n-- the label\na & b");
    e.insert_let(2, "c", "3").unwrap();
    assert_eq!(e.text(), "-- head\nlet a = 1 -- one\nlet b = 2 -- two\nlet c = 3\n\n-- the label\na & b");
    let mut e = Elements::of("join(\", \",\n  a, -- first\n  b, -- second\n  c)").unwrap();
    e.remove(List::Items, 2).unwrap();
    assert_eq!(e.text(), "join(\", \",\n  a, -- first\n  c)");
    e.insert(2, "x").unwrap();
    assert_eq!(e.text(), "join(\", \",\n  a, -- first\n  x, c)");
    let mut e = Elements::of("a -- first\n & b -- second\n & c").unwrap();
    e.remove(List::Items, 2).unwrap();
    assert_eq!(e.text(), "a -- first\n & b -- second\n");
}

#[test]
fn removing_the_last_part_keeps_the_comment_of_the_part_before() {
    let mut e = Elements::of("join(\", \",\n  a,\n  b, -- second\n  c)").unwrap();
    e.remove(List::Items, 3).unwrap();
    assert_eq!(e.text(), "join(\", \",\n  a,\n  b -- second\n)");
    let mut e = Elements::of("a & b -- second\n & c").unwrap();
    e.remove(List::Items, 2).unwrap();
    e.insert(2, "x").unwrap();
    assert_eq!(e.text(), "a & b & x -- second\n");
    // A comment on a line of its own before the part goes with it.
    let mut e = Elements::of("a & b &\n-- about c\nc").unwrap();
    e.remove(List::Items, 2).unwrap();
    assert_eq!(e.text(), "a & b");
}

#[test]
fn a_renamed_variable_keeps_the_text_of_its_line() {
    let src = "let  a  = -- volts\n  rated_voltage\nlet b = 1\nb";
    let mut e = Elements::of(src).unwrap();
    e.set_let(0, "c", "rated_voltage").unwrap();
    assert_eq!(e.text(), "let  c  = -- volts\n  rated_voltage\nlet b = 1\nb");
    e.set_let(0, "a", "rated_voltage").unwrap();
    assert_eq!(e.text(), src);
}

#[test]
fn moving_an_element_back_gives_the_text_back() {
    let src = "let a = 1 -- one\nlet b = 2\na -- first\n & b -- second\n & c";
    let mut e = Elements::of(src).unwrap();
    e.move_to(List::Items, 0, 1).unwrap();
    e.move_to(List::Items, 1, 0).unwrap();
    e.move_to(List::Lets, 0, 1).unwrap();
    e.move_to(List::Lets, 1, 0).unwrap();
    e.insert(1, "x").unwrap();
    e.remove(List::Items, 1).unwrap();
    assert_eq!(e.text(), src);
}

#[test]
fn moved_lets_keep_the_text_before_the_result() {
    let mut e = Elements::of("let a = 1\nlet b = 2\n\n-- the label\na & b").unwrap();
    e.move_to(List::Lets, 1, 0).unwrap();
    assert_eq!(e.text(), "let b = 2\nlet a = 1\n\n-- the label\na & b");
}

#[test]
fn an_edit_that_changes_what_a_name_stands_for_is_refused() {
    let src = "let a = rated_voltage\nlet b = a & \" V\"\nb";
    let mut e = Elements::of(src).unwrap();
    assert!(e.move_to(List::Lets, 1, 0).is_err());
    assert!(e.insert_let(0, "x", "b").is_err());
    assert!(e.set_let(0, "a", "b").is_err());
    assert!(e.remove(List::Lets, 0).is_err());
    assert!(e.insert_let(0, "rated_voltage", "1").is_err());
    assert_eq!(e.text(), src);
    // A use of a property with the name of a later variable may stay as it was.
    let mut e = Elements::of("let a = a & \"x\"\na").unwrap();
    e.set(0, "a & \"y\"").unwrap();
}

#[test]
fn the_separator_of_a_join_stays_first() {
    let mut e = Elements::of("let s = \" \"\njoin(s, a, b)").unwrap();
    assert_eq!(kinds(&e), [ElementKind::Separator, ElementKind::Path, ElementKind::Path]);
    assert!(e.remove(List::Items, 0).is_err());
    assert!(e.move_to(List::Items, 0, 1).is_err());
    assert!(e.move_to(List::Items, 2, 0).is_err());
    assert!(e.insert(0, "x").is_err());
    e.move_to(List::Items, 2, 1).unwrap();
    assert_eq!(e.text(), "let s = \" \"\njoin(s, b, a)");
}

#[test]
fn bad_places_and_names_are_errors() {
    let mut e = Elements::of("a").unwrap();
    assert!(e.set(1, "b").is_err());
    assert!(e.set_let(0, "x", "b").is_err());
    assert!(e.insert(2, "b").is_err());
    assert!(e.insert_let(1, "x", "b").is_err());
    assert!(e.remove(List::Lets, 0).is_err());
    assert!(e.move_to(List::Items, 0, 3).is_err());
    let blank = e.insert_let(0, "  ", "1").unwrap_err();
    assert!(!blank.message.starts_with(' '), "{}", blank.message);
    // A comment before a let does not hide it.
    assert!(e.set(0, "-- note\nlet x = 1\nx").is_err());
}

#[test]
fn a_comment_at_the_end_of_an_element_ends_its_line() {
    let mut e = Elements::of("a & b").unwrap();
    e.set(0, "x -- note").unwrap();
    assert_eq!(tree(&e.text()), tree("x & b"));
}

#[test]
fn names_read_in_filters_and_at_the_elements_of_a_set_count_as_reads() {
    let mut e = Elements::of("let k = \"PE\"\ncount(connection_points[kind = k])").unwrap();
    assert!(e.remove(List::Lets, 0).is_err());
    assert!(e.set_let(0, "k2", "\"PE\"").is_err());
    let mut e = Elements::of("count(connection_points[kind = \"PE\"])").unwrap();
    assert!(e.insert_let(0, "kind", "\"X\"").is_err());
    let mut e = Elements::of("let k = 2\njoin(\", \", map(device_functions, name & k))").unwrap();
    assert!(e.remove(List::Lets, 0).is_err());
    assert!(e.insert_let(0, "name", "1").is_err());
}

#[test]
fn a_name_another_variable_has_is_refused() {
    let mut e = Elements::of("let a = 1\nlet b = a * 2\nb").unwrap();
    assert!(e.insert_let(1, "a", "5").is_err());
    assert!(e.set_let(1, "a", "5").is_err());
    let mut e = Elements::of("let a = 1\na & \"x\"").unwrap();
    assert!(e.insert_let(1, "a", "5").is_err());
    // A text that already shadows a variable keeps what each use reads.
    let mut e = Elements::of("let a = 1\nlet b = a\nlet a = 5\na & b").unwrap();
    assert!(e.move_to(List::Lets, 2, 0).is_err());
    assert!(e.remove(List::Lets, 2).is_err());
    assert!(e.move_to(List::Lets, 0, 1).is_err());
}
