//! Numbering dialogs: device tags (format, start, scope, preview) and pages; the settings of the
//! tags new devices get.

use crate::session::Session;
use openecraft_api::Plugins;
use openecraft_core::allocation::{DeviceTags, PasteTags, TagFormat};
use openecraft_core::engine::{FieldValue, Op, Origin, TypedOp};
use openecraft_core::geom::P;
use openecraft_core::macros::Macro;
use openecraft_core::model::Project;
use openecraft_core::ops::Clip;
use openecraft_core::numbering::{self, DeviceNumbering, PageNumbering};
use openecraft_core::structure::{self, page_name::PageNameError};
use openecraft_i18n::{tr, tr_fmt};
use serde_json::json;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Default)]
pub struct NumberingUi {
    pub show_devices: bool,
    pub show_pages: bool,
    pub devices: DeviceNumbering,
    pub pages: PageNumbering,
    /// Only the pages chosen in the page navigator.
    pub chosen_pages: bool,
    /// Only the current page instead of the whole project.
    pub current_page: bool,
    /// Letters filter as typed (`K, Q`).
    pub letters: String,
    /// The settings of new device tags as edited.
    pub tags: Option<TagsDraft>,
    /// The paste waiting for the answer which tags its devices get.
    pub paste: Option<PasteQuestion>,
}

/// What waits for the answer to the question.
#[derive(Clone, Debug)]
pub enum Asked {
    Clip { clip: Box<Clip>, at: P },
    /// A macro with its values; `listed`: from the Macros pane, else from the insert center.
    Macro { m: Box<Macro>, values: BTreeMap<String, String>, listed: bool },
    /// Multiple copy of items, each copy a distance (mm) further.
    Copies { items: BTreeSet<u64>, count: usize, by: (f32, f32) },
}

/// The question at a paste (roadmap F25.8): what is pasted where, and the answer as chosen so far.
#[derive(Clone, Debug)]
pub struct PasteQuestion {
    pub what: Asked,
    /// The id of the page as it was when the paste was asked for.
    pub page: u64,
    pub tags: PasteTags,
    /// The project takes the answer for every paste and does not ask again.
    pub always: bool,
}

impl PasteQuestion {
    /// The question on the page at row `page`, with the choice of the project first.
    pub fn new(prj: &Project, page: usize, what: Asked) -> PasteQuestion {
        PasteQuestion { what, page: prj.pages[page].id, tags: prj.device_tags.paste, always: false }
    }

    /// The choices and buttons: true pastes, false cancels.
    pub fn ui(&mut self, ui: &mut egui::Ui) -> Option<bool> {
        for tags in PasteTags::ALL {
            ui.radio_value(&mut self.tags, tags, super::engineering::paste_tags_name(tags));
        }
        ui.checkbox(&mut self.always, tr("Always paste this way in this project")).on_hover_text(tr("Device tags… switches the question on again."));
        ui.horizontal(|ui| {
            let paste = ui.button(match self.what {
                Asked::Clip { .. } => tr("Paste"),
                Asked::Macro { .. } => tr("Insert"),
                Asked::Copies { .. } => tr("Copy"),
            });
            // Enter pastes.
            if ui.memory(|m| m.focused().is_none()) {
                paste.request_focus();
            }
            let cancel = ui.button(tr("Cancel"));
            if paste.clicked() { Some(true) } else { cancel.clicked().then_some(false) }
        })
        .inner
    }
}

/// The project pastes with `tags` from now on and does not ask again: one undo step of its own.
pub fn always_paste(session: &mut Session, tags: PasteTags) -> Result<(), String> {
    let before = session.prj.device_tags.clone();
    let after = DeviceTags { paste: tags, paste_ask: false, ..before.clone() };
    let op = TypedOp::set_field(FieldValue::device_tags(before), FieldValue::device_tags(after));
    session.edit_ops(Origin::Editor, "device_tags", vec![Op::Typed(op)]).map(|_| ()).map_err(|e| e.to_string())
}

/// The settings of new device tags being edited: a format being typed may not be readable yet, so the draft is
/// written to the project only when it is.
#[derive(Clone, Debug, PartialEq)]
pub struct TagsDraft {
    pub draft: DeviceTags,
    /// The project's settings the draft was last equal to: when they change (undo), the draft follows.
    pub synced: DeviceTags,
    /// Identifying letters and format of a letter to add.
    pub letter: String,
    pub letter_format: String,
}

impl TagsDraft {
    /// The draft of the project's settings `now`, kept while they did not change.
    pub fn follow(draft: Option<TagsDraft>, now: &DeviceTags) -> TagsDraft {
        match draft {
            Some(d) if d.synced == *now => d,
            Some(d) => TagsDraft { draft: now.clone(), synced: now.clone(), ..d },
            None => TagsDraft { draft: now.clone(), synced: now.clone(), letter: String::new(), letter_format: String::new() },
        }
    }
}

