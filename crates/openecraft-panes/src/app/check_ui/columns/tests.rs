use super::*;
use openecraft_core::issue::{Issue, Severity};

fn row(target: Option<(usize, u64)>, check: &str) -> IssueRow {
    let mut issue = Issue::plain(Severity::Warning, "Found", target);
    issue.check = check.into();
    IssueRow { issue, page: String::new(), object: String::new(), check: check.into(), category: String::new() }
}

#[test]
fn a_column_is_shown_once_and_never_none() {
    assert_eq!(shown(&[Column::X, Column::Page, Column::X]), [Column::X, Column::Page]);
    assert_eq!(shown(&[]), Column::DEFAULT);
}

#[test]
fn the_columns_say_where_the_object_is_and_what_a_wire_joins() {
    let prj = openecraft_core::sample::demo_project();
    let plugins = Plugins::new(Vec::<String>::new());
    let analysis = openecraft_analysis::builtin_analysis(&prj);
    let single = |c: &&openecraft_core::netlist::Connection| c.wires.first().is_some_and(|w| analysis.connections.iter().filter(|o| o.wires.contains(w)).count() == 1);
    let connection = analysis.connections.iter().find(single).expect("a wire of one connection");
    let (page, symbol) = prj.pages.iter().enumerate().find_map(|(i, p)| p.symbols.first().map(|s| (i, s))).expect("a symbol");
    let rows = [row(Some(connection.wires[0]), "devices"), row(Some((page, symbol.id)), "devices"), row(None, "")];
    let facts = Facts::of(&Column::ALL, &prj, &analysis, &plugins, rows.iter());
    let text = |c, i: usize| facts.text(c, &rows[i]);
    assert_eq!((text(Column::Source, 0), text(Column::Target, 0)), (pin_designation(&prj, connection.a), pin_designation(&prj, connection.b)));
    assert!(!text(Column::X, 0).is_empty());
    assert_eq!((text(Column::X, 1), text(Column::Y, 1)), (format!("{:.0}", symbol.pos.x), format!("{:.0}", symbol.pos.y)));
    assert_eq!((text(Column::Source, 1), text(Column::Origin, 1)), (String::new(), "OpenECraft".to_string()));
    assert!([Column::X, Column::Source, Column::Origin, Column::Trade].iter().all(|c| text(*c, 2).is_empty()));
    // The usual columns need no facts.
    assert!(Facts::of(&Column::DEFAULT, &prj, &analysis, &plugins, rows.iter()).text(Column::X, &rows[1]).is_empty());
}

#[test]
fn messages_are_sorted_by_the_position_as_numbers() {
    let prj = openecraft_core::sample::demo_project();
    let plugins = Plugins::new(Vec::<String>::new());
    let page = &prj.pages[0..].iter().position(|p| p.symbols.len() > 3).expect("a page with symbols");
    let rows: Vec<IssueRow> = prj.pages[*page].symbols.iter().map(|s| row(Some((*page, s.id)), "devices")).collect();
    let facts = Facts::of(&[Column::X], &prj, &Analysis::default(), &plugins, rows.iter());
    let mut sorted: Vec<&IssueRow> = rows.iter().collect();
    super::super::sort_messages(&mut sorted, (Column::X.number(), false), &facts);
    let at: Vec<i32> = sorted.iter().map(|m| facts.text(Column::X, m).parse().unwrap()).collect();
    assert!(at.is_sorted(), "{at:?}");
}
