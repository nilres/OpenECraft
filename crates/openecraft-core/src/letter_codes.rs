//! Letter codes of device tags (IEC 81346-2): the letters of `-K1`, `-QA1` say what
//! the device is for. Devices are sorted into object classes ([`CLASSES`]) by the
//! symbol of their main function; a scheme ([`LetterScheme`]) gives the code of every
//! class. The project's scheme gives new devices their letters, the check compares
//! the tags with it and [`convert`] renames the devices of a project into another one.
//!
//! Built in are the main classes and the subclasses of IEC 81346-2:2009, the classes
//! of IEC 81346-2:2019 and the letters of DIN 40719-2 / IEC 61346-2 before them;
//! plugins add schemes of their own (`Registry::letter_schemes`).

use crate::issue::{Issue, Severity};
use crate::model::{Project, SymbolInst};
use crate::parts::FnKind;
use crate::structure::{letters_of, Dt};
use crate::symbols::{Category, ContactKind, Func, SymbolDef};
use openecraft_i18n::{tr, tr_const, tr_fmt};
use std::collections::{BTreeMap, BTreeSet};

pub use crate::model::structure::LetterScheme;

/// An object class: key, title, its codes in the four built-in schemes (IEC 81346-2:2009
/// one letter, two letters, IEC 81346-2:2019, DIN 40719-2); further accepted codes after `|`.
type Row = (&'static str, &'static str, &'static str, &'static str, &'static str, &'static str);

pub static CLASSES: &[Row] = &[
    ("relay", tr_const!("Relay, time relay, counter"), "K", "KF", "KF", "K"),
    ("contactor", tr_const!("Contactor"), "Q", "QA", "QA", "K"),
    ("circuit_breaker", tr_const!("Circuit breaker"), "Q|F", "QA|FC", "QA|FC", "Q|F"),
    ("miniature_circuit_breaker", tr_const!("Miniature circuit breaker"), "F|Q", "FC|QA", "FC|QA", "F|Q"),
    ("motor_protection", tr_const!("Motor protection switch"), "Q|F", "QA|FC", "QA|FC", "Q|F"),
    ("overload_relay", tr_const!("Overload relay"), "F", "FC", "FC", "F"),
    ("fuse", tr_const!("Fuse"), "F", "FC", "FC", "F"),
    ("residual_current_device", tr_const!("Residual current device"), "F", "FB", "FB", "F"),
    ("surge_protection", tr_const!("Surge protective device"), "F|R", "FA|RA", "FA|RA", "F|R"),
    ("disconnector", tr_const!("Disconnector, main switch"), "Q", "QB", "QB", "Q"),
    ("soft_starter", tr_const!("Soft starter"), "Q|T", "QA|TA", "QA|TA", "Q|U|A"),
    ("semiconductor_switch", tr_const!("Thyristor, triac, transistor"), "Q|K", "QA|KF", "QA|KF", "V"),
    ("diode", tr_const!("Diode"), "R|F", "RA|FA", "RA|FA", "V"),
    ("optocoupler", tr_const!("Optocoupler"), "K|T", "KF|TF", "KF|TF", "V|U"),
    ("manual_switch", tr_const!("Push button, switch"), "S", "SF", "SJ|SF|SG|SH|SK", "S"),
    ("position_switch", tr_const!("Position switch, proximity sensor"), "B", "BG", "BG", "S|B"),
    ("temperature_sensor", tr_const!("Temperature sensor"), "B", "BT", "BT", "B|S"),
    ("pressure_sensor", tr_const!("Pressure sensor"), "B", "BP", "BP", "B|S"),
    ("level_sensor", tr_const!("Level sensor"), "B", "BL", "BL", "B|S"),
    ("flow_sensor", tr_const!("Flow sensor"), "B", "BF", "BF", "B|S"),
    ("sensor", tr_const!("Sensor, measuring transducer"), "B", "B", "B", "B"),
    ("smoke_detector", tr_const!("Smoke detector"), "B", "BF|BQ|BR", "BQ|BR", "B"),
    ("signal_lamp", tr_const!("Signal lamp"), "P", "PF", "PF", "H"),
    ("acoustic_signal", tr_const!("Horn, buzzer, bell"), "P", "PJ", "PJ", "H"),
    ("meter", tr_const!("Meter"), "P", "PG", "PG", "P"),
    ("motor", tr_const!("Motor"), "M", "MA", "MA", "M"),
    ("linear_motor", tr_const!("Linear motor"), "M", "MA", "MB", "M"),
    ("fan", tr_const!("Fan"), "G|M", "GQ|MA", "GQ|MA", "M"),
    ("solenoid", tr_const!("Solenoid"), "M", "MB", "MB", "Y"),
    ("brake", tr_const!("Brake"), "Q|R", "QL|RL", "RL|QL", "Y"),
    ("clutch", tr_const!("Clutch"), "Q", "Q", "XP|Q", "Y"),
    ("valve", tr_const!("Valve, solenoid valve"), "Q", "QM", "QM", "Y"),
    ("transformer", tr_const!("Transformer"), "T", "TA", "TA", "T"),
    ("current_transformer", tr_const!("Current transformer"), "T|B", "TA|BE", "BC|TA", "T"),
    ("power_supply", tr_const!("Power supply unit"), "T|G", "TB|TA", "TC|TB", "G|T"),
    ("converter", tr_const!("Inverter, DC/DC converter, charge controller"), "T", "TB|TA", "TB|TA", "U|T"),
    ("frequency_converter", tr_const!("Frequency converter"), "T", "TA|TB", "TA|TB", "U|T"),
    ("rectifier", tr_const!("Rectifier"), "T", "TB", "TB", "V|T"),
    ("battery", tr_const!("Battery"), "G|C", "GB|CC", "GB|CC", "G"),
    ("pv_generator", tr_const!("PV generator"), "G", "GC", "GC", "G"),
    ("capacitor", tr_const!("Capacitor"), "C", "CA", "CA", "C"),
    ("inductor", tr_const!("Inductor, choke"), "R|C", "RA|CB", "RA|CB", "L"),
    ("resistor", tr_const!("Resistor"), "R", "RA", "RA", "R"),
    ("heater", tr_const!("Heater"), "E", "EB", "EB", "E"),
    ("luminaire", tr_const!("Luminaire"), "E", "EA", "EA", "E"),
    ("terminal", tr_const!("Terminal strip"), "X", "XD", "XD", "X"),
    ("plug", tr_const!("Plug, socket outlet"), "X", "XD", "XD", "X"),
    ("signal_outlet", tr_const!("Data or antenna outlet"), "X", "XF|XG", "XG|XF", "X"),
    ("plc", tr_const!("PLC"), "K|A", "KF|A", "KE|KF|A", "A|K"),
    ("cable", tr_const!("Cable"), "W", "WD|WG", "WD|WG", "W"),
];

