//! PeepholeCollectPropertyAssignments: `var x = {}; x.a = 1;` is `var x = {a: 1};`.
use crate::decompose::{can_change, is_known_constant};
use crate::names::Str;
use crate::node::{Ast, Node, flag};
use crate::program::Program;
use crate::token::Token::*;

fn may_change(a: &Ast, n: Node) -> bool {
    can_change(a, n, &|n| is_known_constant(a, n))
}
/// The `x.a` of a statement `x.a = 1`, or null.
fn property_of_name(a: &Ast, n: Node) -> Node {
    if n.is_null() || !a.is_expr_assign(n) {
        return Node::NULL;
    }
    let to = a.first(a.first(n));
    if a.is_normal_get(to) && a.token(a.first(to)) == NAME { to } else { Node::NULL }
}

impl Program {
    pub(super) fn collect_assignments(&mut self, block: Node) {
        let mut is_changed = false;
        let mut n = self.ast.first(block);
        while !n.is_null() {
            let a = &self.ast;
            if !property_of_name(a, a.next(n)).is_null() {
                let (name, value) = if a.is_name_declaration(n) {
                    (a.first(n), a.first(a.first(n)))
                } else if a.is_expr_assign(n) {
                    (a.first(a.first(n)), a.last(a.first(n)))
                } else {
                    (Node::NULL, Node::NULL)
                };
                if !value.is_null() && a.token(name) == NAME && matches!(a.token(value), OBJECTLIT | ARRAYLIT) {
                    let name = a.string(name);
                    while self.collect(self.ast.next(n), name, value) {
                        is_changed = true;
                    }
                }
            }
            n = self.ast.next(n);
        }
        if is_changed {
            self.changed(block);
        }
    }

    /// collectProperty.
    fn collect(&mut self, n: Node, name: Str, value: Node) -> bool {
        let a = &self.ast;
        let to = property_of_name(a, n);
        if to.is_null() || a.string(a.first(to)) != name {
            return false;
        }
        let new = a.next(to);
        if self.may_do(new)
            || may_change(a, new)
            || !a.is_literal(new) && a.any(new, &|n| a.is_name_of(n, name), &|n| a.token(n) != NAME)
        {
            return false;
        }
        let done = if a.token(value) == ARRAYLIT {
            self.collect_element(value, to, new)
        } else {
            self.collect_property(value, to, new, n)
        };
        if done {
            self.ast.detach(n);
        }
        done
    }

    fn collect_element(&mut self, array: Node, to: Node, new: Node) -> bool {
        let a = &self.ast;
        let key = a.last(to);
        if a.token(to) != GETELEM || a.token(key) != NUMBER {
            return false;
        }
        let v = a.number(key);
        let len = a.child_count(array);
        if !(0.0..=2147483647.0).contains(&v) || v.trunc() != v || len + 3 < v as usize {
            return false;
        }
        let old = a.children(array).nth(v as usize);
        if let Some(old) = old {
            if a.token(old) != EMPTY {
                return false;
            }
            self.ast.detach(new);
            self.ast.replace(old, new);
            return true;
        }
        for _ in len..v as usize {
            let empty = self.ast.make(EMPTY);
            self.at(empty, array);
            self.ast.add_back(array, empty);
        }
        self.ast.detach(new);
        self.ast.add_back(array, new);
        true
    }

    fn collect_property(&mut self, object: Node, to: Node, new: Node, statement: Node) -> bool {
        let by_element = self.ast.token(to) == GETELEM;
        let name = if by_element {
            let key = self.ast.last(to);
            match self.ast.token(key) {
                STRINGLIT => self.ast.string(key),
                NUMBER => {
                    let s = self.ast.string_value(key).expect("a number has a text");
                    self.ast.names.add(&s)
                }
                _ => return false,
            }
        } else {
            self.ast.string(to)
        };
        let a = &self.ast;
        let mut old = Node::NULL;
        for c in a.children(object) {
            match a.token(c) {
                STRING_KEY | MEMBER_FUNCTION_DEF if a.string(c) == name => {
                    if may_change(a, a.first(c)) || may_change(a, new) {
                        return false;
                    }
                    old = c;
                    break;
                }
                GETTER_DEF | SETTER_DEF if a.string(c) == name => return false,
                COMPUTED_PROP => self.unsupported(c, "computed properties after ES5"),
                _ => {}
            }
        }
        self.ast.detach(new);
        let key = self.ast.make_string(STRING_KEY, name);
        self.ast.add_back(key, new);
        self.at(key, statement);
        self.ast.set(key, flag::QUOTED, by_element);
        if !old.is_null() {
            self.delete(old);
        }
        self.ast.add_back(object, key);
        true
    }
}
