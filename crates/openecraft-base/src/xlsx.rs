//! Excel workbooks (Office Open XML, `.xlsx`): writing tables as sheets (bold, frozen
//! header row with filter, column widths, numbers as numbers) and reading the cells of
//! all sheets as text, for the round trip of tables and reports through a spreadsheet.

use crate::format_lang::{date_text, days_from_civil};
use crate::xml::{self, esc, Element};
use crate::zip::{read_zip, ZipWriter, MAX_UNPACKED};
use openecraft_i18n::{tr, tr_fmt};
use std::collections::HashMap;
use std::fmt::Write;

/// A sheet: name and rows of cells (the first row is the header).
pub type Sheet<C = String> = (String, Vec<Vec<C>>);

/// A cell as it is read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Cell {
    Text(String),
    /// An error of the spreadsheet (`#NAME?`).
    Error(String),
    /// A formula no spreadsheet has calculated: a script wrote it (`=A1*2`).
    Formula(String),
}

const MAIN: &str = "http://schemas.openxmlformats.org/spreadsheetml/2006/main";
const REL: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const PKG_REL: &str = "http://schemas.openxmlformats.org/package/2006/relationships";

/// Column letters of a 0-based index (`0` → `A`, `27` → `AB`).
pub fn column_name(mut i: usize) -> String {
    let mut s = Vec::new();
    loop {
        s.push(b'A' + (i % 26) as u8);
        if i < 26 {
            break;
        }
        i = i / 26 - 1;
    }
    s.reverse();
    String::from_utf8(s).unwrap_or_default()
}

/// Most rows and columns of a sheet (Excel's limits, `XFD1048576`).
const MAX_ROWS: usize = 1 << 20;
const MAX_COLUMNS: usize = 1 << 14;

/// 0-based column of a cell reference (`B7` → 1); None beyond the last column.
fn column_of(r: &str) -> Option<usize> {
    let letters: Vec<u8> = r.bytes().take_while(u8::is_ascii_alphabetic).map(|b| b.to_ascii_uppercase()).collect();
    if letters.is_empty() || letters.len() > 3 {
        return None;
    }
    Some(letters.iter().fold(0usize, |n, b| n * 26 + (b - b'A' + 1) as usize) - 1).filter(|c| *c < MAX_COLUMNS)
}

/// A cell value written as number: plain decimals without leading zeros or signs that
/// a spreadsheet would change (`007`, `+5`, `1e3` stay texts).
fn is_number(s: &str) -> bool {
    let t = s.trim();
    if t.is_empty() || t != s || t.len() > 15 || t.starts_with('+') || t.contains(['e', 'E']) {
        return false;
    }
    let digits = t.strip_prefix('-').unwrap_or(t);
    let int = digits.split('.').next().unwrap_or("");
    if int.len() > 1 && int.starts_with('0') {
        return false;
    }
    digits.split('.').count() <= 2 && !int.is_empty() && digits.chars().all(|c| c.is_ascii_digit() || c == '.') && !digits.ends_with('.')
}

/// Removes characters XML cannot hold.
fn clean(s: &str) -> String {
    s.chars().filter(|c| matches!(c, '\t' | '\n' | '\r') || *c >= ' ').collect()
}

/// Sheet name as Excel allows it (31 characters, no `[]:*?/\`), unique.
fn sheet_name(name: &str, used: &[String]) -> String {
    let base: String = name.chars().map(|c| if "[]:*?/\\".contains(c) { '_' } else { c }).take(28).collect();
    let base = if base.trim().is_empty() { "Sheet".to_string() } else { base };
    let mut n = base.clone();
    let mut k = 2;
    while used.iter().any(|u| u.eq_ignore_ascii_case(&n)) {
        n = format!("{base} {k}");
        k += 1;
    }
    n
}

