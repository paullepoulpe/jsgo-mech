//! What an expression is known to be (getBooleanValue and the like of NodeUtil). None: not known.
use crate::colors::Color;
use crate::convert::number_to_string;
use crate::node::{Ast, Node, flag};
use crate::token::Token::*;
use crate::util::Value;
use num_bigint::BigInt;

pub fn and(x: Option<bool>, y: Option<bool>) -> Option<bool> {
    match (x, y) {
        (Some(false), _) | (_, Some(false)) => Some(false),
        (Some(true), Some(true)) => Some(true),
        _ => None,
    }
}
pub fn or(x: Option<bool>, y: Option<bool>) -> Option<bool> {
    and(x.map(|x| !x), y.map(|y| !y)).map(|x| !x)
}

pub fn to_int32(v: f64) -> i32 {
    if !v.is_finite() {
        return 0;
    }
    (v.trunc() % 4294967296.0) as i64 as i32
}

/// The character at the start of WTF-8 bytes, and its length.
pub fn decode(b: &[u8]) -> (u32, usize) {
    let at = |i: usize| b[i] as u32 & 0x3F;
    match b[0] as u32 {
        c @ 0..0x80 => (c, 1),
        c @ 0x80..0xE0 => ((c & 0x1F) << 6 | at(1), 2),
        c @ 0xE0..0xF0 => ((c & 0x0F) << 12 | at(1) << 6 | at(2), 3),
        c => ((c & 0x07) << 18 | at(1) << 12 | at(2) << 6 | at(3), 4),
    }
}
/// Java's characters.
pub fn units(mut b: &[u8]) -> Vec<u16> {
    let mut out = Vec::with_capacity(b.len());
    while !b.is_empty() {
        let (c, n) = decode(b);
        if c < 0x10000 {
            out.push(c as u16);
        } else {
            out.push((0xD800 + ((c - 0x10000) >> 10)) as u16);
            out.push((0xDC00 + (c & 0x3FF)) as u16);
        }
        b = &b[n..];
    }
    out
}
pub fn from_units(s: &[u16]) -> Vec<u8> {
    let mut out = Vec::with_capacity(s.len());
    for c in char::decode_utf16(s.iter().copied()) {
        match c {
            Ok(c) => out.extend(c.encode_utf8(&mut [0; 4]).bytes()),
            Err(e) => {
                let c = e.unpaired_surrogate();
                out.extend([0xE0 | (c >> 12) as u8, 0x80 | (c >> 6 & 0x3F) as u8, 0x80 | (c & 0x3F) as u8]);
            }
        }
    }
    out
}
/// Puts two texts together. Two halves of a character, one from each, become one.
pub fn join(x: &[u8], y: &[u8]) -> Vec<u8> {
    let is_half = |b: &[u8], low: bool| b.len() >= 3 && b[0] == 0xED && (b[1] >= 0xB0) == low && b[1] >= 0xA0;
    if x.len() >= 3 && is_half(&x[x.len() - 3..], false) && is_half(y, true) {
        let mut all = units(x);
        all.extend(units(y));
        return from_units(&all);
    }
    [x, y].concat()
}

