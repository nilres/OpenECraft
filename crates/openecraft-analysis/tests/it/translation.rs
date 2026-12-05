use openecraft_core::translation::*;
use openecraft_core::sample::demo_project;

use std::collections::BTreeMap;

#[test]
fn dictionary_is_collected_and_cleaned() {
    let mut prj = demo_project();
    let lines = source_lines(&prj);
    assert!(lines.contains("Power supply conveyor motor"), "{lines:?}");
    assert_eq!(collect(&mut prj), lines.len());
    assert_eq!(collect(&mut prj), 0);
    prj.languages.targets.push("de".into());
    assert_eq!(missing(&prj, "de").len(), lines.len());
    assert!(missing(&prj, "en").is_empty());
    set(&mut prj, "Power supply conveyor motor", "de", "Einspeisung Förderbandmotor");
    assert_eq!(missing(&prj, "de").len(), lines.len() - 1);
    set(&mut prj, "Power supply conveyor motor", "de", "");
    assert_eq!(missing(&prj, "de").len(), lines.len());
    prj.languages.dictionary.insert("old text".into(), BTreeMap::new());
    assert_eq!(remove_unused(&mut prj), 1);
    let an = openecraft_analysis::checked_analysis(&prj);
    assert!(an.issues.iter().any(|i| i.message().contains("not translated into Deutsch")));
}