/// The built-in schemes: name, title, description, column of [`CLASSES`], one letter.
pub static BUILTIN: &[(&str, &str, &str, usize, bool)] = &[
    (
        "iec_81346_2009",
        tr_const!("IEC 81346-2:2009, one letter"),
        tr_const!("Main classes of the edition of 2009, as most schematics use them: -K1 relay, -Q1 contactor, -S1 push button"),
        0,
        true,
    ),
    (
        "iec_81346_2009_two_letters",
        tr_const!("IEC 81346-2:2009, two letters"),
        tr_const!("Subclasses of the edition of 2009: -KF1 relay, -QA1 contactor, -SF1 push button"),
        1,
        false,
    ),
    (
        "iec_81346_2019",
        tr_const!("IEC 81346-2:2019"),
        tr_const!("Classes of the edition of 2019 after the inherent function: -KF1 relay, -QA1 contactor, -SJ1 push button"),
        2,
        false,
    ),
    (
        "din_40719",
        tr_const!("DIN 40719-2 / IEC 61346-2 (older schematics)"),
        tr_const!("Letters before IEC 81346: -K1 relay and contactor, -H1 signal lamp, -V1 diode, -Y1 solenoid valve"),
        3,
        true,
    ),
];

/// The symbols of each class (built-in symbol keys).
static SYMBOLS: &[(&str, &[&str])] = &[
    ("relay", &["coil", "coil_on", "coil_off", "coil_on_off", "coil_clock", "counter_preset", "counter_pulse", "counter_reset", "nfpa_coil", "nfpa_tr_coil", "relay_grid_protection", "temp_controller"]),
    ("contactor", &["sl_contactor"]),
    ("circuit_breaker", &["cb3", "cb4", "nfpa_cb1", "nfpa_cb3", "sl_cb", "coil_motor_operator"]),
    ("miniature_circuit_breaker", &["cb1", "cb2"]),
    ("motor_protection", &["mps3", "sl_mps"]),
    ("overload_relay", &["ol3", "sl_ol", "nfpa_ol"]),
    ("fuse", &["fuse", "fuse2", "fuse3", "nfpa_fuse", "sl_fuse"]),
    ("residual_current_device", &["rcd4"]),
    ("surge_protection", &["spd", "varistor"]),
    ("disconnector", &["disc3", "nfpa_disc3", "sl_disc", "sl_fuse_switch"]),
    ("soft_starter", &["softstarter"]),
    ("semiconductor_switch", &["thyristor", "triac", "nmos", "npn", "pnp"]),
    ("diode", &["diode", "zener"]),
    ("optocoupler", &["optocoupler"]),
    (
        "manual_switch",
        &[
            "pb_no", "pb_nc", "estop", "key_no", "sel", "sel_nc", "co_man", "co_inter", "nfpa_pb_no", "nfpa_pb_nc", "nfpa_estop", "nfpa_ss", "nfpa_foot_no", "inst_switch", "inst_switch2",
            "inst_switch_inter", "inst_switch_series", "inst_switch_blind", "inst_dimmer", "inst_push",
        ],
    ),
    ("position_switch", &["limit", "limit_nc", "prox", "nfpa_ls_no", "nfpa_ls_nc", "nfpa_prox_no", "photo_tx", "inst_contact", "inst_motion"]),
    ("temperature_sensor", &["temp_nc", "ptc", "nfpa_ts_no"]),
    ("pressure_sensor", &["pressure_no", "nfpa_ps_no"]),
    ("level_sensor", &["level_no", "nfpa_fs_no"]),
    ("flow_sensor", &["nfpa_flow_no"]),
    ("sensor", &["transmitter", "photodiode"]),
    ("smoke_detector", &["inst_smoke"]),
    ("signal_lamp", &["lamp", "lamp_flash", "lamp_trafo", "led", "nfpa_lamp", "beacon"]),
    ("acoustic_signal", &["horn", "buzzer", "siren", "nfpa_horn", "inst_bell"]),
    ("meter", &["ammeter", "voltmeter", "galvanometer", "wattmeter_rec", "watt_var_rec", "kwh3", "kwh3_ct", "sl_meter"]),
    (
        "motor",
        &["motor1", "motor1_2", "motor1_aux", "motor1_series", "motor3", "motor3_6", "motor3_series", "motor3_slip", "motor_dc", "motor_dc_shunt", "motor_ec", "nfpa_motor", "sl_motor", "actuator"],
    ),
    ("linear_motor", &["motor3_linear"]),
    ("fan", &["fan1", "fan3", "fan3_6", "inst_fan"]),
    ("solenoid", &["solenoid", "nfpa_sol"]),
    ("brake", &["brake"]),
    ("clutch", &["clutch"]),
    ("valve", &["valve"]),
    ("transformer", &["trafo", "trafo1_ct", "trafo1_screen", "trafo1_taps", "trafo1_var", "trafo3_bank", "trafo_3w", "nfpa_xfmr", "sl_trafo"]),
    ("current_transformer", &["ct"]),
    ("power_supply", &["psu"]),
    ("converter", &["psu_bidir", "psu_dcac", "psu_dcdc", "inverter_charger", "hybrid_inverter", "mppt", "sl_inverter"]),
    ("frequency_converter", &["vfd"]),
    ("rectifier", &["rect_b", "rect_bridge", "rect_c", "rect_d", "bridge_rect"]),
    ("battery", &["battery", "sl_battery"]),
    ("pv_generator", &["pv", "sl_pv"]),
    ("capacitor", &["cap", "cap_pol"]),
    ("inductor", &["inductor"]),
    ("resistor", &["res", "potentiometer", "ldr", "ntc"]),
    ("heater", &["heater", "heater3", "inst_heater"]),
    ("luminaire", &["luminaire", "inst_lamp", "inst_downlight", "inst_emergency", "inst_spot", "inst_wall_light", "inst_luminaire"]),
    ("terminal", &["term", "term_disc", "term_fuse", "term_n", "term_pe", "inst_junction", "inst_connection"]),
    (
        "plug",
        &["plug_f", "plug_m", "plug_pair", "socket", "socket3", "inst_socket", "inst_socket2", "inst_socket3", "inst_socket_cee", "inst_socket_ip44", "inst_socket_switched"],
    ),
    ("signal_outlet", &["inst_data", "inst_aerial"]),
    ("plc", &["plc_ai", "plc_ao", "plc_in", "plc_out", "plcbox_di8", "plcbox_do8"]),
];

