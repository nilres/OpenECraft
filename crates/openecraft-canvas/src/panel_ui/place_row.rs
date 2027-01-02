//! Placing several devices in one go (roadmap F16.2): chosen in the list of the devices to place,
//! put down in a row with one click.

use super::*;
use openecraft_core::panel::placement::End;
use openecraft_core::panel::row::{row, Row, RowOptions};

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
        let range = tags.last().and_then(|t| place(t)).zip(place(tag)).filter(|_| mods.shift);
        if self.in_room {
            // On the walls of a room devices are placed one by one.
            tags = vec![tag.into()];
        } else if mods.command {
            match tags.iter().position(|t| t == tag) {
                Some(i) => {
                    tags.remove(i);
                }
                None => tags.push(tag.into()),
            }
        } else if let Some((from, to)) = range {
            let mut more = listed[from.min(to)..=from.max(to)].to_vec();
            if from > to {
                more.reverse();
            }
            more.retain(|t| !tags.contains(t));
            tags.append(&mut more);
        } else {
            tags = vec![tag.into()];
        }
        self.set_place_tool(tags);
    }

    fn set_place_tool(&mut self, mut tags: Vec<String>) {
        match tags.len() {
            0 => self.set_tool(Tool::Select),
            1 => self.set_tool(Tool::PlaceDevice(tags.remove(0))),
            _ => self.choose_tool(Tool::PlaceRow(tags)),
        }
    }

    /// The button that places all devices the list shows.
    pub(super) fn place_all_button(&mut self, ui: &mut egui::Ui, listed: &[String]) {
        if listed.len() < 2 || self.in_room {
            return;
        }
        let tip = tr("Places all devices listed in one go, each beside the one before. Ctrl+click or Shift+click in the list chooses some of them.");
        if ui.add_enabled(self.shut.is_none(), egui::Button::new(tr_fmt!("Place {} devices in a row", listed.len()))).on_hover_text(tip).clicked() {
            self.set_place_tool(listed.to_vec());
        }
    }

    /// The direction and the gap of the row, above the view.
    pub(super) fn row_options_ui(&mut self, ui: &mut egui::Ui) {
        let Tool::PlaceRow(tags) = &self.tool else { return };
        ui.label(RichText::new(tr_fmt!("Placing {} devices in a row", tags.len())).strong());
        egui::ComboBox::from_id_salt("row_direction").selected_text(self.row_options.to.row_title()).show_ui(ui, |ui| {
            for to in End::ALL {
                ui.selectable_value(&mut self.row_options.to, to, to.row_title());
            }
        });
        ui.label(tr("Gap"));
        ui.add(egui::DragValue::new(&mut self.row_options.gap).speed(0.5).range(0.0..=1000.0).clamp_existing_to_range(false).suffix(" mm"));
    }

    /// The next direction of the row, clockwise.
    pub(super) fn turn_row(&mut self) {
        self.row_options.to = match self.row_options.to {
            End::Right => End::Bottom,
            End::Bottom => End::Left,
            End::Left => End::Top,
            End::Top => End::Right,
        };
    }

    /// Where the row goes with the pointer at `q`, in the middle of the first device.
    pub(super) fn row_at(&self, prj: &Project, ei: usize, tags: &[String], q: P) -> Row {
        let (w, h) = tags.first().and_then(|t| panel::device_size(prj, t)).map_or((panel::DEFAULT_DEVICE.0, panel::DEFAULT_DEVICE.1), |s| (s.w, s.h));
        let RowOptions { to, gap } = self.row_options;
        // The inside of the door is seen from behind.
        let to = match to {
            End::Left if self.face == Face::Door && self.door_inside => End::Right,
            End::Right if self.face == Face::Door && self.door_inside => End::Left,
            to => to,
        };
        row(prj, ei, tags, p(q.x - w / 2.0, q.y - h / 2.0), self.face, RowOptions { to, gap })
    }

    /// Places the row; the devices that find no room stay to be placed with the next click.
    pub(super) fn place_row(&mut self, prj: &mut Project, ei: usize, tags: &[String], q: P) {
        let Row { items, left } = self.row_at(prj, ei, tags, q);
        let (ids, _) = openecraft_core::part_macros::place_devices(prj, ei, items);
        self.status = if left.is_empty() { tr_fmt!("Devices placed: {}", ids.len()) } else { tr_fmt!("Devices placed: {}, no room here for {}", ids.len(), left.len()) };
        self.set_place_tool(left);
        self.selection = ids.into_iter().collect();
    }
}

#[cfg(test)]
mod tests;
