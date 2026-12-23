use super::*;

#[test]
fn a_script_is_read_back_as_it_is_written() {
    let text = r#"{"name":"tidy","help":"Tidies","params":[{"name":"tag","kind":"str"}],"steps":[{"command":"list_pages","result":"all"},{"command":"set_page","args":{"page":{"=":"page.name"}},"if":"page.number > 1","for_each":"all","as":"page"}]}"#;
    let script: Script = serde_json::from_str(text).unwrap();
    assert_eq!((script.command().as_str(), script.steps[0].element(), script.steps[1].element()), ("script_tidy", "item", "page"));
    assert_eq!((script.steps[1].condition.as_str(), script.steps[1].for_each.as_str()), ("page.number > 1", "all"));
    let written = serde_json::to_string(&script).unwrap();
    assert_eq!(serde_json::from_str::<Script>(&written).unwrap(), script);
    assert!(!written.contains("\"if\":\"\""), "what a step does not use is not written: {written}");
}