/// Title of a class in the current language (the key for an unknown one).
pub fn class_title(class: &str) -> String {
    CLASSES.iter().find(|r| r.0 == class).map_or_else(|| class.to_string(), |r| tr(r.1).to_string())
}

/// The built-in schemes with their codes.
pub fn builtin() -> Vec<LetterScheme> {
    BUILTIN.iter().map(|&(name, title, description, column, one_letter)| builtin_scheme(name, title, description, column, one_letter)).collect()
}

fn builtin_scheme(name: &str, title: &str, description: &str, column: usize, one_letter: bool) -> LetterScheme {
    let codes = CLASSES.iter().map(|r| (r.0.to_string(), [r.2, r.3, r.4, r.5][column].to_string())).collect();
    LetterScheme { name: name.into(), title: title.into(), description: description.into(), codes, one_letter }
}

/// The scheme with its codes: a built-in one stored by its name is completed.
pub fn resolve(s: &LetterScheme) -> LetterScheme {
    if !s.codes.is_empty() {
        return s.clone();
    }
    BUILTIN.iter().find(|b| b.0 == s.name).map_or_else(|| s.clone(), |&(name, title, description, column, one)| builtin_scheme(name, title, description, column, one))
}

/// The scheme of the project with its codes; None without one.
pub fn scheme(prj: &Project) -> Option<LetterScheme> {
    prj.structures.letters.as_ref().map(resolve)
}

