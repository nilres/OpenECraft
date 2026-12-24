use super::*;

#[test]
fn column_names_and_references() {
    assert_eq!(column_name(0), "A");
    assert_eq!(column_name(25), "Z");
    assert_eq!(column_name(26), "AA");
    assert_eq!(column_name(27), "AB");
    assert_eq!(column_name(701), "ZZ");
    assert_eq!(column_name(702), "AAA");
    assert_eq!(column_of("B7"), Some(1));
    assert_eq!(column_of("AA10"), Some(26));
    assert_eq!(column_of("7"), None);
}

#[test]
fn numbers_stay_numbers_and_codes_stay_texts() {
    for n in ["0", "12", "-3.5", "0.25", "1500"] {
        assert!(is_number(n), "{n}");
    }
    for t in ["007", "+5", "1e3", "1.5 mm²", "", " 1", "-K1", "3.", "1.2.3", "1234567890123456"] {
        assert!(!is_number(t), "{t}");
    }
    assert_eq!(number_text("2.0"), "2");
    assert_eq!(number_text("0.30000000000000004"), "0.30000000000000004");
    assert_eq!(number_text("1.5"), "1.5");
}

#[test]
fn round_trip_of_sheets() {
    let rows = vec![
        vec!["Key".to_string(), "Description".into(), "Length".into()],
        vec!["-K1".into(), "Pump & fan <main>\nline 2".into(), "12".into()],
        vec!["007".into(), String::new(), "1.5".into()],
    ];
    let bytes = write(&[("Devices".into(), rows.clone()), ("Bad:/name".into(), vec![vec!["a".into()]])]);
    let sheets = read(&bytes).unwrap();
    assert_eq!(sheets.len(), 2);
    assert_eq!(sheets[0].0, "Devices");
    assert_eq!(sheets[1].0, "Bad__name");
    let mut expected = rows.clone();
    expected[2][1] = String::new();
    assert_eq!(sheets[0].1, expected);
    let csv = first_sheet_csv(&bytes).unwrap();
    assert!(csv.starts_with("Key;Description;Length\n-K1;\"Pump & fan <main>\nline 2\";12\n007;;1.5\n"), "{csv}");
    assert_eq!(rows_of_csv(&csv)[1][1], "Pump & fan <main>\nline 2");
    assert!(read(b"not a zip").is_err());
    assert_eq!(sheet_name("Devices", &["devices".into()]), "Devices 2");
}

