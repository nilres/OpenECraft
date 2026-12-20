use openecraft_core::design_spec::{build, DesignSpec, SAMPLE};

/// Roadmap 6.9: the sample specification yields pages that pass every built-in check.
#[test]
fn the_sample_specification_passes_every_check() {
    let prj = build(&DesignSpec::from_json(SAMPLE).unwrap()).unwrap();
    let an = openecraft_core::analysis::Analysis::build(&prj);
    let mut problems = Vec::new();
    for c in openecraft_analysis::checks::builtin() {
        for i in (c.run)(&prj, &an).unwrap_or_default() {
            if i.severity <= openecraft_core::issue::Severity::Warning {
                problems.push(format!("{}: {:?} {} (page {:?})", c.name, i.severity, i.message(), i.target.map(|(page, _)| &prj.pages[page].description)));
            }
        }
    }
    assert!(problems.is_empty(), "{problems:#?}");
}
