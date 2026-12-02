//! JSON text written the way the Python engine's `json.dump` writes it: keys in the
//! order the values carry them, ASCII only (`\uXXXX` escapes), floats as Python's
//! `repr` writes them (0.1, 1e-07, 1e+16, 60.0), NaN / Infinity as Python spells them.

use serde_json::Value;

/// A float as Python's `repr` writes it: the shortest digits that read back the same,
/// fixed notation for exponents from -4 to 15, otherwise `d.ddde+XX`.
pub fn float_repr(v: f64) -> String {
    if v.is_nan() {
        return "NaN".into();
    }
    if v.is_infinite() {
        return if v > 0.0 { "Infinity" } else { "-Infinity" }.into();
    }
    if v == 0.0 {
        return if v.is_sign_negative() { "-0.0" } else { "0.0" }.into();
    }
    // Rust's `{:e}` gives the shortest round-trip digits: "d.ddde<exp>"
    let sci = format!("{:e}", v.abs());
    let (mant, exp) = sci.split_once('e').unwrap_or((&sci, "0"));
    let exp: i32 = exp.parse().unwrap_or(0);
    let digits: String = mant.chars().filter(char::is_ascii_digit).collect();
    let sign = if v < 0.0 { "-" } else { "" };
    if (-4..16).contains(&exp) {
        let n = digits.len() as i32;
        let body = if exp >= 0 {
            let int_len = exp + 1;
            if n <= int_len {
                format!("{digits}{}.0", "0".repeat((int_len - n) as usize))
            } else {
                format!("{}.{}", &digits[..int_len as usize], &digits[int_len as usize..])
            }
        } else {
            format!("0.{}{digits}", "0".repeat((-exp - 1) as usize))
        };
        format!("{sign}{body}")
    } else {
        let m = if digits.len() > 1 { format!("{}.{}", &digits[..1], &digits[1..]) } else { digits };
        format!("{sign}{m}e{}{:02}", if exp < 0 { '-' } else { '+' }, exp.abs())
    }
}

/// A string as a JSON string literal, ASCII only.
pub fn str_lit(s: &str) -> String {
    lit(s, true)
}

/// A string as `json.dumps(..., ensure_ascii=False)` writes it: other characters as
/// they are (control characters still escaped).
pub fn str_lit_utf8(s: &str) -> String {
    lit(s, false)
}

