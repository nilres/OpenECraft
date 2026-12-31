//! Labeling files (roadmap F14.11): the markers or the rows of a report as labels written by a text with placeholders,
//! with a header and a footer, side by side and in pages, as text or XML in the character set a program reads.

use super::{by_material, markers, Encoding, FileFormat, Scheme};
use crate::analysis::Analysis;
use crate::forms;
use crate::model::{Project, ReportId};
use crate::table::header_matches;
use crate::params::Text;
use crate::xml::esc;
use openecraft_i18n::{tr, tr_fmt};

/// The memory the labels of a file may take, in bytes: a mistyped number of repetitions would take all there is.
const MAX_BYTES: usize = 256 << 20;

/// The values of a label by the names of their columns.
type Label = Vec<(Text, String)>;

/// The names of the columns, those of the scheme first, and the labels in the order they are written, each as often as its marker is needed.
fn labels(prj: &Project, an: &Analysis, scheme: &Scheme) -> Result<(Vec<Text>, Vec<Label>), String> {
    let f = &scheme.file;
    if f.report.is_empty() {
        let markers = markers(prj, &an.index, &an.connections);
        let chosen = by_material(&markers).into_iter().filter(|m| scheme.categories.is_empty() || scheme.categories.contains(&m.category));
        // Those of the scheme first, in its order; a label can name the others too.
        let rest = super::Column::ALL.into_iter().filter(|c| !scheme.columns.contains(c));
        let columns: Vec<super::Column> = scheme.columns.iter().copied().chain(rest).collect();
        let mut out: Vec<Label> = Vec::new();
        for m in chosen {
            let (repeat, count) = if scheme.one_row_per_label || !f.label.is_empty() { (m.count, 1) } else { (1, m.count) };
            for _ in 0..repeat {
                let n = out.len() + 1;
                out.push(columns.iter().map(|&c| (Text::Borrowed(c.code()), super::cell(m, c, count, n))).collect());
            }
        }
        return Ok((columns.iter().map(|c| Text::Borrowed(c.code())).collect(), out));
    }
    let id = ReportId::new(&f.report);
    let report = an.report(prj, id).ok_or_else(|| tr_fmt!("Unknown report: {}", f.report))?;
    if report.failed {
        return Err(report.rows.iter().flatten().cloned().collect::<Vec<_>>().join(" "));
    }
    let form = match f.report_scheme.as_str() {
        "" => None,
        name => Some(&prj.library_report_scheme(id, name).ok_or_else(|| tr_fmt!("Unknown report scheme: {}", name))?.form),
    };
    let table = crate::report_blocks::scheme_table(&report, form);
    // Its own sums are no labels.
    let rows = if form.is_some() { table.rows.len() } else { table.rows.len() - table.sum_rows.min(table.rows.len()) };
    let cols = forms::report_columns(form, &table);
    let rest: Vec<usize> = (0..table.headers.len()).filter(|c| !cols.contains(c)).collect();
    let cols: Vec<usize> = cols.into_iter().chain(rest).collect();
    let of = |row: &Vec<String>| cols.iter().map(|&c| (table.headers[c].clone(), row.get(c).cloned().unwrap_or_default())).collect();
    Ok((cols.iter().map(|&c| table.headers[c].clone()).collect(), table.rows[..rows].iter().map(of).collect()))
}

/// How many values of a label a file without a label text writes: those of the columns chosen.
fn shown(prj: &Project, scheme: &Scheme, all: usize) -> usize {
    let f = &scheme.file;
    if f.report.is_empty() {
        return scheme.columns.len();
    }
    let form = prj.library_report_scheme(ReportId::new(&f.report), &f.report_scheme).map(|s| &s.form);
    form.map(|f| f.columns.len()).filter(|n| *n > 0).unwrap_or(all).min(all)
}

/// The text with its placeholders replaced: first by `own`, then as in a title block; a name that is neither stays.
fn fill(text: &str, own: &dyn Fn(&str) -> Option<String>, prj: &Project, xml: bool) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some((before, after)) = rest.split_once('{') {
        out.push_str(before);
        let value = after.split_once('}').and_then(|(name, tail)| {
            let name = name.trim();
            let of_page = || (!prj.pages.is_empty()).then(|| forms::placeholder(prj, 0, name)).flatten();
            Some((own(name).or_else(of_page)?, tail))
        });
        match value {
            Some((value, tail)) => {
                out.push_str(&if xml { esc(&value) } else { value });
                rest = tail;
            }
            None => {
                out.push('{');
                rest = after;
            }
        }
    }
    out + rest
}

/// The labels of one row side by side, line by line.
fn side_by_side(labels: &[String], between: &str) -> String {
    let split: Vec<Vec<&str>> = labels.iter().map(|l| l.trim_end_matches('\n').split('\n').collect()).collect();
    let lines = split.iter().map(Vec::len).max().unwrap_or(0);
    (0..lines).map(|k| split.iter().map(|l| l.get(k).copied().unwrap_or("")).collect::<Vec<_>>().join(between) + "\n").collect()
}

