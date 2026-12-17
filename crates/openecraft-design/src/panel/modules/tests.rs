use super::*;

#[test]
fn an_empty_enclosure_has_no_rails() {
    let prj = Project::default();
    let e = Enclosure::default();
    assert!(fill(&prj, &e).is_empty());
}
