//! Numbers as texts.

use std::rc::Rc;

use super::Value;

/// How many decimals [`format()`] shows at most.
const MAX_DECIMALS: usize = 30;

/// The value as a text, without a space for the sign. There is no zero in front of the point, as in
/// the first versions of Visual Basic.
#[must_use]
pub fn text(value: &Value) -> Rc<str> {
    match value {
        Value::Integer(number) => number.to_string().into(),
        Value::Long(number) => number.to_string().into(),
        Value::Single(number) => digits((*number).into(), 7).into(),
        Value::Double(number) => digits(*number, 15).into(),
        Value::Text(text) => text.clone(),
    }
}

/// A number with at most `precision` digits, and with an exponent if it is very large or small.
fn digits(number: f64, precision: i32) -> String {
    if number == 0.0 {
        return "0".into();
    }

    let decimals = usize::try_from(precision - 1).unwrap_or(0);
    let scientific = format!("{:.decimals$e}", number.abs());
    let (mantissa, exponent) = scientific.split_once('e').expect("it has an exponent");
    let exponent: i32 = exponent.parse().expect("it is a whole number");
    let digits = mantissa.replace('.', "");
    let digits = digits.trim_end_matches('0');
    let sign = if number < 0.0 { "-" } else { "" };

    if !(-5..precision).contains(&exponent) {
        let (first, rest) = digits.split_at(1);
        let point = if rest.is_empty() { "" } else { "." };
        let direction = if exponent < 0 { '-' } else { '+' };
        return format!(
            "{sign}{first}{point}{rest}E{direction}{:02}",
            exponent.abs()
        );
    }

    let Ok(whole) = usize::try_from(exponent + 1) else {
        let zeros = "0".repeat(usize::try_from(-exponent - 1).unwrap_or(0));
        return format!("{sign}.{zeros}{digits}");
    };

    if digits.len() <= whole {
        format!("{sign}{digits:0<whole$}")
    } else if whole == 0 {
        format!("{sign}.{digits}")
    } else {
        format!("{sign}{}.{}", &digits[..whole], &digits[whole..])
    }
}

/// The number at the beginning of a text, or zero if there is none. Spaces do not matter. This is
/// the function `Val`.
#[must_use]
pub fn parse(text: &str) -> f64 {
    let text: String = text.chars().filter(|c| !c.is_whitespace()).collect();
    let text = text.to_ascii_uppercase();

    for (prefix, radix) in [("&H", 16), ("&O", 8)] {
        if let Some(rest) = text.strip_prefix(prefix) {
            let end = rest
                .find(|c: char| !c.is_digit(radix))
                .unwrap_or(rest.len());
            return i32::from_str_radix(&rest[..end], radix).map_or(0.0, f64::from);
        }
    }

    // `D` is the exponent of numbers with double precision.
    let text = text.replace('D', "E");
    let number = text[..decimal_length(&text)].parse().unwrap_or(0.0);

    if f64::is_finite(number) { number } else { 0.0 }
}

/// How many bytes at the beginning of `text` belong to a decimal number.
fn decimal_length(text: &str) -> usize {
    let bytes = text.as_bytes();
    let sign = |at: usize| usize::from(matches!(bytes.get(at), Some(b'+' | b'-')));
    let digits = |at: usize| {
        let rest = bytes.get(at..).unwrap_or_default();
        rest.iter().take_while(|byte| byte.is_ascii_digit()).count()
    };

    let mut end = sign(0);
    end += digits(end);
    if bytes.get(end) == Some(&b'.') {
        end += 1 + digits(end + 1);
    }

    if bytes.get(end) == Some(&b'E') {
        let start = end + 1 + sign(end + 1);
        let length = digits(start);
        if length > 0 {
            end = start + length;
        }
    }

    end
}

/// A pattern for [`format()`], taken apart.
#[derive(Default)]
struct Pattern {
    /// Text in front of the number.
    before: String,
    /// Text behind it.
    after: String,
    /// Fewest digits in front of the point.
    whole: usize,
    /// Fewest digits behind the point.
    least: usize,
    /// Most digits behind the point.
    most: usize,
    /// Whether commas separate the thousands.
    groups: bool,
    /// Whether there is any place for a digit.
    has_digits: bool,
    /// Whether it is in percent.
    percent: bool,
}

impl Pattern {
    /// Takes a section of a pattern apart.
    fn new(section: &str) -> Self {
        let mut pattern = Self::default();
        let mut is_fraction = false;
        let mut letters = section.chars();

        while let Some(letter) = letters.next() {
            match letter {
                '0' | '#' => pattern.add_digit(letter == '0', is_fraction),
                '.' if !is_fraction => {
                    is_fraction = true;
                    pattern.has_digits = true;
                }
                ',' if pattern.has_digits => pattern.groups = true,
                '"' => {
                    let quoted: String = letters.by_ref().take_while(|c| *c != '"').collect();
                    pattern.add_text(&quoted);
                }
                '\\' => pattern.add_text(letters.next().unwrap_or('\\').encode_utf8(&mut [0; 4])),
                other => {
                    pattern.percent |= other == '%';
                    pattern.add_text(other.encode_utf8(&mut [0; 4]));
                }
            }
        }

        pattern
    }

    /// Adds a place for a digit, which is always shown if it is `required`.
    const fn add_digit(&mut self, required: bool, is_fraction: bool) {
        self.has_digits = true;

        if !is_fraction {
            self.whole += if required { 1 } else { 0 };
        } else if self.most < MAX_DECIMALS {
            self.most += 1;
            if required {
                self.least = self.most;
            }
        }
    }

