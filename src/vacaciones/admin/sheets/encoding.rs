//! The text of an uploaded file: UTF-8 when its bytes are valid UTF-8 (a
//! leading BOM dropped), else Windows-1252, what Excel writes as "CSV" on
//! a Spanish Windows. Without it, "días" would arrive as "d�as".

/// The characters of the bytes 0x80 to 0x9F in Windows-1252; the five
/// the code page leaves undefined keep their own code point, as browsers
/// decode them.
const HIGH: [char; 32] = [
    '€', '\u{81}', '‚', 'ƒ', '„', '…', '†', '‡', 'ˆ', '‰', 'Š', '‹', 'Œ', '\u{8D}', 'Ž', '\u{8F}',
    '\u{90}', '‘', '’', '“', '”', '•', '–', '—', '˜', '™', 'š', '›', 'œ', '\u{9D}', 'ž', 'Ÿ',
];

/// `bytes` as text: UTF-8 without its BOM, else Windows-1252.
pub fn decode(bytes: &[u8]) -> String {
    let bytes = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes);
    match std::str::from_utf8(bytes) {
        Ok(text) => text.to_owned(),
        Err(_) => bytes
            .iter()
            .map(|&byte| match byte {
                0x80..=0x9F => HIGH[usize::from(byte - 0x80)],
                other => char::from(other),
            })
            .collect(),
    }
}