/// `exact`: every cell reads back as the text it is, so a number a spreadsheet writes in
/// another way (`1.50`) is a text.
fn sheet_xml(rows: &[Vec<String>], exact: bool) -> String {
    let cols = rows.iter().map(Vec::len).max().unwrap_or(0);
    let mut out = format!("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<worksheet xmlns=\"{MAIN}\">");
    if !rows.is_empty() {
        out.push_str("<sheetViews><sheetView workbookViewId=\"0\"><pane ySplit=\"1\" topLeftCell=\"A2\" activePane=\"bottomLeft\" state=\"frozen\"/></sheetView></sheetViews>");
    }
    if cols > 0 {
        out.push_str("<cols>");
        for c in 0..cols {
            let widest = rows.iter().filter_map(|r| r.get(c)).map(|v| v.lines().map(|l| l.chars().count()).max().unwrap_or(0)).max().unwrap_or(0);
            let _ = write!(out, "<col min=\"{0}\" max=\"{0}\" width=\"{1}\" customWidth=\"1\"/>", c + 1, (widest as f32 * 1.1 + 2.0).clamp(6.0, 60.0));
        }
        out.push_str("</cols>");
    }
    out.push_str("<sheetData>");
    for (ri, row) in rows.iter().enumerate() {
        let _ = write!(out, "<row r=\"{}\">", ri + 1);
        for (ci, v) in row.iter().enumerate() {
            if v.is_empty() {
                continue;
            }
            let r = format!("{}{}", column_name(ci), ri + 1);
            let style = if ri == 0 { " s=\"1\"" } else { "" };
            if ri > 0 && is_number(v) && (!exact || number_text(v) == *v) {
                let _ = write!(out, "<c r=\"{r}\"{style}><v>{v}</v></c>");
            } else {
                let _ = write!(out, "<c r=\"{r}\"{style} t=\"inlineStr\"><is><t xml:space=\"preserve\">{}</t></is></c>", esc(&clean(v)).replace("&#10;", "\n"));
            }
        }
        out.push_str("</row>");
    }
    out.push_str("</sheetData>");
    if cols > 0 && !rows.is_empty() {
        let _ = write!(out, "<autoFilter ref=\"A1:{}{}\"/>", column_name(cols - 1), rows.len().max(1));
    }
    out.push_str("</worksheet>");
    out
}

/// A workbook with one sheet per table.
pub fn write(sheets: &[Sheet]) -> Vec<u8> {
    workbook(sheets, false)
}

/// A workbook of tables to change and read back: every cell reads back as the text it is.
pub fn write_exact(sheets: &[Sheet]) -> Vec<u8> {
    workbook(sheets, true)
}

fn workbook(sheets: &[Sheet], exact: bool) -> Vec<u8> {
    let mut names: Vec<String> = Vec::new();
    for (name, _) in sheets {
        let n = sheet_name(name, &names);
        names.push(n);
    }
    let mut z = ZipWriter::new("2026-01-01");
    let mut types = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\"><Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/><Default Extension=\"xml\" ContentType=\"application/xml\"/><Override PartName=\"/xl/workbook.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml\"/><Override PartName=\"/xl/styles.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.styles+xml\"/>");
    for i in 0..sheets.len() {
        let _ = write!(types, "<Override PartName=\"/xl/worksheets/sheet{}.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml\"/>", i + 1);
    }
    types.push_str("</Types>");
    z.add("[Content_Types].xml", types.as_bytes());
    z.add("_rels/.rels", format!("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<Relationships xmlns=\"{PKG_REL}\"><Relationship Id=\"rId1\" Type=\"{REL}/officeDocument\" Target=\"xl/workbook.xml\"/></Relationships>").as_bytes());
    let mut wb = format!("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<workbook xmlns=\"{MAIN}\" xmlns:r=\"{REL}\"><sheets>");
    let mut rels = format!("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<Relationships xmlns=\"{PKG_REL}\">");
    for (i, n) in names.iter().enumerate() {
        let _ = write!(wb, "<sheet name=\"{}\" sheetId=\"{}\" r:id=\"rId{}\"/>", esc(n), i + 1, i + 1);
        let _ = write!(rels, "<Relationship Id=\"rId{}\" Type=\"{REL}/worksheet\" Target=\"worksheets/sheet{}.xml\"/>", i + 1, i + 1);
    }
    let _ = write!(rels, "<Relationship Id=\"rId{}\" Type=\"{REL}/styles\" Target=\"styles.xml\"/></Relationships>", sheets.len() + 1);
    wb.push_str("</sheets></workbook>");
    z.add("xl/workbook.xml", wb.as_bytes());
    z.add("xl/_rels/workbook.xml.rels", rels.as_bytes());
    let styles = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<styleSheet xmlns=\"{MAIN}\"><fonts count=\"2\"><font><sz val=\"11\"/><name val=\"Calibri\"/></font><font><b/><sz val=\"11\"/><name val=\"Calibri\"/></font></fonts><fills count=\"2\"><fill><patternFill patternType=\"none\"/></fill><fill><patternFill patternType=\"gray125\"/></fill></fills><borders count=\"1\"><border><left/><right/><top/><bottom/><diagonal/></border></borders><cellStyleXfs count=\"1\"><xf numFmtId=\"0\" fontId=\"0\" fillId=\"0\" borderId=\"0\"/></cellStyleXfs><cellXfs count=\"2\"><xf numFmtId=\"0\" fontId=\"0\" fillId=\"0\" borderId=\"0\" xfId=\"0\"/><xf numFmtId=\"0\" fontId=\"1\" fillId=\"0\" borderId=\"0\" xfId=\"0\" applyFont=\"1\"/></cellXfs></styleSheet>"
    );
    z.add("xl/styles.xml", styles.as_bytes());
    for (i, (_, rows)) in sheets.iter().enumerate() {
        z.add(&format!("xl/worksheets/sheet{}.xml", i + 1), sheet_xml(rows, exact).as_bytes());
    }
    z.finish()
}