/// What a device of the letter `K` gets by `format` on page 3 in column 4, row B, counted first: `-K03.4B` for
/// `letter & pad_digits(page, 2) & "." & column & row`; the reason when the format cannot be read.
pub fn tag_example(format: &str) -> Result<String, String> {
    let filled = TagFormat::parse(format)?.fill("K", "3", "4", "B");
    Ok(match filled.counter {
        Some((digits, after)) => format!("-{}{:0digits$}{after}", filled.head, 1),
        None => format!("-{}", filled.head),
    })
}

/// Writes the settings of new device tags `after` as an edit open until the gesture ends (one undo step); settings
/// that cannot be read are refused with the reason.
pub fn open_device_tags(session: &mut Session, after: DeviceTags) -> Result<(), String> {
    if after == session.prj.device_tags {
        return Ok(());
    }
    after.check()?;
    // Made from the project's own field: the op fits.
    let op = TypedOp::set_field(FieldValue::device_tags(session.prj.device_tags.clone()), FieldValue::device_tags(after));
    session.apply_ops(vec![Op::Typed(op)]).map_err(|e| e.to_string())
}

/// The name the commands find the page at row `i` by (its full name). A row the project no longer has is an error, so is
/// a page whose name the commands would read as another page or as none: blank, with a comma (they split lists at
/// it), untrimmed, or shared with another page. Then the page has to be renamed first.
pub fn page_name(prj: &Project, i: usize) -> Result<String, String> {
    let page = prj.pages.get(i).ok_or_else(|| tr_fmt!("No page {}", i + 1))?;
    let name = prj.page_full_name(page);
    if name.trim().is_empty() || name.contains(',') || structure::find_page(prj, &name) != Ok(Some(i)) {
        return Err(tr_fmt!("Page {} cannot be told apart by its name, rename it first", i + 1));
    }
    Ok(name)
}

fn page_names(session: &Session, rows: &[usize]) -> Result<Vec<String>, String> {
    rows.iter().map(|&i| page_name(&session.prj, i)).collect()
}

/// The numbering as the command applies it: a blank format is the default one. The preview of the dialog uses this
/// too, so that it lists the tags the command gives.
pub fn effective(opts: &DeviceNumbering) -> DeviceNumbering {
    let mut opts = opts.clone();
    if opts.format.trim().is_empty() {
        opts.format = DeviceNumbering::default().format;
    }
    opts
}

/// Numbers the device tags as `opts` says by the command `renumber_devices` of the devices plugin, as one undo step
/// after an edit still open; with the plugin switched off, or when the command refuses (a placeholder it does not
/// know), nothing changes. Gives how many tags changed.
pub fn number_devices(session: &mut Session, plugins: &Plugins, opts: &DeviceNumbering) -> Result<usize, String> {
    let pages = page_names(session, &opts.pages)?;
    let opts = effective(opts);
    let mut args = json!({ "format": opts.format, "start": opts.start, "step": opts.step, "letters": opts.letters.join(","), "terminals": !opts.skip_terminals, "only_open": opts.only_open, "untagged": opts.untagged, "keep_plc": opts.keep_plc, "rows": opts.by_rows });
    if !pages.is_empty() {
        args["pages"] = pages.join(",").into();
    }
    let answer = super::plugins_ui::run_named(session, plugins, "renumber_devices", args)?;
    Ok(answer["renamed"].as_array().map_or(0, Vec::len))
}

/// What the preview of the page numbering shows.
pub struct PagePlan {
    /// The pages that get a new name or were given one by hand, in their order.
    pub rows: Vec<(usize, String)>,
    /// [`numbering::page_clashes`]
    pub clashes: Vec<(usize, usize)>,
    /// [`numbering::name_errors`]
    pub errors: Vec<(usize, PageNameError)>,
    /// How many pages get a new name.
    pub renamed: usize,
}

impl PagePlan {
    pub fn new(prj: &Project, opts: &PageNumbering) -> PagePlan {
        let plan = numbering::plan_pages(prj, opts);
        let renamed = plan.len();
        let mut rows: BTreeMap<usize, String> = plan.into_iter().collect();
        for (i, page) in prj.pages.iter().enumerate().filter(|_| !opts.names.is_empty()) {
            // As typed, with the blanks: it is edited in the row.
            if opts.corrected(prj, i).is_some() {
                rows.insert(i, opts.names[&page.id].clone());
            }
        }
        PagePlan { rows: rows.into_iter().collect(), clashes: numbering::page_clashes(prj, opts), errors: numbering::name_errors(prj, opts), renamed }
    }

    /// Something changes and every page gets a name of its own.
    pub fn is_ready(&self) -> bool {
        self.renamed > 0 && self.clashes.is_empty() && self.errors.is_empty()
    }
}

