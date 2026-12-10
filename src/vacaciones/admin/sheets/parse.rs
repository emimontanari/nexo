//! Reading an uploaded sheet (server only): a small RFC 4180 reader (the
//! crate has no CSV dependency), the dates of a cell and the header.

use chrono::NaiveDate;

use super::types::{SheetKind, EMPTY_SHEET, FILE_TOO_BIG, MAX_BYTES, MAX_ROWS, TOO_MANY_ROWS};

/// A row with something written outside the sheet's columns.
pub const EXTRA_CELLS: &str = "La fila tiene datos fuera de las columnas de la planilla.";

/// One non-blank record: the line of the file it starts on and its cells.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Record {
    pub line: usize,
    pub cells: Vec<String>,
}

/// The separator of `text`: `;` when its first line has one (what Excel
/// writes with a Spanish locale), else `,`.
fn separator(text: &str) -> char {
    let first = text.lines().find(|line| !line.trim().is_empty());
    if first.is_some_and(|line| line.contains(';')) {
        ';'
    } else {
        ','
    }
}

/// Keeps `cells` as the record of `line` unless every cell is blank;
/// refuses more than the header and [`MAX_ROWS`] rows.
fn push(records: &mut Vec<Record>, line: usize, cells: Vec<String>) -> Result<(), String> {
    if cells.iter().all(|cell| cell.trim().is_empty()) {
        return Ok(());
    }
    if records.len() > MAX_ROWS {
        return Err(TOO_MANY_ROWS.into());
    }
    records.push(Record { line, cells });
    Ok(())
}

/// The records of `content`, header first: at most [`MAX_BYTES`] bytes
/// and [`MAX_ROWS`] data rows. A leading BOM is dropped; lines end in
/// CRLF, LF or CR; a quoted cell keeps separators, line breaks (as LF)
/// and doubled quotes; blank lines are skipped, but a record keeps the
/// line it starts on, as the spreadsheet numbers it.
pub fn parse(content: &str) -> Result<Vec<Record>, String> {
    if content.len() > MAX_BYTES {
        return Err(FILE_TOO_BIG.into());
    }
    let text = content.strip_prefix('\u{FEFF}').unwrap_or(content);
    let sep = separator(text);
    let mut records = Vec::new();
    let (mut cells, mut cell) = (Vec::new(), String::new());
    let (mut line, mut start, mut quote_line) = (1, 1, 1);
    let (mut quoted, mut closed) = (false, false);
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        let newline = c == '\n' || c == '\r';
        if c == '\r' && chars.peek() == Some(&'\n') {
            chars.next();
        }
        if quoted {
            match c {
                '"' if chars.peek() == Some(&'"') => {
                    chars.next();
                    cell.push('"');
                }
                '"' => (quoted, closed) = (false, true),
                _ if newline => {
                    line += 1;
                    cell.push('\n');
                }
                _ => cell.push(c),
            }
            continue;
        }
        if c == sep || newline {
            cells.push(std::mem::take(&mut cell));
            closed = false;
            if newline {
                push(&mut records, start, std::mem::take(&mut cells))?;
                line += 1;
                start = line;
            }
        } else if closed {
            return Err(format!(
                "En la línea {line} hay texto después de unas comillas que cierran."
            ));
        } else if c == '"' && cell.is_empty() {
            (quoted, quote_line) = (true, line);
        } else {
            cell.push(c);
        }
    }
    if quoted {
        return Err(format!(
            "Las comillas que abren en la línea {quote_line} no se cierran."
        ));
    }
    if !cells.is_empty() || !cell.is_empty() {
        cells.push(cell);
        push(&mut records, start, cells)?;
    }
    if records.len() < 2 {
        return Err(EMPTY_SHEET.into());
    }
    Ok(records)
}

/// `digits` as a number when it is 1 to `max` ASCII digits (`max` exactly
/// when `exact`).
fn number(digits: &str, max: usize, exact: bool) -> Option<u32> {
    let fits = if exact {
        digits.len() == max
    } else {
        (1..=max).contains(&digits.len())
    };
    (fits && digits.bytes().all(|b| b.is_ascii_digit()))
        .then(|| digits.parse().ok())
        .flatten()
}

/// A date written d/m/aaaa or aaaa-mm-dd (a day that exists, a year of
/// four digits).
pub fn parse_date(cell: &str) -> Option<NaiveDate> {
    let cell = cell.trim();
    let (sep, year_first) = if cell.contains('/') {
        ('/', false)
    } else {
        ('-', true)
    };
    let parts: Vec<&str> = cell.split(sep).collect();
    let [a, b, c] = parts[..] else {
        return None;
    };
    let (year, month, day) = if year_first { (a, b, c) } else { (c, b, a) };
    NaiveDate::from_ymd_opt(
        i32::try_from(number(year, 4, true)?).ok()?,
        number(month, 2, false)?,
        number(day, 2, false)?,
    )
}

/// `cell` as a header name: trimmed, lower case, without accents or
/// spaces.
fn header_name(cell: &str) -> String {
    cell.trim()
        .to_lowercase()
        .chars()
        .filter(|c| !c.is_whitespace())
        .map(|c| match c {
            'á' => 'a',
            'é' => 'e',
            'í' => 'i',
            'ó' => 'o',
            'ú' | 'ü' => 'u',
            other => other,
        })
        .collect()
}

/// The columns of `kind`, the required ones first.
fn names(kind: SheetKind) -> (&'static [&'static str], usize) {
    match kind {
        SheetKind::Balances => (&["email", "dias"], 2),
        SheetKind::Absences => (
            &["email", "tipo", "desde", "hasta", "horas", "comentario"],
            4,
        ),
    }
}

/// Where each column of `kind` is in `header` (in [`names`] order; `None`
/// for a missing optional one). Blank header cells are ignored; an
/// unknown, repeated or missing required column refuses the sheet.
pub fn columns(kind: SheetKind, header: &[String]) -> Result<Vec<Option<usize>>, String> {
    let (names, required) = names(kind);
    let mut found = vec![None; names.len()];
    for (at, cell) in header.iter().enumerate() {
        let name = header_name(cell);
        if name.is_empty() {
            continue;
        }
        let Some(slot) = names.iter().position(|known| *known == name) else {
            return Err(format!(
                "La columna «{}» no corresponde a esta planilla.",
                cell.trim()
            ));
        };
        if found[slot].is_some() {
            return Err(format!("La columna «{}» está repetida.", cell.trim()));
        }
        found[slot] = Some(at);
    }
    if let Some(missing) = (0..required).find(|slot| found[*slot].is_none()) {
        return Err(format!("Falta la columna «{}».", names[missing]));
    }
    Ok(found)
}

/// The trimmed cells of `record` in `columns` order (`""` when missing);
/// refuses a row with something written outside those columns.
pub fn fields<'a>(record: &'a Record, columns: &[Option<usize>]) -> Result<Vec<&'a str>, String> {
    let outside = record
        .cells
        .iter()
        .enumerate()
        .any(|(at, cell)| !columns.contains(&Some(at)) && !cell.trim().is_empty());
    if outside {
        return Err(EXTRA_CELLS.into());
    }
    Ok(columns
        .iter()
        .map(|at| {
            at.and_then(|at| record.cells.get(at))
                .map_or("", |c| c.trim())
        })
        .collect())
}
