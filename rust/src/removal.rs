//! GatherExternProperties and ClosureCodeRemoval.
use crate::colors::{CLOSURE_ASSERT, Color};
use crate::jsdoc::{bit, prop};
use crate::names::Str;
use crate::node::{Ast, Node, flag};
use crate::convert::number_to_string;
use rustc_hash::FxHashSet;
use crate::program::Program;
use crate::token::Token::*;

/// The names of all properties in the externs.
pub fn gather_extern_properties(p: &mut Program) {
    fn visit(p: &mut Program, n: Node) {
        let a = &p.ast;
        let is_property = match a.token(n) {
            GETPROP | MEMBER_FUNCTION_DEF | MEMBER_FIELD_DEF | GETTER_DEF | SETTER_DEF => true,
            STRING_KEY => a.token(a.parent(n)) == OBJECTLIT,
            _ => false,
        };
        if is_property {
            p.extern_properties.insert(a.string(n));
        }
        let mut c = a.first(n);
        while !c.is_null() {
            visit(p, c);
            c = p.ast.next(c);
        }
    }
    visit(p, p.externs);
}

/// Abstract methods, and calls of goog.asserts.
pub fn remove_closure_code(p: &mut Program) {
    let names = &mut p.ast.names;
    let (names, asserts) = ([names.add(b"abstractMethod"), names.add(b"goog")], names.add(b"asserts"));
    let mut x = Found { methods: vec![], calls: vec![], names, asserts };
    x.find(p, p.js);
    for n in x.methods {
        // What is assigned to several names goes from all.
        let value = p.ast.last(n);
        let mut last = n;
        let mut up = p.ast.parent(n);
        loop {
            if p.ast.token(up) == EXPR_RESULT {
                p.ast.detach(up);
                break;
            }
            p.ast.detach(value);
            p.ast.replace(last, value);
            if p.ast.token(up) != ASSIGN || !p.ast.is_qualified_name(p.ast.first(up)) {
                break;
            }
            last = up;
            up = p.ast.parent(up);
        }
    }
    for n in x.calls {
        let parent = p.ast.parent(n);
        if p.ast.token(parent) == EXPR_RESULT {
            p.ast.detach(parent);
            continue;
        }
        let first = p.ast.second(n);
        let new = if first.is_null() {
            let new = p.undefined();
            p.ast.set_place_of_tree(new, p.ast.place(n));
            p.set_color(new, Color::NULL);
            p.set_color(p.ast.first(new), Color::NULL);
            new
        } else {
            p.ast.detach(first);
            p.set_color(first, p.color(n));
            first
        };
        p.ast.replace(n, new);
    }
}

struct Found {
    methods: Vec<Node>,
    calls: Vec<Node>,
    names: [Str; 2],
    asserts: Str,
}
impl Found {
    fn find(&mut self, p: &Program, n: Node) {
        let a = &p.ast;
        a.children(n).for_each(|c| self.find(p, c));
        match a.token(n) {
            ASSIGN => {
                let (to, value) = (a.first(n), a.last(n));
                let is_abstract = |d| a.docs.has(d, bit::ABSTRACT) && !a.docs.has(d, bit::CONSTRUCTOR);
                if a.is_qualified_as(value, &self.names) && a.is_qualified_name(to)
                    || is_empty_function(a, value) && a.doc(n).is_some_and(is_abstract)
                {
                    self.methods.push(n);
                }
            }
            CALL => {
                let c = p.color(a.first(n));
                if c != Color::NULL && p.colors.flags(c) & CLOSURE_ASSERT != 0 || self.is_assertion(a, a.first(n)) {
                    self.calls.push(n);
                }
            }
            _ => {}
        }
    }

