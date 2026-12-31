use super::*;
use openecraft_api::Plugins;

/// The settings of the dialog give the command what the dialog lists.
#[test]
fn the_command_makes_the_functions_the_dialog_lists() {
    let plugins = Plugins::new(Vec::<String>::new());
    let mut prj = openecraft_core::sample::demo_project();
    let dialog = GenerateFunctions { designations: "113, 114, 123-144".into(), ..GenerateFunctions::new("-K1") };
    let listed = function_gen::plan(&prj, "-K1", dialog.symbol(), &dialog.designations).unwrap();
    assert_eq!(listed.len(), 4);
    let made = plugins.run(plugins.command("generate_functions").unwrap(), &mut prj, dialog.args().as_object().unwrap()).unwrap();
    assert_eq!(made["generated"], json!(listed));
}

/// Every kind the dialog offers has a symbol that can be kept unplaced and has connection points.
#[test]
fn every_function_offered_can_be_generated() {
    let prj = Project::default();
    for k in FnKind::ALL.into_iter().filter(|k| offered(*k)) {
        let sym = symbol_for(k).unwrap();
        // As many designations as any symbol divides.
        assert!(function_gen::plan(&prj, "-K1", sym, "1-840").is_ok(), "{k:?} {sym}: {:?}", function_gen::plan(&prj, "-K1", sym, "1-840"));
    }
}
