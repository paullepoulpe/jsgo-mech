//! PeepholeFoldConstants: what the compiler can compute itself.
use crate::accessors::{By, defined_by};
use crate::colors::Color;
use crate::decompose::operator_of;
use crate::node::{Ast, Node, flag};
use crate::print::java_string;
use crate::program::Program;
use crate::token::Token::*;
use crate::util::Value;
use crate::values::{TWO_POW_53, join, to_int32};
use num_bigint::BigInt;

fn is_integer(v: f64) -> bool {
    v % 1.0 == 0.0
}

impl Ast {
    pub fn is_number_like(&self, n: Node) -> bool {
        self.token(n) == NUMBER || matches!(self.token(n), NEG | POS) && self.token(self.first(n)) == NUMBER
    }
    /// The number of Java characters of a text.
    pub fn text_len(&self, n: Node) -> usize {
        let b = self.names.get(self.string(n));
        // A character has one byte that starts it, and two units if that is one of four bytes.
        b.iter().map(|&c| (c & 0xC0 != 0x80) as usize + (c >= 0xF0) as usize).sum()
    }
    /// referencesOwnReceiver: whether a function uses `this` or `super`.
    pub fn uses_receiver(&self, f: Node) -> bool {
        fn uses(a: &Ast, n: Node) -> bool {
            matches!(a.token(n), THIS | SUPER)
                || (a.token(n) != FUNCTION || a.has(n, flag::ARROW_FN)) && a.children(n).any(|c| uses(a, c))
        }
        !self.has(f, flag::ARROW_FN) && self.children(f).skip(1).any(|c| uses(self, c))
    }
}

impl Program {
    pub fn text(&mut self, s: &[u8]) -> Node {
        let s = self.ast.names.add(s);
        self.ast.make_string(STRINGLIT, s)
    }
    fn big_node(&mut self, v: BigInt, like: Node) -> Node {
        let s = self.ast.names.add(v.magnitude().to_string().as_bytes());
        let mut n = self.ast.make_string(BIGINT, s);
        if v < BigInt::ZERO {
            n = self.node(NEG, &[n]);
        }
        self.at_tree(n, like)
    }
    /// mayBeString, with the types.
    pub fn may_be_string(&self, n: Node) -> bool {
        match self.color(n) {
            Color::STRING => true,
            Color::NUMBER | Color::BIGINT | Color::BOOLEAN | Color::NULL_OR_VOID => false,
            _ => matches!(self.ast.known_value(n), Value::Object | Value::String | Value::Undetermined),
        }
    }
    fn is_kind(&self, n: Node, value: Value, color: Color) -> bool {
        self.ast.known_value(n) == value || self.color(n) == color
    }