/// The labeling file of the scheme as text; `repeat`: every label this often, in place of the scheme's.
pub fn label_file(prj: &Project, an: &Analysis, scheme: &Scheme, repeat: Option<u32>) -> Result<String, String> {
    let f = &scheme.file;
    let xml = f.format == FileFormat::Xml;
    let (names, labels) = labels(prj, an, scheme)?;
    let shown = shown(prj, scheme, names.len());
    let repeat = repeat.unwrap_or(f.repeat).max(1) as usize;
    let separator = if scheme.separator.is_empty() { ";" } else { scheme.separator.as_str() };
    let quoted = |s: &str| if s.contains(separator) || s.contains(['"', '\n']) { format!("\"{}\"", s.replace('"', "\"\"")) } else { s.to_string() };
    let text = |label: &Label| {
        let values = &label[..shown];
        match (f.label.is_empty(), xml) {
            (true, true) => format!("  <label>\n{}  </label>", values.iter().map(|(name, value)| format!("    <value name=\"{}\">{}</value>\n", esc(name), esc(value))).collect::<String>()),
            (true, false) => values.iter().map(|(_, value)| quoted(value)).collect::<Vec<_>>().join(separator),
            _ => fill(&f.label, &|name| label.iter().find(|(header, _)| header_matches(header, name)).map(|(_, value)| value.clone()), prj, xml),
        }
    };
    let once: Vec<String> = labels.iter().map(text).collect();
    // Each label takes more than its text while the file is put together.
    if once.iter().map(|t| t.len() + 32).sum::<usize>().saturating_mul(repeat) > MAX_BYTES {
        return Err(tr_fmt!("{} labels written {} times each make too large a file", once.len(), repeat));
    }
    let texts: Vec<String> = once.into_iter().flat_map(|t| std::iter::repeat_n(t, repeat)).collect();
    let between = if f.between.is_empty() { "\t" } else { &f.between };
    let rows: Vec<String> = texts.chunks(f.across.max(1) as usize).map(|row| side_by_side(row, between)).collect();
    let pages: Vec<&[String]> = match f.rows_per_page as usize {
        0 => vec![&rows[..]],
        _ if rows.is_empty() => vec![&[]],
        n => rows.chunks(n).collect(),
    };
    let mut out = String::new();
    // The first row with the column names; a header area stands in its place.
    if scheme.header && !xml && f.label.is_empty() && f.header.is_empty() {
        let row = names[..shown].iter().map(|name| quoted(name)).collect::<Vec<_>>().join(separator);
        // Over the labels there are, however many may stand side by side.
        let beside = (f.across as usize).min(texts.len()).max(1);
        out.push_str(&side_by_side(&vec![row; beside], between));
    }
    // An XML file without a header of its own is a whole document.
    let own_frame = xml && f.header.is_empty() && f.footer.is_empty();
    if own_frame {
        let encoding = match f.encoding {
            Encoding::Utf8 => "UTF-8",
            Encoding::Utf16 => "UTF-16",
            Encoding::Windows1252 => "windows-1252",
        };
        out.push_str(&format!("<?xml version=\"1.0\" encoding=\"{encoding}\"?>\n<labels>\n"));
    }
    for (i, page) in pages.iter().enumerate() {
        let of_file = |name: &str| {
            Some(match name {
                "labels" => texts.len().to_string(),
                "file.page" => (i + 1).to_string(),
                "file.pages" => pages.len().to_string(),
                _ => return None,
            })
        };
        // Each area ends its line, also when its text does not.
        let area = |text: &str| Some(fill(text, &of_file, prj, xml)).filter(|t| !t.is_empty()).map(|t| if t.ends_with('\n') { t } else { t + "\n" }).unwrap_or_default();
        out.push_str(&area(&f.header));
        page.iter().for_each(|row| out.push_str(row));
        out.push_str(&area(&f.footer));
    }
    if own_frame {
        out.push_str("</labels>\n");
    }
    Ok(out)
}

/// The text in the character set of the scheme; one with characters the set does not have is refused, naming them.
pub fn encode(text: &str, scheme: &Scheme) -> Result<Vec<u8>, String> {
    match scheme.file.encoding {
        Encoding::Utf8 => Ok(if scheme.bom { ["\u{feff}", text].concat() } else { text.to_string() }.into_bytes()),
        Encoding::Utf16 => Ok("\u{feff}".encode_utf16().chain(text.encode_utf16()).flat_map(u16::to_le_bytes).collect()),
        Encoding::Windows1252 => {
            let mut missing: Vec<char> = text.chars().filter(|c| windows_1252(*c).is_none()).collect();
            missing.sort_unstable();
            missing.dedup();
            if missing.is_empty() {
                return Ok(text.chars().filter_map(windows_1252).collect());
            }
            let missing: Vec<String> = missing.into_iter().map(String::from).collect();
            Err(tr_fmt!("The character set {} does not have: {}", Encoding::Windows1252.title(), missing.join(" ")))
        }
    }
}

/// The byte of a character in Windows-1252.
fn windows_1252(c: char) -> Option<u8> {
    /// The characters of 0x80 to 0x9f; the blanks are not assigned.
    const HIGH: [u32; 32] = [
        0x20ac, 0, 0x201a, 0x0192, 0x201e, 0x2026, 0x2020, 0x2021, 0x02c6, 0x2030, 0x0160, 0x2039, 0x0152, 0, 0x017d, 0, 0, 0x2018, 0x2019, 0x201c, 0x201d, 0x2022, 0x2013, 0x2014, 0x02dc, 0x2122, 0x0161, 0x203a, 0x0153, 0, 0x017e, 0x0178,
    ];
    let code = u32::from(c);
    if code < 0x80 || (0xa0..=0xff).contains(&code) {
        return u8::try_from(code).ok();
    }
    HIGH.iter().position(|h| *h == code).and_then(|i| u8::try_from(0x80 + i).ok())
}

/// Refuses a scheme that names no report there is.
pub fn check(scheme: &Scheme) -> Result<(), String> {
    if scheme.file.report.is_empty() && !scheme.file.report_scheme.is_empty() {
        return Err(tr("A report scheme needs a report").into());
    }
    Ok(())
}

#[cfg(test)]
mod tests;