/// Text of a string item (`<si>`: `<t>` or rich text runs `<r><t>`).
fn item_text(e: &Element) -> String {
    match e.child("t") {
        Some(t) => t.text.clone(),
        None => e.children("r").filter_map(|r| r.child("t")).map(|t| t.text.as_str()).collect(),
    }
}

/// Number written back as it was typed (`2.0` → `2`).
fn number_text(v: &str) -> String {
    match v.parse::<f64>() {
        Ok(f) if f.fract() == 0.0 && f.abs() < 1e15 => format!("{}", f as i64),
        Ok(f) => {
            let s = format!("{f}");
            if s.len() <= v.len() { s } else { v.to_string() }
        }
        Err(_) => v.to_string(),
    }
}

/// What the number format of a cell makes of its number.
#[derive(Clone, Copy, PartialEq)]
enum NumberFormat {
    Plain,
    Percent,
    Date,
}

impl NumberFormat {
    /// The number format `id`: one of the workbook with its code, else a built-in one.
    fn of(id: u32, code: Option<&str>) -> NumberFormat {
        match (code, id) {
            (Some(code), _) => NumberFormat::of_code(code),
            (None, 9 | 10) => NumberFormat::Percent,
            (None, 14..=22 | 27..=36 | 45 | 47 | 50..=58) => NumberFormat::Date,
            _ => NumberFormat::Plain,
        }
    }

    /// By the first section of a format code (`dd/mm/yyyy;@`), without its literal texts,
    /// colours and languages (`"m"`, `\\m`, `[Red]`). Elapsed times (`[h]:mm`) stay numbers.
    fn of_code(code: &str) -> NumberFormat {
        if code.eq_ignore_ascii_case("general") {
            return NumberFormat::Plain;
        }
        let mut chars = code.chars();
        while let Some(c) = chars.next() {
            match c.to_ascii_lowercase() {
                '"' => {
                    chars.by_ref().find(|c| *c == '"');
                }
                '\\' | '_' | '*' => {
                    chars.next();
                }
                '[' => {
                    let inner: String = chars.by_ref().take_while(|c| *c != ']').collect();
                    if matches!(inner.to_ascii_lowercase().as_str(), "h" | "hh" | "m" | "mm" | "s" | "ss") {
                        return NumberFormat::Plain;
                    }
                }
                'y' | 'm' | 'd' | 'h' | 's' => return NumberFormat::Date,
                '%' => return NumberFormat::Percent,
                ';' => break,
                '0' | '#' | '?' if !code.contains('%') => return NumberFormat::Plain,
                _ => {}
            }
        }
        NumberFormat::Plain
    }
}