pub fn is_space(c: u32) -> bool {
    matches!(c, 0x20 | 0x0A | 0x0D | 0x09 | 0x0C | 0xA0 | 0x2028 | 0x2029 | 0xFEFF | 0x1680 | 0x2000..=0x200A | 0x202F | 0x205F | 0x3000)
}
/// trimJsWhiteSpace. None if it has a vertical tab, which is not a space everywhere.
fn trim(b: &[u8]) -> Option<&[u8]> {
    (!b.contains(&0x0B)).then(|| trim_space(b))
}
/// The same, where a vertical tab stays.
pub fn trim_space(b: &[u8]) -> &[u8] {
    let (mut start, mut end, mut i) = (b.len(), 0, 0);
    while i < b.len() {
        let (c, n) = decode(&b[i..]);
        if !is_space(c) {
            start = start.min(i);
            end = i + n;
        }
        i += n;
    }
    if start < end { &b[start..end] } else { &[] }
}
fn radix(s: &[u8]) -> Option<u32> {
    if s.len() < 2 || s[0] != b'0' {
        return None;
    }
    match s[1] {
        b'x' | b'X' => Some(16),
        b'o' | b'O' => Some(8),
        b'b' | b'B' => Some(2),
        _ => None,
    }
}
/// getStringNumberValue.
pub fn text_to_number(b: &[u8]) -> Option<f64> {
    let s = trim(b)?;
    if s.is_empty() {
        return Some(0.0);
    }
    if let Some(radix) = radix(s) {
        let digits = &s[2..];
        if digits.is_empty() || !digits.iter().all(|&c| (c as char).is_digit(radix)) {
            return Some(f64::NAN);
        }
        let v = BigInt::parse_bytes(digits, radix).expect("digits");
        // As text, it is rounded as Java does it.
        return Some(v.to_string().parse().expect("a number"));
    }
    if s.len() > 3 && matches!(s[0], b'-' | b'+') && s[1] == b'0' && matches!(s[2], b'x' | b'X') {
        return None;
    }
    match s {
        b"infinity" | b"-infinity" | b"+infinity" => return None,
        b"Infinity" | b"+Infinity" => return Some(f64::INFINITY),
        b"-Infinity" => return Some(f64::NEG_INFINITY),
        _ => {}
    }
    if !s.iter().all(|c| matches!(c, b'0'..=b'9' | b'.' | b'e' | b'E' | b'+' | b'-')) {
        return Some(f64::NAN);
    }
    Some(std::str::from_utf8(s).unwrap().parse().unwrap_or(f64::NAN))
}
/// getStringBigIntValue.
pub fn text_to_big(b: &[u8]) -> Option<BigInt> {
    let s = trim(b)?;
    if s.is_empty() {
        return Some(BigInt::ZERO);
    }
    let (digits, radix) = match radix(s) {
        Some(r) if s.len() > 2 => (&s[2..], r),
        _ => (s, 10),
    };
    let unsigned = digits.strip_prefix(b"-").or(digits.strip_prefix(b"+")).unwrap_or(digits);
    let all = !unsigned.is_empty() && unsigned.iter().all(|&c| (c as char).is_digit(radix));
    all.then(|| BigInt::parse_bytes(digits, radix).expect("digits"))
}

pub const TWO_POW_53: f64 = 9007199254740992.0;
fn to_big(v: f64) -> Option<BigInt> {
    (v.abs() < TWO_POW_53 && v == v.trunc()).then(|| (v as i64).into())
}

impl Ast {
    /// getBooleanValue.
    pub fn boolean_value(&self, n: Node) -> Option<bool> {
        Some(match self.token(n) {
            NULL | FALSE | VOID => false,
            TRUE | REGEXP | FUNCTION | CLASS | NEW | ARRAYLIT | OBJECTLIT => true,
            TEMPLATELIT if self.has_one_child(n) => {
                let (_, cooked) = self.template(self.first(n));
                cooked.is_some_and(|s| s.0 != 0)
            }
            STRINGLIT => self.string(n).0 != 0,
            NUMBER => self.number(n) != 0.0,
            BIGINT => self.names.get(self.string(n)) != b"0",
            NOT => !self.boolean_value(self.last(n))?,
            NAME => match self.names.get(self.string(n)) {
                b"undefined" | b"NaN" => false,
                b"Infinity" => true,
                _ => return None,
            },
            BITNOT | POS | NEG => match self.number_value(n) {
                Some(v) => !v.is_nan() && v != 0.0,
                None => self.big_value(n)? != BigInt::ZERO,
            },
            ASSIGN | COMMA => self.boolean_value(self.last(n))?,
            AND | ASSIGN_AND => and(self.boolean_value(self.first(n)), self.boolean_value(self.last(n)))?,
            OR | ASSIGN_OR => or(self.boolean_value(self.first(n)), self.boolean_value(self.last(n)))?,
            HOOK => {
                let (x, y) = (self.boolean_value(self.second(n)), self.boolean_value(self.last(n)));
                return if x == y { x } else { None };
            }
            COALESCE | ASSIGN_COALESCE => {
                let (x, y) = (self.boolean_value(self.first(n)), self.boolean_value(self.last(n)));
                return if x == Some(true) || x == y { x } else { None };
            }
            _ => return None,
        })
    }

