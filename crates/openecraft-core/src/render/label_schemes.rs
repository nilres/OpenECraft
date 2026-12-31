//! The labels a labelling scheme gives the items of a mounting layout page (roadmap F16.9,
//! `openecraft_model::model::panel_labels`): their texts, and the size and turn that fit a device.

use super::*;
use crate::block_format::{self, Derived, ERROR_TEXT};
use crate::format_lang::Value;
use crate::model::panel_labels::{LabelRule, LabelTurn, Labelled, PanelLabelScheme};
use crate::properties::{DerivedKind, Object};

/// A scheme with the texts it gives the items of the faces a page shows.
pub(super) struct SchemeLabels<'a> {
    scheme: &'a PanelLabelScheme,
    /// The text of every item whose rule has a format.
    texts: BTreeMap<u64, String>,
}

impl<'a> SchemeLabels<'a> {
    /// The labels by the scheme `name` of the project's standards; none without one.
    pub(super) fn of(prj: &'a Project, e: &Enclosure, faces: &[Face], name: &str) -> Option<SchemeLabels<'a>> {
        let scheme = prj.library_panel_label_scheme(name).filter(|_| !name.is_empty())?;
        let items: Vec<&PanelItem> = e.items.iter().filter(|i| faces.contains(&i.face)).collect();
        let rows = Items { prj, e, items: &items };
        let texts = items.iter().enumerate().filter_map(|(row, it)| {
            let rule = scheme.rule(Labelled::of(it.kind)?).filter(|r| !r.hidden && !r.format.trim().is_empty())?;
            Some((it.id, rows.text(row, &rule.format)))
        });
        Some(SchemeLabels { scheme, texts: texts.collect() })
    }

    pub(super) fn rule(&self, kind: ItemKind) -> Option<&LabelRule> {
        self.scheme.rule(Labelled::of(kind)?)
    }

    /// The text the scheme gives an item; none: that of the drawing.
    pub(super) fn text(&self, item: u64) -> Option<&String> {
        self.texts.get(&item)
    }
}

/// The items as rows a format reads ([`DerivedKind::Item`]).
struct Items<'a> {
    prj: &'a Project,
    e: &'a Enclosure,
    items: &'a [&'a PanelItem],
}

impl Items<'_> {
    /// The text of a format at the item `row`, read beside its device or part; [`ERROR_TEXT`] where the format fails.
    fn text(&self, row: usize, format: &str) -> String {
        let it = self.items[row];
        let object = match it.kind {
            ItemKind::Device => Object::Device(it.tag.clone()),
            _ => Object::Part(it.part.clone()),
        };
        match block_format::evaluate_beside(self.prj, self, (DerivedKind::Item, row as u32), &object, format) {
            Ok(c) if !matches!(c.value, Value::Error(_)) => c.value.text(),
            _ => ERROR_TEXT.to_string(),
        }
    }
}

impl Derived for Items<'_> {
    fn value(&self, kind: DerivedKind, row: u32, name: &str) -> Option<Value> {
        let it = self.items.get(row as usize).filter(|_| kind == DerivedKind::Item)?;
        let text = |t: String| if t.is_empty() { Value::Empty } else { Value::Text(t) };
        // As the drawing prints them: tenths of a millimetre.
        let mm = |x: f32| Value::Num((f64::from(x) * 10.0).round() / 10.0);
        let profile = it.kind.is_profile();
        Some(match name {
            "label" if profile => text(it.profile_label(self.prj.layout.units)),
            "label" if it.kind == ItemKind::Accessory => text(item_labels::accessory_text(it)),
            "label" | "short_tag" => text(PageTags::page(None).text(self.prj, self.e, it)),
            "kind" => Value::Text(Labelled::of(it.kind)?.key().into()),
            "tag" => text(PageTags::default().text(self.prj, self.e, it)),
            "part" => text(it.part.clone()),
            "enclosure" => text(self.e.name.clone()),
            "cross_section" if profile => text(it.profile_section()),
            "length" if profile => mm(it.length()),
            "cross_section" | "length" => Value::Empty,
            "width" => mm(it.w),
            "height" => mm(it.h),
            "depth" => mm(it.d),
            _ => return None,
        })
    }
}

/// The width of the widest line of a label.
pub(super) fn widest(text: &str, size: f32) -> f32 {
    text.lines().map(|l| text_width(l, size)).fold(0.0, f32::max)
}

/// Height of a label of `lines` lines on its background, in text heights.
pub(super) fn label_height(lines: usize) -> f32 {
    1.5 + lines.saturating_sub(1) as f32 * item_labels::LINE_PITCH
}

/// Whether an upright label fits its device, along it and beside its neighbours.
fn fits_upright(it: &PanelItem, text: &str, size: f32, k: f32) -> bool {
    widest(text, size) + size * 0.4 <= it.h * k && label_height(text.lines().count()) * size <= it.w * k
}

/// How the label of a device is drawn: its text height, its angle and whether it fits the device.
pub(super) fn on_device(it: &PanelItem, text: &str, rule: Option<&LabelRule>, wanted: f32, k: f32) -> (f32, f32, bool) {
    let size = height(rule, wanted, PAGE_TAG_MIN);
    let level = tag_fits(it, text, size, k);
    match rule.map_or(LabelTurn::AsDrawn, |r| r.turn) {
        LabelTurn::AsDrawn | LabelTurn::Horizontal => (size, 0.0, level),
        LabelTurn::Fit if level => (size, 0.0, true),
        LabelTurn::Vertical => (size, 90.0, fits_upright(it, text, size, k)),
        LabelTurn::Fit => {
            let upright = fits_upright(it, text, size, k);
            (size, if upright { 90.0 } else { 0.0 }, upright)
        }
    }
}

/// The text height: the rule's own, else the one `wanted` by the size of the item, not below the smallest.
pub(super) fn height(rule: Option<&LabelRule>, wanted: f32, smallest: f32) -> f32 {
    match rule.and_then(|r| r.size) {
        Some(size) => size,
        None => wanted.max(rule.and_then(|r| r.min_size).unwrap_or(smallest)),
    }
}

/// The angle of a label drawn at `drawn` without a rule, whose text is `width` wide where the item is `room` wide.
pub(super) fn angle(rule: Option<&LabelRule>, drawn: f32, width: f32, room: f32) -> f32 {
    match rule.map_or(LabelTurn::AsDrawn, |r| r.turn) {
        LabelTurn::AsDrawn => drawn,
        LabelTurn::Horizontal => 0.0,
        LabelTurn::Vertical => 90.0,
        LabelTurn::Fit => if width <= room { 0.0 } else { 90.0 },
    }
}

#[cfg(test)]
mod tests;
