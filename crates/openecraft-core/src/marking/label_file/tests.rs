use super::*;
use crate::marking::{builtin_schemes, LabelFile};
use crate::sample::demo_project;

fn demo() -> (Project, Analysis) {
    let mut prj = demo_project();
    prj.info.name = "R&D line".into();
    let an = Analysis::build(&prj);
    (prj, an)
}

fn builtin(name: &str) -> Scheme {
    builtin_schemes().into_iter().find(|s| s.name == name).unwrap()
}

#[test]
fn the_two_built_in_files_write_the_same_labels() {
    let (prj, an) = demo();
    let texts: Vec<String> = by_material(&markers(&prj, &an.index, &an.connections)).into_iter().flat_map(|m| std::iter::repeat_n(m.text.clone(), m.count as usize)).collect();
    let file = label_file(&prj, &an, &builtin("Text, 4 x 10"), None).unwrap();
    let pages = texts.len().div_ceil(40);
    assert!(pages > 0 && texts.len() > 4);
    let lines: Vec<&str> = file.lines().collect();
    assert_eq!(lines[0], format!("R&D line, {}", prj.info.date));
    assert_eq!(lines[1], texts[..4].join("\t"));
    assert_eq!(*lines.last().unwrap(), format!("{pages} / {pages}"));
    let written: Vec<&str> = lines.iter().filter(|l| !l.starts_with("R&D line") && !l.contains(" / ")).flat_map(|l| l.split('\t')).collect();
    assert_eq!(written, texts);

    let xml = label_file(&prj, &an, &Scheme { one_row_per_label: true, ..builtin("XML") }, None).unwrap();
    let root = crate::xml::parse(&xml).unwrap();
    assert_eq!(root.name, "labels");
    let of = |l: &crate::xml::Element| l.children("value").find(|v| v.attr("name") == Some("Text")).unwrap().text.clone();
    assert_eq!(root.children("label").map(of).collect::<Vec<_>>(), texts);
}

#[test]
fn texts_with_several_lines_stand_side_by_side() {
    assert_eq!(side_by_side(&["a\n1".into(), "b".into()], " | "), "a | b\n1 | \n");
    let (prj, an) = demo();
    let mut s = Scheme { categories: vec![crate::marking::Category::Cable], file: Box::new(LabelFile { header: "<job name=\"{project}\" n=\"{labels}\">".into(), label: "<l>{Text}{unknown}</l>".into(), footer: "</job>".into(), format: FileFormat::Xml, ..Default::default() }), ..Default::default() };
    let n = prj.cables.len() * 2;
    let file = label_file(&prj, &an, &s, Some(3)).unwrap();
    assert!(file.starts_with(&format!("<job name=\"R&amp;D line\" n=\"{}\">\n<l>{}{{unknown}}</l>\n", n * 3, prj.cables[0].tag)), "{file}");
    assert!(file.ends_with("</l>\n</job>\n"));
    // Without a text of the label: the columns with the separator, the count in its column.
    *s.file = LabelFile::default();
    s.columns = vec![crate::marking::Column::Text, crate::marking::Column::Count];
    s.separator = ",".into();
    assert_eq!(label_file(&prj, &an, &s, None).unwrap().lines().next(), Some(format!("{},2", prj.cables[0].tag).as_str()));
}

#[test]
fn a_label_text_names_the_data_of_the_part() {
    let (mut prj, an) = demo();
    prj.cables[0].part = "C-1".into();
    prj.parts.push(crate::parts::Part { number: "C-1".into(), manufacturer: "Maker".into(), ..Default::default() });
    let s = Scheme { categories: vec![crate::marking::Category::Cable], file: Box::new(LabelFile { label: "{Text}: {PartNumber} {Manufacturer}".into(), ..Default::default() }), ..Default::default() };
    assert_eq!(label_file(&prj, &an, &s, None).unwrap().lines().next(), Some(format!("{}: C-1 Maker", prj.cables[0].tag).as_str()));
}

#[test]
fn a_character_the_set_does_not_have_is_named() {
    let of = |encoding| Scheme { bom: true, file: Box::new(LabelFile { encoding, ..Default::default() }), ..Default::default() };
    assert_eq!(encode("Ö", &of(Encoding::Utf8)).unwrap(), "\u{feff}Ö".as_bytes());
    assert_eq!(encode("Ö", &of(Encoding::Utf16)).unwrap(), [0xff, 0xfe, 0xd6, 0]);
    assert_eq!(encode("Ö€–", &of(Encoding::Windows1252)).unwrap(), [0xd6, 0x80, 0x96]);
    let error = encode("Ω 端 Ω", &of(Encoding::Windows1252)).unwrap_err();
    assert!(error.contains("Ω 端"), "{error}");
}

#[test]
fn a_report_that_is_not_there_is_refused() {
    let (prj, an) = demo();
    let s = Scheme { file: Box::new(LabelFile { report: "nope".into(), ..Default::default() }), ..Default::default() };
    assert!(label_file(&prj, &an, &s, None).unwrap_err().contains("nope"));
    assert!(check(&Scheme { file: Box::new(LabelFile { report_scheme: "A".into(), ..Default::default() }), ..Default::default() }).is_err());
}

#[test]
fn a_number_of_repetitions_no_memory_holds_is_refused() {
    let (prj, an) = demo();
    let scheme = builtin("Text, 4 x 10");
    for repeat in [1_000_000, u32::MAX] {
        assert!(label_file(&prj, &an, &scheme, Some(repeat)).unwrap_err().contains(&repeat.to_string()));
        let stored = Scheme { file: Box::new(LabelFile { repeat, ..(*scheme.file).clone() }), ..scheme.clone() };
        assert!(label_file(&prj, &an, &stored, None).is_err());
    }
    assert!(label_file(&prj, &an, &scheme, Some(1_000)).is_ok());
}
