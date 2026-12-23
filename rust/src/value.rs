//! What NodeUtil says about the value of an expression without running it: getBooleanValue,
//! getNumberValue, getStringValue, isNaN.
use crate::convert::number_to_string;
use crate::node::{Ast, Node};
use crate::token::Token::*;

/// Tri: ordered, so that `and` is the smaller one and `or` the larger one.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Tri {
    False,
    Unknown,
    True,
}

impl Tri {
    pub fn of(b: bool) -> Tri {
        if b { Tri::True } else { Tri::False }
    }
    pub fn not(self) -> Tri {
        match self {
            Tri::False => Tri::True,
            Tri::Unknown => Tri::Unknown,
            Tri::True => Tri::False,
        }
    }
    pub fn known(self) -> Option<bool> {
        (self != Tri::Unknown).then_some(self == Tri::True)
    }
}

/// TokenUtil.isStrWhiteSpaceChar, where it is sure.
fn is_space(c: char) -> bool {
    matches!(
        c,
        ' ' | '\n' | '\r' | '\t' | '\u{A0}' | '\u{C}' | '\u{2028}' | '\u{2029}' | '\u{FEFF}' | '\u{1680}'
            | '\u{2000}'..='\u{200A}' | '\u{202F}' | '\u{205F}' | '\u{3000}'
    )
}

/// getStringNumberValue: None if browsers differ.
pub fn string_to_number(s: &[u8]) -> Option<f64> {
    if s.contains(&0x0B) {
        return None;
    }
    let Ok(s) = str::from_utf8(s) else { return Some(f64::NAN) };
    let s = s.trim_matches(is_space);
    let b = s.as_bytes();
    let radix = match b {
        [] => return Some(0.0),
        [b'0', b'x' | b'X', ..] => 16,
        [b'0', b'b' | b'B', ..] => 2,
        [b'0', b'o' | b'O', ..] => 8,
        [b'-' | b'+', b'0', b'x' | b'X', _, ..] => return None,
        _ => 0,
    };
    if radix != 0 {
        return Some(digits_to_number(&b[2..], radix));
    }
    match s {
        "infinity" | "-infinity" | "+infinity" => None,
        "Infinity" | "+Infinity" => Some(f64::INFINITY),
        "-Infinity" => Some(f64::NEG_INFINITY),
        _ if b.iter().all(|c| matches!(c, b'0'..=b'9' | b'.' | b'e' | b'E' | b'+' | b'-')) => {
            Some(s.parse().unwrap_or(f64::NAN))
        }
        _ => Some(f64::NAN),
    }
}

/// Rounded once, however many digits there are; the radix is a power of two.
fn digits_to_number(digits: &[u8], radix: u32) -> f64 {
    let (mut top, mut dropped, mut rest) = (0u64, 0i32, false);
    let width = radix.trailing_zeros();
    for &c in digits {
        let Some(d) = (c as char).to_digit(radix) else { return f64::NAN };
        if top >> (64 - width) == 0 {
            top = top << width | d as u64;
        } else {
            dropped = dropped.saturating_add(width as i32);
            rest |= d != 0;
        }
    }
    if digits.is_empty() {
        return f64::NAN;
    }
    // What is dropped only counts if the rest is exactly in the middle.
    (top | rest as u64) as f64 * 2f64.powi(dropped)
}

fn to_int32(v: f64) -> i32 {
    if !v.is_finite() {
        return 0;
    }
    v.trunc().rem_euclid(4294967296.0) as u32 as i32
}

impl Ast {
    /// getBooleanValue.
    pub fn boolean_value(&self, n: Node) -> Tri {
        let both = |a: Node, b: Node| (self.boolean_value(a), self.boolean_value(b));
        match self.token(n) {
            NULL | FALSE | VOID => Tri::False,
            TRUE | REGEXP | FUNCTION | CLASS | NEW | ARRAYLIT | OBJECTLIT => Tri::True,
            TEMPLATELIT if self.has_one_child(n) => {
                let cooked = self.template(self.first(n)).1;
                Tri::of(cooked.is_some_and(|s| !self.names.get(s).is_empty()))
            }
            STRINGLIT => Tri::of(!self.names.get(self.string(n)).is_empty()),
            // NaN is one of them.
            NUMBER => Tri::of(self.number(n) != 0.0),
            BIGINT => Tri::of(self.bigint(n) != Some(0)),
            NOT => self.boolean_value(self.first(n)).not(),
            NAME => match self.names.get(self.string(n)) {
                b"undefined" | b"NaN" => Tri::False,
                b"Infinity" => Tri::True,
                _ => Tri::Unknown,
            },
            BITNOT | POS | NEG => match (self.number_value(n), self.bigint(n)) {
                (Some(v), _) => Tri::of(!v.is_nan() && v != 0.0),
                (_, Some(v)) => Tri::of(v != 0),
                _ => Tri::Unknown,
            },
            ASSIGN | COMMA => self.boolean_value(self.last(n)),
            AND | ASSIGN_AND => {
                let (a, b) = both(self.first(n), self.last(n));
                a.min(b)
            }
            OR | ASSIGN_OR => {
                let (a, b) = both(self.first(n), self.last(n));
                a.max(b)
            }
            HOOK => {
                let (a, b) = both(self.second(n), self.last(n));
                if a == b { a } else { Tri::Unknown }
            }
            COALESCE | ASSIGN_COALESCE => {
                let (a, b) = both(self.first(n), self.last(n));
                if a == Tri::True || a == b { a } else { Tri::Unknown }
            }
            _ => Tri::Unknown,
        }
    }