    /// getNumberValue.
    pub fn number_value(&self, n: Node) -> Option<f64> {
        self.number_of(n, true)
    }
    /// doGetNumberValue.
    pub fn number_of(&self, n: Node, convert: bool) -> Option<f64> {
        match self.token(n) {
            NUMBER => Some(self.number(n)),
            VOID if convert => Some(f64::NAN),
            NAME => match self.names.get(self.string(n)) {
                b"undefined" if convert => Some(f64::NAN),
                b"NaN" => Some(f64::NAN),
                b"Infinity" => Some(f64::INFINITY),
                _ => None,
            },
            POS => self.number_of(self.first(n), convert),
            NEG => self.number_of(self.first(n), convert).map(|v| -v),
            BITNOT => self.number_of(self.first(n), convert).map(|v| !to_int32(v) as f64),
            FALSE | NOT | NULL | TRUE if convert => self.boolean_value(n).map(|b| b as u8 as f64),
            TEMPLATELIT | ARRAYLIT | OBJECTLIT if convert => text_to_number(&self.string_value(n)?),
            STRINGLIT if convert => text_to_number(self.names.get(self.string(n))),
            _ => None,
        }
    }

    /// getBigIntValue.
    pub fn big_value(&self, n: Node) -> Option<BigInt> {
        match self.token(n) {
            NUMBER => to_big(self.number(n)),
            BIGINT => BigInt::parse_bytes(self.names.get(self.string(n)), 10),
            FALSE | NOT | TRUE => self.boolean_value(n).map(|b| (b as i32).into()),
            STRINGLIT => text_to_big(self.names.get(self.string(n))),
            NEG => self.big_value(self.first(n)).map(|v| -v),
            BITNOT => self.big_value(self.first(n)).map(|v| !v),
            ARRAYLIT | OBJECTLIT | TEMPLATELIT => text_to_big(&self.string_value(n)?),
            _ => None,
        }
    }

    /// getStringValue.
    pub fn string_value(&self, n: Node) -> Option<Vec<u8>> {
        let text = |s: &str| Some(s.as_bytes().to_vec());
        match self.token(n) {
            STRINGLIT | STRING_KEY => Some(self.names.get(self.string(n)).to_vec()),
            TEMPLATELIT => {
                let mut out = vec![];
                for c in self.children(n) {
                    let e = if self.token(c) == TEMPLATELIT_SUB { self.first(c) } else { c };
                    out = join(&out, &self.string_value(e)?);
                }
                Some(out)
            }
            TEMPLATELIT_STRING => self.template(n).1.map(|s| self.names.get(s).to_vec()),
            NAME => {
                let s = self.names.get(self.string(n));
                matches!(s, b"undefined" | b"Infinity" | b"NaN").then(|| s.to_vec())
            }
            NEG | NUMBER => Some(number_to_string(self.number_value(n)?).into_bytes()),
            BIGINT => Some(self.names.get(self.string(n)).to_vec()),
            FALSE => text("false"),
            TRUE => text("true"),
            NULL => text("null"),
            VOID => text("undefined"),
            NOT => text(if self.boolean_value(self.first(n))? { "false" } else { "true" }),
            ARRAYLIT => {
                let mut out = vec![];
                for c in self.children(n) {
                    if c != self.first(n) {
                        out.push(b',');
                    }
                    if self.token(c) != EMPTY && self.token(c) != NULL && !self.is_undefined(c) {
                        out = join(&out, &self.string_value(c)?);
                    }
                }
                Some(out)
            }
            OBJECTLIT if self.first(n).is_null() => text("[object Object]"),
            _ => None,
        }
    }

    pub fn is_undefined(&self, n: Node) -> bool {
        self.token(n) == VOID || self.token(n) == NAME && self.names.get(self.string(n)) == b"undefined"
    }
    /// NodeUtil.isNaN.
    pub fn is_nan(&self, n: Node) -> bool {
        let is_zero = |n: Node| self.token(n) == NUMBER && self.number(n) == 0.0;
        match self.token(n) {
            NAME => self.names.get(self.string(n)) == b"NaN",
            DIV => is_zero(self.first(n)) && is_zero(self.last(n)),
            GETPROP => {
                let owner = self.first(n);
                self.names.get(self.string(n)) == b"NaN"
                    && self.token(owner) == NAME
                    && self.names.get(self.string(owner)) == b"Number"
            }
            _ => false,
        }
    }
    /// NodeUtil.has: whether `f` holds for n or something in it; `enter` says where to look.
    pub fn any(&self, n: Node, f: &dyn Fn(Node) -> bool, enter: &dyn Fn(Node) -> bool) -> bool {
        f(n) || enter(n) && self.children(n).any(|c| self.any(c, f, enter))
    }
}

