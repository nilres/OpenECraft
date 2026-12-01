use super::*;
use openecraft_core::sample::demo_project;

#[test]
fn the_page_selection_and_check_go_along() {
    let prj = demo_project();
    let p = prj.pages.iter().position(|p| !p.symbols.is_empty()).unwrap();
    let s = &prj.pages[p].symbols[0];
    let issues = vec![
        Issue::plain(Severity::Error, "Wire open", Some((p, 1))),
        Issue::plain(Severity::Info, "Hint", None),
    ];
    let text = context(&prj, Some(p), &[s.id, 424_242], Some(&issues));
    assert!(text.contains(&format!("The editor shows page {}", page_full_name(&prj.pages[p]))));
    assert!(text.contains(&format!("(id {})", s.id)));
    assert!(text.contains("other items with the ids 424242"));
    assert!(text.contains("1 errors, 0 warnings") && text.contains("Wire open") && !text.contains("Hint"));
    assert_eq!(context(&prj, None, &[], None), "");
}