    /// Adds a text, which belongs behind the number as soon as there was a place for a digit.
    fn add_text(&mut self, text: &str) {
        if self.has_digits {
            self.after.push_str(text);
        } else {
            self.before.push_str(text);
        }
    }

    /// Shows a number that is not negative.
    fn show(&self, number: f64) -> String {
        if !self.has_digits {
            return self.before.clone();
        }

        let number = if self.percent { number * 100.0 } else { number };
        let rounded = format!("{:.*}", self.most, round(number, self.most));
        let (whole, fraction) = rounded.split_once('.').unwrap_or((&rounded, ""));

        let mut fraction = fraction.to_owned();
        while fraction.len() > self.least && fraction.ends_with('0') {
            fraction.pop();
        }

        let whole = format!("{:0>1$}", whole.trim_start_matches('0'), self.whole);
        let whole = if self.groups { group(&whole) } else { whole };
        let point = if self.most > 0 { "." } else { "" };

        format!("{}{whole}{point}{fraction}{}", self.before, self.after)
    }
}

/// Rounds a half up, which `format!` would not do.
fn round(number: f64, decimals: usize) -> f64 {
    let scale = 10_f64.powi(i32::try_from(decimals).unwrap_or(0));
    let scaled = number * scale;

    if scaled < 1e15 {
        scaled.round() / scale
    } else {
        number
    }
}

/// Puts commas between the thousands.
fn group(digits: &str) -> String {
    let mut grouped = String::new();

    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index).is_multiple_of(3) {
            grouped.push(',');
        }
        grouped.push(digit);
    }

    grouped
}

/// Shows a number in the way that a pattern like `#,##0.00` describes. This is the function
/// `Format$`.
///
/// The pattern can have up to three sections, separated by semicolons, for positive numbers,
/// negative ones and zero.
#[must_use]
pub fn format(number: f64, pattern: &str) -> String {
    let sections = sections(pattern);
    let chosen = if number < 0.0 {
        sections.get(1)
    } else if number == 0.0 {
        sections.get(2)
    } else {
        None
    };

    if let Some(section) = chosen.filter(|section| !section.is_empty()) {
        return Pattern::new(section).show(number.abs());
    }

    let shown = Pattern::new(&sections[0]).show(number.abs());
    // What was rounded to zero has no sign.
    let is_negative = number < 0.0 && shown.contains(|c| ('1'..='9').contains(&c));

    if is_negative {
        format!("-{shown}")
    } else {
        shown
    }
}

/// Splits a pattern at semicolons outside of quotes. There is at least one section.
fn sections(pattern: &str) -> Vec<String> {
    let mut sections = vec![String::new()];
    let mut is_quoted = false;

    for letter in pattern.chars() {
        is_quoted ^= letter == '"';

        if letter == ';' && !is_quoted {
            sections.push(String::new());
        } else if let Some(section) = sections.last_mut() {
            section.push(letter);
        }
    }

    sections
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Numbers look as in the first versions of Visual Basic.
    #[test]
    fn numbers_as_text() {
        for (value, expected) in [
            (Value::Integer(-5), "-5"),
            (Value::Single(0.1), ".1"),
            (Value::Single(-1.5), "-1.5"),
            (Value::Single(1.0 / 3.0), ".3333333"),
            (Value::Single(1e7), "1E+07"),
            (Value::Single(123_456.0), "123456"),
            (Value::Double(0.1), ".1"),
            (Value::Double(0.0001), ".0001"),
            (Value::Double(0.000_001), "1E-06"),
            (Value::Double(1.5e20), "1.5E+20"),
            (Value::Double(1_234_567.891), "1234567.891"),
            (Value::Double(100.0), "100"),
            (Value::Double(-0.0), "0"),
        ] {
            assert_eq!(&*text(&value), expected);
        }
    }

    /// `Val` takes as much as it can.
    #[test]
    fn texts_as_numbers() {
        for (text, expected) in [
            ("12", 12.0),
            (" 1 2.5 apples", 12.5),
            ("-.5", -0.5),
            ("1e3x", 1000.0),
            ("1d3", 1000.0),
            ("1e", 1.0),
            (".", 0.0),
            ("", 0.0),
            ("äö", 0.0),
            ("&hFF", 255.0),
            ("&o17", 15.0),
            ("1e999", 0.0),
        ] {
            assert_eq!(parse(text), expected, "{text:?}");
        }
    }

    /// The patterns of `Format$`.
    #[test]
    fn patterns() {
        for (number, pattern, expected) in [
            (1234.5, "#,##0.00", "1,234.50"),
            (0.5, "0.00", "0.50"),
            (0.5, "#.##", ".5"),
            (2.5, "0", "3"),
            (-2.0, "0.0", "-2.0"),
            (-0.001, "0.0", "0.0"),
            (0.25, "0%", "25%"),
            (7.0, "000", "007"),
            (1_234_567.0, "#,###", "1,234,567"),
            (3.0, "\"No; \"0", "No; 3"),
            (3.0, "$0 \\0", "$3 0"),
            (-3.0, "0;(0);zero", "(3)"),
            (0.0, "0;(0);zero", "zero"),
            (1.0, "", ""),
        ] {
            assert_eq!(format(number, pattern), expected, "{pattern:?}");
        }
    }
}
