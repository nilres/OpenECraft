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
use openecraft_core::numbering::{self, DeviceNumbering, PageNumbering, PlannedDevice};
use openecraft_core::structure::{self, page_name::PageNameError, Dt};
use openecraft_i18n::{tr, tr_fmt};
use serde_json::json;
use std::collections::{BTreeMap, BTreeSet};

/// The devices the device numbering covers.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DeviceScope {
    #[default]
    Project,
    /// The page shown.
    Page,
    /// The devices selected on the page shown.
    Selected,
    /// Those of [`DeviceNumbering::structure`].
    Structure,
}

#[derive(Default)]
pub struct NumberingUi {
    pub show_devices: bool,
    pub show_pages: bool,
    pub devices: DeviceNumbering,
    pub pages: PageNumbering,
    /// Only the pages chosen in the page navigator.
    pub chosen_pages: bool,
    pub scope: DeviceScope,
    /// The structure of [`DeviceScope::Structure`] as typed.
    pub structure: String,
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

/// What the preview of the device numbering shows.
#[derive(Default)]
pub struct DevicePlan {
    /// The devices that get a new tag, were given one by hand or cannot get theirs, in schematic order.
    pub rows: Vec<PlannedDevice>,
    /// How many devices get a new tag.
    pub renamed: usize,
    /// How many devices cannot get theirs.
    pub problems: usize,
    /// Why nothing is numbered: the scope names no devices.
    pub refused: Option<String>,
}

impl DevicePlan {
    /// The plan of the dialog; takes its scope over into [`NumberingUi::devices`]: the page `page` shown and the devices
    /// `selected` on it.
    pub fn new(prj: &Project, st: &mut NumberingUi, page: usize, selected: &BTreeSet<String>) -> DevicePlan {
        let opts = &mut st.devices;
        opts.pages = if st.scope == DeviceScope::Page { vec![page] } else { Vec::new() };
        opts.devices = if st.scope == DeviceScope::Selected { selected.clone() } else { BTreeSet::new() };
        opts.structure = if st.scope == DeviceScope::Structure { st.structure.trim().to_string() } else { String::new() };
        let refused = match st.scope {
            DeviceScope::Selected if selected.is_empty() => Some(tr("Select the devices to number on the page.").to_string()),
            DeviceScope::Structure => match Dt::filter(&opts.structure) {
                Ok(None) => Some(tr("Enter the structure whose devices are to be numbered.").to_string()),
                Ok(Some(_)) => None,
                Err(e) => Some(e),
            },
            _ => None,
        };
        if refused.is_some() {
            return DevicePlan { refused, ..Default::default() };
        }
        let mut rows = numbering::device_plan(prj, &effective(opts));
        rows.retain(|d| d.new != d.old || d.problem.is_some() || opts.tags.contains_key(&d.old));
        DevicePlan { renamed: rows.iter().filter(|d| d.new != d.old).count(), problems: rows.iter().filter(|d| d.problem.is_some()).count(), rows, refused: None }
    }

