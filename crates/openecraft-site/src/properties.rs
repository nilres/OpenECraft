//! The property catalog as pages: an overview of the built-in properties by the objects
//! they belong to and their categories ([`overview`], in every language) and a page for
//! every property with its key, permanent id, object classes, data type, unit, selection
//! list and whether it can be changed ([`property_page`], in the required languages).
//! The pages are written from `openecraft_core::properties::builtin`, so a new
//! property has its page with the next build.

use crate::frame::{attribute, escape, files, hero, shortened, File, Kind, Langs, Page, Place, DESCRIPTION};
use openecraft_core::properties::{builtin, Group, ObjectClass, PropDef};
use openecraft_i18n::{tr, tr_fmt, Lang};

/// The folder of the overview below the site.
pub const FOLDER: &str = "reference/properties";

/// What the folder of a property page starts with, beside the overview.
const PREFIX: &str = "property-";

/// The folder of a property below the site: `reference/property-device-rated-voltage`.
pub fn folder(def: &PropDef) -> String {
    let key: String = def.key.chars().map(|c| if c.is_ascii_alphanumeric() { c.to_ascii_lowercase() } else { '-' }).collect();
    format!("reference/{PREFIX}{key}")
}

/// Whether `name`, a folder below `reference/`, is the page of a property.
pub fn is_property_folder(name: &str) -> bool {
    name.starts_with(PREFIX)
}

/// The object classes a property applies to.
fn classes(def: &PropDef) -> Vec<ObjectClass> {
    if def.kinds.is_empty() {
        vec![def.class]
    } else {
        def.kinds.clone()
    }
}

fn class_names(def: &PropDef) -> String {
    classes(def).into_iter().map(ObjectClass::title).collect::<Vec<_>>().join(", ")
}

fn fact(label: &str, value: &str) -> String {
    format!("<dt>{}</dt><dd>{value}</dd>", escape(label))
}

fn link(place: Place, def: &PropDef) -> String {
    format!("<a href=\"{}\">{}</a>", place.to(&format!("{}/", folder(def))), escape(&def.title()))
}

fn actions(place: Place) -> String {
    format!(
        "<a class=\"button primary\" href=\"{}\">{}</a><a class=\"button\" data-link=\"editor\" href=\"#\">{}</a>",
        place.to("#studio"),
        escape(tr("Try the live demo")),
        escape(tr("Open the web editor"))
    )
}

/// The overview in `lang`: the properties of every object class, by category.
pub fn overview(lang: Lang) -> Page {
    let place = Place::of(FOLDER, lang);
    let count = builtin().len();
    let lead = tr_fmt!("The {} properties that come with OpenECraft, by the objects they belong to: the key, data type and unit of each, as they appear in the editor, the reports and the command line.", count);
    let mut main = hero(tr("Property catalog"), tr("Properties of projects, devices and parts"), &lead, &actions(place));
    for class in ObjectClass::ALL {
        let of_class: Vec<&PropDef> = builtin().iter().filter(|def| def.class == class).collect();
        if of_class.is_empty() {
            continue;
        }
        main.push_str(&format!("\n<section class=\"band\" id=\"{}\">\n    <h2>{}</h2>\n", attribute(class.key()), escape(class.title())));
        for group in Group::ALL {
            let in_group: Vec<&&PropDef> = of_class.iter().filter(|def| def.group == group).collect();
            if in_group.is_empty() {
                continue;
            }
            main.push_str(&format!("    <h3>{}</h3>\n    <p class=\"symbol-links\">\n", escape(group.title())));
            for def in in_group {
                main.push_str(&format!("        {}\n", link(place, def)));
            }
            main.push_str("    </p>\n");
        }
        main.push_str("</section>\n");
    }
    Page {
        folder: FOLDER.to_string(),
        title: tr("Property catalog – OpenECraft").to_string(),
        description: tr("The properties of projects, pages, devices, terminals, cables and parts of OpenECraft, the free open source electrical CAE: key, data type and unit of each.").to_string(),
        main,
        kind: Kind::Plain,
        langs: Langs::All,
    }
}

