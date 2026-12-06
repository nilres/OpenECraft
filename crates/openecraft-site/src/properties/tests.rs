use super::*;
use std::collections::BTreeSet;

fn english(def: &PropDef) -> Page {
    openecraft_i18n::with_lang(Lang::En, || property_page(def, Lang::En))
}

#[test]
fn every_property_has_a_folder_of_its_own() {
    let folders: BTreeSet<String> = builtin().iter().map(folder).collect();
    assert_eq!(folders.len(), builtin().len(), "two properties share a folder");
    for folder in &folders {
        let name = folder.strip_prefix("reference/").unwrap();
        assert!(is_property_folder(name) && name.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-'), "{folder}");
        assert_eq!(Langs::of(&format!("{folder}/")), Langs::Required);
    }
    assert_eq!(Langs::of(&format!("{FOLDER}/")), Langs::All);
    assert!(!is_property_folder("properties") && !is_property_folder("ip-ratings"));
}

#[test]
fn the_site_has_a_page_for_every_property_in_every_required_language() {
    let files = site();
    let paths: BTreeSet<&str> = files.iter().map(|f| f.path.as_str()).collect();
    assert_eq!(paths.len(), files.len());
    assert_eq!(files.len(), Lang::ALL.len() + builtin().len() * Lang::REQUIRED.len());
    for def in builtin() {
        for lang in Lang::REQUIRED {
            let path = format!("{}/{}", folder(def), openecraft_i18n::page::file_name(lang));
            assert!(paths.contains(path.as_str()), "{}: no page {path}", def.key);
        }
    }
    assert!(paths.contains("reference/properties/index.html") && paths.contains("reference/properties/ko.html"));
}

#[test]
fn the_overview_links_every_property_by_class_and_category() {
    let page = openecraft_i18n::with_lang(Lang::En, || overview(Lang::En));
    assert_eq!(page.folder, FOLDER);
    assert_eq!(page.main.matches("<h1").count(), 1);
    for def in builtin() {
        assert!(page.main.contains(&format!("href=\"../../{}/\"", folder(def))), "{}", def.key);
    }
    assert!(page.main.contains(&format!("The {} properties that come with OpenECraft", builtin().len())));
    assert!(page.main.contains("<h2>Device</h2>") && page.main.contains("<h3>Electrical data</h3>"));
    let german = openecraft_i18n::with_lang(Lang::De, || overview(Lang::De));
    assert!(german.main.contains("href=\"../../reference/property-device-rated-voltage/de.html\""));
    assert_ne!(german.title, page.title);
}

#[test]
fn a_property_page_tells_what_the_property_is() {
    let def = builtin().iter().find(|def| def.key == "device.rated_voltage").unwrap();
    let page = english(def);
    assert_eq!(page.folder, "reference/property-device-rated-voltage");
    assert_eq!(page.langs, Langs::Required);
    assert_eq!(page.main.matches("<h1").count(), 1);
    assert!(page.main.contains(&format!("<h1>{}</h1>", def.title())));
    assert!(page.main.contains("<dt>Key</dt><dd><code>device.rated_voltage</code></dd>"));
    assert!(page.main.contains(&format!("<dt>Property ID</dt><dd>{}</dd>", def.id.0)));
    assert!(page.main.contains("<dt>Applies to</dt><dd><a href=\"../../reference/properties/#device\">Device</a></dd>"));
    assert!(page.main.contains("<dt>Read only</dt><dd>No</dd>"));
    assert!(page.main.contains("href=\"../../reference/properties/\""));
    // A property with a selection list shows it, a computed one is read only.
    let choice = builtin().iter().find(|def| !def.choices.is_empty()).unwrap();
    assert!(english(choice).main.contains(&format!("<dt>Selection list</dt><dd>{}</dd>", escape(&choice.choices.join(", ")))));
    let computed = builtin().iter().find(|def| def.read_only).unwrap();
    assert!(english(computed).main.contains("<dt>Read only</dt><dd>Yes</dd>"));
}

#[test]
fn every_page_has_a_title_and_a_description_search_engines_show_whole() {
    let mut titles = BTreeSet::new();
    for lang in Lang::REQUIRED {
        openecraft_i18n::with_lang(lang, || {
            let pages: Vec<Page> = builtin().iter().map(|def| property_page(def, lang)).chain([overview(lang)]).collect();
            for page in pages {
                assert!(page.title.chars().count() <= 70, "{}: {}", lang.code(), page.title);
                assert!(DESCRIPTION.contains(&page.description.chars().count()), "{}: {}", lang.code(), page.description);
                assert!(titles.insert((lang.code(), page.title.clone())), "{}: {} twice", lang.code(), page.title);
            }
        });
    }
}