    /// Something changes and every device gets a tag of its own.
    pub fn is_ready(&self) -> bool {
        self.renamed > 0 && self.problems == 0
    }
}

/// The choice of the devices to number; `selected`: how many are selected on the page shown.
pub fn device_scope(ui: &mut egui::Ui, prj: &Project, st: &mut NumberingUi, selected: usize) {
    let text = |scope: DeviceScope| match scope {
        DeviceScope::Project => tr("Whole project").to_string(),
        DeviceScope::Page => tr("Only devices on the current page").to_string(),
        DeviceScope::Selected => tr_fmt!("Only the selected devices ({})", selected),
        DeviceScope::Structure => tr("Only the devices of a structure").to_string(),
    };
    ui.horizontal(|ui| {
        egui::ComboBox::from_id_salt("devscope").selected_text(text(st.scope)).width(240.0).show_ui(ui, |ui| {
            for scope in [DeviceScope::Project, DeviceScope::Page, DeviceScope::Selected, DeviceScope::Structure] {
                ui.add_enabled_ui(scope != DeviceScope::Selected || selected > 0, |ui| ui.selectable_value(&mut st.scope, scope, text(scope)));
            }
        });
        if st.scope == DeviceScope::Structure {
            ui.add(openecraft_ui::ui_kit::text_field(ui, &mut st.structure, 120.0).hint_text("=A1+C1")).on_hover_text(tr("With everything below it: =A1 takes the devices of =A1.P2 too"));
            egui::ComboBox::from_id_salt("devstructure").selected_text("…").width(30.0).show_ui(ui, |ui| {
                let nodes: BTreeSet<String> = prj.all_tags().iter().flat_map(|t| structure::steps(&Dt::parse(t).structure())).map(|s| s.structure).collect();
                for node in nodes {
                    if ui.button(&node).clicked() {
                        st.structure = node;
                    }
                }
            });
        }
    });
}

/// The new tags of the devices beside the old ones, each to be corrected (into [`DeviceNumbering::tags`]); those that
/// cannot be given in red with the reason.
pub fn device_plan(ui: &mut egui::Ui, plan: &DevicePlan, opts: &mut DeviceNumbering) {
    if let Some(reason) = &plan.refused {
        ui.label(reason);
        return;
    }
    if plan.rows.is_empty() {
        ui.label(tr("All devices are numbered already."));
        return;
    }
    let red = ui.visuals().error_fg_color;
    ui.label(if plan.renamed == 1 { tr("1 device gets a new tag").to_string() } else { tr_fmt!("{} devices get a new tag", plan.renamed) });
    if plan.problems > 0 {
        ui.colored_label(red, tr("Correct the tags in red to number the devices."));
    }
    if plan.rows.iter().any(|d| opts.tags.contains_key(&d.old)) && ui.button(tr("Discard the corrected tags")).clicked() {
        opts.tags.clear();
    }
    let row = ui.spacing().interact_size.y;
    egui::ScrollArea::vertical().id_salt("device_plan").max_height(260.0).show_rows(ui, row, plan.rows.len(), |ui, rows| {
        for d in &plan.rows[rows] {
            ui.horizontal(|ui| {
                if d.untagged.is_some() {
                    // Its new tag is not to be corrected: the corrections go by the old one.
                    ui.weak(tr("No tag"));
                    ui.monospace(format!("› {}", d.new));
                    return;
                }
                ui.monospace(format!("{} ›", d.old));
                // As typed, with the blanks: it is edited in the row.
                let mut text = opts.tags.get(&d.old).unwrap_or(&d.new).clone();
                let edit = egui::TextEdit::singleline(&mut text).id_salt(("device_plan_tag", &d.old)).font(egui::TextStyle::Monospace).desired_width(140.0);
                let field = ui.add(edit.text_color_opt(d.problem.is_some().then_some(red)));
                if field.changed() {
                    opts.tags.insert(d.old.clone(), text);
                }
                if let Some(reason) = &d.problem {
                    ui.colored_label(red, reason);
                    field.on_hover_text(reason);
                }
            });
        }
    });
}

/// Numbers the device tags as `opts` says by the command `renumber_devices` of the devices plugin, as one undo step
/// after an edit still open; with the plugin switched off, or when the command refuses (a placeholder it does not
/// know), nothing changes. Gives how many tags changed.
pub fn number_devices(session: &mut Session, plugins: &Plugins, opts: &DeviceNumbering) -> Result<usize, String> {
    let pages = page_names(session, &opts.pages)?;
    let opts = effective(opts);
    let mut args = json!({ "format": opts.format, "start": opts.start, "step": opts.step, "letters": opts.letters.join(","), "terminals": !opts.skip_terminals, "only_open": opts.only_open, "untagged": opts.untagged, "keep_plc": opts.keep_plc, "rows": opts.by_rows, "group": opts.group, "structure": opts.structure });
    if !pages.is_empty() {
        args["pages"] = pages.join(",").into();
    }
    if !opts.devices.is_empty() {
        args["devices"] = opts.devices.iter().map(String::as_str).collect::<Vec<_>>().join(",").into();
    }
    // The tags typed for devices that a changed scope no longer covers are left out: the command refuses them.
    if !opts.tags.is_empty() {
        args["tags"] = numbering::device_plan(&session.prj, &opts).into_iter().filter_map(|d| Some((d.old.clone(), opts.tags.get(&d.old)?.trim().into()))).collect::<serde_json::Map<_, _>>().into();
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