    pub(super) fn fold_constants(&mut self, n: Node, late: bool) -> Node {
        let a = &self.ast;
        let left = a.first(n);
        match a.token(n) {
            CALL | OPTCHAIN_CALL => {
                if a.token(n) == CALL && defined_by(a, n) == Some(By::Properties) {
                    let last = a.last(n);
                    if a.token(last) == OBJECTLIT && a.first(last).is_null() {
                        let of = a.second(n);
                        self.ast.detach(of);
                        self.put(n, of);
                    }
                }
                n
            }
            NEW => self.fold_new(n),
            TYPEOF => self.fold_typeof(n),
            ITER_SPREAD | OBJECT_SPREAD | TEMPLATELIT => self.unsupported(n, "spreads and templates after ES5"),
            NOT | POS | NEG | BITNOT => {
                self.operands_to_numbers(n);
                self.fold_unary(n, late)
            }
            VOID => {
                if !(a.token(left) == NUMBER && a.number(left) == 0.0) && !self.may_do(n) {
                    let zero = self.ast.make_number(0.0);
                    self.put(left, zero);
                }
                n
            }
            GETPROP | OPTCHAIN_GETPROP => self.fold_property(n),
            t => {
                if left.is_null() {
                    return n;
                }
                self.operands_to_numbers(n);
                let left = self.ast.first(n);
                let right = self.ast.next(left);
                if right.is_null() {
                    return n;
                }
                match t {
                    GETELEM | OPTCHAIN_GETELEM => self.fold_element(n, left, right),
                    INSTANCEOF => self.fold_instanceof(n, left, right),
                    AND | OR => self.fold_and_or(n, left, right),
                    COALESCE => self.fold_coalesce(n, left, right),
                    LSH | RSH | URSH => self.fold_shift(n, left, right),
                    ASSIGN if late => self.fold_into_assignment(n, left, right),
                    ASSIGN_BITOR | ASSIGN_BITXOR | ASSIGN_BITAND | ASSIGN_LSH | ASSIGN_RSH | ASSIGN_URSH
                    | ASSIGN_ADD | ASSIGN_SUB | ASSIGN_MUL | ASSIGN_DIV | ASSIGN_MOD | ASSIGN_EXPONENT
                        if !late && !self.may_do(left) =>
                    {
                        self.ast.detach(left);
                        self.ast.detach(right);
                        let copy = self.copy_tree(left);
                        let value = self.node(operator_of(t), &[copy, right]);
                        self.at(value, n);
                        let new = self.node(ASSIGN, &[left, value]);
                        self.put(n, new)
                    }
                    ADD => self.fold_add(n, left, right),
                    SUB | DIV | MOD | MUL | EXPONENT => self.fold_arithmetic(n, left, right),
                    BITAND | BITOR | BITXOR => {
                        let new = self.fold_arithmetic(n, left, right);
                        if new == n { self.fold_left_child(n, left, right) } else { new }
                    }
                    LT | GT | LE | GE | EQ | NE | SHEQ | SHNE => match self.effects().compare(t, left, right) {
                        Some(v) => {
                            let new = self.plain_boolean(v);
                            self.put(n, new)
                        }
                        None => n,
                    },
                    _ => n,
                }
            }
        }
    }

    /// tryReduceOperandsForOp.
    fn operands_to_numbers(&mut self, n: Node) {
        let a = &self.ast;
        match a.token(n) {
            ADD if self.may_be_string(a.first(n)) || self.may_be_string(a.last(n)) => {}
            ASSIGN_BITOR | ASSIGN_BITXOR | ASSIGN_BITAND | ASSIGN_LSH | ASSIGN_RSH | ASSIGN_URSH | ASSIGN_SUB
            | ASSIGN_MUL | ASSIGN_MOD | ASSIGN_DIV => self.to_number(a.last(n)),
            ADD | BITNOT | BITOR | BITXOR | BITAND | LSH | RSH | URSH | SUB | MUL | MOD | DIV | POS | NEG | EXPONENT => {
                let mut c = a.first(n);
                while !c.is_null() {
                    let next = self.ast.next(c);
                    self.to_number(c);
                    c = next;
                }
            }
            _ => {}
        }
    }
    /// tryConvertToNumber.
    fn to_number(&mut self, n: Node) {
        let a = &self.ast;
        match a.token(n) {
            NUMBER => return,
            AND | OR | COMMA | COALESCE => return self.to_number(a.last(n)),
            HOOK => {
                self.to_number(a.second(n));
                return self.to_number(self.ast.last(n));
            }
            NAME if !a.is_undefined(n) => return,
            NEG => {
                // These are what comes out again.
                let c = a.first(n);
                if a.token(c) == NUMBER || a.token(c) == NAME && a.names.get(a.string(c)) == b"Infinity" {
                    return;
                }
            }
            _ => {}
        }
        if let Some(v) = self.effects().number(n) {
            let new = self.number_node(v, n);
            self.put(n, new);
        }
    }

    fn fold_typeof(&mut self, n: Node) -> Node {
        let a = &self.ast;
        let c = a.first(n);
        if !a.is_literal(c) {
            return n;
        }
        let s: &[u8] = match a.token(c) {
            FUNCTION => b"function",
            STRINGLIT => b"string",
            NUMBER => b"number",
            TRUE | FALSE => b"boolean",
            NULL | OBJECTLIT | ARRAYLIT => b"object",
            VOID => b"undefined",
            NAME if a.is_undefined(c) => b"undefined",
            _ => return n,
        };
        let new = self.text(s);
        self.put(n, new)
    }

