use openecraft_analysis::{builtin_analysis, checks};
use openecraft_core::model::PageKind;
use openecraft_core::sample::demo_project;

#[test]
fn the_check_names_a_drilling_page_without_its_enclosure() {
    let mut prj = demo_project();
    let at = {
        let n = prj.pages.len();
        openecraft_core::ops::add_page(&mut prj, PageKind::Drilling(9_999_999), n)
    };
    let an = builtin_analysis(&prj);
    let issues = checks::run_builtin(&prj, &an);
    assert!(issues.iter().any(|i| i.target.map(|t| t.0) == Some(at)), "{issues:?}");
}