    /// The value of a BigInt literal with signs before it, as far as it matters whether it is 0:
    /// a very large one is only a large one.
    fn bigint(&self, n: Node) -> Option<i128> {
        match self.token(n) {
            BIGINT => {
                let s = str::from_utf8(self.names.get(self.string(n))).ok()?;
                Some(s.parse().unwrap_or(i128::MAX / 2))
            }
            NEG => Some(-self.bigint(self.first(n))?),
            BITNOT => Some(!self.bigint(self.first(n))?),
            _ => None,
        }
    }

    /// getNumberValue.
    pub fn number_value(&self, n: Node) -> Option<f64> {
        match self.token(n) {
            NUMBER => Some(self.number(n)),
            VOID => Some(f64::NAN),
            NAME => match self.names.get(self.string(n)) {
                b"undefined" | b"NaN" => Some(f64::NAN),
                b"Infinity" => Some(f64::INFINITY),
                _ => None,
            },
            POS => self.number_value(self.first(n)),
            NEG => self.number_value(self.first(n)).map(|v| -v),
            BITNOT => self.number_value(self.first(n)).map(|v| !to_int32(v) as f64),
            FALSE | NOT | NULL | TRUE => self.boolean_value(n).known().map(|b| b as u8 as f64),
            STRINGLIT => string_to_number(self.names.get(self.string(n))),
            TEMPLATELIT | ARRAYLIT | OBJECTLIT => string_to_number(&self.string_value(n)?),
            _ => None,
        }
    }

    /// getStringValue.
    pub fn string_value(&self, n: Node) -> Option<Vec<u8>> {
        let mut out = Vec::new();
        self.add_string_value(n, &mut out).then_some(out)
    }
    fn add_string_value(&self, n: Node, out: &mut Vec<u8>) -> bool {
        let s: &[u8] = match self.token(n) {
            STRINGLIT | STRING_KEY | BIGINT => self.names.get(self.string(n)),
            TEMPLATELIT => {
                return self.children(n).all(|c| {
                    let c = if self.token(c) == TEMPLATELIT_SUB { self.first(c) } else { c };
                    self.add_string_value(c, out)
                });
            }
            TEMPLATELIT_STRING => match self.template(n).1 {
                Some(s) => self.names.get(s),
                None => return false,
            },
            NAME => match self.names.get(self.string(n)) {
                s @ (b"undefined" | b"Infinity" | b"NaN") => s,
                _ => return false,
            },
            NEG | NUMBER => match self.number_value(n) {
                Some(v) => {
                    out.extend(number_to_string(v).as_bytes());
                    return true;
                }
                None => return false,
            },
            FALSE => b"false",
            TRUE => b"true",
            NULL => b"null",
            VOID => b"undefined",
            NOT => match self.boolean_value(n) {
                Tri::True => b"true",
                Tri::False => b"false",
                Tri::Unknown => return false,
            },
            ARRAYLIT => {
                let first = self.first(n);
                return self.children(n).all(|c| {
                    if c != first {
                        out.push(b',');
                    }
                    self.is_null_or_undefined(c) || self.token(c) == EMPTY || self.add_string_value(c, out)
                });
            }
            OBJECTLIT if self.first(n).is_null() => b"[object Object]",
            _ => return false,
        };
        out.extend(s);
        true
    }

    pub fn is_null_or_undefined(&self, n: Node) -> bool {
        match self.token(n) {
            NULL | VOID => true,
            NAME => self.names.get(self.string(n)) == b"undefined",
            _ => false,
        }
    }

    pub fn is_nan(&self, n: Node) -> bool {
        let is_name = |n, s: &[u8]| self.token(n) == NAME && self.names.get(self.string(n)) == s;
        let is_zero = |n| self.token(n) == NUMBER && self.number(n) == 0.0;
        match self.token(n) {
            NAME => is_name(n, b"NaN"),
            DIV => is_zero(self.first(n)) && is_zero(self.last(n)),
            GETPROP => self.names.get(self.string(n)) == b"NaN" && is_name(self.first(n), b"Number"),
            _ => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_of_strings() {
        let v = |s: &str| string_to_number(s.as_bytes());
        assert_eq!(v(""), Some(0.0));
        assert_eq!(v(" \u{3000}12.5e1\n"), Some(125.0));
        assert_eq!(v("0x1f"), Some(31.0));
        assert_eq!(v("0b101"), Some(5.0));
        assert!(v("0x").unwrap().is_nan() && v("0o8").unwrap().is_nan() && v("1px").unwrap().is_nan());
        assert_eq!(v("-0x1"), None);
        assert_eq!(v("infinity"), None);
        assert_eq!(v("1\u{b}"), None);
        assert_eq!(v("-Infinity"), Some(f64::NEG_INFINITY));
        // Halfway between two doubles, and a little more.
        assert_eq!(v("0x20000000000001"), Some(9007199254740992.0));
        assert_eq!(v("0x200000000000010000000001"), Some(2f64.powi(93) + 2f64.powi(41)));
        assert_eq!(to_int32(4294967295.0), -1);
        assert_eq!(to_int32(-1.5), -1);
    }
}
