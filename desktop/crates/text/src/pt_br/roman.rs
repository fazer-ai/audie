//! Roman numerals ("século XXI", "Dom Pedro II").

use std::sync::LazyLock;

use regex::Regex;

use super::context::Context;
use super::numbers::cardinal;
use super::ordinals::ordinal;
use super::rewrite::replace_caps;
use super::scan::re;

fn roman_value(s: &str) -> Option<u64> {
    let value = |c| match c {
        'I' => Some(1),
        'V' => Some(5),
        'X' => Some(10),
        'L' => Some(50),
        'C' => Some(100),
        'D' => Some(500),
        'M' => Some(1000),
        _ => None,
    };
    let vals: Vec<u64> = s.chars().map(value).collect::<Option<_>>()?;
    let mut total = 0i64;
    for (i, &v) in vals.iter().enumerate() {
        if vals.get(i + 1).is_some_and(|&next| next > v) {
            total -= v as i64;
        } else {
            total += v as i64;
        }
    }
    let total = total as u64;
    // Only canonical numerals: "IIII" or "IC" are not read as numbers.
    (to_roman(total) == s).then_some(total)
}

fn to_roman(mut n: u64) -> String {
    const TABLE: [(u64, &str); 13] = [
        (1000, "M"),
        (900, "CM"),
        (500, "D"),
        (400, "CD"),
        (100, "C"),
        (90, "XC"),
        (50, "L"),
        (40, "XL"),
        (10, "X"),
        (9, "IX"),
        (5, "V"),
        (4, "IV"),
        (1, "I"),
    ];
    let mut out = String::new();
    for (v, s) in TABLE {
        while n >= v {
            out.push_str(s);
            n -= v;
        }
    }
    out
}

pub(super) fn roman_numerals(ctx: &mut Context, text: &str) -> String {
    // "século XXI", "capítulo VII": a cardinal.
    static COUNTED: LazyLock<Regex> = LazyLock::new(|| {
        re(r"(?i:\b(século|capítulo|volume|parte|livro|tomo|ato|cena))\s+([IVXLCDM]{1,7})\b")
    });
    // "Dom Pedro II", "Luís XIV": a regnal ordinal.
    static REGNAL: LazyLock<Regex> = LazyLock::new(|| re(r"\b(\p{Lu}\p{Ll}+)\s+([IVX]{2,6})\b"));
    let text = replace_caps(ctx, text, &COUNTED, |_, _, c| {
        let n = roman_value(&c[2])?;
        Some(format!("{} {}", &c[1], cardinal(n, false)))
    });
    replace_caps(ctx, &text, &REGNAL, |_, _, c| {
        let n = roman_value(&c[2])?;
        Some(format!("{} {}", &c[1], ordinal(n, false)?))
    })
}