fn lit(s: &str, ascii: bool) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\u{8}' => out.push_str("\\b"),
            '\u{c}' => out.push_str("\\f"),
            c if (ascii && !(' '..='~').contains(&c)) || (c as u32) < 0x20 || c == '\u{7f}' && ascii => {
                let mut buf = [0u16; 2];
                for u in c.encode_utf16(&mut buf) {
                    out.push_str(&format!("\\u{u:04x}"));
                }
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn number(n: &serde_json::Number) -> String {
    if n.is_f64() { float_repr(n.as_f64().unwrap_or(f64::NAN)) } else { n.to_string() }
}

/// `json.dumps(v)`: one line, ", " between items and ": " after keys.
pub fn dumps(v: &Value) -> String {
    let mut out = String::new();
    write(&mut out, v, None, 0, str_lit);
    out
}

/// `json.dumps(v, indent=n)`: each item on its own line, nested `n` spaces deeper.
pub fn dumps_indent(v: &Value, indent: usize) -> String {
    let mut out = String::new();
    write(&mut out, v, Some(indent), 0, str_lit);
    out
}

/// `json.dumps(v, indent=n, ensure_ascii=False)`.
pub fn dumps_indent_utf8(v: &Value, indent: usize) -> String {
    let mut out = String::new();
    write(&mut out, v, Some(indent), 0, str_lit_utf8);
    out
}

/// `json.dumps(v, separators=(",", ":"), ensure_ascii=False)`.
pub fn dumps_compact_utf8(v: &Value) -> String {
    match v {
        Value::Array(a) => format!("[{}]", a.iter().map(dumps_compact_utf8).collect::<Vec<_>>().join(",")),
        Value::Object(o) => format!("{{{}}}", o.iter().map(|(k, x)| format!("{}:{}", str_lit_utf8(k), dumps_compact_utf8(x))).collect::<Vec<_>>().join(",")),
        Value::String(s) => str_lit_utf8(s),
        other => dumps(other),
    }
}

/// `json.dumps(v, separators=(",", ":"))`: no spaces at all.
pub fn dumps_compact(v: &Value) -> String {
    match v {
        Value::Array(a) => format!("[{}]", a.iter().map(dumps_compact).collect::<Vec<_>>().join(",")),
        Value::Object(o) => format!("{{{}}}", o.iter().map(|(k, x)| format!("{}:{}", str_lit(k), dumps_compact(x))).collect::<Vec<_>>().join(",")),
        other => dumps(other),
    }
}

fn write(out: &mut String, v: &Value, indent: Option<usize>, level: usize, lit: fn(&str) -> String) {
    match v {
        Value::Null => out.push_str("null"),
        Value::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
        Value::Number(n) => out.push_str(&number(n)),
        Value::String(s) => out.push_str(&lit(s)),
        Value::Array(a) => {
            if a.is_empty() {
                out.push_str("[]");
                return;
            }
            out.push('[');
            for (i, x) in a.iter().enumerate() {
                sep(out, indent, level + 1, i == 0);
                write(out, x, indent, level + 1, lit);
            }
            close(out, indent, level);
            out.push(']');
        }
        Value::Object(o) => {
            if o.is_empty() {
                out.push_str("{}");
                return;
            }
            out.push('{');
            for (i, (k, x)) in o.iter().enumerate() {
                sep(out, indent, level + 1, i == 0);
                out.push_str(&lit(k));
                out.push_str(": ");
                write(out, x, indent, level + 1, lit);
            }
            close(out, indent, level);
            out.push('}');
        }
    }
}

fn sep(out: &mut String, indent: Option<usize>, level: usize, first: bool) {
    match indent {
        Some(n) => {
            if !first {
                out.push(',');
            }
            out.push('\n');
            out.push_str(&" ".repeat(n * level));
        }
        None => {
            if !first {
                out.push_str(", ");
            }
        }
    }
}

fn close(out: &mut String, indent: Option<usize>, level: usize) {
    if let Some(n) = indent {
        out.push('\n');
        out.push_str(&" ".repeat(n * level));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn floats_read_as_python_writes_them() {
        for (v, w) in [(0.1, "0.1"), (60.0, "60.0"), (1e-7, "1e-07"), (1e16, "1e+16"), (1.5e16, "1.5e+16"), (123456789012345.6, "123456789012345.6"), (0.0001, "0.0001"), (0.00012, "0.00012"), (-2.5, "-2.5"), (1e-5, "1e-05"), (2e300, "2e+300"), (0.3125, "0.3125"), (9999999999999998.0, "9999999999999998.0")] {
            assert_eq!(float_repr(v), w, "{v}");
        }
    }

    #[test]
    fn indented_text_matches_python() {
        let v = json!({"a": [1, 2.0, {"b": []}], "c": {}, "d": "caf\u{e9} \"x\""});
        assert_eq!(dumps_indent(&v, 2), "{\n  \"a\": [\n    1,\n    2.0,\n    {\n      \"b\": []\n    }\n  ],\n  \"c\": {},\n  \"d\": \"caf\\u00e9 \\\"x\\\"\"\n}");
        assert_eq!(dumps(&v), "{\"a\": [1, 2.0, {\"b\": []}], \"c\": {}, \"d\": \"caf\\u00e9 \\\"x\\\"\"}");
        assert_eq!(dumps_compact(&json!({"a": [1, true], "b": null})), "{\"a\":[1,true],\"b\":null}");
    }
}
