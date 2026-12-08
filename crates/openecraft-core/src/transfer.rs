//! Copying pages and objects from one project into another (dragging them between
//! the windows of two projects). The copies get new ids of the target and are drawn
//! in the target's standard: symbols, parts, plot frames, title blocks, report schemes
//! and layers are looked up in the target by their key, and the target's own
//! definitions are never replaced. Only a definition the target lacks is copied from
//! the source with the objects that use it. The source is not changed.
//!
//! Pages keep their content (terminal designations, fixed wire numbers; the others are
//! given again by the target's numbering): a device, terminal strip, plug or cable whose
//! tag the target uses already gets a new tag on all copied pages at once. Objects are
//! pasted as by the clipboard.

use openecraft_i18n::{tr, tr_fmt};
use crate::geom::P;
use crate::model::*;
use crate::ops::{self, Clip};
use crate::subproject::tags_of;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Component, Path, PathBuf};

/// What a copy added to the target. The definitions are those the target lacked and
/// that came from the source with the objects that use them.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Copied {
    /// The new pages, in their order.
    pub pages: Vec<u64>,
    /// The new objects on them, or on the target page.
    pub objects: BTreeSet<u64>,
    /// Keys of the symbols that came along.
    pub symbols: Vec<String>,
    /// Numbers of the parts that came along.
    pub parts: Vec<String>,
    /// Names of the plot frames that came along.
    pub frames: Vec<String>,
    /// Names of the title blocks that came along.
    pub title_blocks: Vec<String>,
    /// Names of the report schemes that came along.
    pub schemes: Vec<String>,
    /// Names of the layers that came along.
    pub layers: Vec<String>,
    /// Names of the project options that came along with content of the pages.
    pub options: Vec<String>,
    /// Device and cable tags of copied pages that the target used, with the tags the
    /// copies got; also the PLC stations whose name the target used for another one.
    pub renamed: Vec<(String, String)>,
    /// Files of reference drawings that lost their link: relative to a project folder
    /// that is not known.
    pub unlinked: Vec<String>,
}

impl Copied {
    /// How many definitions were copied because the target lacked them.
    pub fn definitions(&self) -> usize {
        self.symbols.len() + self.parts.len() + self.frames.len() + self.title_blocks.len() + self.schemes.len() + self.layers.len() + self.options.len()
    }
}

/// Whether pages of this kind can be copied into another project: not those that show
/// objects of their own project (panel layout, buildings).
pub fn copies(kind: PageKind) -> bool {
    !matches!(kind, PageKind::Mounting(_) | PageKind::Drilling(_) | PageKind::Model(_) | PageKind::InstallationPlan(_))
}

/// The objects `sel` of page `page_i` of `from` as a clip for `to`: with the data of
/// their devices, cables, parts and strips (property rows as text values), and with the
/// symbol definitions only that `to` cannot draw from its own library.
pub fn clip_for(from: &Project, page_i: usize, sel: &BTreeSet<u64>, to: &Project) -> Clip {
    let mut clip = ops::copy(&from.pages[page_i], sel);
    clip.include_project_data(from);
    clip.symbol_defs.retain(|d| to.symbol(&d.key).is_none());
    clip
}

/// Copies the layers of `from` named in `used` that `to` lacks.
fn copy_layers<'a>(from: &Project, to: &mut Project, used: impl Iterator<Item = &'a String>, copied: &mut Copied) {
    for name in used.filter(|n| !n.is_empty()) {
        if to.layers.iter().any(|l| &l.name == name) {
            continue;
        }
        if let Some(layer) = from.layers.iter().find(|l| &l.name == name) {
            to.layers.push(layer.clone());
            copied.layers.push(name.clone());
        }
    }
}

/// The layers the items of a clip are on, placed property texts too.
fn clip_layers(clip: &Clip) -> impl Iterator<Item = &String> {
    clip.texts.iter().map(|t| &t.layer)
        .chain(clip.shapes.iter().map(|s| &s.layer))
        .chain(clip.dimensions.iter().map(|d| &d.layer))
        .chain(clip.images.iter().map(|i| &i.layer))
        .chain(clip.symbols.iter().flat_map(|s| s.props.iter().map(|p| &p.text.layer)))
}

