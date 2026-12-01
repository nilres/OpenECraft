//! Generic meter cabinets after DIN VDE 0603-1 and VDE-AR-N 4100: empty cabinets with a
//! field grid of 250 mm wide fields and 150 mm high rows, the meter, distribution,
//! media and blind panels for their fields, and the devices of the connection rooms
//! (selective main circuit breakers, main switches, main line branch terminals,
//! combined arresters) and the meters the metering point operator provides. They stand
//! in for the parts of a manufacturer whose catalog lacks one.

use super::C;
use crate::FnKind::{self, *};

const SD: &str = "Safety devices";
const MAIN3: &str = "1 3 5 2 4 6";
/// Rows of the generic cabinets and panels.
pub(crate) const ROWS: [u32; 2] = [7, 9];

fn tech(lines: &[(&str, String)]) -> String {
    lines.iter().map(|(k, v)| format!("{k}: {v}")).collect::<Vec<_>>().join("\n")
}

/// The panels of `rows` rows: number, description, subgroup, price, part data.
fn panels(rows: u32) -> Vec<(String, String, &'static str, f32, String)> {
    let h = 150 * rows;
    let size = format!("{h} x 250 mm");
    let common = |extra: &[(&str, String)]| {
        let mut l = vec![("Fields", "1".to_string()), ("Rows", rows.to_string()), ("Panel", size.clone())];
        l.extend(extra.iter().cloned());
        tech(&l)
    };
    let meter = |places: &str| {
        common(&[
            ("Meter places", places.to_string()),
            ("Module spaces", (12 * rows).to_string()),
            ("Rated current", "63 A".into()),
            ("Network", "TN-S, TT".into()),
            ("Poles", "5".into()),
            ("Meter wiring", "10 mm²".into()),
            ("Room for additional devices", "150 mm".into()),
            ("Standard", "DIN VDE 0603-1, VDE-AR-N 4100".into()),
        ])
    };
    vec![
        (
            format!("GEN.MP-EHZ1-{rows}"),
            format!("Meter panel, complete and wired, 1 meter place for electronic meters (eHZ) on a BKE-I adapter, wiring 10 mm², 63 A, prepared for selective main circuit breakers, main line branch terminal after the meter, room for additional devices (RfZ), 1 field width, {rows} rows, {size}"),
            "Meter panel",
            465.0,
            meter("1 (eHZ, BKE-I)"),
        ),
        (
            format!("GEN.MP-EHZ2-{rows}"),
            format!("Meter panel, complete and wired, 2 meter places for electronic meters (eHZ) on BKE-I adapters, wiring 10 mm², 63 A, prepared for selective main circuit breakers, main line branch terminals after the meters, room for additional devices (RfZ), 1 field width, {rows} rows, {size}"),
            "Meter panel",
            720.0,
            meter("2 (eHZ, BKE-I)"),
        ),
        (
            format!("GEN.MP-3PT1-{rows}"),
            format!("Meter panel, complete and wired, 1 meter place for 3-point mounting, wiring 10 mm², 63 A, prepared for selective main circuit breakers, main line branch terminal after the meter, room for additional devices (RfZ), 1 field width, {rows} rows, {size}"),
            "Meter panel",
            495.0,
            meter("1 (3-point mounting)"),
        ),
        (
            format!("GEN.DP-APZ-{rows}"),
            format!("Distribution panel with connection point zone (APZ) at the top, mounting rails, N/PE terminals, 1 field width, {rows} rows, {size}"),
            "Distribution panel",
            390.0,
            common(&[
                ("Module spaces", (12 * (rows - 2)).to_string()),
                ("Row spacing", "150 mm".into()),
                ("Device rows", (rows - 2).to_string()),
                ("Connection point zone", "yes".into()),
            ]),
        ),
        (
            format!("GEN.DP-{rows}"),
            format!("Distribution panel with mounting rails, N/PE terminals, 1 field width, {rows} rows, {size}"),
            "Distribution panel",
            255.0,
            common(&[("Module spaces", (12 * rows).to_string()), ("Row spacing", "150 mm".into()), ("Device rows", rows.to_string()), ("Connection point zone", "no".into())]),
        ),
        (
            format!("GEN.MEDIA-{rows}"),
            format!("Media panel with perforated mounting plates, 1 field width, {rows} rows, {size}"),
            "Media panel",
            240.0,
            common(&[("Mounting plates", rows.to_string())]),
        ),
        (format!("GEN.BLIND-{rows}"), format!("Blind panel, 1 field width, {rows} rows, {size}"), "Blind panel", 85.0, common(&[])),
    ]
}

