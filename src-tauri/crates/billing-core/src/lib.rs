// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

//! Pure financial primitives. IPC money is always a decimal string, never a float.

pub mod accounting;
pub mod gstin;
pub mod itc;
pub mod ledger;
pub mod manufacturing;
pub mod stock;
pub mod tax;

/// Fixed-scale quantities and rates; serde is configured for decimal strings.
pub use rust_decimal::Decimal;
#[derive(Debug, PartialEq, Eq, thiserror::Error)]
pub enum MoneyError {
    #[error("Expected an ungrouped decimal string")]
    InvalidDecimal,
    #[error("Amount exceeds the supported integer paise range")]
    Overflow,
}

/// Strict decimal rupees to paise; ties round away from zero (half-up).
pub fn parse_money(input: &str) -> Result<i64, MoneyError> {
    let (negative, unsigned) = input
        .strip_prefix('-')
        .map_or((false, input), |s| (true, s));
    let mut parts = unsigned.split('.');
    let whole = parts.next().ok_or(MoneyError::InvalidDecimal)?;
    let fraction = parts.next();
    if parts.next().is_some()
        || whole.is_empty()
        || !whole.bytes().all(|b| b.is_ascii_digit())
        || (whole.len() > 1 && whole.starts_with('0'))
        || fraction.is_some_and(|s| s.is_empty() || !s.bytes().all(|b| b.is_ascii_digit()))
    {
        return Err(MoneyError::InvalidDecimal);
    }
    let whole: i128 = whole.parse().map_err(|_| MoneyError::Overflow)?;
    let digits = fraction.unwrap_or("").as_bytes();
    let digit = |i| i128::from(digits.get(i).map_or(0, |b| b - b'0'));
    let paise = whole
        .checked_mul(100)
        .and_then(|n| n.checked_add(digit(0) * 10 + digit(1) + i128::from(digit(2) >= 5)))
        .ok_or(MoneyError::Overflow)?;
    i64::try_from(if negative { -paise } else { paise }).map_err(|_| MoneyError::Overflow)
}

pub fn money_string(paise: i64) -> String {
    let n = i128::from(paise).abs();
    format!(
        "{}{}.{:02}",
        if paise < 0 { "-" } else { "" },
        n / 100,
        n % 100
    )
}

fn words(n: u64) -> String {
    const SMALL: [&str; 20] = [
        "Zero",
        "One",
        "Two",
        "Three",
        "Four",
        "Five",
        "Six",
        "Seven",
        "Eight",
        "Nine",
        "Ten",
        "Eleven",
        "Twelve",
        "Thirteen",
        "Fourteen",
        "Fifteen",
        "Sixteen",
        "Seventeen",
        "Eighteen",
        "Nineteen",
    ];
    const TENS: [&str; 10] = [
        "", "", "Twenty", "Thirty", "Forty", "Fifty", "Sixty", "Seventy", "Eighty", "Ninety",
    ];
    for (scale, label) in [
        (10_000_000, "Crore"),
        (100_000, "Lakh"),
        (1000, "Thousand"),
        (100, "Hundred"),
    ] {
        if n >= scale {
            return format!(
                "{} {}{}",
                words(n / scale),
                label,
                if n.is_multiple_of(scale) {
                    String::new()
                } else {
                    format!(" {}", words(n % scale))
                }
            );
        }
    }
    if n < 20 {
        SMALL[n as usize].into()
    } else {
        format!(
            "{}{}",
            TENS[(n / 10) as usize],
            if n.is_multiple_of(10) {
                String::new()
            } else {
                format!(" {}", SMALL[(n % 10) as usize])
            }
        )
    }
}

pub fn amount_in_words_inr(paise: i64) -> String {
    let n = paise.unsigned_abs();
    format!(
        "{}Rupees {}{} Only",
        if paise < 0 { "Minus " } else { "" },
        words(n / 100),
        if n.is_multiple_of(100) {
            String::new()
        } else {
            format!(" and {} Paise", words(n % 100))
        }
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;
    #[test]
    fn strict_and_rounding() {
        for s in ["", "+1", "01", "1.", ".5", " 1", "1e2", "1,000", "NaN"] {
            assert_eq!(parse_money(s), Err(MoneyError::InvalidDecimal));
        }
        for (s, p) in [
            ("1.005", 101),
            ("-1.005", -101),
            ("0.0049", 0),
            ("9.999", 1000),
        ] {
            assert_eq!(parse_money(s), Ok(p));
        }
        assert_eq!(
            parse_money("92233720368547758.08"),
            Err(MoneyError::Overflow)
        );
        assert_eq!(parse_money("-92233720368547758.08"), Ok(i64::MIN));
    }
    #[test]
    fn indian_words() {
        assert_eq!(
            amount_in_words_inr(123456789),
            "Rupees Twelve Lakh Thirty Four Thousand Five Hundred Sixty Seven and Eighty Nine Paise Only"
        );
        assert_eq!(amount_in_words_inr(1000000000), "Rupees One Crore Only");
        assert_eq!(amount_in_words_inr(0), "Rupees Zero Only");
    }
    proptest! {
        #[test]
        fn exact_roundtrip(n in any::<i64>()) { prop_assert_eq!(parse_money(&money_string(n)), Ok(n)); }
        #[test]
        fn half_up(n in 0i64..1_000_000_000) { prop_assert_eq!(parse_money(&format!("{n}.005")), Ok(n * 100 + 1)); }
    }
}
