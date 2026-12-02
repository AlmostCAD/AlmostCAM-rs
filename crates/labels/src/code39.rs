//! Code 39 (3 of 9), the 1-D barcode every shop scanner reads.
//!
//! Each character is 9 elements (5 bars, 4 spaces), 3 of them wide; a narrow gap
//! separates characters and every symbol starts and ends with `*`. The 43-character set
//! is digits, A-Z, space and `- . $ / + %`. Lower case is read as upper case; anything
//! else is refused by name, never dropped (a label that scans as the wrong piece is
//! worse than none). Written from the public symbology.

/// The element pattern of each character, bar first, `1` = wide.
const PATTERNS: [(char, &str); 44] = [
    ('0', "000110100"),
    ('1', "100100001"),
    ('2', "001100001"),
    ('3', "101100000"),
    ('4', "000110001"),
    ('5', "100110000"),
    ('6', "001110000"),
    ('7', "000100101"),
    ('8', "100100100"),
    ('9', "001100100"),
    ('A', "100001001"),
    ('B', "001001001"),
    ('C', "101001000"),
    ('D', "000011001"),
    ('E', "100011000"),
    ('F', "001011000"),
    ('G', "000001101"),
    ('H', "100001100"),
    ('I', "001001100"),
    ('J', "000011100"),
    ('K', "100000011"),
    ('L', "001000011"),
    ('M', "101000010"),
    ('N', "000010011"),
    ('O', "100010010"),
    ('P', "001010010"),
    ('Q', "000000111"),
    ('R', "100000110"),
    ('S', "001000110"),
    ('T', "000010110"),
    ('U', "110000001"),
    ('V', "011000001"),
    ('W', "111000000"),
    ('X', "010010001"),
    ('Y', "110010000"),
    ('Z', "011010000"),
    ('-', "010000101"),
    ('.', "110000100"),
    (' ', "011000100"),
    ('$', "010101000"),
    ('/', "010100010"),
    ('+', "010001010"),
    ('%', "000101010"),
    ('*', "010010100"),
];

/// Wide : narrow ratio (2 to 3 is legal; 3 reads best on thermal stock).
pub const RATIO: f64 = 3.0;

fn pattern(c: char) -> Option<&'static str> {
    PATTERNS.iter().find(|(k, _)| *k == c).map(|(_, p)| *p)
}

/// The characters a symbol can carry, in table order (`*` is the start / stop).
pub fn charset() -> String {
    PATTERNS.iter().map(|(k, _)| *k).filter(|k| *k != '*').collect()
}

/// A character as the Python engine's `repr` prints it in a message.
fn py_repr(c: char) -> String {
    match c {
        '\'' => "\"'\"".into(),
        '\\' => "'\\\\'".into(),
        '\n' => "'\\n'".into(),
        '\r' => "'\\r'".into(),
        '\t' => "'\\t'".into(),
        c if (c as u32) < 0x20 || c as u32 == 0x7f => format!("'\\x{:02x}'", c as u32),
        c => format!("'{c}'"),
    }
}

/// The text as Code 39 carries it: upper case, refused when a character has no bar
/// pattern or the text is empty.
pub fn clean(text: &str) -> Result<String, String> {
    let t: String = text.chars().flat_map(char::to_uppercase).collect();
    let mut bad: Vec<char> = t.chars().filter(|&c| c == '*' || pattern(c).is_none()).collect();
    bad.sort_unstable();
    bad.dedup();
    if !bad.is_empty() {
        let list: Vec<String> = bad.into_iter().map(py_repr).collect();
        return Err(format!("Code 39 cannot carry {} - use digits, A-Z, space and - . $ / + %", list.join(", ")));
    }
    if t.is_empty() {
        return Err("a Code 39 barcode needs at least one character".into());
    }
    Ok(t)
}

/// The symbol as (is bar, width in narrow units) runs, start and stop included, a
/// narrow gap between characters.
pub fn modules(text: &str, ratio: f64) -> Result<Vec<(bool, f64)>, String> {
    let t: Vec<char> = format!("*{}*", clean(text)?).chars().collect();
    let mut out = Vec::with_capacity(t.len() * 10);
    for (i, ch) in t.iter().enumerate() {
        let pat = pattern(*ch).unwrap_or("");
        for (k, e) in pat.bytes().enumerate() {
            out.push((k % 2 == 0, if e == b'1' { ratio } else { 1.0 }));
        }
        if i + 1 < t.len() {
            out.push((false, 1.0));
        }
    }
    Ok(out)
}

/// The symbol's whole width in narrow units.
pub fn total_units(text: &str, ratio: f64) -> Result<f64, String> {
    Ok(modules(text, ratio)?.iter().map(|m| m.1).sum())
}

/// (x, width) of every bar when the symbol, with `quiet` narrow units of blank either
/// side, is fitted to `width` starting at `x`.
pub fn bars(text: &str, x: f64, width: f64, ratio: f64, quiet: f64) -> Result<Vec<(f64, f64)>, String> {
    let mods = modules(text, ratio)?;
    let units = mods.iter().map(|m| m.1).sum::<f64>() + 2.0 * quiet;
    let u = width / units;
    let mut out = Vec::new();
    let mut cx = x + quiet * u;
    for (is_bar, w) in mods {
        if is_bar {
            out.push((cx, w * u));
        }
        cx += w * u;
    }
    Ok(out)
}

/// Read a symbol back from its element widths (bar, space, bar ...), as a scanner does.
pub fn decode_widths(widths: &[f64]) -> Result<String, String> {
    if widths.is_empty() {
        return Err("no bars".into());
    }
    let narrow = widths.iter().copied().fold(f64::INFINITY, f64::min);
    let mut s = String::new();
    let mut i = 0;
    while i + 9 <= widths.len() {
        let pat: String = widths[i..i + 9].iter().map(|&w| if w > 1.5 * narrow { '1' } else { '0' }).collect();
        let ch = PATTERNS.iter().find(|(_, p)| *p == pat).map(|(k, _)| *k).ok_or_else(|| format!("unreadable character at element {i}"))?;
        s.push(ch);
        i += 10;
    }
    if !(s.starts_with('*') && s.ends_with('*')) {
        return Err("no start / stop character".into());
    }
    Ok(s[1..s.len() - 1].to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_character_has_three_wide_elements_and_scans_back() {
        for (c, p) in PATTERNS {
            assert_eq!(p.len(), 9, "{c}");
            assert_eq!(p.bytes().filter(|b| *b == b'1').count(), 3, "{c}");
        }
        let text = charset();
        let widths: Vec<f64> = modules(&text, RATIO).unwrap().iter().map(|m| m.1).collect();
        assert_eq!(decode_widths(&widths).unwrap(), text);
    }
}