/// The layers the items of a page are on, placed property texts too.
fn page_layers(pg: &Page) -> impl Iterator<Item = &String> {
    let g = pg.graphics();
    pg.texts.iter().map(|t| &t.layer)
        .chain(g.shapes().iter().map(|s| &s.layer))
        .chain(g.dimensions().iter().map(|d| &d.layer))
        .chain(g.images().iter().map(|i| &i.layer))
        .chain(pg.symbols.iter().flat_map(|s| s.props.iter().map(|p| &p.text.layer)))
}

/// Copies the title block `name` of `from` when `to` has none of that name.
fn copy_title_block(from: &Project, to: &mut Project, name: &str, copied: &mut Copied) {
    if name.is_empty() || crate::forms::names(to).iter().any(|n| n == name) {
        return;
    }
    if let Some(form) = from.forms.title_blocks.iter().find(|f| f.name == name) {
        to.forms.title_blocks.push(form.clone());
        copied.title_blocks.push(name.to_string());
    }
}

/// Copies the plot frame, title block and report scheme a page names when `to` has
/// none of that name; with the name of its own `to` draws the page in its own. A report
/// scheme is one of the page's report kind.
fn copy_page_forms(from: &Project, to: &mut Project, page: &Page, copied: &mut Copied) {
    if !page.frame.is_empty() && !crate::frame::names(to).contains(&page.frame) {
        if let Some(frame) = from.forms.frames.iter().find(|f| f.name == page.frame) {
            to.forms.frames.push(frame.clone());
            copied.frames.push(frame.name.clone());
            copy_title_block(from, to, &frame.title_block, copied);
        }
    }
    copy_title_block(from, to, &page.title_block, copied);
    let scheme = page.report.as_ref().map(|r| r.scheme.as_str()).unwrap_or_default();
    if let (PageKind::Report(kind), false) = (page.kind, scheme.is_empty()) {
        let of = |s: &&crate::model::forms::ReportScheme| s.kind == kind && s.name == scheme;
        if !to.forms.schemes.iter().any(|s| of(&s)) {
            if let Some(s) = from.forms.schemes.iter().find(of) {
                to.forms.schemes.push(s.clone());
                copied.schemes.push(s.name.clone());
            }
        }
    }
}

/// Copies the symbols the pages use and the parts `parts` that `to` lacks from `from`.
fn copy_library(from: &Project, to: &mut Project, pages: &[Page], parts: &BTreeSet<String>, copied: &mut Copied) {
    let keys: BTreeSet<&str> = pages.iter().flat_map(|p| p.symbols.iter()).map(|s| crate::symlib::scale_of(&s.sym).0).collect();
    for key in keys {
        if to.symbol(key).is_some() {
            continue;
        }
        if let Some(def) = from.symbols.iter().find(|s| s.key == key) {
            to.symbols.push(def.clone());
            copied.symbols.push(key.to_string());
        }
    }
    for number in parts {
        if to.parts.iter().any(|p| &p.number == number) {
            continue;
        }
        if let Some(part) = from.parts.iter().find(|p| &p.number == number) {
            to.parts.push(part.clone());
            copied.parts.push(number.clone());
        }
    }
}

/// A path of a reference drawing relative to the folder of its project.
fn relative(path: &str) -> bool {
    !path.is_empty() && !Path::new(path).is_absolute() && !path.starts_with(['/', '\\']) && path.get(1..2) != Some(":")
}

/// `path` with its `.` and `..` resolved by name.
fn plain_path(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for c in path.components() {
        match c {
            Component::CurDir => {}
            Component::ParentDir if matches!(out.components().next_back(), Some(Component::Normal(_))) => {
                out.pop();
            }
            c => out.push(c),
        }
    }
    out
}

/// The folders the reference drawings of the source and of the target are relative to
/// (`ref_drawing::base_folder` of their files): `None` for a project without a folder.
#[derive(Clone, Copy, Debug, Default)]
pub struct Folders<'a> {
    pub from: Option<&'a Path>,
    pub to: Option<&'a Path>,
}