/// The page of a property in `lang`.
pub fn property_page(def: &PropDef, lang: Lang) -> Page {
    let place = Place::of(&folder(def), lang);
    let (name, key, class_list) = (def.title(), def.key.as_str(), class_names(def));
    let lead = tr_fmt!("The property {} of {} in the property catalog of OpenECraft: its key, data type and unit, and where its value comes from.", name, class_list);
    let mut main = format!(
        "<section class=\"hero page-hero\">\n    <div class=\"hero-text\">\n        <p class=\"eyebrow\"><a href=\"{}\">{}</a></p>\n        <h1>{}</h1>\n        <p class=\"lead\">{}</p>\n        <div class=\"actions\">{}</div>\n    </div>\n</section>\n",
        place.to(&format!("{FOLDER}/")),
        escape(tr("Property catalog")),
        escape(&name),
        escape(&lead),
        actions(place),
    );
    let mut facts = fact(tr("Key"), &format!("<code>{}</code>", escape(key)));
    facts.push_str(&fact(tr("Property ID"), &def.id.0.to_string()));
    let linked: Vec<String> = classes(def).into_iter().map(|class| format!("<a href=\"{}\">{}</a>", place.to(&format!("{FOLDER}/#{}", class.key())), escape(class.title()))).collect();
    facts.push_str(&fact(tr("Applies to"), &linked.join(", ")));
    facts.push_str(&fact(tr("Category"), &escape(def.group.title())));
    facts.push_str(&fact(tr("Data type"), &escape(def.ty.title())));
    if !def.unit.is_empty() {
        facts.push_str(&fact(tr("Unit"), &escape(&def.unit)));
    }
    if !def.unit_group.is_empty() {
        facts.push_str(&fact(tr("Unit group"), &escape(&def.unit_group)));
    }
    if !def.choices.is_empty() {
        facts.push_str(&fact(tr("Selection list"), &escape(&def.choices.join(", "))));
    }
    if def.indices > 0 {
        facts.push_str(&fact(tr("Number of indices"), &def.indices.to_string()));
    }
    if !def.default.is_empty() {
        facts.push_str(&fact(tr("Default value"), &escape(&def.default)));
    }
    if !def.description.is_empty() {
        facts.push_str(&fact(tr("Description"), &escape(&def.description)));
    }
    facts.push_str(&fact(tr("Read only"), &escape(if def.read_only { tr("Yes") } else { tr("No") })));
    main.push_str(&format!(
        "\n<section class=\"band\">\n    <h2>{}</h2>\n    <dl>{facts}</dl>\n    <p class=\"text\">{}</p>\n</section>\n",
        escape(tr("Data")),
        escape(tr("The value of a property is kept with its object. Without a value the property takes the default of the function definition or the data of the part, where it has one.")),
    ));
    let others: Vec<&PropDef> = builtin().iter().filter(|other| other.class == def.class && other.group == def.group && other.key != def.key).collect();
    if !others.is_empty() {
        main.push_str(&format!("\n<section class=\"band\">\n    <h2>{}</h2>\n    <p class=\"symbol-links\">\n", escape(&tr_fmt!("More properties of the category {}", def.group.title()))));
        for other in others {
            main.push_str(&format!("        {}\n", link(place, other)));
        }
        main.push_str("    </p>\n</section>\n");
    }
    Page {
        title: crate::frame::title(tr_fmt!("{} ({}) – property | OpenECraft", name, key), &format!("{} ({})", shortened(&name, 30), key)),
        description: shortened(&tr_fmt!("{} ({}): property of {} in OpenECraft, the free open source electrical CAE. Data type: {}.", name, key, class_list, def.ty.title()), DESCRIPTION.end - 1),
        folder: folder(def),
        main,
        kind: Kind::Plain,
        langs: Langs::Required,
    }
}

/// The pages of the catalog in every language they have.
pub fn site() -> Vec<File> {
    let mut out = files(Langs::All, overview);
    for def in builtin() {
        out.extend(files(Langs::Required, |lang| property_page(def, lang)));
    }
    out
}

#[cfg(test)]
mod tests;