fn both_undetermined(x: Value, y: Value) -> bool {
    x == Value::Undetermined || y == Value::Undetermined
}

impl crate::effects::Effects<'_> {
    pub fn boolean(self, n: Node) -> Option<bool> {
        self.ast.boolean_value(n).filter(|_| !self.may_have(n))
    }
    pub fn number(self, n: Node) -> Option<f64> {
        self.ast.number_value(n).filter(|_| !self.may_have(n))
    }
    pub fn big(self, n: Node) -> Option<BigInt> {
        self.ast.big_value(n).filter(|_| !self.may_have(n))
    }
    pub fn text(self, n: Node) -> Option<Vec<u8>> {
        self.ast.string_value(n).filter(|_| !self.may_have(n))
    }

    /// PeepholeFoldConstants.evaluateComparison.
    pub fn compare(self, op: crate::token::Token, x: Node, y: Node) -> Option<bool> {
        if self.may_have(x) || self.may_have(y) {
            return None;
        }
        let not = |v: Option<bool>| v.map(|v| !v);
        match op {
            EQ => self.equal(x, y),
            NE => not(self.equal(x, y)),
            SHEQ => self.same(x, y),
            SHNE => not(self.same(x, y)),
            LT => self.less(x, y, false),
            GT => self.less(y, x, false),
            LE => not(self.less(y, x, true)),
            GE => not(self.less(x, y, true)),
            _ => panic!("not a comparison"),
        }
    }

    fn is_same_typeof(self, x: Node, y: Node) -> bool {
        let a = self.ast;
        let of = |n: Node| (a.token(n) == TYPEOF && a.token(a.first(n)) == NAME).then(|| a.string(a.first(n)));
        of(x).is_some() && of(x) == of(y)
    }

    /// tryAbstractRelationalComparison.
    fn less(self, x: Node, y: Node, negated: bool) -> Option<bool> {
        let a = self.ast;
        let (s, t) = (a.known_value(x), a.known_value(y));
        if s == Value::String && t == Value::String {
            if let (Some(x), Some(y)) = (self.text(x), self.text(y)) {
                return (!x.contains(&0x0B) && !y.contains(&0x0B)).then(|| units(&x) < units(&y));
            }
            if self.is_same_typeof(x, y) {
                return Some(false);
            }
        }
        if s == Value::BigInt && t == Value::String {
            return match text_to_big(&self.text(y)?) {
                None => Some(negated),
                Some(y) => Some(self.big(x)? < y),
            };
        }
        if s == Value::String && t == Value::BigInt {
            return match text_to_big(&self.text(x)?) {
                None => Some(negated),
                Some(x) => Some(x < self.big(y)?),
            };
        }
        let (bx, by) = (self.big(x), self.big(y));
        if let (Some(x), Some(y)) = (&bx, &by) {
            return Some(x < y);
        }
        let (nx, ny) = (self.number(x), self.number(y));
        match (nx, ny, &bx, &by) {
            (Some(x), Some(y), ..) => return Some(if x.is_nan() || y.is_nan() { negated } else { x < y }),
            (_, Some(v), Some(b), _) => return big_less(b, v, false, negated),
            (Some(v), _, _, Some(b)) => return big_less(b, v, true, negated),
            _ => {}
        }
        (!negated && a.token(x) == NAME && a.token(y) == NAME && a.string(x) == a.string(y)).then_some(false)
    }

    /// tryAbstractEqualityComparison.
    fn equal(self, x: Node, y: Node) -> Option<bool> {
        let a = self.ast;
        let (s, t) = (a.known_value(x), a.known_value(y));
        if both_undetermined(s, t) {
            return None;
        }
        self.equal_values(Side::Node(x, s), Side::Node(y, t))
    }
    fn equal_values(self, x: Side, y: Side) -> Option<bool> {
        use Value::*;
        let (s, t) = (x.kind(), y.kind());
        if s == t {
            return match (x, y) {
                (Side::Node(x, _), Side::Node(y, _)) => self.same(x, y),
                _ => {
                    let is_nan = |v: Side| matches!(v, Side::Node(n, _) if self.ast.is_nan(n));
                    if is_nan(x) || is_nan(y) {
                        return Some(false);
                    }
                    match (x.number(self), y.number(self)) {
                        (Some(x), Some(y)) => Some(x == y),
                        // Java goes on with the texts and then with the truth of both.
                        _ => {
                            let of = |v: Side| match v {
                                Side::Node(n, _) => self.boolean(n),
                                Side::Number(v) => Some(v != 0.0 && !v.is_nan()),
                            };
                            let (x, y) = (of(x), of(y));
                            or(and(x, y), and(x.map(|x| !x), y.map(|y| !y)))
                        }
                    }
                }
            };
        }
        if matches!((s, t), (Null, Void) | (Void, Null)) {
            return Some(true);
        }
        if s == Number && t == String || t == Boolean {
            return self.equal_values(x, Side::Number(y.number(self)?));
        }
        if s == String && t == Number || s == Boolean {
            return self.equal_values(Side::Number(x.number(self)?), y);
        }
        let big = |v: Side| match v {
            Side::Node(n, _) => self.big(n),
            Side::Number(v) => to_big(v),
        };
        let text = |v: Side| match v {
            Side::Node(n, _) => self.text(n),
            Side::Number(v) => Some(number_to_string(v).into_bytes()),
        };
        if s == BigInt && t == String || s == String && t == BigInt {
            let (big_one, other) = if s == BigInt { (x, y) } else { (y, x) };
            return match text_to_big(&text(other)?) {
                None => Some(false),
                Some(v) => Some(big(big_one)? == v),
            };
        }
        if s == BigInt || t == BigInt {
            let (bx, by) = (big(x), big(y));
            if let (Some(x), Some(y)) = (bx, by) {
                return Some(x == y);
            }
            return (matches!(s, Null | Void) || matches!(t, Null | Void)).then_some(false);
        }
        if matches!(s, String | Number) && t == Object || s == Object && matches!(t, String | Number) {
            return None;
        }
        Some(false)
    }

    /// tryStrictEqualityComparison.
    fn same(self, x: Node, y: Node) -> Option<bool> {
        let a = self.ast;
        let (s, t) = (a.known_value(x), a.known_value(y));
        if !both_undetermined(s, t) {
            if s != t {
                return Some(false);
            }
            let by_truth = || {
                let (x, y) = (self.boolean(x), self.boolean(y));
                or(and(x, y), and(x.map(|x| !x), y.map(|y| !y)))
            };
            match s {
                Value::Void | Value::Null => return Some(true),
                Value::Number => {
                    if a.is_nan(x) || a.is_nan(y) {
                        return Some(false);
                    }
                    if let (Some(x), Some(y)) = (self.number(x), self.number(y)) {
                        return Some(x == y);
                    }
                }
                Value::String => {
                    if let (Some(x), Some(y)) = (self.text(x), self.text(y)) {
                        return (!x.contains(&0x0B) && !y.contains(&0x0B)).then(|| x == y);
                    }
                    if self.is_same_typeof(x, y) {
                        return Some(true);
                    }
                }
                Value::Boolean => return by_truth(),
                Value::BigInt => {
                    if let (Some(x), Some(y)) = (self.big(x), self.big(y)) {
                        return Some(x == y);
                    }
                }
                _ => return None,
            }
        }
        (a.is_nan(x) || a.is_nan(y)).then_some(false)
    }
}

