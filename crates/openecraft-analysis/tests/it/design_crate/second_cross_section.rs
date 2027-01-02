use openecraft_core::issue::Severity;
use openecraft_core::model::*;
use openecraft_core::netlist::{connections, Netlist};
use openecraft_core::second_cross_section::{fits, problems};

fn with_second(mut prj: Project, tag: &str, second: &str) -> Project {
    let c = prj.cables.iter_mut().find(|c| c.tag == tag).unwrap();
    c.values.insert(Cable::ALTERNATIVE_CROSS_SECTION.into(), second.into());
    prj
}

#[test]
fn the_usual_pairs_fit_and_two_sizes_apart_do_not() {
    let pairs = [
        ("0.25 mm²", "24 AWG"), ("0.5 mm²", "20 AWG"), ("0.75 mm²", "18 AWG"), ("1.0", "18 AWG"), ("1.5 mm²", "16 AWG"), ("2.5 mm²", "14 AWG"),
        ("4", "12 AWG"), ("6", "10 AWG"), ("10", "8 AWG"), ("16", "6 AWG"), ("25", "4 AWG"), ("35", "2 AWG"), ("50", "1/0 AWG"), ("70", "2/0 AWG"),
        ("95", "3/0 AWG"), ("120", "4/0 AWG"), ("120", "250 kcmil"), ("150", "300 kcmil"), ("14 AWG", "2.5 mm²"), ("1,5", "1.5 mm²"),
    ];
    for (a, b) in pairs {
        assert_eq!(fits(a, b), Some(true), "{a} beside {b}");
    }
    for (a, b) in [("2.5 mm²", "16 AWG"), ("1.5 mm²", "12 AWG"), ("16 AWG", "2.5 mm²"), ("1.5 mm²", "16")] {
        assert_eq!(fits(a, b), Some(false), "{a} beside {b}");
    }
    for (a, b) in [("", "16 AWG"), ("3x120+70", "4/0 AWG"), ("1.5 mm²", "thick")] {
        assert_eq!(fits(a, b), None, "{a} beside {b}");
    }
}

#[test]
fn a_pair_that_does_not_fit_is_named_and_one_without_a_size_is_not_verified() {
    let cables = [("-W1", "2.5 mm²", "16 AWG"), ("-W2", "1.5 mm²", "16 AWG"), ("-W3", "", "16 AWG"), ("-W4", "1.5 mm²", " ")]
        .into_iter()
        .enumerate()
        .map(|(i, (tag, main, second))| {
            let values = [(Cable::ALTERNATIVE_CROSS_SECTION.to_string(), second.to_string())].into();
            Cable { id: 900 + i as u64, tag: tag.into(), cross_section: main.into(), values, ..Default::default() }
        })
        .collect();
    let prj = Project { cables, ..Default::default() };
    let found: Vec<(Severity, String)> = problems(&prj).iter().map(|i| (i.severity, i.message())).collect();
    assert_eq!(found.len(), 2, "{found:?}");
    assert_eq!(found[0], (Severity::Warning, "-W1: alternative cross-section 16 AWG does not fit the cross-section 2.5 mm², which the calculations take".into()));
    assert!(found[1].0 == Severity::Info && found[1].1.ends_with(": -W3"), "{found:?}");
}

/// Whatever the second value says, the sizing answers the same.
#[test]
fn the_calculations_take_the_cross_section_of_the_cable() {
    let answers = |prj: &Project| {
        let (nl, open) = (Netlist::build(prj, true), Netlist::build(prj, false));
        let conns = connections(prj, &nl, &open);
        let sizing: Vec<String> = openecraft_core::sizing::problems(prj, &nl, &open, &conns, &openecraft_core::shortcircuit::rated_bars(prj, &nl)).iter().map(|i| i.message()).collect();
        let sizes: Vec<String> = conns.iter().map(|c| c.cross_section.clone()).collect();
        (format!("{:?}", (openecraft_core::sizing::cable_drops(prj, &conns), openecraft_core::sizing::overloads(prj, &nl, &open))), sizing, sizes)
    };
    let prj = openecraft_core::sample::demo_project();
    let before = answers(&prj);
    let tags: Vec<String> = prj.cables.iter().filter(|c| !c.cross_section.is_empty()).map(|c| c.tag.clone()).collect();
    assert!(!tags.is_empty() && before.2.iter().any(|s| !s.is_empty()));
    let other = tags.iter().fold(prj, |prj, tag| with_second(prj, tag, "30 AWG"));
    assert_eq!(answers(&other), before);
    assert_eq!(problems(&other).iter().filter(|i| i.severity == Severity::Warning).count(), tags.len());
}
