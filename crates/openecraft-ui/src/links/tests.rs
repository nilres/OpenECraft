use super::*;

#[test]
fn a_collected_file_opens_only_where_a_project_is_offered_and_a_path_never() {
    let ctx = Context::default();
    assert!(opens(&ctx, "https://example.com/a.pdf") && !opens(&ctx, "document:a.pdf"));
    open(&ctx, "document:a.pdf");
    assert!(ctx.data(|d| d.get_temp::<Asked>(id())).is_none(), "asked for nowhere");

    offer(&ctx, 0);
    for link in ["docs/a.pdf", "C:/a.exe", "file:///C:/a.exe", "//server/a.exe", "javascript:a", "document:", "documents:a", ""] {
        assert!(!opens(&ctx, link), "{link}");
        open(&ctx, link);
    }
    open(&ctx, " Document:a.pdf ");
    offer(&ctx, 7);
    open(&ctx, "document:b.pdf");
    assert_eq!(take(&ctx), [(0, "Document:a.pdf".to_string()), (7, "document:b.pdf".to_string())]);
    assert!(take(&ctx).is_empty() && opens(&ctx, "document:a.pdf"));
}

#[test]
fn a_link_of_what_belongs_to_no_project_opens_no_file_of_the_project_in_front() {
    let ctx = Context::default();
    assert!(!without_project(&ctx, || opens(&ctx, "document:a.pdf")) && !opens(&ctx, "document:a.pdf"));
    offer(&ctx, 7);
    without_project(&ctx, || {
        assert!(opens(&ctx, "https://example.com/a.pdf") && !opens(&ctx, "document:a.pdf"));
        open(&ctx, "document:a.pdf");
    });
    assert!(take(&ctx).is_empty());
    open(&ctx, "document:b.pdf");
    assert_eq!(take(&ctx), [(7, "document:b.pdf".to_string())]);
}
