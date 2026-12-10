use super::*;
use crate::lighting::calculate;
use crate::lighting::tests::{lamp, place, room};
use openecraft_i18n::{with_lang, Lang};

const CEILING: &str = "GEN.LAMP-CEILING-LED";

#[test]
fn the_table_lists_the_rooms_that_have_light_or_ask_for_it() {
    with_lang(Lang::En, || {
        let (mut prj, ri) = room();
        // A room that says nothing is no row.
        assert!(rooms(&prj).is_empty() && table(&prj).rows.is_empty());
        // A room that asks for light without luminaires: no light.
        prj.layout.enclosures[ri].lighting.usage = "corridor".into();
        let t = table(&prj);
        assert_eq!(t.headers.len(), t.widths.len());
        assert_eq!(t.rows, [["+R1", "Corridor", "100 lx, uniformity 0.4", "0", "0", "0.00", "0", "0", "0", "0.0", "No light"].map(String::from).to_vec()]);
        // With a luminaire the row has the numbers of the calculation.
        place(&mut prj, ri, CEILING, [2000.0, 1500.0]);
        let c = calculate(&prj, ri).unwrap();
        let row = &table(&prj).rows[0];
        assert_eq!(row[3..6], [format!("{:.0}", c.average), format!("{:.0}", c.minimum), format!("{:.2}", c.uniformity)]);
        assert_eq!(row[6..10], ["1", "2000", "18", "1.5"].map(String::from));
        assert_eq!(row[10], if c.meets(&crate::lighting::target(&prj.layout.enclosures[ri].lighting).unwrap()) { "Reached" } else { "Not reached" });
        // A luminaire that stays dark is counted apart; a room that asks for nothing says so.
        lamp(&mut prj, "X.DARK", |p| {
            p.photometry = None;
            p.tech_data = "Ceiling mounting: yes".into();
        });
        place(&mut prj, ri, "X.DARK", [1000.0, 1000.0]);
        prj.layout.enclosures[ri].lighting.usage.clear();
        let row = &table(&prj).rows[0];
        assert_eq!((row[1].as_str(), row[2].as_str(), row[6].as_str(), row[10].as_str()), ("", "", "1 + 1", "Nothing required"));
    });
}

#[test]
fn the_verdict_holds_the_result_against_the_room() {
    let (mut prj, ri) = room();
    let dark = calculate(&prj, ri).unwrap();
    assert_eq!(Verdict::of(&prj.layout.enclosures[ri].lighting, &dark), Verdict::NoLight);
    place(&mut prj, ri, CEILING, [2000.0, 1500.0]);
    let c = calculate(&prj, ri).unwrap();
    let l = &mut prj.layout.enclosures[ri].lighting;
    assert_eq!(Verdict::of(l, &c), Verdict::NothingRequired);
    l.required = 20.0;
    assert_eq!(Verdict::of(l, &c), Verdict::Reached);
    l.required = 2000.0;
    assert_eq!(Verdict::of(l, &c), Verdict::NotReached);
    assert_eq!(required(l), with_lang(Lang::En, || required(l)));
    assert_eq!(with_lang(Lang::De, || required(l)), "2000 lx");
    l.uniformity = 0.5;
    assert_eq!(with_lang(Lang::De, || required(l)), "2000 lx, Gleichmäßigkeit 0.5");
}

#[test]
fn the_sheet_of_a_room_says_what_was_asked_found_and_used() {
    with_lang(Lang::En, || {
        let (mut prj, ri) = room();
        prj.layout.enclosures[ri].lighting.usage = "office".into();
        lamp(&mut prj, "X.OWN", |p| {
            p.description = "Panel of the project".into();
            p.photometry = None;
            p.tech_data = "Luminous flux: 1500 lm\nCeiling mounting: yes".into();
        });
        for x in [1000.0, 3000.0] {
            place(&mut prj, ri, CEILING, [x, 1000.0]);
        }
        place(&mut prj, ri, "X.OWN", [2000.0, 2000.0]);
        let e = &prj.layout.enclosures[ri];
        let asked = inputs(e);
        let value = |lines: &[Line], name: &str| lines.iter().find(|l| l.0 == name).map(|l| l.1.clone());
        assert_eq!(value(&asked, "Use").as_deref(), Some("Office"));
        assert_eq!(value(&asked, "Required illuminance").as_deref(), Some("500 lx"));
        assert_eq!(value(&asked, "Required uniformity").as_deref(), Some("0.60"));
        assert_eq!(value(&asked, "Height of the room").as_deref(), Some("2800 mm"));
        assert_eq!(value(&asked, "Working plane"), Some(format!("{:.0} mm above the floor", e.lighting.plane)));
        assert_eq!(value(&asked, "Maintenance factor"), Some(format!("{:.2}", e.lighting.maintenance)));
        let c = calculate(&prj, ri).unwrap();
        let found = results(&c);
        assert_eq!(value(&found, "Average illuminance"), Some(format!("{:.0} lx", c.average)));
        assert_eq!(value(&found, "Luminous flux").as_deref(), Some("5500 lm"));
        assert_eq!(value(&found, "Floor area").as_deref(), Some("12.0 m\u{b2}"));
        assert!(value(&found, "Points of the calculation").unwrap().ends_with(" m apart"));
        // The luminaires part by part, in the order they first hang in.
        let used = fittings(&prj, ri);
        assert_eq!(used.iter().map(|f| (f.part.as_str(), f.count, f.flux)).collect::<Vec<_>>(), [(CEILING, 2, 2000.0), ("X.OWN", 1, 1500.0)]);
        assert_eq!((used[1].description.as_str(), used[1].source, used[1].light()), ("Panel of the project", Source::Flux, "Estimated"));
        assert_eq!((used[0].source, used[0].light()), (Source::File, "File"));
        // The notes: the verdict, what was estimated, and that it is a planning aid.
        let said = notes(&e.lighting, &c);
        assert_eq!(said.len(), 3);
        assert_eq!(said[0], "The required values are not reached");
        assert!(said[1].starts_with("A luminaire is calculated from its luminous flux alone") && said[2].starts_with("A planning aid, not a verification"));
        // A room without anything: only the planning aid, and no light.
        let (prj, ri) = room();
        let c = calculate(&prj, ri).unwrap();
        assert_eq!(notes(&prj.layout.enclosures[ri].lighting, &c).len(), 2);
        assert!(inputs(&prj.layout.enclosures[ri]).iter().all(|l| l.0 != "Use" && l.0 != "Required illuminance"));
    });
}
