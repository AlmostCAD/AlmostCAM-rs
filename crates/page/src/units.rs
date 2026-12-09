//! Inches as the classic page reads and writes them: a field takes `12`, `12.5`,
//! `12 1/2`, `12-1/2`, `1/2` or `12"`; a size is shown to the sixteenth (`12-1/2"`), a
//! coil length in feet and inches (`12' 4-1/2"`).

/// The number at the start of `s` the way JavaScript's `parseFloat` reads it (leading
/// space skipped, then a sign, digits, a point, digits and an exponent), or `None`.
pub fn js_parse_float(s: &str) -> Option<f64> {
    let t = s.trim_start();
    let b = t.as_bytes();
    let mut i = 0;
    if i < b.len() && (b[i] == b'+' || b[i] == b'-') {
        i += 1;
    }
    if t[i..].starts_with("Infinity") {
        return Some(if t.starts_with('-') {
            f64::NEG_INFINITY
        } else {
            f64::INFINITY
        });
    }
    let digits = |i: &mut usize| {
        let s = *i;
        while *i < b.len() && b[*i].is_ascii_digit() {
            *i += 1;
        }
        *i > s
    };
    let mut any = digits(&mut i);
    if i < b.len() && b[i] == b'.' {
        let mut j = i + 1;
        if digits(&mut j) || any {
            any = true;
            i = j;
        }
    }
    if !any {
        return None;
    }
    if i < b.len() && (b[i] == b'e' || b[i] == b'E') {
        let mut j = i + 1;
        if j < b.len() && (b[j] == b'+' || b[j] == b'-') {
            j += 1;
        }
        if digits(&mut j) {
            i = j;
        }
    }
    t[..i].parse().ok()
}

/// Whether `x` is a number above 0 (not a NaN).
pub fn pos(x: f64) -> bool {
    x > 0.0
}

/// The whole number at the start of `s` the way JavaScript's `parseInt(s, 10)` reads it.
pub fn js_parse_int(s: &str) -> Option<i64> {
    let t = s.trim_start();
    let neg = t.starts_with('-');
    let body = t.strip_prefix(['-', '+']).unwrap_or(t);
    let n: String = body.chars().take_while(char::is_ascii_digit).collect();
    if n.is_empty() {
        return None;
    }
    n.parse::<i64>().ok().map(|v| if neg { -v } else { v })
}

/// A field's inches (the classic `parseIn`): `12 1/2`, `12-1/2`, `1/2`, or a number;
/// inch marks are dropped; anything else is 0.
pub fn parse_in(s: &str) -> f64 {
    let s: String = s.trim().chars().filter(|c| *c != '"').collect();
    let s = s.as_str();
    // whole, then space(s) or dashes, then a fraction
    if let Some((whole, frac)) = split_mixed(s)
        && let Some((n, d)) = fraction(frac)
        && let Ok(w) = whole.parse::<u64>()
    {
        return w as f64 + n / d;
    }
    if let Some((n, d)) = fraction(s) {
        return n / d;
    }
    js_parse_float(s).filter(|v| !v.is_nan()).unwrap_or(0.0)
}

fn split_mixed(s: &str) -> Option<(&str, &str)> {
    let k = s.find(|c: char| !c.is_ascii_digit())?;
    if k == 0 {
        return None;
    }
    let rest = &s[k..];
    let sep = rest.len() - rest.trim_start_matches([' ', '\t', '-']).len();
    if sep == 0 || !rest[..sep].chars().all(|c| c == '-' || c.is_whitespace()) {
        return None;
    }
    Some((&s[..k], &rest[sep..]))
}

fn fraction(s: &str) -> Option<(f64, f64)> {
    let (n, d) = s.split_once('/')?;
    let ok = |t: &str| !t.is_empty() && t.chars().all(|c| c.is_ascii_digit());
    (ok(n) && ok(d)).then(|| (n.parse().unwrap_or(0.0), d.parse().unwrap_or(0.0)))
}

/// A size to the sixteenth with an inch mark (the classic `frac`): `12"`, `12-1/2"`, `3/8"`.
pub fn frac(v: f64) -> String {
    let n = (v * 16.0).round() as i64;
    let w = n.div_euclid(16);
    let mut r = n.rem_euclid(16);
    if r == 0 {
        return format!("{w}\"");
    }
    let mut d = 16;
    while r % 2 == 0 {
        r /= 2;
        d /= 2;
    }
    if w != 0 {
        format!("{w}-{r}/{d}\"")
    } else {
        format!("{r}/{d}\"")
    }
}

