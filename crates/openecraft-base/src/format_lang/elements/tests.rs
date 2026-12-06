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
            if len > 1 {
                let mut m = e.clone();
                m.move_to(list, 0, len - 1).unwrap_or_else(|err| panic!("{title}: {err:?}"));
                m.move_to(list, len - 1, 0).unwrap_or_else(|err| panic!("{title}: {err:?}"));
                assert_eq!(tree(&m.text()), tree(&src), "{title}: moved: {}", m.text());
            }
        }
        let mut m = e.clone();
        let first = m.items()[0].text.clone();
        if m.items().len() > 1 {
            m.remove(List::Items, 0).unwrap_or_else(|err| panic!("{title}: {err:?}"));
            m.insert(0, &first).unwrap_or_else(|err| panic!("{title}: {err:?}"));
        } else {
            m.insert(1, "x").unwrap_or_else(|err| panic!("{title}: {err:?}"));
            m.remove(List::Items, 1).unwrap_or_else(|err| panic!("{title}: {err:?}"));
        }
        assert_eq!(tree(&m.text()), tree(&src), "{title}: removed and inserted: {}", m.text());
        if let Some(l) = e.lets().first() {
            let mut m = e.clone();
            let (name, text) = (l.name.clone(), l.text.clone());
            m.remove(List::Lets, 0).unwrap_or_else(|err| panic!("{title}: {err:?}"));
            m.insert_let(0, &name, &text).unwrap_or_else(|err| panic!("{title}: {err:?}"));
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
fn an_edit_that_would_run_into_the_text_after_it_is_refused() {
    let mut e = Elements::of("a & b").unwrap();
    assert!(e.set(0, "x -- note").is_err());
    assert_eq!(e.text(), "a & b");
    let mut e = Elements::of("let a = 1\n(2)").unwrap();
    assert!(e.set_let(0, "a", "f").is_err());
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
    // Moved, a text is no separator any more.
    let mut e = e;
    e.move_to(List::Items, 0, 1).unwrap();
    assert_eq!(kinds(&e), [Path, Text, Text, Separator]);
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
fn a_join_with_a_named_argument_or_in_parentheses_is_a_single_part() {
    assert_eq!(Elements::of("join(\" \", a, b, skip: 1)").map(|e| e.form()), Ok(Form::Single));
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