/// What the project stores of a scheme: a built-in one by its name.
pub fn stored(s: &LetterScheme) -> LetterScheme {
    if BUILTIN.iter().any(|b| b.0 == s.name) {
        LetterScheme { name: s.name.clone(), ..Default::default() }
    } else {
        s.clone()
    }
}

/// Title of a scheme in the current language.
pub fn title(s: &LetterScheme) -> String {
    match BUILTIN.iter().find(|b| b.0 == s.name) {
        Some(b) => tr(b.1).to_string(),
        None if s.title.is_empty() => s.name.clone(),
        None => s.title.clone(),
    }
}

/// Description of a scheme in the current language.
pub fn description(s: &LetterScheme) -> String {
    match BUILTIN.iter().find(|b| b.0 == s.name) {
        Some(b) => tr(b.2).to_string(),
        None => s.description.clone(),
    }
}

/// The first code of a class in a scheme, the one new devices get.
pub fn code<'a>(s: &'a LetterScheme, class: &str) -> Option<&'a str> {
    s.codes.get(class).and_then(|c| c.split('|').map(str::trim).find(|c| !c.is_empty()))
}

/// The letters of a tag fit the codes of a class: equal to one of them, or a coarser
/// (`Q` for `QA`) or finer (`QAA` for `QA`) level of it.
pub fn fits(codes: &str, letters: &str) -> bool {
    !letters.is_empty() && codes.split('|').map(str::trim).filter(|c| !c.is_empty()).any(|c| c.starts_with(letters) || letters.starts_with(c))
}

/// Symbols of the national sets keep their national letters.
fn national(def: &SymbolDef) -> bool {
    matches!(def.category, Category::Gb | Category::Gost | Category::Jis)
}