/// A length in feet and inches the way the shop reads a coil (the classic `feetIn`):
/// `12' 4-1/2"`, `3'`, `7-1/4"`.
pub fn feet_in(v: f64) -> String {
    let t = (v * 16.0).round() / 16.0;
    let ft = (t / 12.0).floor();
    let inch = t - ft * 12.0;
    let mut s = String::new();
    if ft != 0.0 {
        s += &format!("{ft}'");
    }
    if inch > 1e-6 || ft == 0.0 {
        if ft != 0.0 {
            s.push(' ');
        }
        s += &frac(inch);
    }
    s
}

/// Inches as a field holds them (the classic `fmtIn`): `12`, `12 1/2`, `3/8`.
pub fn fmt_in(v: f64) -> String {
    let v = (v * 16.0).round() / 16.0;
    let w = v.floor();
    let mut n = ((v - w) * 16.0).round() as i64;
    let mut d = 16;
    while n != 0 && n % 2 == 0 {
        n /= 2;
        d /= 2;
    }
    let w = w as i64;
    if n == 0 {
        w.to_string()
    } else if w != 0 {
        format!("{w} {n}/{d}")
    } else {
        format!("{n}/{d}")
    }
}

/// A run's length (the classic `parseFtIn`): `32'`, `32' 6`, `32' 6 1/2`, `32 ft 6`, or plain
/// inches `120`.
pub fn parse_ft_in(s: &str) -> f64 {
    let s: String = s.trim().chars().filter(|c| *c != '"').collect();
    if s.is_empty() {
        return 0.0;
    }
    let num_end = s
        .find(|c: char| !(c.is_ascii_digit() || c == '.'))
        .unwrap_or(s.len());
    let (num, rest) = s.split_at(num_end);
    let valid_num = !num.is_empty()
        && num.chars().next().is_some_and(|c| c.is_ascii_digit())
        && num.matches('.').count() <= 1
        && !num.ends_with('.');
    if valid_num {
        let r = rest.trim_start();
        let lower = r.to_ascii_lowercase();
        let after = if let Some(x) = r.strip_prefix('\'') {
            Some(x)
        } else if lower.starts_with("ft") {
            let x = &r[2..];
            Some(x.strip_prefix('.').unwrap_or(x))
        } else {
            None
        };
        if let Some(after) = after {
            return num.parse::<f64>().unwrap_or(0.0) * 12.0 + parse_in(after.trim_start());
        }
    }
    parse_in(&s)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fields_read_inches_and_fractions_as_the_classic_page() {
        assert_eq!(parse_in("12"), 12.0);
        assert_eq!(parse_in("12 1/2"), 12.5);
        assert_eq!(parse_in("12-1/2\""), 12.5);
        assert_eq!(parse_in("3/8"), 0.375);
        assert_eq!(parse_in("12.25in"), 12.25);
        assert_eq!(parse_in("abc"), 0.0);
        assert_eq!(parse_in(""), 0.0);
        assert_eq!(parse_in("-2"), -2.0);
        assert_eq!(js_parse_int("5 pcs"), Some(5));
        assert_eq!(js_parse_int("x"), None);
    }

    #[test]
    fn sizes_show_to_the_sixteenth_and_runs_in_feet_and_inches() {
        assert_eq!(frac(12.0), "12\"");
        assert_eq!(frac(12.5), "12-1/2\"");
        assert_eq!(frac(0.375), "3/8\"");
        assert_eq!(feet_in(148.5), "12' 4-1/2\"");
        assert_eq!(feet_in(36.0), "3'");
        assert_eq!(feet_in(7.25), "7-1/4\"");
        assert_eq!(fmt_in(59.0), "59");
        assert_eq!(fmt_in(6.5), "6 1/2");
        assert_eq!(parse_ft_in("32' 6"), 390.0);
        assert_eq!(parse_ft_in("32 ft 6 1/2"), 390.5);
        assert_eq!(parse_ft_in("120"), 120.0);
        assert_eq!(parse_ft_in(""), 0.0);
    }
}
