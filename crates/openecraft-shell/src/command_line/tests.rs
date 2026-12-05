use super::*;

fn en(d: &Def) -> String {
    d.title.to_string()
}

#[test]
fn aliases_are_lower_case_unique_and_no_command_id() {
    let mut seen = std::collections::BTreeSet::new();
    for (a, _) in ALIASES {
        assert!(a.chars().all(|c| c.is_ascii_lowercase()), "alias {a}");
        assert!(seen.insert(*a), "alias {a} twice");
        assert!(commands::by_id(a).is_none(), "alias {a} is the id of a command");
    }
}

#[test]
fn an_alias_runs_its_command() {
    assert_eq!(best("l", en), Some(Cmd::LineTool));
    assert_eq!(best(" REC ", en), Some(Cmd::RectTool));
    assert_eq!(best("cp", en), Some(Cmd::Copy));
    assert_eq!(aliases(Cmd::Copy), ["co", "cp"]);
}

#[test]
fn every_command_runs_by_its_name() {
    for d in commands::ALL {
        assert_eq!(best(d.id, en), Some(d.cmd), "{}", d.id);
        assert_eq!(best(&d.id.replace('_', " "), en), Some(d.cmd), "{}", d.id);
    }
}

#[test]
fn prefixes_and_titles_find_commands() {
    assert_eq!(best("save_a", en), Some(Cmd::SaveAs));
    assert_eq!(best("Save as", en), Some(Cmd::SaveAs));
    assert_eq!(best("zoom in", en), Some(Cmd::ZoomIn));
    assert!(matches("rotat", en).contains(&Cmd::Rotate));
    // The translated title is matched, not only the id.
    let german = |d: &Def| if d.cmd == Cmd::Undo { "Rückgängig".to_string() } else { en(d) };
    assert_eq!(best("rückg", german), Some(Cmd::Undo));
    assert!(matches("", en).is_empty());
    assert!(matches("qqqzzz", en).is_empty());
}