/// The class of a symbol: by its key, otherwise by its function kind; None for symbols
/// of no class (contacts, graphics, fluid and process components, user symbols).
pub fn class_of_symbol(def: &SymbolDef) -> Option<&'static str> {
    if national(def) || !def.library.is_empty() {
        return None;
    }
    if let Some((class, _)) = SYMBOLS.iter().find(|(_, keys)| keys.contains(&def.key)) {
        return Some(class);
    }
    let letter = def.letter;
    Some(match crate::parts::kind_of_symbol(def.key)? {
        FnKind::PushbuttonNo | FnKind::PushbuttonNc | FnKind::SwitchNo | FnKind::SwitchNc if letter.starts_with('S') => "manual_switch",
        FnKind::Sensor | FnKind::SensorNc | FnKind::Transmitter if letter.starts_with('B') => "sensor",
        FnKind::Coil if letter == "K" => "relay",
        FnKind::Fuse | FnKind::Fuse3 => "fuse",
        FnKind::Breaker1 | FnKind::Breaker2 => "miniature_circuit_breaker",
        FnKind::Breaker3 | FnKind::Breaker4 => "circuit_breaker",
        FnKind::ResidualCurrent => "residual_current_device",
        FnKind::SurgeProtection => "surge_protection",
        FnKind::MotorProtection => "motor_protection",
        FnKind::Overload => "overload_relay",
        FnKind::Disconnector3 => "disconnector",
        FnKind::Motor3 | FnKind::Motor1 | FnKind::MotorDc => "motor",
        FnKind::FrequencyConverter => "frequency_converter",
        FnKind::SoftStarter => "soft_starter",
        FnKind::Heater => "heater",
        FnKind::Meter => "meter",
        FnKind::Transformer => "transformer",
        FnKind::CurrentTransformer => "current_transformer",
        FnKind::Battery => "battery",
        FnKind::PvGenerator => "pv_generator",
        FnKind::Terminal => "terminal",
        FnKind::PlugPin | FnKind::SocketOutlet => "plug",
        FnKind::PlcInput | FnKind::PlcOutput | FnKind::PlcAnalogInput | FnKind::PlcAnalogOutput => "plc",
        _ => return None,
    })
}

/// The letters new devices of a class get: the code of the project's scheme, else
/// `fallback` (only its first letter in a scheme of one letter).
pub fn letter_for(prj: &Project, class: Option<&str>, fallback: &str) -> String {
    let Some(s) = scheme(prj) else { return fallback.to_string() };
    match class.and_then(|c| code(&s, c)) {
        Some(c) => c.to_string(),
        None if s.one_letter => fallback.chars().take(1).collect(),
        None => fallback.to_string(),
    }
}

/// The letters a new device of a symbol gets.
pub fn letter(prj: &Project, def: &SymbolDef) -> String {
    if national(def) {
        return def.letter.to_string();
    }
    letter_for(prj, class_of_symbol(def), def.letter)
}

/// A device with its class and the place of the symbol it takes it from (page index,
/// item id; none for a cable).
#[derive(Clone, Debug, PartialEq)]
pub struct Classified {
    pub class: &'static str,
    pub target: Option<(usize, u64)>,
}

/// The classes of the devices of the project, by tag: from the main function (else a
/// PLC, terminal or plug function, else an overview); a relay with main contacts is a
/// contactor. Cables are of the class `cable`.
pub fn device_classes(prj: &Project) -> BTreeMap<String, Classified> {
    let mut best: BTreeMap<String, (u8, Classified)> = BTreeMap::new();
    let mut main_contacts: BTreeSet<&str> = BTreeSet::new();
    for (pi, pg) in prj.pages.iter().enumerate() {
        for s in pg.symbols.iter().filter(|s| !s.tag.is_empty()) {
            let Some(def) = prj.symbol(&s.sym) else { continue };
            if def.func == Func::Aux(ContactKind::MainNo) {
                main_contacts.insert(&s.tag);
            }
            let rank = match def.func {
                Func::Main { .. } => 0,
                Func::Plc | Func::Terminal | Func::Plug(_) => 1,
                Func::Overview => 2,
                _ => continue,
            };
            let Some(class) = class_of_symbol(&def) else { continue };
            if best.get(&s.tag).is_none_or(|(r, _)| rank < *r) {
                best.insert(s.tag.clone(), (rank, Classified { class, target: Some((pi, s.id)) }));
            }
        }
    }
    let mut out: BTreeMap<String, Classified> = best
        .into_iter()
        .map(|(tag, (_, mut c))| {
            if c.class == "relay" && main_contacts.contains(tag.as_str()) {
                c.class = "contactor";
            }
            (tag, c)
        })
        .collect();
    for c in prj.cables.iter().filter(|c| !c.tag.is_empty()) {
        out.entry(c.tag.clone()).or_insert(Classified { class: "cable", target: None });
    }
    out
}

