//! The CSV reader of the sheets: RFC 4180 quotes, either separator, BOM,
//! CRLF, empty lines, the size and row limits, dates and headers.

use chrono::NaiveDate;

use super::encoding::decode;
use super::parse::{columns, fields, parse, parse_date, Record, EXTRA_CELLS};
use super::types::{SheetKind, EMPTY_SHEET, FILE_TOO_BIG, MAX_BYTES, MAX_ROWS, TOO_MANY_ROWS};

fn cells(records: &[Record]) -> Vec<(usize, Vec<&str>)> {
    records
        .iter()
        .map(|r| (r.line, r.cells.iter().map(String::as_str).collect()))
        .collect()
}

#[test]
fn semicolons_commas_bom_and_crlf() {
    let records = parse("\u{FEFF}email;dias\r\nana@x.com;8\r\nbeto@x.com;0\r\n").unwrap();
    assert_eq!(
        cells(&records),
        vec![
            (1, vec!["email", "dias"]),
            (2, vec!["ana@x.com", "8"]),
            (3, vec!["beto@x.com", "0"]),
        ]
    );
    let records = parse("email,dias\nana@x.com,8").unwrap();
    assert_eq!(
        cells(&records),
        vec![(1, vec!["email", "dias"]), (2, vec!["ana@x.com", "8"])]
    );
    // A lone CR ends a line too.
    let records = parse("email;dias\rana@x.com;8\r").unwrap();
    assert_eq!(records.len(), 2);
}

#[test]
fn quotes_keep_separators_newlines_and_doubled_quotes() {
    let text = "email;tipo;desde;hasta;comentario\n\
                a@x.com;Vacaciones;1/2/2024;3/2/2024;\"uno; \"\"dos\"\"\ntres\"\n\
                b@x.com;\"Vacaciones\";2024-02-01;2024-02-03;\n";
    let records = parse(text).unwrap();
    assert_eq!(
        cells(&records)[1..],
        [
            (
                2,
                vec![
                    "a@x.com",
                    "Vacaciones",
                    "1/2/2024",
                    "3/2/2024",
                    "uno; \"dos\"\ntres"
                ]
            ),
            (
                4,
                vec!["b@x.com", "Vacaciones", "2024-02-01", "2024-02-03", ""]
            ),
        ]
    );
}

#[test]
fn a_comma_header_keeps_semicolons_inside_cells() {
    let records = parse("email,comentario\na@x.com,uno;dos").unwrap();
    assert_eq!(cells(&records)[1], (2, vec!["a@x.com", "uno;dos"]));
}

#[test]
fn empty_lines_and_blank_rows_are_skipped_but_counted() {
    let records = parse("email;dias\n\n;\n  ;  \nana@x.com;8\n\n").unwrap();
    assert_eq!(
        cells(&records),
        vec![(1, vec!["email", "dias"]), (5, vec!["ana@x.com", "8"])]
    );
}

#[test]
fn broken_quotes_name_their_line() {
    assert_eq!(
        parse("email;dias\nana@x.com;\"8\n").unwrap_err(),
        "Las comillas que abren en la línea 2 no se cierran."
    );
    assert_eq!(
        parse("email;dias\nana@x.com;\"8\"x\n").unwrap_err(),
        "En la línea 2 hay texto después de unas comillas que cierran."
    );
}

#[test]
fn empty_files_and_a_lone_header_are_refused() {
    for text in ["", "\u{FEFF}", "\n\n", "email;dias\r\n", "email;dias\n;\n"] {
        assert_eq!(parse(text).unwrap_err(), EMPTY_SHEET, "{text:?}");
    }
}

#[test]
fn size_and_row_limits() {
    let mut text = String::from("email;dias\n");
    for i in 0..MAX_ROWS {
        text.push_str(&format!("p{i}@x.com;1\n"));
    }
    assert_eq!(parse(&text).unwrap().len(), MAX_ROWS + 1);
    text.push_str("otra@x.com;1\n");
    assert_eq!(parse(&text).unwrap_err(), TOO_MANY_ROWS);

    let big = format!("email;dias\n{}", "a".repeat(MAX_BYTES));
    assert_eq!(parse(&big).unwrap_err(), FILE_TOO_BIG);
    // Exactly 1 MB is accepted.
    let edge = format!("email;dias\nx@x.com;1\n{}", " ".repeat(MAX_BYTES - 21));
    assert_eq!(edge.len(), MAX_BYTES);
    assert!(parse(&edge).is_ok());
}

