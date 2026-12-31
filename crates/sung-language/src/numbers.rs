//! Numbers as they are written in the language that is spoken. The catalogue says how by writing two of
//! them.

use crate::{mark, tr};

// Translators: How a number of four digits is written. If there is nothing between its digits, nothing is
// put there.
const FOUR: &str = mark!("1,234");
// Translators: How a longer number is written: what stands every three digits, and before a fraction.
const LONGER: &str = mark!("12,345.6");

/// What stands every three digits of the whole number, and before a fraction.
fn signs() -> (&'static str, &'static str) {
    let between = |text: &'static str| {
        let (group, rest) = text.strip_prefix("12")?.split_once("345")?;
        Some((group, rest.strip_suffix('6')?))
    };
    between(tr(LONGER)).unwrap_or((",", "."))
}

/// A whole number: "812", "12,037".
pub fn grouped(count: usize) -> String {
    let digits = count.to_string();
    if digits.len() < 4 || (digits.len() == 4 && tr(FOUR) == "1234") {
        return digits;
    }
    let (group, _) = signs();
    let mut out = String::with_capacity(digits.len() + digits.len() / 3 * group.len());
    for (i, digit) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push_str(group);
        }
        out.push(digit);
    }
    out
}

/// A number with so many digits after the point: "1.5".
pub fn decimal(value: f64, digits: usize) -> String {
    let (_, point) = signs();
    let number = format!("{value:.digits$}");
    if point == "." {
        number
    } else {
        number.replacen('.', point, 1)
    }
}