    fn fold_unary(&mut self, n: Node, late: bool) -> Node {
        let left = self.ast.first(n);
        let Some(value) = self.effects().boolean(left) else { return n };
        let a = &self.ast;
        let new = match a.token(n) {
            NOT => {
                if late && a.token(left) == NUMBER && (a.number(left) == 0.0 || a.number(left) == 1.0) {
                    return n;
                }
                self.plain_boolean(!value)
            }
            POS if a.known_value(left) == Value::Number => left,
            NEG if a.token(left) == NAME && a.names.get(a.string(left)) == b"NaN" => left,
            NEG if a.token(left) == NEG && matches!(a.token(a.first(left)), BIGINT | NUMBER) => a.first(left),
            BITNOT => {
                if let Some(v) = self.effects().number(left) {
                    if !is_integer(v) {
                        return n;
                    }
                    self.number_node(!to_int32(v) as f64, left)
                } else if let Some(v) = self.effects().big(n) {
                    self.big_node(v, n)
                } else {
                    return n;
                }
            }
            _ => return n,
        };
        if !self.ast.parent(new).is_null() {
            self.ast.detach(new);
        }
        self.put(n, new)
    }

    fn fold_instanceof(&mut self, n: Node, left: Node, right: Node) -> Node {
        let a = &self.ast;
        if !a.is_literal(left) || self.may_do(right) {
            return n;
        }
        let is_object = a.token(right) == NAME && a.names.get(a.string(right)) == b"Object";
        if !a.is_immutable(left) && !is_object {
            return n;
        }
        let new = self.plain_boolean(!self.ast.is_immutable(left));
        self.put(n, new)
    }

    /// tryFoldAssign: `x = x + y`.
    fn fold_into_assignment(&mut self, n: Node, left: Node, right: Node) -> Node {
        let a = &self.ast;
        let operator = a.token(right);
        let new = match operator {
            ADD => ASSIGN_ADD,
            BITAND => ASSIGN_BITAND,
            BITOR => ASSIGN_BITOR,
            BITXOR => ASSIGN_BITXOR,
            DIV => ASSIGN_DIV,
            LSH => ASSIGN_LSH,
            MOD => ASSIGN_MOD,
            MUL => ASSIGN_MUL,
            RSH => ASSIGN_RSH,
            SUB => ASSIGN_SUB,
            URSH => ASSIGN_URSH,
            EXPONENT => ASSIGN_EXPONENT,
            _ => return n,
        };
        let (x, y) = (a.first(right), a.last(right));
        if a.second(right) != y || self.may_do(left) {
            return n;
        }
        let value = if self.is_same_tree(left, x) {
            y
        } else if matches!(operator, MUL | BITOR | BITXOR | BITAND) && !self.may_do(x) && self.is_same_tree(left, y) {
            x
        } else if matches!(operator, BITOR | BITXOR | BITAND)
            && a.token(x) == operator
            && self.is_same_tree(left, a.first(x))
        {
            let last = a.last(x);
            self.ast.detach(last);
            self.ast.detach(x);
            self.add_front(right, last);
            right
        } else {
            return n;
        };
        self.ast.detach(left);
        self.ast.detach(value);
        let new = self.node(new, &[left, value]);
        self.put(n, new)
    }

    fn fold_and_or(&mut self, n: Node, left: Node, right: Node) -> Node {
        let a = &self.ast;
        let t = a.token(n);
        let new = match a.boolean_value(left) {
            Some(v) if v == (t == OR) => left,
            Some(_) if !self.may_do(left) => right,
            Some(_) => {
                self.ast.detach_children(n);
                self.node(COMMA, &[left, right])
            }
            None => {
                let parent = a.parent(n);
                let is_first = a.token(parent) == t && a.first(parent) == n;
                if !is_first || a.boolean_value(right) != Some(t == AND) || self.may_do(right) {
                    return n;
                }
                left
            }
        };
        if !self.ast.first(n).is_null() {
            self.ast.detach_children(n);
        }
        self.put(n, new)
    }

    fn fold_coalesce(&mut self, n: Node, left: Node, right: Node) -> Node {
        let new = match self.ast.known_value(left) {
            Value::Null | Value::Void if !self.may_do(left) => right,
            Value::Null | Value::Void => {
                self.ast.detach_children(n);
                let new = self.node(COMMA, &[left, right]);
                return self.put(n, new);
            }
            Value::Undetermined => return n,
            _ => left,
        };
        self.ast.detach_children(n);
        self.put(n, new)
    }