#[test]
fn dates_in_either_format() {
    let d = |y, m, day| NaiveDate::from_ymd_opt(y, m, day);
    assert_eq!(parse_date("2/1/2024"), d(2024, 1, 2));
    assert_eq!(parse_date(" 02/01/2024 "), d(2024, 1, 2));
    assert_eq!(parse_date("2024-01-02"), d(2024, 1, 2));
    assert_eq!(parse_date("29/2/2024"), d(2024, 2, 29));
    for bad in [
        "",
        "29/2/2023",
        "2/1/24",
        "1/13/2024",
        "2024/01/02",
        "2-1-2024",
        "x",
        "2024-1-2x",
        "1//2024",
    ] {
        assert_eq!(parse_date(bad), None, "{bad}");
    }
}

#[test]
fn headers_are_matched_without_case_accents_or_spaces() {
    let header = |text: &str| text.split(';').map(String::from).collect::<Vec<_>>();
    assert_eq!(
        columns(SheetKind::Balances, &header(" EMAIL ;Días")),
        Ok(vec![Some(0), Some(1)])
    );
    assert_eq!(
        columns(SheetKind::Absences, &header("Desde;Hasta;Tipo;Email")),
        Ok(vec![Some(3), Some(2), Some(0), Some(1), None, None])
    );
    assert_eq!(
        columns(
            SheetKind::Absences,
            &header("email;tipo;desde;hasta;Comentario")
        ),
        Ok(vec![Some(0), Some(1), Some(2), Some(3), None, Some(4)])
    );
    assert_eq!(
        columns(SheetKind::Balances, &header("email")),
        Err("Falta la columna «dias».".into())
    );
    assert_eq!(
        columns(SheetKind::Balances, &header("email;dias;legajo")),
        Err("La columna «legajo» no corresponde a esta planilla.".into())
    );
    assert_eq!(
        columns(SheetKind::Balances, &header("email;dias;Email")),
        Err("La columna «Email» está repetida.".into())
    );
}

#[test]
fn fields_follow_the_columns_and_refuse_data_outside_them() {
    let record = Record {
        line: 2,
        cells: vec![" 2/1/2024 ".into(), "a@x.com".into(), "".into()],
    };
    assert_eq!(
        fields(&record, &[Some(1), Some(0), None]),
        Ok(vec!["a@x.com", "2/1/2024", ""])
    );
    let extra = Record {
        line: 2,
        cells: vec!["a@x.com".into(), "8".into(), "sobra".into()],
    };
    assert_eq!(fields(&extra, &[Some(0), Some(1)]), Err(EXTRA_CELLS.into()));
    // A short row reads its missing cells as empty.
    let short = Record {
        line: 2,
        cells: vec!["a@x.com".into()],
    };
    assert_eq!(fields(&short, &[Some(0), Some(1)]), Ok(vec!["a@x.com", ""]));
}

#[test]
fn utf8_files_are_read_as_they_are() {
    let text = "email;días\nnúñez@nexo.test;8 “ok” €\n";
    assert_eq!(decode(text.as_bytes()), text);
}

#[test]
fn a_utf8_bom_is_dropped() {
    assert_eq!(decode(b"\xEF\xBB\xBFemail;d\xC3\xADas\n"), "email;días\n");
    assert_eq!(decode(b"\xEF\xBB\xBF"), "");
}

#[test]
fn windows_1252_files_keep_their_accents() {
    // What Excel writes with "CSV (delimitado por comas)" on Windows.
    let bytes =
        b"email;d\xEDas\nn\xFA\xF1ez@nexo.test;8\n\xC1lvaro@nexo.test;\x80 \x93ok\x94 \x96\n";
    let text = decode(bytes);
    assert_eq!(
        text,
        "email;días\nnúñez@nexo.test;8\nÁlvaro@nexo.test;€ “ok” –\n"
    );
    let records = parse(&text).unwrap();
    assert!(columns(SheetKind::Balances, &records[0].cells).is_ok());
    assert_eq!(records[1].cells[0], "núñez@nexo.test");
    // Every byte is a character: nothing is lost or replaced.
    let all: Vec<u8> = (0..=255).collect();
    let decoded = decode(&all);
    assert_eq!(decoded.chars().count(), 256);
    assert!(!decoded.contains('\u{FFFD}'));
}
