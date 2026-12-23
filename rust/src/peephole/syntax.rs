//! PeepholeSubstituteAlternateSyntax: the same in fewer characters.
use crate::names::Str;
use crate::node::{Node, flag};
use crate::print::precedence;
use crate::program::Program;
use crate::token::Token::{self, *};
use crate::util::Value;

fn is_associative(t: Token) -> bool {
    matches!(t, AND | OR | COALESCE | BITOR | BITXOR | BITAND)
}

impl Program {
    /// With `free`, a call without a receiver.
    fn set_free(&mut self, call: Node, free: bool) {
        self.ast.set(call, flag::FREE_CALL, free);
    }
    fn is(&self, n: Node, s: &[u8]) -> bool {
        self.ast.token(n) == NAME && self.ast.names.get(self.ast.string(n)) == s
    }

    pub(super) fn substitute_syntax(&mut self, n: Node, late: bool) -> Node {
        let a = &self.ast;
        let first = a.first(n);
        match a.token(n) {
            ASSIGN_SUB => {
                let mut right = a.last(n);
                let is_negative = a.token(right) == NEG;
                if is_negative {
                    right = a.first(right);
                }
                if a.token(right) != NUMBER || a.number(right) != 1.0 {
                    return n;
                }
                self.ast.detach(first);
                let new = self.node(if is_negative { INC } else { DEC }, &[first]);
                self.put(n, new)
            }
            TRUE | FALSE if late => {
                let value = a.token(n) == TRUE;
                let is_compared = matches!(a.token(a.parent(n)), EQ | GT | GE | LE | LT | NE);
                let mut new = self.ast.make_number((value == is_compared) as u8 as f64);
                if !is_compared {
                    new = self.node(NOT, &[new]);
                    self.at_tree(new, n);
                }
                self.put(n, new)
            }
            NEW => {
                if !self.normalized || a.token(first) != NAME {
                    return n;
                }
                let argument = a.next(first);
                let is_same = match a.names.get(a.string(first)) {
                    b"Object" | b"Array" | b"Error" => true,
                    b"RegExp" => argument.is_null() || a.token(argument) == STRINGLIT,
                    _ => false,
                };
                if !is_same {
                    return n;
                }
                self.ast.set_token(n, CALL);
                self.set_free(n, true);
                self.changed(n);
                self.reduce_call(n)
            }
            CALL => self.reduce_call(n),
            RETURN if !first.is_null() => {
                if a.token(first) == VOID && !self.may_do(a.first(first)) || self.is(first, b"undefined") {
                    self.ast.detach(first);
                    self.changed(n);
                }
                n
            }
            EXPR_RESULT if a.token(first) == COMMA && !late && a.token(a.parent(n)) != LABEL => {
                self.ast.detach(first);
                let left = self.split_comma(first, false, n);
                self.ast.add_back(n, left);
                self.at(n, left);
                self.changed(left);
                left
            }
            NAME if self.normalized && a.is_undefined(n) && !a.is_lvalue(n) => {
                let new = self.void_zero(n);
                self.put(n, new)
            }
            ARRAYLIT if late => self.split_strings(n),
            GETPROP if self.normalized && self.is(first, b"window") => {
                let s = a.string(n);
                if !matches!(a.names.get(s), b"Object" | b"Array" | b"Error" | b"RegExp" | b"Math") {
                    return n;
                }
                let parent = a.parent(n);
                let new = self.ast.make_string(NAME, s);
                self.put(n, new);
                if matches!(self.ast.token(parent), CALL | OPTCHAIN_CALL) {
                    self.set_free(parent, true);
                }
                new
            }
            TEMPLATELIT => self.unsupported(n, "templates after ES5"),
            AND | OR | BITOR | BITXOR | BITAND | COALESCE if late => self.rotate(n),
            MUL if late && !self.may_do(n) => self.rotate_commutative(n),
            _ => n,
        }
    }

    /// splitComma: what is right of the commas goes after a statement, `n` has no parent.
    fn split_comma(&mut self, mut n: Node, insert: bool, after: Node) -> Node {
        let place = |p: &mut Program, e: Node| {
            let new = p.node(EXPR_RESULT, &[e]);
            p.at(new, e);
            p.ast.insert_after(new, after);
        };
        while self.ast.token(n) == COMMA {
            let (left, right) = (self.ast.first(n), self.ast.last(n));
            self.ast.detach_children(n);
            if self.ast.token(right) == COMMA {
                self.split_comma(right, true, after);
            } else {
                place(self, right);
            }
            n = left;
        }
        if insert {
            place(self, n);
        }
        n
    }

    /// tryReduceCall.
    fn reduce_call(&mut self, n: Node) -> Node {
        let a = &self.ast;
        let f = a.first(n);
        if a.token(f) != NAME {
            return self.call_bound(n);
        }
        let argument = a.next(f);
        let count = a.child_count(n) - 1;
        let new = match a.names.get(a.string(f)) {
            b"Object" if self.normalized && count == 0 => self.ast.make(OBJECTLIT),
            b"Array" if self.normalized => {
                let keeps = match a.token(argument) {
                    _ if count != 1 => count > 1,
                    STRINGLIT | ARRAYLIT => true,
                    NUMBER if a.number(argument) == 0.0 => false,
                    _ => return n,
                };
                self.ast.detach(f);
                let new = self.ast.make(ARRAYLIT);
                if keeps {
                    self.ast.move_children(n, new);
                }
                new
            }
            b"Boolean" if count == 1 => {
                self.ast.detach(argument);
                let new = if self.ast.known_value(argument) == Value::Boolean {
                    argument
                } else {
                    let not = self.node(NOT, &[argument]);
                    self.at(not, n);
                    self.node(NOT, &[not])
                };
                self.put(n, new);
                return n;
            }
            b"String" if count == 1 && a.is_immutable(argument) => {
                self.ast.detach(argument);
                let empty = self.ast.make_string(STRINGLIT, Str(0));
                self.at(empty, f);
                self.node(ADD, &[empty, argument])
            }
            _ => return n,
        };
        self.put(n, new)
    }