/// The path a reference drawing of the source keeps in the target: a relative one
/// rebased onto the target's folder, `None` when one of the folders is not known.
fn rebased(path: &str, folders: Folders) -> Option<String> {
    if !relative(path) {
        return Some(path.to_string());
    }
    let file = plain_path(&folders.from?.join(path));
    Some(crate::ref_drawing::stored_path(&file, Some(folders.to?)))
}

/// The source with the chosen pages only, the device and cable tags `to` uses renamed
/// on all of them at once (one rename against the target's tags of before the copy), and
/// the property rows of the pages and their objects as text values.
fn staged(from: &Project, pages: &[usize], to: &Project, copied: &mut Copied) -> Project {
    let mut stage = from.without_pages();
    stage.pages = pages.iter().map(|&i| from.pages[i].clone()).collect();
    let tags = tags_of(&stage.pages);
    // A device with nothing but rows has no entry of its own.
    for t in &tags {
        if !stage.devices.contains_key(t) && stage.device_id(t).is_some_and(|id| stage.property_rows.has_object(id)) {
            stage.devices.insert(t.clone(), Default::default());
        }
    }
    let used = |prj: &Project| -> BTreeSet<String> {
        prj.all_tags().into_iter().chain(prj.unplaced_tags().map(String::from))
            .chain(prj.cables.iter().map(|c| c.tag.clone())).chain(prj.harnesses.iter().map(|h| h.tag.clone())).collect()
    };
    let taken = used(to);
    // The stage still holds the devices and cables of the source's other pages: a new
    // tag must name none of them, or the copy would take their data.
    let mut reserved: BTreeSet<String> = tags.iter().chain(&taken).cloned().chain(used(from)).collect();
    for tag in tags.iter().filter(|t| taken.contains(*t)) {
        let dt = crate::structure::Dt::parse(tag);
        let letter = crate::structure::letters_of(&dt.name).unwrap_or_else(|| "X".into());
        let new = to.next_tag_reserved(&dt.structure(), &letter, &reserved);
        reserved.insert(new.clone());
        ops::rename_device(&mut stage, tag, &new);
        copied.renamed.push((tag.clone(), new));
    }
    stage.pages = crate::properties::pages_with_rows(&stage).into_owned();
    stage.devices = crate::properties::devices_with_rows(&stage).into_owned();
    stage.cables = crate::properties::cables_with_rows(&stage).into_owned();
    stage
}

/// The name the page `page` copied to position `at` of `to` gets: its number within its
/// section (`local`) in the section it comes into, or the next free one there (with page
/// numbers per designation: among the pages of its designation).
fn page_name(to: &Project, at: usize, local: &str, page: &Page) -> String {
    let section = crate::sections::section_at(to, at);
    let name = format!("{}{local}", crate::sections::prefix(to, section));
    if local.is_empty() || crate::sections::name_taken(to, &name, page) {
        crate::sections::next_page_name_like(to, section, page)
    } else {
        name
    }
}

/// A name of a PLC station that `to` has none of: `name` with a number.
fn free_station_name(to: &Project, name: &str) -> String {
    (2..).map(|n| format!("{name} {n}")).find(|n| !to.plc.stations.iter().any(|s| &s.name == n)).unwrap_or_default()
}