    /// tryFoldAdjacentLiteralLeaves: `x + "a" + ("b" + y)`.
    fn fold_adjacent(&mut self, n: Node, left: Node, right: Node) -> Node {
        let a = &self.ast;
        let mut left = left;
        while a.token(left) == ADD {
            left = a.last(left);
        }
        let (mut right_parent, mut right) = (n, right);
        while a.token(right) == ADD {
            right_parent = right;
            right = a.first(right);
        }
        if a.token(left) != STRINGLIT || !a.is_literal_value(right, false) {
            return n;
        }
        let after = a.next(right);
        let is_text = |n: Node| a.known_value(n) == Value::String;
        let around = a.parent(right_parent);
        let is_safe = after.is_null()
            || is_text(after)
            || a.token(right) == STRINGLIT && a.token(around) == ADD && is_text(a.second(around));
        if !is_safe {
            return n;
        }
        let s = a.string_value(right);
        let s = join(a.names.get(a.string(left)), s.as_deref().unwrap_or(b"null"));
        let rest = if after.is_null() { a.first(right_parent) } else { after };
        let new = self.text(&s);
        let is_rest = rest == left;
        self.ast.replace(left, new);
        let rest = if is_rest { new } else { rest };
        self.ast.detach(rest);
        self.put(right_parent, rest);
        n
    }

    fn fold_add(&mut self, n: Node, left: Node, right: Node) -> Node {
        if !self.may_be_string(n) {
            return self.fold_arithmetic(n, left, right);
        }
        let a = &self.ast;
        let is_empty = |n: Node| a.token(n) == STRINGLIT && a.string(n).0 == 0;
        if a.is_literal_value(left, false) && a.is_literal_value(right, false) {
            let is_text = |n: Node| matches!(a.token(n), STRINGLIT | ARRAYLIT);
            if !is_text(left) && !is_text(right) {
                return n;
            }
            let (Some(x), Some(y)) = (self.effects().text(left), self.effects().text(right)) else { return n };
            let new = self.text(&join(&x, &y));
            return self.put(n, new);
        }
        let rest = if is_empty(left) && self.is_kind(right, Value::String, Color::STRING) {
            right
        } else if is_empty(right) && self.is_kind(left, Value::String, Color::STRING) {
            left
        } else {
            return self.fold_adjacent(n, left, right);
        };
        self.ast.detach(rest);
        self.put(n, rest)
    }