    /// tryFoldImmediateCallToBoundFunction: `goog.bind(f, x, 1)(2)` is `f.call(x, 1, 2)`.
    fn call_bound(&mut self, n: Node) -> Node {
        let a = &self.ast;
        let bind = a.first(n);
        if a.token(bind) != CALL {
            return n;
        }
        let f = a.first(bind);
        let next = a.next(f);
        let is_goog = |s: &[u8], flat: &[u8]| {
            self.is(f, flat) || a.token(f) == GETPROP && a.names.get(a.string(f)) == s && self.is(a.first(f), b"goog")
        };
        let after = |n: Node| if n.is_null() { n } else { a.next(n) };
        let is_prototype_call = || {
            // Function.prototype.bind.call
            let names: [&[u8]; 3] = [b"call", b"bind", b"prototype"];
            let mut x = f;
            for s in names {
                if a.token(x) != GETPROP || a.names.get(a.string(x)) != s {
                    return false;
                }
                x = a.first(x);
            }
            self.is(x, b"Function")
        };
        let (target, this, mut parameter) = if is_goog(b"bind", b"goog$bind") || is_prototype_call() {
            (next, after(next), after(after(next)))
        } else if is_goog(b"partial", b"goog$partial") {
            (next, Node::NULL, after(next))
        } else if a.token(f) == GETPROP && a.names.get(a.string(f)) == b"bind" && a.token(a.first(f)) == FUNCTION {
            (a.first(f), next, after(next))
        } else {
            return n;
        };
        if target.is_null() {
            return n;
        }
        self.ast.detach(target);
        self.ast.replace(bind, target);
        let mut last = target;
        while !parameter.is_null() {
            let copy = self.copy_tree(parameter);
            self.ast.insert_after(copy, last);
            last = copy;
            parameter = self.ast.next(parameter);
        }
        let has_this = !this.is_null() && !self.ast.is_undefined(this);
        if has_this {
            let next = self.ast.next(target);
            self.ast.detach(target);
            let call = self.ast.names.add(b"call");
            let new = self.ast.make_string(GETPROP, call);
            self.ast.add_back(new, target);
            self.at(new, target);
            if next.is_null() { self.ast.add_back(n, new) } else { self.ast.insert_before(new, next) }
            let this = self.copy_tree(this);
            self.ast.insert_after(this, new);
        }
        self.set_free(n, !has_this);
        self.changed(n);
        n
    }

    // --- late

    /// tryMinimizeStringArrayLiteral: `"a b c".split(" ")`.
    fn split_strings(&mut self, n: Node) -> Node {
        let a = &self.ast;
        let count = a.child_count(n);
        if a.children(n).any(|c| a.token(c) != STRINGLIT) || count * 2 <= ".split('.')".len() {
            return n;
        }
        let all: Vec<&[u8]> = a.children(n).map(|c| a.names.get(a.string(c))).collect();
        let by: &[u8] = if a.children(n).all(|c| a.text_len(c) == 1) {
            b""
        } else {
            let found = b" ;,{}".iter().position(|by| all.iter().all(|s| !s.contains(by)));
            match found {
                Some(i) => &b" ;,{}"[i..i + 1],
                None => return n,
            }
        };
        let mut text = vec![];
        for (i, s) in all.iter().enumerate() {
            text = if i == 0 { s.to_vec() } else { crate::values::join(&crate::values::join(&text, by), s) };
        }
        let (text, by) = (self.text(&text), self.text(by));
        let split = self.ast.names.add(b"split");
        let f = self.ast.make_string(GETPROP, split);
        self.ast.add_back(f, text);
        let new = self.node(CALL, &[f, by]);
        self.at_tree(new, n);
        self.put(n, new)
    }

    /// tryRotateAssociativeOperator: `a && (b && c)`.
    fn rotate(&mut self, n: Node) -> Node {
        let a = &self.ast;
        let (t, right) = (a.token(n), a.last(n));
        if a.token(right) == t {
            let (x, y, z) = (a.first(n), a.first(right), a.last(right));
            for c in [x, y, z] {
                self.ast.detach(c);
            }
            let left = self.node(t, &[x, y]);
            self.at(left, n);
            let new = self.node(t, &[left, z]);
            self.at(new, right);
            return self.put(n, new);
        }
        if matches!(t, BITOR | BITXOR | BITAND) && !self.may_do(n) { self.rotate_commutative(n) } else { n }
    }
    /// tryRotateCommutativeOperator: `a * (b / c)` is `b / c * a`.
    fn rotate_commutative(&mut self, n: Node) -> Node {
        let a = &self.ast;
        let (t, right) = (a.token(n), a.last(n));
        let mut left = a.first(n);
        while a.token(left) == t && is_associative(t) {
            left = a.first(left);
        }
        let of = |n: Node| precedence(a.token(n));
        if of(right) == of(n) && of(left) != of(n) {
            self.ast.detach(right);
            self.ast.replace(left, right);
            self.ast.add_back(n, left);
            self.changed(n);
        }
        n
    }
}