/// Copies the device, strip, plug, PLC card and cable data of the staged pages into `to`;
/// returns the numbers of the parts they name. A PLC card's station comes along when
/// the target has none of its name; when the target's station of that name is another
/// one, under a free name, so that the card does not join a station of the target.
fn copy_device_data(stage: &Project, to: &mut Project, copied: &mut Copied) -> BTreeSet<String> {
    let tags = tags_of(&stage.pages);
    let mut parts = BTreeSet::new();
    let mut stations: BTreeMap<String, String> = BTreeMap::new();
    for t in &tags {
        if let Some(d) = stage.devices.get(t) {
            parts.extend(d.parts.iter().map(|p| p.number.clone()));
            to.devices.insert(t.clone(), d.clone());
        }
        if let Some(s) = stage.strips.get(t) {
            to.strips.insert(t.clone(), s.clone());
        }
        if let Some(p) = stage.plugs.get(t) {
            to.plugs.insert(t.clone(), p.clone());
        }
        if let Some(card) = stage.plc_cards.get(t) {
            let mut card = card.clone();
            if let Some(station) = stage.plc.stations.iter().find(|s| !card.station.is_empty() && s.name == card.station) {
                if let Some(name) = stations.get(&station.name) {
                    card.station = name.clone();
                } else {
                    let name = match to.plc.stations.iter().find(|s| s.name == station.name) {
                        None => {
                            to.plc.stations.push(station.clone());
                            station.name.clone()
                        }
                        Some(same) if same == station => station.name.clone(),
                        Some(_) => {
                            let name = free_station_name(to, &station.name);
                            to.plc.stations.push(crate::model::plc_hw::Station { name: name.clone(), ..station.clone() });
                            copied.renamed.push((station.name.clone(), name.clone()));
                            name
                        }
                    };
                    stations.insert(station.name.clone(), name.clone());
                    card.station = name;
                }
            }
            to.plc_cards.insert(t.clone(), card);
        }
    }
    for c in stage.cables.iter().filter(|c| tags.contains(&c.tag)) {
        if !c.part.is_empty() {
            parts.insert(c.part.clone());
        }
        let id = to.new_id();
        to.cables.push(Cable { id, ..c.clone() });
    }
    parts
}

/// Copies the pages `pages` (ids) of `from` into `to`, inserted at position `at`
/// (clamped) in their order. Pages of the panel layout and of buildings are refused:
/// they show objects of their project. The folders of both projects are not known: a
/// reference drawing linked relative to the source's folder loses its link.
pub fn copy_pages(from: &Project, pages: &[u64], to: &mut Project, at: usize) -> Result<Copied, String> {
    copy_pages_between(from, pages, to, at, Folders::default())
}

/// Content of project options on the pages and items `ids`: refused while an option of
/// the source hides some of it, or when the target has the option of that name switched
/// off (the copies would be shown while the option's other content is not).
fn check_options(from: &Project, ids: &BTreeSet<u64>, to: &Project) -> Result<(), String> {
    if let Some(o) = from.model_options.parked_on(ids).first() {
        return Err(tr_fmt!("Activate option {} first: it hides content of these pages", o));
    }
    for o in from.model_options.options.iter().filter(|o| o.members.iter().any(|id| ids.contains(id))) {
        if to.model_options.get(&o.name).is_some_and(|t| !t.active) {
            return Err(tr_fmt!("Activate option {} in the target project first", o.name));
        }
    }
    Ok(())
}

/// The options of `from` take the copies (`new`: old id to new id) of their members
/// along: into the target's option of that name, or into a copy of the option.
fn copy_options(from: &Project, to: &mut Project, new: &BTreeMap<u64, u64>, copied: &mut Copied) {
    for o in &from.model_options.options {
        let members: BTreeSet<u64> = o.members.iter().filter_map(|id| new.get(id)).copied().collect();
        if members.is_empty() {
            continue;
        }
        match to.model_options.options.iter_mut().find(|t| t.name == o.name) {
            Some(t) => t.members.extend(members),
            None => {
                // A condition on configurator options the target lacks would fail there.
                let condition = if o.condition.trim().is_empty() || to.configuration.holds(&o.condition).is_ok() { o.condition.clone() } else { String::new() };
                to.model_options.options.push(crate::options::ModelOption { members, parked: Vec::new(), condition, ..o.clone() });
                copied.options.push(o.name.clone());
            }
        }
    }
}