/// The new names of the pages beside the old ones, each to be corrected (into [`PageNumbering::names`]); those another
/// page has then too, and those that are no page names, in red with the reason.
pub fn page_plan(ui: &mut egui::Ui, prj: &Project, plan: &PagePlan, opts: &mut PageNumbering) {
    if plan.rows.is_empty() {
        return;
    }
    let red = ui.visuals().error_fg_color;
    let clashes = plan.clashes.len();
    if clashes > 0 {
        ui.colored_label(red, if clashes == 1 { tr("1 page would get a name another page has. Correct its name or choose another start, step or all pages.").to_string() } else { tr_fmt!("{} pages would get a name another page has. Correct their names or choose another start, step or all pages.", clashes) });
    }
    if !opts.names.is_empty() && ui.button(tr("Discard the corrected names")).clicked() {
        opts.names.clear();
    }
    let row = ui.spacing().interact_size.y;
    egui::ScrollArea::vertical().id_salt("page_plan").max_height(260.0).show_rows(ui, row, plan.rows.len(), |ui, rows| {
        for (i, name) in &plan.rows[rows] {
            let page = &prj.pages[*i];
            let clash = plan.clashes.iter().find(|(c, _)| c == i).map(|(_, other)| tr_fmt!("Page {} has this name then too", prj.page_full_name(&prj.pages[*other])));
            let wrong = plan.errors.iter().find(|(c, _)| c == i).map(|(_, e)| e.message()).or(clash);
            ui.horizontal(|ui| {
                ui.monospace(format!("{} ›", prj.page_full_name(page)));
                let mut text = name.clone();
                let mut edit = egui::TextEdit::singleline(&mut text).id_salt(("page_plan_name", page.id)).desired_width(90.0);
                if wrong.is_some() {
                    edit = edit.text_color(red);
                }
                let field = ui.add(edit);
                if field.changed() {
                    opts.names.insert(page.id, text);
                }
                match wrong {
                    Some(reason) => {
                        ui.colored_label(red, &reason).on_hover_text(&page.description);
                        field.on_hover_text(reason);
                    }
                    None => {
                        ui.label(&page.description);
                    }
                }
            });
        }
    });
}

/// What happens to the sub-pages, as one choice.
pub fn subpage_choice(ui: &mut egui::Ui, opts: &mut PageNumbering) {
    let title = |(keep, count): (bool, bool)| match (keep, count) {
        (true, false) => tr("Keep them with the page before (3.a, 3.1)"),
        (true, true) => tr("Count them from 1 for every page"),
        (false, _) => tr("Turn them into pages"),
    };
    let mut now = (opts.subpages, opts.subpages && opts.count_subpages);
    egui::ComboBox::from_id_salt("subpage_numbering").width(260.0).selected_text(title(now)).show_ui(ui, |ui| {
        for choice in [(true, false), (true, true), (false, false)] {
            ui.selectable_value(&mut now, choice, title(choice));
        }
    });
    (opts.subpages, opts.count_subpages) = now;
}

/// How pages are counted: start, step, sub-pages, distances and text.
pub fn count_fields(ui: &mut egui::Ui, opts: &mut PageNumbering) {
    egui::Grid::new("pagenum").num_columns(2).show(ui, |ui| {
        ui.label(tr("Start at"));
        ui.add(egui::DragValue::new(&mut opts.start).range(0..=100_000).clamp_existing_to_range(false));
        ui.end_row();
        ui.label(tr("Step"));
        ui.add_enabled(!opts.keep_interval, egui::DragValue::new(&mut opts.step).range(1..=1000).clamp_existing_to_range(false));
        ui.end_row();
        ui.label(tr("Sub-pages"));
        subpage_choice(ui, opts);
        ui.end_row();
    });
    ui.checkbox(&mut opts.keep_interval, tr("Keep the distances between the numbers")).on_hover_text(tr("Pages 1, 2, 3 and 8 from 2 become 2, 3, 4 and 9"));
    ui.checkbox(&mut opts.keep_text, tr("Keep the text around the numbers")).on_hover_text(tr("E12b becomes E5b; a page without a number keeps its name"));
}

/// Numbers the pages as `opts` says by the command `renumber_pages` of the pages plugin, as one undo step after an
/// edit still open. Gives how many pages got a new name.
pub fn number_pages(session: &mut Session, plugins: &Plugins, opts: &PageNumbering) -> Result<usize, String> {
    let pages = page_names(session, &opts.pages)?;
    let mut args = json!({ "start": opts.start, "step": opts.step, "per_structure": opts.per_structure, "subpages": opts.subpages, "count_subpages": opts.count_subpages, "keep_interval": opts.keep_interval, "keep_text": opts.keep_text, "sections": opts.sections });
    if !pages.is_empty() {
        args["pages"] = pages.join(",").into();
    }
    if !opts.names.is_empty() {
        let prj = &session.prj;
        let names = (0..prj.pages.len()).filter_map(|i| Some((i, opts.corrected(prj, i)?)));
        args["names"] = names.map(|(i, name)| Ok((page_name(prj, i)?, name.into()))).collect::<Result<serde_json::Map<_, _>, String>>()?.into();
    }
    let answer = super::plugins_ui::run_named(session, plugins, "renumber_pages", args)?;
    Ok(answer["renamed"].as_u64().unwrap_or(0) as usize)
}
