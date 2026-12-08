//! Copying pages and objects from one project into another (dragging them between
//! the windows of two projects). The copies get new ids of the target and are drawn
//! in the target's standard: symbols, parts, plot frames, title blocks, report schemes
//! and layers are looked up in the target by their key, and the target's own
//! definitions are never replaced. Only a definition the target lacks is copied from
//! the source with the objects that use it. Device tags that are taken in the target
//! get new numbers, as when pasting. The source is not changed.

use openecraft_i18n::{tr, tr_fmt};
use crate::geom::P;
use crate::model::*;
use crate::ops::{self, Clip};
use std::collections::BTreeSet;

/// What a copy added to the target.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Copied {
    /// The new pages, in their order.
    pub pages: Vec<u64>,
    /// The new objects on them, or on the target page.
    pub objects: BTreeSet<u64>,
    /// Definitions the target lacked, copied from the source with the objects: keys of
    /// symbols, numbers of parts, names of plot frames, title blocks, report schemes
    /// and layers.
    pub symbols: Vec<String>,
    pub parts: Vec<String>,
    pub frames: Vec<String>,
    pub title_blocks: Vec<String>,
    pub schemes: Vec<String>,
    pub layers: Vec<String>,
}

impl Copied {
    /// How many definitions were copied because the target lacked them.
    pub fn definitions(&self) -> usize {
        self.symbols.len() + self.parts.len() + self.frames.len() + self.title_blocks.len() + self.schemes.len() + self.layers.len()
    }
}

/// The objects `sel` of page `page_i` of `from` as a clip for `to`: with the data of
/// their devices, cables, parts and strips, and with the symbol definitions only that
/// `to` cannot draw from its own library.
pub fn clip_for(from: &Project, page_i: usize, sel: &BTreeSet<u64>, to: &Project) -> Clip {
    let mut clip = ops::copy(&from.pages[page_i], sel);
    clip.include_project_data(from);
    clip.symbol_defs.retain(|d| to.symbol(&d.key).is_none());
    clip
}

/// Pastes a clip of [`clip_for`] onto page `page_i` of `to` with its top left corner at
/// `at` (`None`: where it was), noting what it added in `copied`.
fn paste(to: &mut Project, page_i: usize, clip: &Clip, at: Option<P>, copied: &mut Copied) {
    let parts: BTreeSet<String> = to.parts.iter().map(|p| p.number.clone()).collect();
    copied.symbols.extend(clip.symbol_defs.iter().map(|d| d.key.clone()));
    let new = ops::paste(to, page_i, clip, at.unwrap_or_else(|| clip.bounds().min));
    copied.objects.extend(new);
    copied.parts.extend(to.parts.iter().filter(|p| !parts.contains(&p.number)).map(|p| p.number.clone()));
}

/// Copies the layers of `from` that the items of `clip` are on and `to` lacks.
fn copy_layers(from: &Project, to: &mut Project, clip: &Clip, copied: &mut Copied) {
    let used = clip.texts.iter().map(|t| &t.layer).chain(clip.shapes.iter().map(|s| &s.layer)).chain(clip.dimensions.iter().map(|d| &d.layer)).chain(clip.images.iter().map(|i| &i.layer));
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
/// none of that name; with the name of its own `to` draws the page in its own.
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
    if !scheme.is_empty() && !to.forms.schemes.iter().any(|s| s.name == scheme) {
        if let Some(s) = from.forms.schemes.iter().find(|s| s.name == scheme) {
            to.forms.schemes.push(s.clone());
            copied.schemes.push(s.name.clone());
        }
    }
}

/// The page that comes into `to`: the settings of `page` without its objects (they come
/// by a paste), under a new id, with a name of its own in `to`, not released.
fn empty_copy(to: &mut Project, page: &Page, at: usize) -> Page {
    let mut pg = page.clone();
    pg.id = to.new_id();
    if to.pages.iter().any(|p| p.name == pg.name) {
        pg.name = ops::next_page_name(to, at);
    }
    pg.symbols.clear();
    pg.wires.clear();
    pg.texts.clear();
    pg.graphics_mut().shapes_mut().clear();
    pg.graphics_mut().dimensions_mut().clear();
    pg.graphics_mut().images_mut().clear();
    pg.conn_defs.clear();
    pg.cable_defs.clear();
    pg.junctions.clear();
    pg.structure_boxes.clear();
    // The boxes of window macros and the open line ends name the items by their old ids.
    pg.macro_boxes.clear();
    pg.moved_lines.clear();
    pg.locked = false;
    pg.generated = false;
    for r in pg.graphics_mut().ref_drawings_mut() {
        r.id = to.new_id();
    }
    // A report block of the source is no block of the target.
    if let Some(r) = &mut pg.report {
        r.block.clear();
    }
    pg
}

/// Copies the pages `pages` (ids) of `from` into `to`, inserted at position `at`
/// (clamped) in their order. Pages of the panel layout and of buildings are refused:
/// they show objects of their project.
pub fn copy_pages(from: &Project, pages: &[u64], to: &mut Project, at: usize) -> Result<Copied, String> {
    if pages.is_empty() {
        return Err(tr("Choose the pages to copy").into());
    }
    let source = crate::properties::pages_with_rows(from);
    let mut chosen = Vec::new();
    for id in pages {
        let i = from.pages.iter().position(|p| p.id == *id).ok_or_else(|| tr_fmt!("No page with id {}", id))?;
        let pg = &source[i];
        if matches!(pg.kind, PageKind::Mounting(_) | PageKind::Drilling(_) | PageKind::Model(_) | PageKind::InstallationPlan(_)) {
            return Err(tr_fmt!("Page {}: pages of the panel layout and of buildings stay in their project", pg.name));
        }
        chosen.push(i);
    }
    let mut copied = Copied::default();
    let mut at = at.min(to.pages.len());
    for i in chosen {
        let pg = &source[i];
        let all: BTreeSet<u64> = ops::all_ids(&from.pages[i]).into_iter().collect();
        let clip = clip_for(from, i, &all, to);
        copy_page_forms(from, to, pg, &mut copied);
        copy_layers(from, to, &clip, &mut copied);
        let page = empty_copy(to, pg, at);
        copied.pages.push(page.id);
        let k = ops::insert_page(to, at, page);
        if !clip.is_empty() {
            paste(to, k, &clip, None, &mut copied);
        }
        at = k + 1;
    }
    to.move_values_to_rows();
    Ok(copied)
}

/// Copies the objects `sel` of page `page` (id) of `from` onto page `target` (id) of
/// `to`, their top left corner at `at` (`None`: where they were).
pub fn copy_objects(from: &Project, page: u64, sel: &BTreeSet<u64>, to: &mut Project, target: u64, at: Option<P>) -> Result<Copied, String> {
    let i = from.pages.iter().position(|p| p.id == page).ok_or_else(|| tr_fmt!("No page with id {}", page))?;
    let k = to.pages.iter().position(|p| p.id == target).ok_or_else(|| tr_fmt!("No page with id {}", target))?;
    if to.pages[k].locked {
        return Err(tr_fmt!("Page {} is released: it cannot be changed", to.pages[k].name));
    }
    let clip = clip_for(from, i, sel, to);
    if clip.is_empty() {
        return Err(tr("Choose the objects to copy").into());
    }
    let mut copied = Copied::default();
    copy_layers(from, to, &clip, &mut copied);
    paste(to, k, &clip, at, &mut copied);
    to.move_values_to_rows();
    Ok(copied)
}

#[cfg(test)]
mod tests;
