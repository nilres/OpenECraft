//! PLC hardware window: stations with racks and modules, bus systems with the port
//! connections and a topology view, device descriptions, automatic configuration and
//! the exchange with PLC programming systems (AutomationML, IEC 61131-3).

use openecraft_core::engine::{FieldValue, Op, TypedOp};
use openecraft_core::model::PlcCard;
use openecraft_core::plc_hw::{Hardware, PortRef, Scheme};

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub enum Tab {
    #[default]
    Stations,
    Bus,
    Descriptions,
}

#[derive(Default)]
pub struct PlcUi {
    pub open: bool,
    pub tab: Tab,
    pub station: String,
    pub rename: String,
    pub new_a: PortRef,
    pub new_b: PortRef,
    pub new_cable: String,
    /// The automatic configuration creates no bus cables.
    pub no_cables: bool,
}

pub enum Action {
    Auto,
    ExportAml,
    ImportAml,
    ExportIec,
    ImportDescriptions,
    AddStation,
    RemoveStation(String),
    Rename(String, String),
    Scheme(usize, Scheme),
    AddCard(String),
    Card(String, PlcCard),
    AddNetwork,
    RemoveNetwork(String),
    Connect,
    Disconnect(usize),
    CreateCables,
}

pub fn combo(ui: &mut egui::Ui, id: impl std::hash::Hash + std::fmt::Debug, value: &mut String, options: &[String], width: f32) {
    egui::ComboBox::from_id_salt(id).width(width).selected_text(value.as_str()).show_ui(ui, |ui| {
        ui.selectable_value(value, String::new(), "–");
        for o in options {
            ui.selectable_value(value, o.clone(), o);
        }
    });
}

/// The op that sets the PLC hardware of the project, now `before`, to `after`.
pub fn plc_op(before: &Hardware, after: Hardware) -> Op {
    Op::Typed(TypedOp::set_field(FieldValue::plc(before.clone()), FieldValue::plc(after)))
}
