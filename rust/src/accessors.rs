//! GatherGetterAndSetterProperties: the names of the properties that have a getter or a setter
//! somewhere, in an object, a class or a call of Object.defineProperty and the like.
use crate::names::Str;
use crate::node::{Ast, Node};
use crate::program::Program;
use crate::token::Token::*;
use rustc_hash::FxHashMap;

pub const GETTER: u8 = 1;
pub const SETTER: u8 = 2;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum By {
    Property,
    Properties,
    Create,
}

/// Whether a call is one of Object.defineProperty, Object.defineProperties and Object.create with
/// all arguments.
pub fn defined_by(a: &Ast, call: Node) -> Option<By> {
    let f = a.first(call);
    if a.token(f) != GETPROP {
        return None;
    }
    let (by, count) = match a.names.get(a.string(f)) {
        b"defineProperty" => (By::Property, 4),
        b"defineProperties" => (By::Properties, 3),
        b"create" => (By::Create, 3),
        _ => return None,
    };
    let is = |n: Node, t, s: &[u8]| a.token(n) == t && a.names.get(a.string(n)) == s;
    let of = a.first(f);
    let is_object = is(of, NAME, b"Object")
        || is(of, GETPROP, b"Object") && {
            let g = a.first(of);
            is(g, NAME, b"$jscomp$global") || is(g, GETPROP, b"global") && is(a.first(g), NAME, b"$jscomp")
        };
    (is_object && a.child_count(call) == count).then_some(by)
}

pub fn gather(p: &mut Program) {
    let a = &p.ast;
    let mut found: FxHashMap<Str, u8> = FxHashMap::default();
    let mut add = |n: Node, s: Str, kind: u8| {
        if found.get(&s).is_none_or(|k| k & kind != kind) && a.is_in_program(n) {
            *found.entry(s).or_default() |= kind;
        }
    };
    for n in (1..a.len() as u32).map(Node) {
        match a.token(n) {
            GETTER_DEF => add(n, a.string(n), GETTER),
            SETTER_DEF => add(n, a.string(n), SETTER),
            CALL => {
                let Some(by) = defined_by(a, n) else { continue };
                let what = a.next(a.second(n));
                let mut describe = |name: Str, d: Node| {
                    if a.token(d) == OBJECTLIT {
                        for k in a.children(d).filter(|&k| matches!(a.token(k), STRING_KEY | MEMBER_FUNCTION_DEF)) {
                            match a.names.get(a.string(k)) {
                                b"get" => add(n, name, GETTER),
                                b"set" => add(n, name, SETTER),
                                _ => {}
                            }
                        }
                    }
                };
                if by == By::Property && a.token(what) == STRINGLIT {
                    describe(a.string(what), a.next(what));
                } else if by != By::Property && a.token(what) == OBJECTLIT {
                    for k in a.children(what).filter(|&k| a.token(k) == STRING_KEY) {
                        describe(a.string(k), a.first(k));
                    }
                }
            }
            _ => {}
        }
    }
    p.accessors = found;
}