/// Devices whose letters do not fit the project's scheme (none without a scheme).
pub fn problems(prj: &Project) -> Vec<Issue> {
    let Some(s) = scheme(prj) else { return Vec::new() };
    let name = title(&s);
    let mut v = Vec::new();
    for (tag, c) in device_classes(prj) {
        let (Some(codes), Some(letters)) = (s.codes.get(c.class), letters_of(&Dt::parse(&tag).name)) else { continue };
        if !fits(codes, &letters) {
            let want = code(&s, c.class).unwrap_or_default();
            v.push(crate::issue!(Severity::Warning, c.target, "{}: the class {} has the letter code {} in {}", tag, class_title(c.class), want, name));
        }
    }
    v
}

/// The tag of a device with other letters: `-K1` → `-QA1`, `=A1-1K2` → `=A1-1QA2`.
pub fn with_letters(tag: &str, letters: &str) -> String {
    let mut dt = Dt::parse(tag);
    let Some(old) = letters_of(&dt.name) else { return tag.to_string() };
    let body = dt.name.trim_start_matches('-');
    let digits = body.len() - body.trim_start_matches(|c: char| c.is_ascii_digit()).len();
    let rest = &body[digits + old.len()..];
    dt.name = format!("-{}{letters}{rest}", &body[..digits]);
    dt.tag()
}

/// Renames the devices whose letters do not fit `to` into the codes of their class
/// there and makes `to` the scheme of the project. A tag that is taken gets the next
/// free number. Returns the renames (old, new tag).
pub fn convert(prj: &mut Project, to: &LetterScheme) -> Result<Vec<(String, String)>, String> {
    let to = resolve(to);
    if to.name.is_empty() {
        return Err(tr("The letter code scheme needs a name").into());
    }
    let plans: Vec<(String, String)> = device_classes(prj)
        .into_iter()
        .filter_map(|(tag, c)| {
            let (codes, want, letters) = (to.codes.get(c.class)?, code(&to, c.class)?, letters_of(&Dt::parse(&tag).name)?);
            (!fits(codes, &letters)).then(|| (tag, want.to_string()))
        })
        .collect();
    let leaving: BTreeSet<&str> = plans.iter().map(|(t, _)| t.as_str()).collect();
    if let Some(pg) = prj.pages.iter().find(|pg| pg.locked && pg.symbols.iter().any(|s: &SymbolInst| leaving.contains(s.tag.as_str()))) {
        return Err(tr_fmt!("Page {} is released: unlock it to rename its devices", pg.name));
    }
    let existing = crate::structure::device_tags(prj);
    let mut taken: BTreeSet<String> = BTreeSet::new();
    let mut renames: Vec<(String, String)> = Vec::new();
    for (tag, want) in &plans {
        let mut new = with_letters(tag, want);
        if taken.contains(&new) || (existing.contains(&new) && !leaving.contains(new.as_str())) {
            let mut reserved = taken.clone();
            reserved.extend(existing.iter().cloned());
            new = prj.next_tag_reserved(&Dt::parse(tag).structure(), want, &reserved);
        }
        taken.insert(new.clone());
        renames.push((tag.clone(), new));
    }
    // Through names of their own first, so that renames into each other's tags do not merge devices.
    let tmp = |i: usize| format!("-~letter_codes~{i}");
    for (i, (from, _)) in renames.iter().enumerate() {
        crate::ops::rename_device(prj, from, &tmp(i));
    }
    for (i, (_, to)) in renames.iter().enumerate() {
        crate::ops::rename_device(prj, &tmp(i), to);
    }
    prj.structures.letters = Some(stored(&to));
    Ok(renames)
}

#[cfg(test)]
mod tests;
