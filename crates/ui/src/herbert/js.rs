//! The few places where what Herbert shows depends on how JavaScript computes: numbers written with two decimals
//! (his gaze), numbers cut to whole ones (the badge), names put into lines, the length of a line.

/// herbert.js's own clamp (a number that is not one stays as it is).
pub fn clamp(value: f64, low: f64, high: f64) -> f64 {
    if value < low {
        low
    } else if value > high {
        high
    } else {
        value
    }
}

/// `value || fallback` for numbers: 0 and NaN take the fallback.
pub fn or(value: f64, fallback: f64) -> f64 {
    if value == 0.0 || value.is_nan() { fallback } else { value }
}

/// `value | 0`: the whole part, wrapped into 32 bits; 0 for what is no number.
pub fn to_int32(value: f64) -> i32 {
    if !value.is_finite() {
        return 0;
    }
    (value.trunc().rem_euclid(4_294_967_296.0) as u32) as i32
}

/// `value.toFixed(2)`: the nearest number with two decimals, the larger one when it is exactly in between (Rust's
/// own `{:.2}` takes the even one there, and 0.125 is such a number: a pointer 7.5 px beside his eyes).
pub fn to_fixed2(value: f64) -> String {
    if value.is_nan() {
        return "NaN".into();
    }
    let magnitude = value.abs();
    if magnitude >= 1e21 {
        // (JavaScript writes these as it writes any number; his gaze is clamped far below.)
        return if magnitude.is_infinite() { format!("{}Infinity", if value < 0.0 { "-" } else { "" }) } else { format!("{value:e}") };
    }
    // magnitude = mantissa × 2^power, exactly.
    let bits = magnitude.to_bits();
    let exponent = ((bits >> 52) & 0x7ff) as i32;
    let fraction = bits & ((1u64 << 52) - 1);
    let (mantissa, power) = if exponent == 0 { (fraction, -1074) } else { (fraction | (1u64 << 52), exponent - 1075) };
    let hundredfold = u128::from(mantissa) * 100;
    let hundredths = if power >= 0 {
        hundredfold << power
    } else {
        let shift = (-power) as u32;
        if shift >= 127 {
            0
        } else {
            let whole = hundredfold >> shift;
            let rest = hundredfold & ((1u128 << shift) - 1);
            if rest >= 1u128 << (shift - 1) { whole + 1 } else { whole }
        }
    };
    let sign = if value < 0.0 { "-" } else { "" };
    format!("{sign}{}.{:02}", hundredths / 100, hundredths % 100)
}

/// `text.length`: JavaScript counts in UTF-16 units.
pub fn length(text: &str) -> usize {
    text.encode_utf16().count()
}

/// `text.replace(/needle/g, replacement)` for a needle that is plain text. In the replacement JavaScript reads "$$" as
/// a dollar sign, "$&" as what was found, "$`" as the text before it and "$'" as the text after it (a name may hold
/// these).
pub fn replace_all(text: &str, needle: &str, replacement: &str) -> String {
    if needle.is_empty() {
        return text.to_string();
    }
    let mut out = String::with_capacity(text.len());
    let mut from = 0;
    while let Some(found) = text[from..].find(needle) {
        let start = from + found;
        let end = start + needle.len();
        out.push_str(&text[from..start]);
        let mut rest = replacement;
        while let Some(dollar) = rest.find('$') {
            out.push_str(&rest[..dollar]);
            let after = &rest[dollar + 1..];
            rest = match after.chars().next() {
                Some('$') => {
                    out.push('$');
                    &after[1..]
                }
                Some('&') => {
                    out.push_str(&text[start..end]);
                    &after[1..]
                }
                Some('`') => {
                    out.push_str(&text[..start]);
                    &after[1..]
                }
                Some('\'') => {
                    out.push_str(&text[end..]);
                    &after[1..]
                }
                _ => {
                    out.push('$');
                    after
                }
            };
        }
        out.push_str(rest);
        from = end;
    }
    out.push_str(&text[from..]);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn two_decimals_as_javascript_writes_them() {
        // (each checked against node: (x).toFixed(2))
        for (value, written) in [
            (0.0, "0.00"),
            (-0.0, "0.00"),
            (0.125, "0.13"),
            (-0.125, "-0.13"),
            (0.375, "0.38"),
            (0.625, "0.63"),
            (1.005, "1.00"),
            (2.675, "2.67"),
            (1.115, "1.11"),
            (3.84, "3.84"),
            (-3.84, "-3.84"),
            (0.005, "0.01"),
            (0.004999, "0.00"),
            (-0.001, "-0.00"),
            (1.0, "1.00"),
            (-1.0, "-1.00"),
            (2.6, "2.60"),
            (0.03125 * 4.0, "0.13"),
            (-0.26 * 3.2 * 1.2, "-1.00"),
            (0.999, "1.00"),
            (123456.785, "123456.79"),
            (5e-324, "0.00"),
            (1e20, "100000000000000000000.00"),
        ] {
            assert_eq!(to_fixed2(value), written, "{value}");
        }
        assert_eq!(to_fixed2(f64::NAN), "NaN");
    }

    #[test]
    fn whole_numbers_as_javascript_cuts_them() {
        assert_eq!(to_int32(3.9), 3);
        assert_eq!(to_int32(-3.9), -3);
        assert_eq!(to_int32(f64::NAN), 0);
        assert_eq!(to_int32(f64::INFINITY), 0);
        assert_eq!(to_int32(2_147_483_648.0), -2_147_483_648);
        assert_eq!(to_int32(4_294_967_297.0), 1);
        assert_eq!(to_int32(-1.0), -1);
        assert_eq!(clamp(5.0, 0.0, 2.0), 2.0);
        assert_eq!(clamp(-5.0, 0.0, 2.0), 0.0);
        assert!(clamp(f64::NAN, 0.0, 2.0).is_nan());
        assert_eq!(or(0.0, 7.0), 7.0);
        assert_eq!(or(f64::NAN, 7.0), 7.0);
        assert_eq!(or(3.0, 7.0), 3.0);
    }

    #[test]
    fn names_go_into_lines_as_javascript_puts_them() {
        assert_eq!(replace_all("Morning, {name}. Hello, {name}!", "{name}", "Ada"), "Morning, Ada. Hello, Ada!");
        assert_eq!(replace_all("Morning, {name}.", ", {name}", ""), "Morning.");
        assert_eq!(replace_all("Hi {name}!", "{name}", "A$$AP"), "Hi A$AP!");
        assert_eq!(replace_all("Hi {name}!", "{name}", "<$&>"), "Hi <{name}>!");
        assert_eq!(replace_all("Hi {name}!", "{name}", "[$`]"), "Hi [Hi ]!");
        assert_eq!(replace_all("Hi {name}!", "{name}", "[$']"), "Hi [!]!");
        assert_eq!(replace_all("Hi {name}!", "{name}", "$1 $ $"), "Hi $1 $ $!");
        assert_eq!(replace_all("{n} deliveries", "{n}", "25"), "25 deliveries");
        assert_eq!(length("Mmh… ♪"), 6);
        assert_eq!(length("🦄"), 2);
    }
}