    /// AssertionFunctionLookup.lookupByCallee.
    fn is_assertion(&self, a: &Ast, f: Node) -> bool {
        a.token(f) == GETPROP
            && a.is_qualified_as(a.first(f), &[self.asserts, self.names[1]])
            && matches!(
                a.names.get(a.string(f)),
                b"assert"
                    | b"assertArray"
                    | b"assertBoolean"
                    | b"assertElement"
                    | b"assertFunction"
                    | b"assertInstanceof"
                    | b"assertNumber"
                    | b"assertObject"
                    | b"assertString"
            )
    }
}

fn is_empty_function(a: &Ast, n: Node) -> bool {
    a.token(n) == FUNCTION && a.is_function_expression(n) && a.first(a.last(n)).is_null()
}

/// ReplaceIdGenerators: there are none in the programs so far.
pub fn replace_id_generators(p: &mut Program) {
    for n in (1..p.ast.len() as u32).map(Node) {
        if p.ast.doc(n).is_some_and(|d| p.ast.docs.get(d, prop::ID_GENERATOR).is_some()) && p.is_in_js(n) {
            p.unsupported(n, "an id generator");
        }
    }
}

/// ClosureOptimizePrimitives: goog.object.create and createSet with constants are object literals.
pub fn primitives(p: &mut Program) {
    for n in (1..p.ast.len() as u32).map(Node) {
        let a = &p.ast;
        if a.token(n) != CALL || !a.is_in_program(n) || !p.is_in_js(n) {
            continue;
        }
        let f = a.first(n);
        if crate::disambiguate::is_property_reflection(a, f) {
            let name = p.ast.names.add(b"JSCompiler_renameProperty");
            if p.ast.token(f) == NAME && p.ast.string(f) == name {
                continue;
            }
            let new = p.ast.make_string(NAME, name);
            p.at(new, f);
            p.ast.replace(f, new);
            p.ast.set(n, flag::FREE_CALL, true);
            p.changed(n);
            continue;
        }
        let is_set = match a.names.get(a.string(f)) {
            _ if !matches!(a.token(f), NAME | GETPROP) => continue,
            b"goog$object$create" | b"module$contents$goog$object_create" if a.token(f) == NAME => false,
            b"goog$object$createSet" | b"module$contents$goog$object_createSet" if a.token(f) == NAME => true,
            s @ (b"create" | b"createSet") if a.token(f) == GETPROP => {
                let of = a.first(f);
                let is = |n: Node, t, s: &[u8]| a.token(n) == t && a.names.get(a.string(n)) == s;
                if !is(of, GETPROP, b"object") || !is(a.first(of), NAME, b"goog") {
                    continue;
                }
                s == b"createSet"
            }
            _ => continue,
        };
        let is_key = |c: Node| matches!(a.token(c), STRINGLIT | NUMBER);
        let text = |c: Node| if a.token(c) == NUMBER { number_to_string(a.number(c)).into_bytes() } else { a.names.get(a.string(c)).to_vec() };
        let all: Vec<Node> = a.children(n).skip(1).collect();
        if is_set {
            let mut seen = FxHashSet::default();
            if !all.iter().all(|&c| is_key(c) && seen.insert(text(c))) {
                continue;
            }
        } else if all.len() % 2 != 0 || !all.iter().step_by(2).all(|&c| is_key(c)) {
            continue;
        }
        let new = p.ast.make(OBJECTLIT);
        p.at(new, n);
        for part in all.chunks(if is_set { 1 } else { 2 }) {
            let mut key = part[0];
            let value = part.get(1).copied().unwrap_or_else(|| p.ast.make(TRUE));
            if is_set {
                p.at(value, key);
            } else {
                p.ast.detach(value);
            }
            p.ast.detach(key);
            if p.ast.token(key) == NUMBER {
                let s = p.ast.names.add(number_to_string(p.ast.number(key)).as_bytes());
                let old = std::mem::replace(&mut key, p.ast.make_string(STRINGLIT, s));
                p.at(key, old);
            }
            p.ast.set_token(key, STRING_KEY);
            p.ast.set(key, flag::QUOTED, true);
            p.ast.add_back(key, value);
            p.ast.add_back(new, key);
        }
        p.put(n, new);
    }
}