/// The number formats of a workbook's cell styles, by the index a cell names.
fn number_formats(styles: &Element) -> Vec<NumberFormat> {
    let own: HashMap<&str, &str> = styles.child("numFmts").iter().flat_map(|e| e.children("numFmt")).filter_map(|f| Some((f.attr("numFmtId")?, f.attr("formatCode")?))).collect();
    let format = |xf: &Element| {
        let id = xf.attr("numFmtId").unwrap_or("0");
        NumberFormat::of(id.parse().unwrap_or(0), own.get(id).copied())
    };
    styles.child("cellXfs").iter().flat_map(|e| e.children("xf")).map(format).collect()
}

/// The date a spreadsheet stores as the number `v` of days: `2026-12-23`, `2026-12-23 14:05`,
/// `14:05` without a day (seconds only when there are some). None for a number that is no date.
fn date_of(v: &str, from_1904: bool) -> Option<String> {
    let serial = v.parse::<f64>().ok().filter(|f| (0.0..2_958_466.0).contains(f))?;
    let seconds = (serial * 86_400.0).round() as i64;
    let (day, time) = (seconds / 86_400, seconds % 86_400);
    let mut clock = format!("{:02}:{:02}", time / 3600, time / 60 % 60);
    if time % 60 != 0 {
        let _ = write!(clock, ":{:02}", time % 60);
    }
    let since_1970 = match day {
        0 => return Some(clock),
        _ if from_1904 => day + days_from_civil(1904, 1, 1),
        // The calendar of 1900 counts a 29 February that did not exist.
        1..=59 => day + days_from_civil(1899, 12, 31),
        _ => day + days_from_civil(1899, 12, 30),
    };
    let date = date_text(i32::try_from(since_1970).ok()?);
    Some(if time == 0 { date } else { format!("{date} {clock}") })
}

/// A number as the cell shows it: a date as `2026-12-23`, a percentage with its sign.
fn formatted(v: &str, format: NumberFormat, from_1904: bool) -> String {
    match format {
        NumberFormat::Date => date_of(v, from_1904).unwrap_or_else(|| number_text(v)),
        // Rounded, for 0.07 * 100 is not quite 7.
        NumberFormat::Percent => v.parse::<f64>().map_or_else(|_| v.to_string(), |f| format!("{}%", (f * 1e12).round() / 1e10)),
        NumberFormat::Plain => number_text(v),
    }
}

/// The sheets of a workbook with their cells as text (gaps filled with empty cells); a
/// formula without a value is an empty cell.
pub fn read(bytes: &[u8]) -> Result<Vec<Sheet>, String> {
    let text = |c| match c {
        Cell::Text(v) | Cell::Error(v) => v,
        Cell::Formula(_) => String::new(),
    };
    Ok(read_cells(bytes)?.into_iter().map(|(name, rows)| (name, rows.into_iter().map(|r| r.into_iter().map(text).collect()).collect())).collect())
}

/// [`read`], with the cells that have no value told apart.
pub fn read_cells(bytes: &[u8]) -> Result<Vec<Sheet<Cell>>, String> {
    read_cells_limited(bytes, MAX_UNPACKED)
}

