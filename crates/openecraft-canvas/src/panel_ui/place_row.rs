//! Placing several devices in one go (roadmap F16.2): chosen in the list of the devices to place,
//! put down in a row with one click.

use super::*;
use openecraft_core::panel::row::{self, Row, RowDirection};

impl PanelUi {
    /// Whether the device `tag` is placed with the next click.
    pub(super) fn placing(&self, tag: &str) -> bool {
        match &self.tool {
            Tool::PlaceDevice(t) => t == tag,
            Tool::PlaceRow(tags) => tags.iter().any(|t| t == tag),
            _ => false,
        }
    }

    /// A click on a device to place: that one alone, with Ctrl another one (or one less), with
    /// Shift all from the last one chosen to it. `listed`: the devices the list shows.
    pub(super) fn pick_to_place(&mut self, tag: &str, listed: &[String], mods: egui::Modifiers) {
        let mut tags = match &self.tool {
            Tool::PlaceDevice(t) => vec![t.clone()],
            Tool::PlaceRow(tags) => tags.clone(),
            _ => Vec::new(),
        };
        let place = |t: &str| listed.iter().position(|l| l == t);
        if mods.command {
            match tags.iter().position(|t| t == tag) {
                Some(i) => {
                    tags.remove(i);
                }
                None => tags.push(tag.into()),
            }
        } else if let (true, Some(from), Some(to)) = (mods.shift, tags.last().and_then(|t| place(t)), place(tag)) {
            let range: Vec<&String> = if from <= to { listed[from..=to].iter().collect() } else { listed[to..=from].iter().rev().collect() };
            for t in range {
                if !tags.contains(t) {
                    tags.push(t.clone());
                }
            }
        } else {
            tags = vec![tag.into()];
        }
        self.set_place_tool(tags);
    }

    fn set_place_tool(&mut self, mut tags: Vec<String>) {
        self.set_tool(match tags.len() {
            0 => Tool::Select,
            1 => Tool::PlaceDevice(tags.remove(0)),
            _ => Tool::PlaceRow(tags),
        });
    }

    /// The button that places all devices the list shows.
    pub(super) fn place_all_button(&mut self, ui: &mut egui::Ui, listed: &[String]) {
        if listed.len() < 2 {
            return;
        }
        let tip = tr("Places all devices listed in one go, each beside the one before. Ctrl+click or Shift+click in the list chooses some of them.");
        if ui.button(tr_fmt!("Place {} devices in a row", listed.len())).on_hover_text(tip).clicked() {
            self.set_place_tool(listed.to_vec());
            if self.view == View::ThreeD {
                self.view = View::Front;
            }
        }
    }

    /// The direction and the distance of the row, above the view.
    pub(super) fn row_options_ui(&mut self, ui: &mut egui::Ui) {
        let Tool::PlaceRow(tags) = &self.tool else { return };
        ui.label(RichText::new(tr_fmt!("Placing {} devices in a row", tags.len())).strong());
        egui::ComboBox::from_id_salt("row_direction").selected_text(self.row_options.direction.title()).show_ui(ui, |ui| {
            for d in RowDirection::ALL {
                ui.selectable_value(&mut self.row_options.direction, d, d.title());
            }
        });
        ui.label(tr("Distance"));
        ui.add(egui::DragValue::new(&mut self.row_options.distance).range(0.0..=1000.0).clamp_existing_to_range(false).speed(0.5).suffix(" mm"));
    }

    /// The next direction of the row, clockwise.
    pub(super) fn turn_row(&mut self) {
        self.row_options.direction = match self.row_options.direction {
            RowDirection::Right => RowDirection::Down,
            RowDirection::Down => RowDirection::Left,
            RowDirection::Left => RowDirection::Up,
            RowDirection::Up => RowDirection::Right,
        };
    }

    /// Top left corner of the first device with the pointer at `q` in its middle.
    fn row_corner(prj: &Project, tags: &[String], q: P) -> P {
        let (w, h) = tags.first().and_then(|t| panel::device_size(prj, t)).map_or((panel::DEFAULT_DEVICE.0, panel::DEFAULT_DEVICE.1), |s| (s.w, s.h));
        p(q.x - w / 2.0, q.y - h / 2.0)
    }

    /// Where the row goes with the pointer at `q`.
    pub(super) fn row_at(&self, prj: &Project, ei: usize, tags: &[String], q: P) -> Row {
        row::row(prj, ei, tags, Self::row_corner(prj, tags, q), self.face, self.row_options)
    }

    /// Places the row; the devices that find no room stay to be placed with the next click.
    pub(super) fn place_row(&mut self, prj: &mut Project, ei: usize, tags: &[String], q: P) {
        let at = Self::row_corner(prj, tags, q);
        let (ids, left) = row::place_row(prj, ei, tags, at, self.face, self.row_options);
        self.status = if left.is_empty() { tr_fmt!("Devices placed: {}", ids.len()) } else { tr_fmt!("Devices placed: {}, no room here for {}", ids.len(), left.len()) };
        self.set_place_tool(left);
        self.selection = ids.into_iter().collect();
    }
}

#[cfg(test)]
mod tests;