/// [`copy_pages`] between projects whose folders are known: a reference drawing linked
/// relative to the source's folder is linked relative to the target's.
pub fn copy_pages_between(from: &Project, pages: &[u64], to: &mut Project, at: usize, folders: Folders) -> Result<Copied, String> {
    if pages.is_empty() {
        return Err(tr("Choose the pages to copy").into());
    }
    let mut chosen = Vec::new();
    for id in pages {
        let i = from.pages.iter().position(|p| p.id == *id).ok_or_else(|| tr_fmt!("No page with id {}", id))?;
        if !copies(from.pages[i].kind) {
            return Err(tr_fmt!("Page {}: pages of the panel layout and of buildings stay in their project", from.pages[i].name));
        }
        chosen.push(i);
    }
    let ids: BTreeSet<u64> = chosen.iter().flat_map(|&i| std::iter::once(from.pages[i].id).chain(crate::options::item_ids(&from.pages[i]))).collect();
    check_options(from, &ids, to)?;
    let mut copied = Copied::default();
    let stage = staged(from, &chosen, to, &mut copied);
    let parts = copy_device_data(&stage, to, &mut copied);
    copy_library(&stage, to, &stage.pages, &parts, &mut copied);
    let mut at = at.min(to.pages.len());
    // The new ids of each copied page by the old ones (a page chosen twice is copied twice).
    let mut new = BTreeMap::new();
    for (pg, &i) in stage.pages.iter().zip(&chosen) {
        copy_page_forms(&stage, to, pg, &mut copied);
        copy_layers(&stage, to, page_layers(pg), &mut copied);
        let mut page = pg.clone();
        new.clear();
        let mut renew = |id: &mut u64| {
            let n = to.new_id();
            new.insert(*id, n);
            *id = n;
        };
        renew(&mut page.id);
        crate::options::item_ids_mut(&mut page, renew);
        page.name = page_name(to, at, crate::sections::local_name(from, i), &page);
        // The boxes of window macros and the open line ends name the items by their old ids.
        page.macro_boxes.clear();
        page.moved_lines.clear();
        page.locked = false;
        page.generated = false;
        for w in page.wires.iter_mut().filter(|w| !w.number_fixed) {
            w.number.clear();
        }
        // A path relative to the source's folder would name another file in the target's.
        for r in page.graphics_mut().ref_drawings_mut() {
            match rebased(&r.path, folders) {
                Some(path) => r.path = path,
                None => copied.unlinked.push(std::mem::take(&mut r.path)),
            }
        }
        // A report block of the source is no block of the target.
        if let Some(r) = &mut page.report {
            r.block.clear();
        }
        copied.pages.push(page.id);
        copied.objects.extend(crate::options::item_ids(&page));
        at = ops::insert_page(to, at, page) + 1;
        copy_options(from, to, &new, &mut copied);
    }
    to.move_values_to_rows();
    to.sync_device_ids();
    Ok(copied)
}

/// Copies the objects `sel` of page `page` (id) of `from` onto page `target` (id) of
/// `to`, their top left corner at `at` (`None`: where they were), as a paste: device
/// tags taken in the target get new numbers. The target page must be a drawing page
/// that is not released.
pub fn copy_objects(from: &Project, page: u64, sel: &BTreeSet<u64>, to: &mut Project, target: u64, at: Option<P>) -> Result<Copied, String> {
    let i = from.pages.iter().position(|p| p.id == page).ok_or_else(|| tr_fmt!("No page with id {}", page))?;
    let k = to.pages.iter().position(|p| p.id == target).ok_or_else(|| tr_fmt!("No page with id {}", target))?;
    if to.pages[k].locked {
        return Err(tr_fmt!("Page {} is released: it cannot be changed", to.pages[k].name));
    }
    if !to.pages[k].kind.is_drawing() {
        return Err(tr_fmt!("Objects are copied onto a schematic, overview or graphics page only; page {} is none of them", to.pages[k].name));
    }
    let clip = clip_for(from, i, sel, to);
    if clip.is_empty() {
        return Err(tr("Choose the objects to copy").into());
    }
    let mut copied = Copied::default();
    copy_layers(from, to, clip_layers(&clip), &mut copied);
    let parts: BTreeSet<String> = to.parts.iter().map(|p| p.number.clone()).collect();
    copied.symbols.extend(clip.symbol_defs.iter().map(|d| d.key.clone()));
    copied.objects = ops::paste(to, k, &clip, at.unwrap_or_else(|| clip.bounds().min));
    copied.parts.extend(to.parts.iter().filter(|p| !parts.contains(&p.number)).map(|p| p.number.clone()));
    to.move_values_to_rows();
    Ok(copied)
}

#[cfg(test)]
mod tests;
