//! Cross reference settings: format, structure, interruption points, contact images.

use openecraft_i18n::tr;
use openecraft_core::model::{ContactImageForm, ContactImagePlace, InterruptionMode, XrefPage, XrefStructure};

pub fn structure_title(s: XrefStructure) -> &'static str {
    match s {
        XrefStructure::Different => tr("When it differs from the page"),
        XrefStructure::Always => tr("Always"),
        XrefStructure::Never => tr("Never"),
    }
}

pub fn page_title(p: XrefPage) -> &'static str {
    match p {
        XrefPage::Full => tr("Full page name"),
        XrefPage::LocalInSection => tr("Number within the section if the target is in the same section"),
    }
}

pub fn interruption_title(m: InterruptionMode) -> &'static str {
    match m {
        InterruptionMode::All => tr("All other points of the name"),
        InterruptionMode::Star => tr("Star: the first point refers to all, the others to it"),
        InterruptionMode::Pairs => tr("Pairs in schematic order (1-2, 3-4 …)"),
        InterruptionMode::Chain => tr("Chain: outgoing points to the next page, incoming points to the previous one"),
    }
}

pub fn contact_image_place_title(p: ContactImagePlace) -> &'static str {
    match p {
        ContactImagePlace::Symbol => tr("Below the symbol"),
        ContactImagePlace::PageBottom => tr("At the bottom of the page"),
    }
}

pub fn contact_image_form_title(f: ContactImageForm) -> &'static str {
    match f {
        ContactImageForm::Mirror => tr("Contacts with connection points"),
        ContactImageForm::Cross => tr("Cross with cross references"),
    }
}