    fn fold_arithmetic(&mut self, n: Node, left: Node, right: Node) -> Node {
        let Some(new) = self.compute(n, left, right) else { return n };
        self.place_missing(new, self.ast.place(n));
        self.put(n, new)
    }
    /// performArithmeticOp: a node without a parent, which can be one of the two.
    fn compute(&mut self, n: Node, left: Node, right: Node) -> Option<Node> {
        let t = self.ast.token(n);
        if t == ADD && (self.may_be_string(left) || self.may_be_string(right)) {
            return None;
        }
        let is_big = |n| self.is_kind(n, Value::BigInt, Color::BIGINT);
        if is_big(left) && is_big(right) {
            return self.compute_big(n, left, right);
        }
        let (x, y) = (self.effects().number(left), self.effects().number(right));
        let is_number = |n| self.is_kind(n, Value::Number, Color::NUMBER);
        if x.is_none() && y.is_none() || !is_number(left) || !is_number(right) {
            return None;
        }
        let (x, y) = match (x, y) {
            (Some(x), Some(y)) => (x, y),
            (x, y) => {
                // Java makes a copy of the one that stays.
                let (rest, negate) = match t {
                    ADD | SUB if x == Some(0.0) => (right, t == SUB),
                    ADD | SUB if y == Some(0.0) => (left, false),
                    MUL if x == Some(1.0) => (right, false),
                    MUL | DIV if y == Some(1.0) => (left, false),
                    _ => return None,
                };
                self.ast.detach(rest);
                return Some(if negate { self.node(NEG, &[rest]) } else { rest });
            }
        };
        let v = match t {
            ADD => x + y,
            SUB => x - y,
            MUL => x * y,
            DIV | MOD if y == 0.0 => return None,
            DIV => x / y,
            MOD => x % y,
            EXPONENT => power(x, y),
            BITAND => (to_int32(x) & to_int32(y)) as f64,
            BITOR => (to_int32(x) | to_int32(y)) as f64,
            BITXOR => (to_int32(x) ^ to_int32(y)) as f64,
            _ => panic!("no arithmetic: {t:?}"),
        };
        let is_short = || java_string(v).len() <= java_string(x).len() + java_string(y).len() + 1;
        (!v.is_finite() || v.abs() <= TWO_POW_53 && is_short()).then(|| self.number_node(v, Node::NULL))
    }
    fn compute_big(&mut self, n: Node, left: Node, right: Node) -> Option<Node> {
        let t = self.ast.token(n);
        let (x, y) = (self.effects().big(left), self.effects().big(right));
        if let (Some(x), Some(y)) = (&x, &y) {
            let v = match t {
                ADD => x + y,
                SUB => x - y,
                MUL => x * y,
                DIV | MOD if *y == BigInt::ZERO => return None,
                DIV => x / y,
                MOD => x % y,
                EXPONENT => x.pow(u32::try_from(y).ok()?),
                BITAND => x & y,
                BITOR => x | y,
                BITXOR => x ^ y,
                _ => return None,
            };
            return Some(self.big_node(v, n));
        }
        let is = |v: &Option<BigInt>, i: i32| v.as_ref().is_some_and(|v| *v == i.into());
        let (rest, negate) = match t {
            ADD | SUB if is(&x, 0) => (right, t == SUB),
            ADD | SUB if is(&y, 0) => (left, false),
            MUL if is(&x, 1) => (right, false),
            MUL | DIV if is(&y, 1) => (left, false),
            _ => return None,
        };
        self.ast.detach(rest);
        Some(if negate { self.node(NEG, &[rest]) } else { rest })
    }

    /// tryFoldLeftChildOp: `x & 1 & 2`.
    fn fold_left_child(&mut self, n: Node, left: Node, right: Node) -> Node {
        if self.ast.token(left) != self.ast.token(n)
            || self.effects().number(right).is_none() && self.effects().big(right).is_none()
        {
            return n;
        }
        let (x, y) = (self.ast.first(left), self.ast.last(left));
        let (new, done) = match self.compute(n, x, right) {
            Some(new) => (new, x),
            None => match self.compute(n, y, right) {
                Some(new) => (new, y),
                None => return n,
            },
        };
        self.ast.detach(done);
        let rest = self.take_first(left);
        self.ast.replace(left, rest);
        self.place_missing(new, self.ast.place(right));
        self.ast.replace(right, new);
        self.changed(n);
        n
    }

    fn fold_shift(&mut self, n: Node, left: Node, right: Node) -> Node {
        let (Some(x), Some(y)) = (self.effects().number(left), self.effects().number(right)) else { return n };
        if !is_integer(x) || !is_integer(y) || !(0.0..32.0).contains(&y) {
            return n;
        }
        let (bits, by) = (to_int32(x), y as u32);
        let v = match self.ast.token(n) {
            LSH => (bits << by) as f64,
            RSH => (bits >> by) as f64,
            _ => (bits as u32 >> by) as f64,
        };
        let new = self.number_node(v, n);
        self.put(n, new)
    }

    /// tryFoldInForcedStringContext: `new String("a") + x`.
    fn fold_new(&mut self, n: Node) -> Node {
        let a = &self.ast;
        let parent = a.parent(n);
        let is_text = a.token(parent) == ADD || a.token(parent) == GETELEM && a.last(parent) == n;
        let f = a.first(n);
        if !is_text || a.token(f) != NAME || a.names.get(a.string(f)) != b"String" {
            return n;
        }
        let value = a.next(f);
        let s = if value.is_null() { Some(vec![]) } else { self.effects().text(value) };
        let Some(s) = s else { return n };
        let new = self.text(&s);
        self.put(n, new)
    }