/// An expression, or the number that a comparison makes of it.
#[derive(Clone, Copy)]
enum Side {
    Node(Node, Value),
    Number(f64),
}
impl Side {
    fn kind(self) -> Value {
        match self {
            Side::Node(_, v) => v,
            Side::Number(_) => Value::Number,
        }
    }
    fn number(self, e: crate::effects::Effects<'_>) -> Option<f64> {
        match self {
            Side::Node(n, _) => e.number(n),
            Side::Number(v) => Some(v),
        }
    }
}

/// bigintLessThanDouble; `swap` if the number is on the left.
fn big_less(b: &BigInt, v: f64, swap: bool, negated: bool) -> Option<bool> {
    if v.is_nan() {
        return Some(negated);
    }
    if v.is_infinite() {
        return Some((v > 0.0) != swap);
    }
    if v.abs() >= TWO_POW_53 {
        return None;
    }
    let n = BigInt::from(v as i64);
    Some(match b.cmp(&n) {
        std::cmp::Ordering::Less => !swap,
        std::cmp::Ordering::Greater => swap,
        _ if v == v.trunc() => false,
        _ => (v > 0.0) != swap,
    })
}

impl crate::program::Program {
    /// NodeUtil.numberNode, at the place of `like` if it is there.
    pub fn number_node(&mut self, v: f64, like: Node) -> Node {
        let mut n = if v.is_nan() || v.is_infinite() {
            let n = self.new_name(if v.is_nan() { "NaN" } else { "Infinity" }, Color::NULL);
            self.ast.set(n, flag::IS_CONSTANT_NAME, true);
            n
        } else {
            self.ast.make_number(v.abs())
        };
        if v.is_sign_negative() && !v.is_nan() {
            n = self.node(NEG, &[n]);
        }
        if !like.is_null() {
            self.at_tree(n, like);
        }
        n
    }
    /// NodeUtil.booleanNode: as here, new nodes of the peepholes have no color.
    pub fn plain_boolean(&mut self, v: bool) -> Node {
        self.ast.make(if v { TRUE } else { FALSE })
    }
    /// NodeUtil.newUndefinedNode.
    pub fn void_zero(&mut self, like: Node) -> Node {
        let zero = self.ast.make_number(0.0);
        let n = self.node(VOID, &[zero]);
        self.at_tree(n, like)
    }
}

