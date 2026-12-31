use super::*;

/// A file with a page, `before` in front of it and a table said to be at `table`, by default where it is.
fn file(before: &str, table: Option<usize>) -> Vec<u8> {
    let mut out = before.as_bytes().to_vec();
    out.extend(b"%PDF-1.4\n");
    let mut places = String::new();
    for (n, body) in ["<< /Type /Catalog /Pages 2 0 R >>", "<< /Type /Pages /Count 1 /Kids [3 0 R] >>", "<< /Type /Page /Parent 2 0 R >>"].iter().enumerate() {
        places += &format!("{:010} 00000 n \n", out.len() - before.len());
        out.extend(format!("{} 0 obj\n{body}\nendobj\n", n + 1).into_bytes());
    }
    let at = table.unwrap_or(out.len() - before.len());
    out.extend(format!("xref\n0 4\n0000000000 65535 f \n{places}trailer\n<< /Size 4 /Root 1 0 R >>\nstartxref\n{at}\n%%EOF\n").into_bytes());
    out
}

#[test]
fn a_wrong_place_of_the_table_behind_something_in_front_is_no_crash() {
    let before = "x".repeat(300) + "\n";
    let size = file(&before, None).len();
    // Within the file, but not together with what stands in front.
    for table in [None, Some(size - 20), Some(size - 1), Some(size), Some(usize::MAX)] {
        let (objects, end) = read(&file(&before, table)).unwrap();
        assert!(usable(&objects, &end), "{table:?}");
        assert_eq!(objects.objects.len(), 3);
    }
}

#[test]
fn places_behind_the_end_are_no_object() {
    let s = file("", None);
    for at in [s.len() - 1, s.len(), s.len() + 1, usize::MAX] {
        assert_eq!(head(&s, at), None);
        assert!(section(&s, at, &mut HashMap::new()).is_none());
    }
}

#[test]
fn a_file_without_a_page_says_so() {
    let nothing = format!("{}%PDF-1.4\nstartxref\n1\n%%EOF", "x".repeat(100));
    assert!(read(nothing.as_bytes()).is_err_and(|e| e == tr("The PDF file has no pages")));
}
