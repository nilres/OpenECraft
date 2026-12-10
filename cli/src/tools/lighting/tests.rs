use super::*;
use crate::testing::*;
use serde_json::json;

#[test]
fn a_light_distribution_read_from_a_file_is_one_named_step() {
    assert!(TOOLS.iter().all(|t| t.needs_project));
    let mut s = session();
    run(&mut s, "new_project", json!({ "name": "Light" })).unwrap();
    let dir = temp_dir("photometry-step");
    let file = dir.join("Downlight 7W.IES");
    std::fs::write(&file, "IESNA:LM-63-2002\n[LUMINAIRE] Test downlight\nTILT=NONE\n1 1000 1 3 1 1 2 0.1 0.1 0\n1 1 10\n0 45 90\n0\n300 200 0\n").unwrap();
    let path = file.to_str().unwrap();
    let r = one_step(&mut s, "import_photometry", json!({ "path": path, "part": "GEN.LAMP-DOWNLIGHT-LED" }), "import_photometry");
    assert_eq!((r["part"].as_str(), r["light"].as_str(), r["photometry"]["name"].as_str(), r["photometry"]["peak"].as_f64()), (Some("GEN.LAMP-DOWNLIGHT-LED"), Some("file"), Some("Test downlight"), Some(300.0)));
    let part = s.project().unwrap().parts.iter().find(|p| p.number == "GEN.LAMP-DOWNLIGHT-LED").unwrap();
    assert_eq!(part.photometry.as_ref().map(|p| p.max_intensity()), Some(300.0));
    // An unknown part, a missing file, a file that is no light distribution.
    refused(&mut s, "import_photometry", json!({ "path": path, "part": "NO.SUCH-PART" }));
    refused(&mut s, "import_photometry", json!({ "path": dir.join("none.ies").to_str().unwrap(), "part": "GEN.LAMP-DOWNLIGHT-LED" }));
    let text = dir.join("notes.txt");
    std::fs::write(&text, "no light").unwrap();
    refused(&mut s, "import_photometry", json!({ "path": text.to_str().unwrap(), "part": "GEN.LAMP-DOWNLIGHT-LED" }));
    // The commands of the plugin see it.
    let taken = run(&mut s, "set_part_photometry", json!({ "part": "GEN.LAMP-DOWNLIGHT-LED", "remove": true })).unwrap();
    assert_eq!((taken["light"].as_str(), taken["flux"].as_f64()), (Some("flux"), Some(600.0)));
}
