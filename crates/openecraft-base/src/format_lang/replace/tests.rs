use super::*;
use crate::format_lang::{compile, evaluate, parse, Options, Resolve, ResolveError, Step, DEFAULT_BUDGET};
use std::collections::BTreeMap;

#[derive(Default)]
struct Tables {
    tables: BTreeMap<String, Vec<(String, String)>>,
    asked: Vec<(String, String)>,
}

impl Resolve for Tables {
    fn path(&mut self, _: &[Step]) -> Result<Value, ResolveError> {
        Err(ResolveError::Unknown)
    }

    fn replacement(&mut self, table: &str, key: &str) -> Result<Option<String>, ResolveError> {
        self.asked.push((table.to_string(), key.to_string()));
        let t = self.tables.get(table).ok_or(ResolveError::Unknown)?;
        Ok(t.iter().find(|(k, _)| k == key).map(|(_, v)| v.clone()))
    }
}

fn colours() -> Tables {
    let mut t = Tables::default();
    t.tables.insert("colours".into(), vec![("PE".into(), "green-yellow".into()), ("N".into(), "blue".into())]);
    t
}

fn value(source: &str, resolve: &mut Tables) -> Value {
    evaluate(&parse(source).unwrap(), resolve, &Options::default()).value
}

#[test]
fn a_local_table_wins_without_asking_the_model() {
    let mut t = colours();
    assert_eq!(value("replace(\"PE\", [[\"PE\", \"gn\"]], \"colours\")", &mut t), Value::Text("gn".into()));
    assert!(t.asked.is_empty());
}

#[test]
fn a_local_table_falls_back_to_the_named_table_of_the_model() {
    let mut t = colours();
    assert_eq!(value("replace(\"N\", [[\"PE\", \"gn\"]], \"colours\")", &mut t), Value::Text("blue".into()));
    assert_eq!(t.asked, [("colours".to_string(), "N".to_string())]);
    // A key the model lacks stays as it is.
    assert_eq!(value("replace(\"L1\", [[\"PE\", \"gn\"]], \"colours\")", &mut t), Value::Text("L1".into()));
}

#[test]
fn a_value_no_table_has_passes_through_unchanged() {
    let mut t = colours();
    assert_eq!(value("replace(5, [[1, \"one\"]])", &mut t), Value::Num(5.0));
    assert_eq!(value("replace(5, \"colours\")", &mut t), Value::Num(5.0));
}

#[test]
fn a_table_nobody_has_is_an_error_value() {
    let mut t = colours();
    assert!(matches!(value("replace(\"N\", \"none\")", &mut t), Value::Error(m) if m.contains("No replacement table none")));
    assert!(matches!(value("replace(\"N\", [[\"x\", \"y\"]], \"none\")", &mut t), Value::Error(m) if m.contains("No replacement table none")));
}

#[test]
fn a_message_of_the_model_is_the_error() {
    struct Failing;
    impl Resolve for Failing {
        fn path(&mut self, _: &[Step]) -> Result<Value, ResolveError> {
            Err(ResolveError::Unknown)
        }
        fn replacement(&mut self, _: &str, _: &str) -> Result<Option<String>, ResolveError> {
            Err(ResolveError::Message("cycle".into()))
        }
    }
    let out = evaluate(&parse("replace(\"a\", \"t\")").unwrap(), &mut Failing, &Options::default());
    assert_eq!(out.value, Value::Error("cycle".into()));
}

#[test]
fn a_blank_value_is_blank_and_asks_nothing() {
    let mut t = colours();
    assert_eq!(value("replace(empty, \"colours\")", &mut t), Value::Empty);
    assert!(t.asked.is_empty());
}

#[test]
fn the_program_gives_what_the_tree_gives() {
    for source in ["replace(\"PE\", \"colours\")", "replace(\"x\", [[\"x\", \"y\"]])", "replace(\"L\", [[\"x\", \"y\"]], \"colours\")", "replace(1, \"colours\")"] {
        let options = Options::default();
        let tree = evaluate(&parse(source).unwrap(), &mut colours(), &options);
        let program = compile(&parse(source).unwrap(), &options).run(&mut colours(), DEFAULT_BUDGET);
        assert_eq!(tree, program, "{source}");
    }
}

#[test]
fn a_call_is_never_folded() {
    // A program that folded it would not ask the model.
    let options = Options::default();
    let mut t = colours();
    let out = compile(&parse("replace(1, \"colours\")").unwrap(), &options).run(&mut t, DEFAULT_BUDGET);
    assert_eq!(out.value, Value::Num(1.0));
    assert_eq!(t.asked.len(), 1);
}

#[test]
fn the_tables_a_format_names_are_listed_once_in_the_order_of_the_text() {
    let tree = parse("join(\" \", replace(a, \"colours\"), replace(b, [[1, 2]], \"sizes\"), replace(c, \"colours\"), replace(d, name), replace(e, [[1, 2]]))").unwrap();
    assert_eq!(replacement_tables(&tree), ["colours", "sizes"]);
    assert!(replacement_tables(&parse("1 + 1").unwrap()).is_empty());
    assert_eq!(replacement_tables(&parse("let x = replace(a, \"t1\")\nreplace(x, \"t2\")").unwrap()), ["t1", "t2"]);
}
