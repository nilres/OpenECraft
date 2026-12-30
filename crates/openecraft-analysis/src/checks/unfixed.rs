//! Why the messages of the built-in checks have no quick fix (roadmap 6.10), shown with the explanation of a message
//! without one ([`Check::unfixed`](openecraft_core::ext::Check::unfixed)).

use openecraft_i18n::tr_const;

/// Several repairs are possible.
pub const CHOICE: &str = tr_const!("No quick fix: several repairs are possible, and which one is right is your decision.");
/// The data of the repair is not in the project.
pub const DATA: &str = tr_const!("No quick fix: the repair needs data that the project does not hold.");
/// The drawing has to be changed at a place chosen on the page.
pub const DRAWING: &str = tr_const!("No quick fix: the repair is a change of the drawing, and its place has to be chosen on the page.");
/// The layout has to be changed.
pub const LAYOUT: &str = tr_const!("No quick fix: the repair changes the layout, and what has to move is decided there.");
/// The technical design has to be changed.
pub const DESIGN: &str = tr_const!("No quick fix: the repair changes the technical design, which a person has to decide.");
/// What was built has to be looked at.
pub const WORKSHOP: &str = tr_const!("No quick fix: the enclosure has to be looked at first.");
/// The check has quick fixes, but not for this message.
pub const HERE: &str = tr_const!("No quick fix here: there is one where a single repair is possible, no data is lost and the page is not released.");

/// The reason for a built-in check.
pub fn of(check: &str) -> &'static str {
    match check {
        "integration" | "translations" | "part_properties" => DATA,
        "connection_symbols" | "readability" | "moved_lines" => DRAWING,
        "busbars" | "duct_fill" | "separation" | "field_wiring" | "buildings" | "routing_3d" | "door_crossings" | "panel_manufacturing" | "panel_layout" => LAYOUT,
        "climate" | "temperature_rise" | "cable_sizing" | "short_circuit" | "assembly_ratings" | "busbar_ratings" | "loads" | "motor_rotation" | "emc" | "safety" | "ferrule_sizes" | "clamp_wires" | "terminal_clamps" | "installation" | "knx" | "grid_operator" | "lighting" | "emergency_lighting" | "daylight" => DESIGN,
        "wiring_marks" | "mounting_marks" => WORKSHOP,
        "required_accessories" | "module_devices" | "part_number_case" | "orphan_definition_point" | "page_numbers" | "interruption_directions" | "open_wire_ends" | "property_arrangements" => HERE,
        _ => CHOICE,
    }
}
