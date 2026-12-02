//! The labels in the label printer's language (ZPL): one `^XA .. ^XZ` block per piece,
//! 4" x 3-1/3" at 203 dpi.

use crate::records::Record;
use serde_json::Value;

/// One field's data: `^FD<text>`. `^` and `~` start the printer's commands, so a text
/// holding one goes out as `^FH^FD` with `_5E` / `_7E` for them (and `_5F` for the `_`
/// that `^FH` makes the escape character) - printed as typed, never obeyed.
pub fn zpl_field(text: &str) -> String {
    if !text.contains('^') && !text.contains('~') {
        return format!("^FD{text}");
    }
    format!("^FH^FD{}", text.replace('_', "_5F").replace('^', "_5E").replace('~', "_7E"))
}

/// A record field as text ("" when absent).
pub fn field(r: &Record, k: &str) -> String {
    match r.get(k) {
        None | Some(Value::Null) => String::new(),
        Some(v) => almostcam_engine::pipeline::py_str(v),
    }
}

/// The text before the first " OF" (the L-piece number on the seam line).
fn lpiece_no(lp: &str) -> &str {
    lp.split(" OF").next().unwrap_or(lp)
}

/// The labels as the label printer's language, newline-separated, one block per piece.
pub fn write_zpl(recs: &[Record]) -> String {
    let f = |r: &Record, k: &str| field(r, k);
    let mut blocks = Vec::new();
    for r in recs {
        let or1 = |v: String| if v.is_empty() { "1".to_string() } else { v };
        let ordash = |v: String| if v.is_empty() { "-".to_string() } else { v };
        let lp = f(r, "lpiece");
        let mut z: Vec<String> = vec![
            "^XA".into(),
            "^PW812".into(),
            "^LL676".into(),
            "^CI28".into(),
            format!("^FO30,22^A0N,80,80{}^FS", zpl_field(&f(r, "num"))),
            format!("^FO420,26^A0N,30,30{}^FS", zpl_field(&format!("DL # {}", f(r, "dl")))),
            "^FO585,20^GB190,40,2^FS".into(),
            format!("^FO595,30^A0N,26,26{}^FS", zpl_field(&format!("{}  {}", or1(f(r, "qty")), f(r, "fitting")))),
            format!("^FO160,64^A0N,22,22{}^FS", zpl_field(&f(r, "date"))),
            "^FO30,96^GB380,74,2^FS".into(),
            format!("^FO40,106^A0N,26,26{}^FS", zpl_field(&format!("Proj: {}", ordash(f(r, "proj"))))),
            format!("^FO40,138^A0N,26,26{}^FS", zpl_field(&format!("Job: {}", f(r, "jobname")))),
            format!("^FO30,186^A0N,26,26{}^FS", zpl_field(&format!("PC #  {}", f(r, "piece")))),
            format!("^FO30,228^A0N,34,34{}^FS", zpl_field(&f(r, "gauge_line"))),
            "^FO30,272^GB300,42,2^FS".into(),
            format!("^FO90,282^A0N,26,26{}^FS", zpl_field(&f(r, "liner"))),
            format!(
                "^FO30,330^A0N,44,44{}^FS",
                zpl_field(&format!("{}{}", f(r, "seam_big"), if lp.is_empty() { String::new() } else { format!("  L{}", lpiece_no(&lp)) }))
            ),
        ];
        let mut yy = 384;
        let bd = f(r, "breakdown");
        let bd_line = if !bd.is_empty() && bd != "FLAT" { bd } else { String::new() };
        let drives = f(r, "drives");
        let line = match (drives.is_empty(), bd_line.is_empty()) {
            (false, false) => Some(format!("{drives}   {bd_line}")),
            (false, true) => Some(drives),
            (true, false) => Some(bd_line),
            (true, true) => None,
        };
        if let Some(t) = line {
            z.push(format!("^FO30,{yy}^A0N,20,20{}^FS", zpl_field(&t)));
            yy += 28;
        }
        z.extend([
            format!("^FO440,120^A0N,24,24{}^FS", zpl_field(&format!("Floor: {}", f(r, "floor")))),
            format!("^FO440,150^A0N,24,24{}^FS", zpl_field(&format!("Sys: {}", f(r, "sys")))),
            "^FO440,200^GB340,120,2^FS".into(),
            "^FO595,208^A0N,22,22^FDA^FS".into(),
            format!("^FO450,236^A0N,22,22{}^FS", zpl_field(&f(r, "conn_a"))),
            format!("^FO640,236^A0N,22,22{}^FS", zpl_field(&f(r, "conn_b"))),
            format!("^FO450,266^A0N,22,22{}^FS", zpl_field(&format!("{} x {}", f(r, "A16"), f(r, "B16")))),
            format!("^FO640,266^A0N,22,22{}^FS", zpl_field(&format!("LG {}", f(r, "L16")))),
            "^FO595,292^A0N,22,22^FDB^FS".into(),
        ]);
        z.push(format!("^FO30,{}^A0N,28,28{}^FS", yy + 12, zpl_field(&f(r, "blank_line"))));
        if !f(r, "special").is_empty() {
            z.push(format!("^FO30,{}^A0N,30,30{}^FS", yy + 52, zpl_field(&f(r, "special"))));
        }
        if !f(r, "face_line").is_empty() {
            z.push(format!("^FO30,{}^A0N,22,22{}^FS", yy + 92, zpl_field(&f(r, "face_line"))));
        }
        z.push(format!("^FO30,608^A0N,34,34{}^FS", zpl_field(&f(r, "seq5"))));
        z.push(format!("^FO180,616^A0N,20,20{}^FS", zpl_field(&format!("{}   {}   {}", f(r, "prog"), f(r, "seq"), f(r, "company")))));
        z.push(format!("^FO620,380^BQN,2,4{}^FS", zpl_field(&format!("LA,{}", f(r, "qr")))));
        z.push("^XZ".into());
        blocks.push(z.join("\n"));
    }
    blocks.join("\n") + "\n"
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn printer_commands_in_a_text_are_printed_not_obeyed() {
        assert_eq!(zpl_field("A-01"), "^FDA-01");
        assert_eq!(zpl_field("A^B_~C"), "^FH^FDA_5EB_5F_7EC");
    }
}