    fn fold_element(&mut self, n: Node, left: Node, right: Node) -> Node {
        let a = &self.ast;
        let t = a.token(left);
        if t == OBJECTLIT && a.token(right) == STRINGLIT {
            return self.fold_object_property(n, left, a.string(right));
        }
        if !matches!(t, ARRAYLIT | STRINGLIT) || a.is_lvalue(n) {
            return n;
        }
        let Some(index) = self.effects().number(right).filter(|v| v.is_finite()) else { return n };
        let i = index as i32;
        let is_key = match a.token(right) {
            STRINGLIT => i >= 0 && a.names.get(a.string(right)) == i.to_string().as_bytes(),
            _ => a.known_value(right) == Value::Number,
        };
        if !is_key || i as f64 != index {
            return n;
        }
        if t == STRINGLIT {
            let s = a.names.get(a.string(left));
            // Java only knows these characters to be one everywhere.
            let before = &s[..s.len().min((i.max(0) as usize).saturating_add(1))];
            let new = if i < 0 || i as usize >= a.text_len(left) {
                self.void_zero(left)
            } else if before.iter().all(|c| (32..=127).contains(c)) {
                let c = [s[i as usize]];
                self.text(&c)
            } else {
                return n;
            };
            return self.put(n, new);
        }
        let mut element = Node::NULL;
        for (k, c) in a.children(left).enumerate() {
            if k as i64 == i as i64 {
                element = c;
            } else if self.may_do(c) {
                return n;
            }
        }
        let new = if element.is_null() || a.token(element) == EMPTY {
            self.void_zero(if element.is_null() { left } else { element })
        } else {
            self.ast.detach(element);
            element
        };
        self.put(n, new)
    }

    fn fold_property(&mut self, n: Node) -> Node {
        let a = &self.ast;
        let left = a.first(n);
        let t = a.token(left);
        if t == OBJECTLIT {
            return self.fold_object_property(n, left, a.string(n));
        }
        if !matches!(t, ARRAYLIT | STRINGLIT) || a.names.get(a.string(n)) != b"length" || a.is_lvalue(n) {
            return n;
        }
        if t == ARRAYLIT && self.may_do(left) {
            return n;
        }
        let len = if t == ARRAYLIT { a.child_count(left) } else { a.text_len(left) };
        let new = self.ast.make_number(len as f64);
        self.put(n, new)
    }

    /// tryFoldObjectPropAccess: `{a: x}.a`.
    fn fold_object_property(&mut self, n: Node, object: Node, name: crate::names::Str) -> Node {
        let a = &self.ast;
        if a.is_lvalue(n) {
            return n;
        }
        // The value is null where there is only a setter.
        let (mut key, mut value) = (Node::NULL, Node::NULL);
        for c in a.children(object) {
            match a.token(c) {
                COMPUTED_PROP => self.unsupported(c, "computed properties after ES5"),
                SETTER_DEF if a.string(c) == name => {
                    if !key.is_null() && a.token(key) != GETTER_DEF {
                        (key, value) = (c, Node::NULL);
                    }
                }
                GETTER_DEF | STRING_KEY | MEMBER_FUNCTION_DEF if a.string(c) == name => (key, value) = (c, a.first(c)),
                _ => {}
            }
        }
        if key.is_null() || a.children(object).any(|c| (c != key || value.is_null()) && self.may_do(c)) {
            return n;
        }
        let is_getter = a.token(key) == GETTER_DEF;
        let is_called = a.is_invocation_target(n);
        if (is_getter || is_called) && (value.is_null() || a.token(value) != FUNCTION || a.uses_receiver(value)) {
            return n;
        }
        if value.is_null() {
            value = self.void_zero(key);
        } else {
            self.ast.detach(value);
        }
        if is_getter {
            value = self.node(CALL, &[value]);
            self.ast.set(value, flag::FREE_CALL, true);
        } else if is_called {
            let call = self.ast.parent(n);
            self.ast.set(call, flag::FREE_CALL, true);
        }
        self.put(n, value);
        n
    }
}

/// Math.pow: unlike in C, one to the power of something that is no number or endless is no number.
pub fn power(x: f64, y: f64) -> f64 {
    if y.is_nan() || x.abs() == 1.0 && y.is_infinite() { f64::NAN } else { x.powf(y) }
}