pub(super) fn parts(c: &mut C) {
    for amps in [35, 50, 63] {
        let p = c.add(
            &format!("GEN.SLS-3P-E{amps}"),
            &format!("Selective main circuit breaker 3P E{amps} A, for the 40 mm busbar system of the connection room before the meter, sealable"),
            SD,
            "Selective main circuit breaker",
            "F",
            118.0,
            (81.0, 158.0, 116.0, 0.7),
            &[(Breaker3, MAIN3)],
        );
        p.current = format!("{amps} A");
        p.mounting = "Busbar 40 mm".into();
        p.tech_data = tech(&[
            ("Characteristic", "E".into()),
            ("Poles", "3".into()),
            ("Breaking capacity", "25 kA".into()),
            ("Modules", "4.5".into()),
            ("Power loss", "9 W".into()),
            ("Standard", "DIN VDE 0645".into()),
        ]);
    }
    let p = c.add("GEN.MS-3P-63A-DIN", "Main switch 3P 63 A for mounting rails, lockable, for the connection room after the meter", SD, "Main switch", "Q", 42.0, (52.5, 90.0, 70.0, 0.3), &[(Disconnector3, MAIN3)]);
    p.current = "63 A".into();
    p.tech_data = tech(&[("Poles", "3".into()), ("Modules", "3".into()), ("Power loss", "4 W".into())]);
    let p = c.add(
        "GEN.SPD-T1T2-3P1",
        "Combined arrester type 1 + 2, 3+1 circuit, 12.5 kA per pole, for the connection room before the meter",
        SD,
        "Surge protection",
        "F",
        265.0,
        (72.0, 90.0, 68.0, 0.5),
        &[(SurgeProtection, "L1 PE"), (SurgeProtection, "L2 PE"), (SurgeProtection, "L3 PE"), (SurgeProtection, "N PE")],
    );
    p.voltage = "255 V AC".into();
    p.tech_data = tech(&[
        ("Type", "1 + 2 (T1 + T2)".into()),
        ("Lightning impulse current Iimp", "12.5 kA per pole".into()),
        ("Voltage protection level Up", "1.5 kV".into()),
        ("Circuit", "3+1".into()),
        ("System", "TN-S, TT".into()),
        ("Modules", "4".into()),
    ]);
    let p = c.add("GEN.HLAK-5P-25", "Main line branch terminal 5-pole up to 25 mm², sealable cover", "Terminals", "Branch terminal", "X", 34.0, (90.0, 90.0, 60.0, 0.25), &[]);
    p.tech_data = tech(&[("Poles", "5".into()), ("Cross-section", "25 mm²".into()), ("Modules", "5".into())]);
    for amps in [20, 25, 32] {
        let p = c.add(&format!("GEN.MCB-3P-C{amps}"), &format!("Miniature circuit breaker 3P C{amps}"), SD, "Circuit breaker", "Q", 29.0 + amps as f32 / 4.0, (54.0, 90.0, 70.0, 0.36), &[(Breaker3, MAIN3)]);
        p.current = format!("{amps} A");
        p.tech_data = tech(&[("Characteristic", "C".into()), ("Breaking capacity", "6 kA".into()), ("Poles", "3".into()), ("Power loss", "7 W".into())]);
    }
    let p = c.add("GEN.RCCB-4P-63A-30MA", "Residual current circuit breaker 4P 63 A, 30 mA, type A", SD, "Residual current device", "F", 82.0, (72.0, 90.0, 70.0, 0.4), &[(ResidualCurrent, "1 3 5 N 2 4 6 N'")]);
    p.current = "63 A".into();
    p.tech_data = tech(&[("Rated residual current", "30 mA".into()), ("Type", "A".into()), ("Poles", "4".into()), ("Power loss", "6 W".into())]);
    let p = c.add("GEN.RCCB-4P-40A-30MA-B", "Residual current circuit breaker 4P 40 A, 30 mA, type B", SD, "Residual current device", "F", 380.0, (72.0, 90.0, 70.0, 0.45), &[(ResidualCurrent, "1 3 5 N 2 4 6 N'")]);
    p.current = "40 A".into();
    p.tech_data = tech(&[("Rated residual current", "30 mA".into()), ("Type", "B (AC, pulsating and smooth DC residual currents)".into()), ("Poles", "4".into()), ("Power loss", "6 W".into())]);
    let meter = |c: &mut C, number: &str, desc: &str, mounting: &str| {
        let p = c.add(number, desc, "Measuring instruments", "Energy meter", "P", 0.0, (0.0, 0.0, 0.0, 0.8), &[(FnKind::Meter, "1 3 5 N 2 4 6 N'")]);
        p.voltage = "3 x 230/400 V AC".into();
        p.current = "5 (60) A".into();
        p.mounting.clear();
        p.tech_data = format!("Accuracy class: B (MID)\nMounting: {mounting}");
    };
    meter(c, "GEN.METER-EHZ", "Electronic household meter (eHZ) 3-phase, direct, for BKE-I contact adapters (provided by the metering point operator)", "eHZ, BKE-I");
    meter(c, "GEN.METER-3PT", "Energy meter 3-phase, direct, for 3-point mounting (provided by the metering point operator)", "3-point mounting (DIN VDE 0603)");

    for rows in ROWS {
        let list = panels(rows);
        for (number, desc, subgroup, price, data) in &list {
            let p = c.add(number, desc, "Mounting", subgroup, "", *price, (250.0, (150 * rows) as f32, 160.0, 4.5), &[]);
            p.mounting.clear();
            p.tech_data = data.clone();
        }
        for fields in 1..=4u32 {
            let (w, h) = (250 * fields + 50, 150 * rows + 50);
            let p = c.add(
                &format!("GEN.MC-{fields}F-{rows}R"),
                &format!("Meter cabinet, empty, with door, {fields} field widths, {rows} rows, {h} x {w} x 215 mm, IP44, protection class II, for meter, distribution and media panels"),
                "Mounting",
                "Enclosure",
                "",
                260.0 + 190.0 * fields as f32 + 30.0 * rows as f32,
                (w as f32, h as f32, 215.0, 8.0 + 5.0 * fields as f32),
                &[],
            );
            p.mounting = "Wall".into();
            p.tech_data = tech(&[
                ("Protection", "IP44".into()),
                ("Protection class", "II".into()),
                ("Fields", fields.to_string()),
                ("Rows", rows.to_string()),
                ("Module spaces", (12 * rows * fields).to_string()),
                ("Rated current", "250 A".into()),
                ("Mounting type", "surface, flush with trim frame".into()),
                ("Standard", "DIN VDE 0603-1, DIN 43870-1, DIN EN 61439-3".into()),
            ]);
            p.accessories = list.iter().map(|l| l.0.clone()).collect();
        }
    }
}
