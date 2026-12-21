//! The Rust tables the shipped symbol files were generated from (roadmap 3.32): the
//! reference of the test that every symbol read from its file draws as the tables built it,
//! and of the generator in `openecraft-core` (`UPDATE_GOLDEN=1` writes the files). Until
//! plan PR 4 deletes them, a symbol is added here and its file generated.

use super::*;
use crate::symlib::{UserPin, UserSymbol};
use std::sync::OnceLock;

/// The symbols of the tables, without the national sets, in the order the tables add them.
pub fn reference() -> &'static [SymbolDef] {
    static LIB: OnceLock<Vec<SymbolDef>> = OnceLock::new();
    LIB.get_or_init(build_library)
}

/// The latching switches by key, which the shipped files were written from.
pub fn latching_by_key(key: &str) -> bool {
    matches!(key, "estop" | "sel" | "sel_nc" | "key_no" | "disc3" | "co_man" | "co_inter") || iec::latching(key)
}

/// The standard whose folder holds the file of a symbol of the tables.
pub fn standard(def: &SymbolDef) -> &'static str {
    match def.category {
        Category::Nfpa => "nfpa",
        Category::BlackBox | Category::Fluid | Category::Process => "general",
        _ => "iec",
    }
}

/// A symbol of the tables as the item of its library file; the generator in `openecraft-core`
/// adds the function kind and the class of the key tables (`parts::kind_by_key`,
/// `letter_codes::class_by_key`).
pub fn item(def: &SymbolDef) -> UserSymbol {
    UserSymbol {
        key: def.key.into(),
        name: def.name.into(),
        library: def.library.into(),
        letter: def.letter.into(),
        func: def.func,
        domain: match def.category {
            Category::Fluid => SymbolDomain::Fluid,
            Category::Process => SymbolDomain::Process,
            _ => SymbolDomain::Electrical,
        },
        single_line: def.category == Category::SingleLine,
        plc_point: def.plc_point,
        plc_channel: def.plc_channel.clone(),
        plc_channels: def.plc_channels.clone(),
        default_label: def.default_label.into(),
        auto_number: def.auto_number,
        show_tag: def.show_tag,
        show_pin_labels: def.show_pin_labels,
        prims: def.prims.clone(),
        pins: def.pins.iter().map(|pin| UserPin { pos: pin.pos, label: pin.label.into(), internal: pin.internal }).collect(),
        fluid_ports: def.fluid_ports.clone(),
        pin_directions: def.pin_directions.clone(),
        pin_label_sides: def.pin_label_sides.clone(),
        directed_junction: def.directed_junction,
        bridges: def.bridges.clone(),
        category: Some(def.category),
        function_kind: iec::kind(def.key),
        latching: latching_by_key(def.key),
        ..Default::default()
    }
}