/// What Java compares of the properties of a node.
const COMPARED: u32 = flag::ARROW_FN
    | flag::ASYNC_FN
    | flag::GENERATOR_FN
    | flag::START_OF_OPT_CHAIN
    | flag::STATIC_MEMBER
    | flag::YIELD_ALL
    | flag::EXPORT_DEFAULT
    | flag::EXPORT_ALL_FROM
    | flag::INCRDECR
    | flag::QUOTED
    | flag::FREE_CALL
    | flag::DIRECT_EVAL
    | flag::COMPUTED_PROP_METHOD
    | flag::COMPUTED_PROP_GETTER
    | flag::COMPUTED_PROP_SETTER;

impl Ast {
    /// Node.isEquivalentTo, where `f` has to hold for each pair of nodes as well.
    fn is_same_as(&self, x: Node, y: Node, f: &dyn Fn(Node, Node) -> bool) -> bool {
        let t = self.token(x);
        let is_call = matches!(t, CALL | NEW | OPTCHAIN_CALL | TAGGED_TEMPLATELIT);
        let compared = if is_call { COMPARED & !flag::NO_EFFECTS } else { COMPARED };
        if t != self.token(y)
            || (self.flags(x) ^ self.flags(y)) & compared != 0
            || self.has_string(x) && self.string(x) != self.string(y)
            || t == NUMBER && self.number(x) != self.number(y)
            || t == TEMPLATELIT_STRING && self.template(x) != self.template(y)
            || !f(x, y)
        {
            return false;
        }
        let (mut c, mut d) = (self.first(x), self.first(y));
        while !c.is_null() && !d.is_null() {
            if !self.is_same_as(c, d, f) {
                return false;
            }
            (c, d) = (self.next(c), self.next(d));
        }
        c == d
    }
    /// Node.isEquivalentTo.
    pub fn is_equivalent(&self, x: Node, y: Node) -> bool {
        self.is_same_as(x, y, &|_, _| true)
    }
}
impl crate::program::Program {
    /// isEquivalentToTyped: with the colors and the comments.
    pub fn is_same_tree(&self, x: Node, y: Node) -> bool {
        let a = &self.ast;
        a.is_same_as(x, y, &|x, y| {
            self.color(x) == self.color(y)
                && match (a.doc(x), a.doc(y)) {
                    (Some(d), Some(e)) => a.docs.is_same(d, e),
                    (d, e) => d.is_none() && e.is_none(),
                }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_of_strings() {
        let v = |s: &str| text_to_number(s.as_bytes());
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