#[test]
fn shared_strings_written_by_excel_are_read() {
    let mut z = ZipWriter::new("2026-01-01");
    z.add("xl/workbook.xml", br#"<workbook xmlns:r="x"><sheets><sheet name="Tab" sheetId="1" r:id="rId1"/></sheets></workbook>"#);
    z.add("xl/_rels/workbook.xml.rels", br#"<Relationships><Relationship Id="rId1" Target="worksheets/sheet1.xml"/></Relationships>"#);
    z.add("xl/sharedStrings.xml", br#"<sst><si><t>Tag</t></si><si><r><t>Rich </t></r><r><t>text</t></r></si></sst>"#);
    z.add("xl/worksheets/sheet1.xml", br#"<worksheet><sheetData><row r="1"><c r="A1" t="s"><v>0</v></c><c r="C1" t="s"><v>1</v></c></row><row r="3"><c r="B3"><v>4.0</v></c><c r="C3" t="b"><v>1</v></c></row></sheetData></worksheet>"#);
    let sheets = read(&z.finish()).unwrap();
    assert_eq!(sheets[0].1, vec![vec!["Tag".to_string(), String::new(), "Rich text".into()], vec![], vec![String::new(), "4".into(), "TRUE".into()]]);
}

#[test]
fn row_and_column_references_out_of_range_count_as_missing() {
    let mut z = ZipWriter::new("2026-01-01");
    z.add("xl/workbook.xml", br#"<workbook><sheets><sheet name="Tab" sheetId="1"/></sheets></workbook>"#);
    let sheet = br#"<worksheet><sheetData><row r="0"><c r="A0" t="str"><v>a</v></c></row><row r="99999999999"><c r="AAAAAAAAAAAAAAAAAAAA2" t="str"><v>b</v></c><c r="XFE2" t="str"><v>c</v></c></row></sheetData></worksheet>"#;
    z.add("xl/worksheets/sheet1.xml", sheet);
    let sheets = read(&z.finish()).unwrap();
    assert_eq!(sheets[0].1, vec![vec!["a".to_string()], vec!["b".to_string(), "c".into()]]);
    assert_eq!((column_of("XFD1"), column_of("XFE1"), column_of("AAAA1")), (Some(16383), None, None));
}

/// A workbook of one sheet with the cells `cells` of its first row and the number formats
/// 0 (general), 14 (date), 9 (percent), `own` and 46 (elapsed time) as styles 0 to 4.
fn styled(cells: &str, own: &str, workbook: &str) -> Vec<Vec<Cell>> {
    let mut z = ZipWriter::new("2026-01-01");
    z.add("xl/workbook.xml", format!("<workbook>{workbook}<sheets><sheet name=\"Tab\" sheetId=\"1\"/></sheets></workbook>").as_bytes());
    z.add("xl/styles.xml", format!("<styleSheet><numFmts><numFmt numFmtId=\"164\" formatCode=\"{}\"/></numFmts><cellStyleXfs><xf numFmtId=\"14\"/></cellStyleXfs><cellXfs><xf numFmtId=\"0\"/><xf numFmtId=\"14\"/><xf numFmtId=\"9\"/><xf numFmtId=\"164\"/><xf numFmtId=\"46\"/></cellXfs></styleSheet>", esc(own)).as_bytes());
    z.add("xl/worksheets/sheet1.xml", format!("<worksheet><sheetData><row>{cells}</row></sheetData></worksheet>").as_bytes());
    read_cells(&z.finish()).unwrap().remove(0).1
}

#[test]
fn an_exact_workbook_reads_back_as_written() {
    let texts = ["1.50", "0.40", "-0", "007", "12", "-3.5", "1.5", "=GEN+CAB-K1", "+5", "-K1", "TRUE", "1e3", "12345678901234567890", "3%", "2026-12-23", " a ", "Ω ß 中 \"<&>\"", "a\nb", "#N/A"];
    let rows: Vec<Vec<String>> = std::iter::once(vec!["Key".to_string()]).chain(texts.iter().map(|t| vec![t.to_string()])).collect();
    let bytes = write_exact(&[("Devices".into(), rows.clone())]);
    assert_eq!(read(&bytes).unwrap()[0].1, rows);
    let sheet = |bytes: &[u8]| String::from_utf8(crate::zip::read_entry(bytes, "xl/worksheets/sheet1.xml").unwrap().unwrap()).unwrap();
    // Numbers stay numbers to calculate with; a plain table keeps 1.50 as one too.
    assert!(sheet(&bytes).contains("<c r=\"A8\"><v>1.5</v></c>"));
    assert!(sheet(&write(&[("Report".into(), rows)])).contains("<c r=\"A2\"><v>1.50</v></c>"));
}

#[test]
fn numbers_with_a_format_read_as_the_cell_shows_them() {
    let text = |cell: &str, own: &str| match styled(cell, own, "").remove(0).remove(0) {
        Cell::Text(t) => t,
        other => panic!("{other:?}"),
    };
    let date = |v: &str| text(&format!("<c s=\"1\"><v>{v}</v></c>"), "0");
    // Excel: 46379 is 23 December 2026, 1 is 1 January 1900, 61 the 1 March after the day it invents.
    assert_eq!([date("46379"), date("1"), date("61")], ["2026-12-23", "1900-01-01", "1900-03-01"]);
    assert_eq!([date("46379.5"), date("46379.500011574"), date("0.25")], ["2026-12-23 12:00", "2026-12-23 12:00:01", "06:00"]);
    assert_eq!([date("-1"), date("1e300"), date("")], ["-1", "1e300", ""]);
    assert_eq!(text("<c t=\"d\"><v>2026-12-23T00:00:00</v></c>", "0"), "2026-12-23");
    assert_eq!(text("<c t=\"d\"><v>2026-12-23T14:05:00</v></c>", "0"), "2026-12-23 14:05");
    assert_eq!(text("<c s=\"2\"><v>0.07</v></c>", "0"), "7%");
    assert_eq!(text("<c s=\"4\"><v>1.5</v></c>", "0"), "1.5", "elapsed time");
    let own = |code: &str| text("<c s=\"3\"><v>2</v></c>", code);
    for code in ["dd/mm/yyyy;@", "[$-407]d. mmmm yyyy", "yyyy\\-mm\\-dd"] {
        assert_eq!(own(code), "1900-01-02", "{code}");
    }
    for code in ["General", "0.00", "#,##0.00 \"mm²\"", "0\\ \\m", "[Red]0", "_-* #,##0.00_-", "@", "0 \"%\""] {
        assert_eq!(own(code), "2", "{code}");
    }
    assert_eq!(own("0.0%"), "200%");
    let old_mac = styled("<c s=\"1\"><v>44917</v></c>", "0", "<workbookPr date1904=\"1\"/>");
    assert_eq!(old_mac[0], [Cell::Text("2026-12-23".into())]);
}

#[test]
fn a_small_workbook_that_fills_too_much_memory_is_refused() {
    let workbook = |shared: &str, rows: &str| {
        let mut z = ZipWriter::new("2026-01-01");
        z.add("xl/workbook.xml", b"<workbook><sheets><sheet name=\"Tab\" sheetId=\"1\"/></sheets></workbook>");
        z.add("xl/sharedStrings.xml", format!("<sst><si><t>{shared}</t></si></sst>").as_bytes());
        z.add("xl/worksheets/sheet1.xml", format!("<worksheet><sheetData>{rows}</sheetData></worksheet>").as_bytes());
        z.finish()
    };
    // The last column in every row, and one long text in every cell.
    let wide = workbook("", &"<row><c r=\"XFD1\"/></row>".repeat(3));
    let long = workbook(&"x".repeat(300_000), &"<row><c t=\"s\"><v>0</v></c></row>".repeat(4));
    for file in [wide, long] {
        assert!(read_cells_limited(&file, 1 << 20).unwrap_err().contains("more than 1 MB"));
        assert!(read_cells_limited(&file, 1 << 22).is_ok());
    }
}

#[test]
fn a_cell_without_a_value_is_told_apart() {
    let cells = "<c><f>A1*2</f><v></v></c><c t=\"e\"><f>-K2</f><v>#NAME?</v></c><c t=\"str\"><f>\"\"</f><v></v></c><c><f>1+1</f><v>2</v></c><c s=\"1\"/>";
    let row = styled(cells, "0", "").remove(0);
    let text = |t: &str| Cell::Text(t.into());
    assert_eq!(row, [Cell::Formula("=A1*2".into()), Cell::Error("#NAME?".into()), text(""), text("2"), text("")]);
}