/// `limit`: most bytes the rows, the cells with the gaps between them and their texts may take. A
/// small file could fill far more than it unpacks to (one cell in the last column of every row, one
/// long shared string in every cell).
fn read_cells_limited(bytes: &[u8], limit: usize) -> Result<Vec<Sheet<Cell>>, String> {
    let mut left = limit;
    let mut take = |size: usize| -> Result<(), String> {
        left = left.checked_sub(size).ok_or_else(|| tr_fmt!("The archive unpacks to more than {} MB", limit >> 20))?;
        Ok(())
    };
    let files: HashMap<String, Vec<u8>> = read_zip(bytes)?.into_iter().collect();
    let text = |name: &str| files.get(name).map(|b| String::from_utf8_lossy(b).into_owned());
    let not_xlsx = || tr("Not an Excel workbook (.xlsx)").to_string();
    let wb = xml::parse(&text("xl/workbook.xml").ok_or_else(not_xlsx)?)?;
    let rels = text("xl/_rels/workbook.xml.rels").map(|t| xml::parse(&t)).transpose()?;
    let target = |id: &str| -> Option<String> {
        let r = rels.as_ref()?.children("Relationship").find(|r| r.attr("Id") == Some(id))?;
        let t = r.attr("Target")?;
        Some(t.strip_prefix('/').map(String::from).unwrap_or_else(|| format!("xl/{t}")))
    };
    let shared: Vec<String> = match text("xl/sharedStrings.xml") {
        Some(t) => xml::parse(&t)?.children("si").map(item_text).collect(),
        None => Vec::new(),
    };
    let formats = text("xl/styles.xml").map(|t| xml::parse(&t)).transpose()?.map(|s| number_formats(&s)).unwrap_or_default();
    let from_1904 = wb.child("workbookPr").and_then(|p| p.attr("date1904")).is_some_and(|v| matches!(v, "1" | "true"));
    let mut out = Vec::new();
    for (i, s) in wb.descendants("sheet").into_iter().enumerate() {
        let name = s.attr("name").unwrap_or_default().to_string();
        let path = s.attr("id").and_then(target).unwrap_or_else(|| format!("xl/worksheets/sheet{}.xml", i + 1));
        let Some(sheet) = text(&path) else { continue };
        let sheet = xml::parse(&sheet)?;
        let mut rows: Vec<Vec<Cell>> = Vec::new();
        for row in sheet.descendants("row") {
            // Row numbers out of range count as missing (the row after the last one).
            let r = row.attr("r").and_then(|r| r.parse::<usize>().ok()).filter(|r| (1..=MAX_ROWS).contains(r)).unwrap_or(rows.len() + 1);
            take(r.saturating_sub(rows.len()) * std::mem::size_of::<Vec<Cell>>())?;
            while rows.len() < r {
                rows.push(Vec::new());
            }
            let cells = &mut rows[r - 1];
            for c in row.children("c") {
                let col = c.attr("r").and_then(column_of).unwrap_or(cells.len());
                let v = c.child("v").map(|v| v.text.as_str()).unwrap_or("");
                let text = match c.attr("t") {
                    Some("s") => v.parse::<usize>().ok().and_then(|i| shared.get(i).cloned()).unwrap_or_default(),
                    Some("inlineStr") => c.child("is").map(item_text).unwrap_or_default(),
                    Some("b") => if v == "1" { "TRUE".into() } else { "FALSE".into() },
                    Some("str") | Some("e") => v.to_string(),
                    Some("d") => {
                        let v = v.replacen('T', " ", 1);
                        v.strip_suffix(" 00:00:00").or(v.strip_suffix(":00")).unwrap_or(&v).to_string()
                    }
                    _ => {
                        let format = c.attr("s").and_then(|s| formats.get(s.parse::<usize>().ok()?)).copied().unwrap_or(NumberFormat::Plain);
                        formatted(v, format, from_1904)
                    }
                };
                take((col + 1).saturating_sub(cells.len()) * std::mem::size_of::<Cell>() + text.len())?;
                while cells.len() <= col {
                    cells.push(Cell::Text(String::new()));
                }
                cells[col] = match (c.attr("t"), c.child("f")) {
                    (Some("e"), _) => Cell::Error(text),
                    // A formula that gives an empty text says so (`t="str"`).
                    (None | Some("n"), Some(f)) if v.is_empty() => Cell::Formula(format!("={}", f.text)),
                    _ => Cell::Text(text),
                };
            }
        }
        out.push((name, rows));
    }
    Ok(out)
}

/// The rows of a workbook's first sheet as CSV text (`;` separated, like the CSV
/// exports), so every CSV import also takes `.xlsx` files.
pub fn first_sheet_csv(bytes: &[u8]) -> Result<String, String> {
    let sheets = read(bytes)?;
    let (_, rows) = sheets.into_iter().next().ok_or_else(|| tr("The workbook has no sheet").to_string())?;
    let esc = |s: &str| if s.contains([';', '"', '\n']) { format!("\"{}\"", s.replace('"', "\"\"")) } else { s.to_string() };
    let mut out = String::new();
    for r in rows {
        out.push_str(&r.iter().map(|c| esc(c)).collect::<Vec<_>>().join(";"));
        out.push('\n');
    }
    Ok(out)
}

/// A CSV text (`;` separated, first row header) as rows for [`write`].
pub fn rows_of_csv(text: &str) -> Vec<Vec<String>> {
    openecraft_parts::parse_csv(text.trim_start_matches('\u{feff}'))
}

#[cfg(test)]
mod tests;
