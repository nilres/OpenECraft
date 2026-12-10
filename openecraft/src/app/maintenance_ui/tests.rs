use super::*;

#[test]
fn the_window_removes_only_the_kinds_ticked() {
    let opts = Opts { parts: true, structure: false, translations: true, schemes: false, unknown: false };
    let args = compress_args(&opts);
    assert_eq!(args, json!({ "dry_run": false, "parts": true, "structure": false, "translations": true, "schemes": false, "unknown": false }));
    // Every key is a parameter of the command.
    let plugins = openecraft_api::Plugins::new(Vec::<String>::new());
    let params: Vec<String> = plugins.command("compress_project").unwrap().params.iter().map(|p| p.name.to_string()).collect();
    assert!(args.as_object().unwrap().keys().all(|k| params.contains(k)), "{params:?}");
}
