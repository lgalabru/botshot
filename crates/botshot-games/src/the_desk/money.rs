//! Money: whole hundredths of a credit, and how they map onto the exchange's cash, which counts
//! hundred-millionths.

/// Whole hundredths of a credit.
pub(crate) type Cents = i64;

/// The exchange's cash unit is a hundred-millionth of a credit.
pub(crate) const UNITS_PER_CENT: i128 = 1_000_000;

/// Cents as the credits the exchange's API takes. Exact for every amount a game can hold.
pub(crate) fn credits(cents: Cents) -> f64 {
    cents as f64 / 100.0
}

/// Exchange units as cents, rounded down, and what is left over (`0 ≤ rest < 1 cent`).
pub(crate) fn split_units(units: i128) -> (Cents, i128) {
    let cents = units.div_euclid(UNITS_PER_CENT);
    (cents as Cents, units - cents * UNITS_PER_CENT)
}

/// Credits, as the exchange reports equity, to the nearest hundredth.
pub(crate) fn to_cents(credits: f64) -> Cents {
    if credits.is_finite() {
        (credits * 100.0).round() as Cents
    } else {
        0
    }
}

/// `1234567` hundredths as `12,346`: whole credits with thousands separators.
pub(crate) fn whole(cents: Cents) -> String {
    thousands((cents as f64 / 100.0).round() as i64)
}

/// `3000` as `3,000`; negative numbers with a minus sign.
pub(crate) fn thousands(n: i64) -> String {
    let digits = n.unsigned_abs().to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    if n < 0 { format!("−{out}") } else { out }
}

/// A signed amount of whole credits: `+4,100`, `−310`, `0`.
pub(crate) fn signed(cents: Cents) -> String {
    let n = (cents as f64 / 100.0).round() as i64;
    if n > 0 {
        format!("+{}", thousands(n))
    } else {
        thousands(n)
    }
}

/// Rounds to `places` decimals for the screen.
pub(crate) fn round_to(x: f64, places: i32) -> f64 {
    let scale = 10f64.powi(places);
    if x.is_finite() {
        (x * scale).round() / scale
    } else {
        0.0
    }
}

pub(crate) fn ordinal(n: usize) -> String {
    let suffix = match (n % 10, n % 100) {
        (_, 11..=13) => "th",
        (1, _) => "st",
        (2, _) => "nd",
        (3, _) => "rd",
        _ => "th",
    };
    format!("{n}{suffix}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn units_split_into_cents_and_a_remainder() {
        assert_eq!(split_units(2_500_000), (2, 500_000));
        assert_eq!(split_units(-1), (-1, 999_999));
        assert_eq!(split_units(-2_000_000), (-2, 0));
        assert_eq!(whole(12_345_678), "123,457");
        assert_eq!(signed(-31_000), "−310");
        assert_eq!(ordinal(2), "2nd");
        assert_eq!(ordinal(11), "11th");
    }
}
